// Make it real: turn a Board into a VectoCode project. One small sheet, one tap. Nothing goes live and nothing is sent.
// Map: /mnt/project-files/flows/FLOW-MAP.md. Server: server/src/features/code_board.rs. Entry: the ⋯ menu on a Board
// (features/artifacts.js calls MB.makeReal.open(art)). Plain English words; the person's tap is the only thing that acts.
(() => {
  const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
  // Every new word lives here, so the Spanish pass can lift them in one go.
  const T = {
    title: "Make it real", cancel: "Cancel", start: "Start in Code",
    intro: (t) => `Starts a code project from "${t}". The Board goes in as the picture of what to build. Nothing goes online and nothing is sent.`,
    approve: "Approve this Board to make it real.",
    picture: "This Board is a picture. Ask a Bot to rebuild it as a page first.",
    noProject: "Connect GitHub in Apps and start a project, then come back.",
    connect: "Connect GitHub", startProject: "Start a project", close: "Close",
    what: "What is it?", name: "Name", where: "Where should the code live?",
    notBoard: "Only a Board can be made real. Files stay in the Library.", started: "Started.", partial: "Only the first part of this Board was handed over.", failed: "That could not be started.",
  };
  const PAGE_FORMATS = ["html", "svg", "md", "txt"];
  const KINDS = [
    ["website", "A website"],
    ["app", "An app"],
    ["dashboard", "A dashboard"],
  ];
  // Only a Board (design, dashboard, page) can be made real; a file stays in the Library.
  const can = (a) => !!a && ["design", "dashboard", "page"].includes(a.kind);

  async function repos() {
    try {
      const r = await MB.api("GET", "/api/code/projects");
      const seen = new Set();
      return (r.projects || []).filter((p) => p.repo && (!p.status || p.status === "ready") && !seen.has(p.repo) && seen.add(p.repo)).map((p) => p.repo);
    } catch { return []; }
  }

  async function githubConnected() {
    try { return (await MB.api("GET", "/api/github/status")).state === "connected"; } catch { return false; }
  }

  async function open(a, v) {
    if (!can(a)) { MB.toast(T.notBoard, { kind: "error" }); return; }
    // Only an approved Board, and only one that is a page (a picture has no text to build from).
    const blocked = a.status !== "approved" ? T.approve : v && v.format && !PAGE_FORMATS.includes(v.format) ? T.picture : "";
    if (blocked) {
      MB.dialog({ title: T.title, body: `<p class="mb-sub" style="margin:0">${esc(blocked)}</p>`, actions: [{ label: T.close, kind: "primary" }] });
      return;
    }
    let busy = false;
    const list = await repos();
    const linked = list.length ? true : await githubConnected();
    const first = a.kind === "dashboard" ? "dashboard" : "website";
    const full = `<div class="mr-sheet">
        <p class="mb-sub" style="margin:0 0 .75rem">${esc(T.intro(a.title))}</p>
        <label class="mb-sub" for="mr-kind">${T.what}</label>
        <div class="k-seg mr-kinds" role="radiogroup" aria-label="${T.what}">${KINDS.map(([id, label]) => `<button type="button" role="radio" data-kind="${id}" aria-checked="${id === first}" class="${id === first ? "on" : ""}">${esc(label)}</button>`).join("")}</div>
        <label class="mb-sub" for="mr-name" style="display:block;margin-top:.75rem">${T.name}</label>
        <input id="mr-name" class="k-field" maxlength="80" value="${esc(a.title)}" />
        <label class="mb-sub" for="mr-repo" style="display:block;margin-top:.75rem">${T.where}</label>
        <select id="mr-repo" class="k-field">${list.map((r) => `<option value="${esc(r)}">${esc(r)}</option>`).join("")}</select>
      </div>`;
    // With no project ready the sheet is just the sentence and one button.
    const empty = `<p class="mb-sub" id="mr-norepo" style="margin:0">${esc(T.noProject)}</p>`;
    MB.dialog({
      title: T.title,
      body: list.length ? full : empty,
      actions: [
        { label: T.cancel },
        { label: list.length ? T.start : linked ? T.startProject : T.connect, kind: "primary", onClick: async (el) => {
          if (!list.length) { MB.openApps?.("github"); return; }
          if (busy) return false;
          busy = true;
          const kind = el.querySelector(".mr-kinds .on")?.dataset.kind || first;
          const repo = el.querySelector("#mr-repo")?.value || "";
          try {
            const r = await MB.api("POST", "/api/vc/from-board", { artifact: a.id, kind, name: el.querySelector("#mr-name")?.value || a.title, repo });
            MB.toast(r.partial ? `${r.next || T.started} ${T.partial}` : r.next || T.started);
            location.hash = `#view=code&id=${encodeURIComponent(r.project)}`;
          } catch (e) { busy = false; MB.toast(e.message || T.failed, { kind: "error" }); return false; }
        } },
      ],
    });
    const el = document.querySelector(".k-dialog");
    el?.addEventListener("click", (e) => {
      const b = e.target.closest?.("[data-kind]");
      if (!b) return;
      el.querySelectorAll(".mr-kinds button").forEach((x) => { const on = x === b; x.classList.toggle("on", on); x.setAttribute("aria-checked", String(on)); });
    });
  }

  MB.makeReal = { open, can };
})();
