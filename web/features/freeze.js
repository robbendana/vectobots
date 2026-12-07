// MegaBots feature: freeze recorder. A worker pings the page; if the page stops answering for 4 seconds the worker tells the server
// what the page was last doing (the last events and the begin/end of its big calls), so a "Page Unresponsive" freeze names its own cause in the server log.
(() => {
  if (typeof Worker === "undefined" || typeof Blob === "undefined") return;
  let w;
  try {
    const src = `
      let stack = [], user = [], other = [], last = Date.now(), sent = 0, hidden = false, tick = Date.now(), page = '';
      onmessage = (e) => { if (e.data.page !== undefined) page = e.data.page; if (e.data.vis !== undefined) { hidden = e.data.vis; last = Date.now(); } else if (e.data.crumb) { const { crumb: c, kind: k } = e.data; if (k === 'b') { stack.push(c); other.push('begin ' + c); } else if (k === 'e') { const i = stack.lastIndexOf(c); if (i >= 0) stack.splice(i, 1); other.push('end ' + c); } else if (k === 'u') { user.push(c); user = user.slice(-10); } else other.push(c); other = other.slice(-40); stack = stack.slice(-30); } else last = Date.now(); };
      setInterval(() => {
        const late = Date.now() - tick > 2500; tick = Date.now(); // the worker itself was asleep (sleep, lock): not a page freeze
        const gap = Date.now() - last;
        if (late) last = Date.now();
        else if (!hidden && gap > 4000 && Date.now() - sent > 60000) {
          sent = Date.now();
          fetch(${JSON.stringify(location.origin + "/api/stall")}, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ stalledMs: gap, openCalls: stack, userMarks: user, lastMarks: other, page }), credentials: "include" }).catch(() => {});
        }
      }, 1000);`;
    w = new Worker(URL.createObjectURL(new Blob([src], { type: "text/javascript" })));
  } catch { return; }
  const copy = []; // the same marks kept on the page, for stalls that end on their own
  const stamp = () => new Date().toISOString().slice(11, 23);
  const crumb = (c, kind = "o") => { const t = `${String(c).slice(0, 120)}`; copy.push(`${stamp()} ${kind} ${t}`); if (copy.length > 60) copy.shift(); try { w.postMessage({ crumb: kind === "u" ? `${stamp()} ${t} ${location.hash.slice(0, 40)}` : t, kind }); } catch { /* worker gone */ } };
  setInterval(() => { try { w.postMessage({ page: location.hash.slice(0, 80) }); w.postMessage({ ping: 1 }); } catch { /* worker gone */ } }, 1000);
  const vis = () => { try { w.postMessage({ vis: document.visibilityState !== "visible" }); } catch { /* worker gone */ } };
  document.addEventListener("visibilitychange", vis); vis();
  for (const t of ["click", "input", "touchstart", "keydown", "hashchange", "visibilitychange"]) addEventListener(t, (e) => crumb(`${t} ${e.target?.id || (typeof e.target?.className === "string" ? e.target.className : "")}`, "u"), true);
  // Begin and end marks around the page's big calls. A call that never returns leaves its "begin" as the last mark in the report.
  const labels = new WeakMap();
  const label = (fn) => { let l = labels.get(fn); if (!l) { l = String(fn).replace(/\s+/g, " ").slice(0, 50); labels.set(fn, l); } return l; };
  const wrap = (name, fn) => { const nm = `${name} ${label(fn)}`; return function (...args) { crumb(nm, "b"); try { return fn.apply(this, args); } finally { crumb(nm, "e"); } }; };
  const patch = () => {
    for (const n of ["render", "renderChat", "load"]) try { if (typeof window[n] === "function" && !window[n].__fz) { window[n] = Object.assign(wrap(n, window[n]), { __fz: 1 }); } } catch { /* not writable */ }
    try { MB._sideParts = MB._sideParts.map((fn, i) => (fn.__fz ? fn : Object.assign(wrap(`sidePart ${i}`, fn), { __fz: 1 }))); } catch { /* none */ }
    if (!MB._emit.__fz) {
      const emit = function (e) { const ls = this._listeners[e.type] || []; const en = `emit ${e.type} x${ls.length}`; crumb(en, "b"); ls.forEach((fn, i) => { const ln = `listener ${e.type}#${i} ${label(fn)}`; crumb(ln, "b"); try { fn(e); } catch (err) { console.error(err); } crumb(ln, "e"); }); crumb(en, "e"); };
      MB._emit = Object.assign(emit, { __fz: 1 });
    }
  };
  // Slow stretches the browser itself measured (long-animation-frame carries which script and function), kept for the report.
  const slow = [];
  for (const type of ["long-animation-frame", "longtask"]) try {
    new PerformanceObserver((l) => { for (const x of l.getEntries()) { slow.push(`${type} ${Math.round(x.duration)}ms ${(x.scripts || []).slice(0, 3).map((s) => `${s.sourceURL || ""}:${s.sourceFunctionName || ""}@${s.sourceCharPosition}`).join(",")}`); if (slow.length > 10) slow.shift(); } }).observe({ type, buffered: true });
  } catch { /* type not supported */ }
  // A stall that ended on its own (2 s or more) is reported too, with what the browser measured.
  let lastTick = Date.now(), skip = 0;
  document.addEventListener("visibilitychange", () => { lastTick = Date.now(); skip = 1; }); // switching apps stops timers: not a freeze
  setInterval(() => {
    const now = Date.now(), gap = now - lastTick; lastTick = now;
    if (skip) { skip = 0; return; }
    if (gap > 2000 && gap < 20000 && document.visibilityState === "visible") setTimeout(() => fetch("/api/stall", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ endedAfterMs: gap, slow, marks: copy.slice(-40), page: location.hash.slice(0, 80) }) }).catch(() => {}), 0);
  }, 500);
  // How a slow draw splits between our code and the browser laying the page out (read straight after the draw). Only slow draws are kept.
  const lagStart = setInterval(() => { if (typeof MB === "undefined") return; clearInterval(lagStart); MB.lag = (name, o) => { try { if (name === "chat" && (o.patch || 0) + (o.layout || 0) < 40) return; crumb(`lag ${name} ${Object.entries(o).map(([k, v]) => `${k}=${v}`).join(" ")}`); } catch { /* none */ } }; }, 200);
  const wait = setInterval(() => { if (typeof MB !== "undefined" && MB.on && MB._emit) { clearInterval(wait); patch(); for (const k of ["status", "message", "bots", "resync", "liveFeed", "artifact"]) try { MB.on(k, (e) => crumb(`event ${k} ${e && (e.type || e.botId || "")}`)); } catch { /* unknown event */ } } }, 500);
})();

// Settings > Computer > App freezes: the reports the recorder above sent to the server, so a freeze can be read without a shell on the server.
(() => {
  const wait = setInterval(() => {
    if (typeof MB === "undefined" || !MB.settingsTab || !MB.api) return;
    clearInterval(wait);
    const { esc } = MB;
    const secs = (ms) => (ms >= 10000 ? Math.round(ms / 1000) : Math.round(ms / 100) / 10);
    const stamp = (at) => MB.zone.fmt({ weekday: "short", month: "short", day: "numeric", hour: "numeric", minute: "2-digit" }, at);
    const text = (s) => [`${stamp(s.at)}: the page ${s.ended ? "was stuck" : "is stuck"} for ${secs(s.ms)} seconds${s.ended ? " and then recovered" : ""}.`, s.page && `Screen: ${s.page}`, s.openCalls && `Calls still open: ${s.openCalls}`, s.userMarks && `Your last taps: ${s.userMarks}`, s.slow && `Slow parts: ${s.slow}`, s.lastMarks && `Last steps: ${s.lastMarks}`].filter(Boolean).join("\n");
    const chev = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 9l6 6 6-6"/></svg>';
    const row = (s) => `<div class="mb-row srow fz-row"><div class="grow"><div class="s-t">Stuck for ${secs(s.ms)} seconds</div>
      <div class="mb-sub">${esc(stamp(s.at))}. ${s.ended ? "It recovered on its own." : "It had not recovered when this was sent."}</div>
      <button type="button" class="rm-more fz-tog" aria-expanded="false" data-fz-tog>Details${chev}</button><pre class="fz-pre" hidden>${esc(text(s))}</pre></div></div>`;
    MB.settingsTab({
      id: "freezes", title: "App freezes", order: 46, page: "computer",
      words: "freeze frozen stuck lag unresponsive slow page stalled report",
      async summary() {
        const r = await MB.api("GET", "/api/stalls");
        const n = (r.stalls || []).length;
        return n ? `${n} saved` : "None saved";
      },
      async render(el) {
        el.innerHTML = '<div class="d-sub">Loading…</div>';
        let list = [];
        try { list = (await MB.api("GET", "/api/stalls")).stalls || []; } catch (err) { el.innerHTML = '<div class="d-sub">Could not load the reports.</div>'; return; }
        let shown = 20;
        const draw = () => {
          el.innerHTML = `<div class="d-card"><div class="mb-row srow"><div class="grow">${MB.learn("freeze-reports")}</div></div>
            ${list.length ? list.slice(0, shown).map(row).join("") : '<div class="mb-row srow"><div class="grow"><div class="s-t">No freezes saved</div></div></div>'}
            ${list.length > shown ? `<div class="mb-row srow"><div class="grow"><button type="button" class="rm-more" data-fz-older>Show older (${list.length - shown})</button></div></div>` : ""}</div>
            ${list.length ? '<div class="s-acts fz-acts"><button type="button" class="mb-btn" data-fz-copy>Copy all</button><button type="button" class="mb-btn ghost" data-fz-clear>Clear</button></div>' : ""}`;
          el.querySelector("[data-fz-older]")?.addEventListener("click", () => { shown += 20; draw(); });
          for (const t of el.querySelectorAll("[data-fz-tog]")) t.addEventListener("click", () => {
            const open = t.getAttribute("aria-expanded") !== "true";
            t.setAttribute("aria-expanded", String(open));
            t.nextElementSibling.hidden = !open;
          });
          el.querySelector("[data-fz-copy]")?.addEventListener("click", async (e) => {
            try { await navigator.clipboard.writeText(list.map(text).join("\n\n")); e.target.textContent = "Copied"; } catch { e.target.textContent = "Could not copy"; }
          });
          el.querySelector("[data-fz-clear]")?.addEventListener("click", async () => {
            if (!(await MB.confirm({ title: "Clear all saved freezes?", body: "This erases the reports. They help find why the app froze.", ok: "Clear", danger: true }))) return;
            await MB.api("DELETE", "/api/stalls").catch(() => {});
            list = []; draw();
          });
        };
        draw();
      },
    });
  }, 300);
})();
