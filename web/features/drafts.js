// MegaBots feature: drafts. Draft cards for emails and messages (Send / Edit / Discard).
// See megabots-master-spec.md, Part 2, WP7.
(() => {
  const esc = (x) => MB.esc(x);
  const GRANT_MS = 15 * 60000;
  // Edit state per card (message id). The core re-renders the chat on every live event,
  // so what the user is typing lives here and render() restores it.
  const edits = new Map(); // id -> { values, focus, sel, busy, error }

  const ICON_CHECK = '<svg viewBox="0 0 24 24"><path d="M5 12.5l4.5 4.5L19 7.5"/></svg>';
  const FIELDS = { email: [["to", "To"], ["cc", "Cc"], ["subject", "Subject"]], message: [["to", "To"]] };

  const text = (s) => esc(s || "").replace(/\n/g, "<br>");

  function rows(d) {
    const list = d.kind === "email" ? [["To", d.to], ["Cc", d.cc], ["Subject", d.subject]] : [["To", d.to]];
    const html = list.filter(([, v]) => v).map(([k, v]) => `<div class="dr-row"><span class="dr-k">${k}</span><span class="dr-v">${esc(v)}</span></div>`).join("");
    return html ? `<div class="dr-head">${html}</div>` : "";
  }

  function editForm(m, d, st) {
    const v = st.values;
    const fields = (FIELDS[d.kind] || FIELDS.message).map(([f, label]) => `<label class="mb-field dr-f"><span>${f === "to" && d.kind === "message" ? "Where it goes" : label}</span>
      <input data-f="${f}" value="${esc(v[f] || "")}" maxlength="${f === "subject" ? 300 : 1000}" autocomplete="off"></label>`).join("");
    return `${fields}<label class="mb-field dr-f"><span>Message</span><textarea data-f="body" rows="8" maxlength="20000">${esc(v.body || "")}</textarea></label>
      ${st.error ? `<div class="dr-error">${esc(st.error)}</div>` : ""}
      <div class="dr-actions">
        <button class="mb-btn primary" data-act="send" ${st.busy ? "disabled" : ""}>Send</button>
        <button class="mb-btn" data-act="save" ${st.busy ? "disabled" : ""}>Save</button>
        <button class="mb-btn" data-act="cancel" ${st.busy ? "disabled" : ""}>Cancel</button>
      </div>`;
  }

  function render(m) {
    const d = m.question.draft;
    const st = edits.get(m.id);
    const kindLabel = d.kind === "email" ? "Email draft" : "Message draft";
    let head = `<div class="dr-tag">${kindLabel}</div>`;
    let body = "", foot = "";
    if (d.status === "pending") {
      if (st) {
        body = editForm(m, d, st);
      } else {
        body = `${rows(d)}<div class="dr-body">${text(d.body)}</div>`;
        foot = `<div class="dr-actions">
          <button class="mb-btn primary" data-act="send">Send</button>
          <button class="mb-btn" data-act="edit">Edit</button>
          <button class="mb-btn danger" data-act="discard">Discard</button></div>`;
      }
    } else if (d.status === "approved") {
      const late = Date.now() - (d.approvedAt || 0) > GRANT_MS;
      body = `${rows(d)}<div class="dr-body">${text(d.body)}</div>`;
      foot = `<div class="dr-state ${late ? "warn" : ""}">${late ? "Approved, not sent yet" : "Approved, waiting for the Bot to send it"}</div>`;
    } else if (d.status === "sent") {
      body = `${rows(d)}<div class="dr-body">${text(d.body)}</div>`;
      foot = `<div class="dr-state ok">${ICON_CHECK}<span>Sent ${esc(MB.when(d.sentAt || m.at))} to ${esc(d.cc ? `${d.to}, ${d.cc}` : d.to)}</span></div>`;
    } else {
      body = `${rows(d)}<div class="dr-body">${text(d.body)}</div>`;
      foot = `<div class="dr-state">Discarded</div>`;
    }
    return `<div class="mb-draft dr-${esc(d.status)}">${head}${body}${foot}</div>`;
  }

  function collect(el) {
    const v = {};
    el.querySelectorAll("[data-f]").forEach((i) => (v[i.dataset.f] = i.value));
    return v;
  }

  // Catches the common slips before asking the server (which checks again).
  function problem(d, v) {
    if (!(v.body || "").trim()) return "The draft has no text. Write the body first.";
    if (d.kind !== "email") return (v.to || "").trim() ? "" : "Say where this message goes.";
    const list = (s) => (s || "").split(/[,;\n]/).map((x) => x.trim()).filter(Boolean);
    if (!list(v.to).length) return "Add at least one recipient in To.";
    const badAddr = [...list(v.to), ...list(v.cc)].find((a) => !/^[^\s@]+@[^\s@]+\.[^\s@]+>?$/.test(a.replace(/^.*</, "")));
    return badAddr ? `"${badAddr}" doesn't look like an email address.` : "";
  }

  async function call(m, el, act) {
    const base = `/api/bots/${m.botId}/drafts/${m.id}`;
    const st = edits.get(m.id);
    const d = m.question.draft;
    try {
      if (act === "send") {
        const values = st ? (el.querySelector("[data-f]") ? collect(el) : st.values) : null;
        if (st) {
          st.values = values;
          st.error = problem(d, values);
          st.busy = !st.error;
          MB.refresh();
          if (st.error) return;
        }
        await MB.api("POST", `${base}/send`, values || {});
        edits.delete(m.id);
      } else if (act === "save") {
        st.values = collect(el);
        st.error = problem(d, st.values);
        st.busy = !st.error;
        MB.refresh();
        if (st.error) return;
        await MB.api("POST", `${base}/save`, st.values);
        edits.delete(m.id);
        MB.toast("Draft saved.");
      } else if (act === "discard") {
        if (!(await MB.confirm({ title: "Discard this draft?", body: "The Bot won't send it.", ok: "Discard", danger: true }))) return;
        await MB.api("POST", `${base}/discard`, {});
      }
    } catch (err) {
      if (st) { st.busy = false; st.error = err.message || "That didn't work. Try again."; }
      else MB.toast(err.message || "That didn't work. Try again.");
    }
    MB.refresh();
  }

  function onClick(e, m, el) {
    const b = e.target.closest("[data-act]");
    if (!b || b.disabled) return;
    const act = b.dataset.act;
    const d = m.question.draft;
    if (act === "edit") {
      edits.set(m.id, { values: { to: d.to, cc: d.cc, subject: d.subject, body: d.body }, busy: false, error: "" });
      MB.refresh();
      document.querySelector(`.mb-card[data-id="${m.id}"] [data-f="body"]`)?.focus();
    } else if (act === "cancel") {
      edits.delete(m.id);
      MB.refresh();
    } else {
      call(m, el, act);
    }
  }

  // Keep typing and focus across chat re-renders.
  document.addEventListener("input", (e) => {
    const f = e.target.closest?.(".mb-draft [data-f]");
    const card = f?.closest(".mb-card");
    const st = card && edits.get(+card.dataset.id);
    if (!st) return;
    st.values[f.dataset.f] = f.value;
    st.focus = f.dataset.f;
    st.sel = [f.selectionStart, f.selectionEnd];
  });
  document.addEventListener("focusin", (e) => {
    const f = e.target.closest?.(".mb-draft [data-f]");
    const st = f && edits.get(+f.closest(".mb-card").dataset.id);
    if (st) st.focus = f.dataset.f;
  });
  function restoreFocus() {
    setTimeout(() => {
      for (const [id, st] of edits) {
        if (!st.focus) continue;
        const f = document.querySelector(`.mb-card[data-id="${id}"] [data-f="${st.focus}"]`);
        if (f && document.activeElement !== f) {
          f.focus();
          if (st.sel) try { f.setSelectionRange(st.sel[0], st.sel[1]); } catch {}
        }
      }
    }, 0);
  }
  for (const t of ["message", "bot", "status", "draft"]) MB.on(t, restoreFocus);

  MB.card({ id: "draft", match: (m) => !!m.question?.draft, render, onClick });
})();
