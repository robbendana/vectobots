/* global MB */
// VectoCode Studio (R9): single visual approval card with Desktop & Phone screenshots,
// Security Diff Audit summary, and one-tap Deploy to main + Verify SHA / Rollback.
(() => {
  const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
  const T = (en) => (MB.t ? MB.t(en) : en);

  const S = {
    pid: null,
    req: 0,
    runs: null,
    busy: new Set(),
    confirm: null, // { runId, act: "deploy" | "rollback" }
    err: {},
  };

  async function load(pid, quiet = false) {
    if (!pid) return;
    if (S.pid !== pid) {
      S.pid = pid;
      S.runs = null;
      S.confirm = null;
      S.err = {};
    }
    const seq = ++S.req;
    try {
      const r = await MB.api("GET", `/api/vc/projects/${encodeURIComponent(pid)}/studio/runs`);
      if (S.pid !== pid || seq !== S.req) return;
      S.runs = Array.isArray(r.runs) ? r.runs : [];
    } catch {
      if (!quiet && S.pid === pid && seq === S.req && !S.runs) S.runs = [];
    }
  }

  function hasRunForDecision(did) {
    return Array.isArray(S.runs) && S.runs.some((r) => r.decision_id === did);
  }

  function statusText(st) {
    if (st === "qa_ready") return T("Ready for main deploy");
    if (st === "review_needed") return T("Waiting for Reviewer sign-off");
    if (st === "qa_blocked") return T("Blocked by visual or security check");
    if (st === "deployed") return T("Deployed on main");
    if (st === "rolled_back") return T("Rolled back on main");
    if (st === "integrated") return T("Merged to preview");
    if (st === "checks_failed") return T("Checks failed");
    if (st === "merge_conflict") return T("Merge conflict");
    return T("Parallel worktrees active");
  }

  function secLabel(v) {
    if (v === "pass") return T("Pass");
    if (v === "warn") return T("Review advised");
    if (v === "block") return T("Blocked");
    return T("Pending");
  }

  function renderCard(pid, r) {
    const rid = r.id || "";
    const busy = S.busy.has(rid);
    const err = S.err[rid] || "";
    const tasks = Array.isArray(r.tasks) ? r.tasks : [];
    const checks = r.checks || {};
    const vis = r.visual || {};
    const axe = vis.axe || {};
    const sec = r.security || {};
    const findings = Array.isArray(sec.findings) ? sec.findings : [];
    const shots = Array.isArray(vis.shots) ? vis.shots : [];
    const shotUrl = (name) => `/api/vc/projects/${encodeURIComponent(pid)}/studio/runs/${encodeURIComponent(rid)}/shots/${encodeURIComponent(name)}`;
    const asking = S.confirm && S.confirm.runId === rid ? S.confirm.act : null;

    const shotsHtml = shots.length === 4 ? `
      <div class="vx-st-shots">
        <figure class="vx-st-shot">
          <img src="${esc(shotUrl("before-desktop.png"))}" alt="${esc(T("Desktop before screenshot (1280x800)"))}" loading="lazy">
          <figcaption>${esc(T("Desktop before"))} <span translate="no">1280×800</span></figcaption>
        </figure>
        <figure class="vx-st-shot">
          <img src="${esc(shotUrl("after-desktop.png"))}" alt="${esc(T("Desktop after screenshot (1280x800)"))}" loading="lazy">
          <figcaption>${esc(T("Desktop after"))} <span translate="no">1280×800</span></figcaption>
        </figure>
        <figure class="vx-st-shot">
          <img src="${esc(shotUrl("before-phone.png"))}" alt="${esc(T("Phone before screenshot (390x844)"))}" loading="lazy">
          <figcaption>${esc(T("Phone before"))} <span translate="no">390×844</span></figcaption>
        </figure>
        <figure class="vx-st-shot">
          <img src="${esc(shotUrl("after-phone.png"))}" alt="${esc(T("Phone after screenshot (390x844)"))}" loading="lazy">
          <figcaption>${esc(T("Phone after"))} <span translate="no">390×844</span></figcaption>
        </figure>
      </div>` : "";

    const findingsHtml = findings.length ? `<ul class="vx-st-find">${findings.slice(0, 4).map((f) =>
      `<li><b>${esc(String(f.severity || "info").toUpperCase())}</b> · <span translate="no">${esc(f.file || "")}</span>: ${esc(T(f.message || ""))}</li>`).join("")}</ul>` : "";

    const receiptHtml = r.deploy_verified ? `<div class="vx-st-receipt" role="status">
      <b>${esc(T("Deploy verified on main"))}</b>: <code translate="no">${esc(String(r.deploy_sha || "").slice(0, 7))}</code>
      ${r.rollback_verified ? ` · <b>${esc(T("Rollback verified"))}</b>: <code translate="no">${esc(String(r.rollback_sha || "").slice(0, 7))}</code>` : ""}
    </div>` : "";

    let actionsHtml = "";
    if (asking === "deploy") {
      actionsHtml = `<div class="vx-confirm" role="alertdialog">
        <b class="vx-cft">${esc(T("Deploy Studio build to main?"))}</b>
        <span class="vx-cfd">${esc(T("Pushes the verified preview commit to main and checks the remote SHA."))}</span>
        <div class="vx-btns">
          <button type="button" class="mb-btn primary vx-st-btn" data-studio="deploy-yes" data-rid="${esc(rid)}" ${busy ? "disabled" : ""}>${esc(busy ? T("Working…") : T("Confirm deploy to main"))}</button>
          <button type="button" class="mb-btn vx-st-btn" data-studio="cancel" ${busy ? "disabled" : ""}>${esc(T("Cancel"))}</button>
        </div>
      </div>`;
    } else if (asking === "rollback") {
      actionsHtml = `<div class="vx-confirm" role="alertdialog">
        <b class="vx-cft">${esc(T("Roll back main to before this build?"))}</b>
        <span class="vx-cfd">${esc(T("Restores the previous main files cleanly and verifies the new commit SHA."))}</span>
        <div class="vx-btns">
          <button type="button" class="mb-btn primary vx-st-btn" data-studio="rollback-yes" data-rid="${esc(rid)}" ${busy ? "disabled" : ""}>${esc(busy ? T("Working…") : T("Confirm rollback"))}</button>
          <button type="button" class="mb-btn vx-st-btn" data-studio="cancel" ${busy ? "disabled" : ""}>${esc(T("Cancel"))}</button>
        </div>
      </div>`;
    } else if (r.status === "qa_ready") {
      actionsHtml = `<div class="vx-acts"><button type="button" class="mb-btn primary vx-st-btn" data-studio="deploy" data-rid="${esc(rid)}" ${busy ? "disabled" : ""}>${esc(T("Deploy to main + Verify SHA"))}</button></div>`;
    } else if (r.status === "deployed") {
      actionsHtml = `<div class="vx-acts"><button type="button" class="mb-btn vx-st-btn" data-studio="rollback" data-rid="${esc(rid)}" ${busy ? "disabled" : ""}>${esc(T("Rollback"))}</button></div>`;
    }

    const chkTxt = checks.passed
      ? `${tasks.length} ${esc(T("worktrees merged"))} · ${esc(T("Checks pass"))} · <span translate="no">${esc(checks.diff_summary || "")}</span>`
      : `${tasks.length} ${esc(T("worktrees"))}`;
    const axeTxt = typeof axe.blocking === "number" ? `${axe.blocking} ${esc(T("blocking accessibility issues"))}` : esc(T("Accessibility pending"));

    return `<article class="vx-card vx-dec vx-st-card" data-studio-card="${esc(rid)}">
      <div class="vx-dhead">
        <span class="vx-rmain">
          <b class="vx-ct">${esc(r.title || T("Studio release"))}</b>
          <span class="mb-sub vx-rs">${esc(T("Autonomous Studio"))} · ${esc(statusText(r.status))}</span>
        </span>
      </div>
      <p class="vx-dsum">${esc(r.goal || "")}</p>
      <dl class="vx-facts">
        <div class="vx-fact"><dt>${esc(T("Build"))}</dt><dd>${chkTxt}</dd></div>
        <div class="vx-fact"><dt>${esc(T("Visual QA"))}</dt><dd>${axeTxt}</dd></div>
        <div class="vx-fact"><dt>${esc(T("Security audit"))}</dt><dd>${esc(secLabel(sec.verdict))}${sec.diff_sha ? ` (<code translate="no">${esc(String(sec.diff_sha).slice(0, 7))}</code>)` : ""}</dd></div>
      </dl>
      ${findingsHtml}
      ${shotsHtml}
      ${receiptHtml}
      ${err ? `<div class="vx-err" role="alert">${esc(err)}</div>` : ""}
      ${actionsHtml}
    </article>`;
  }

  function renderHtml(pid) {
    if (!pid || S.pid !== pid || !Array.isArray(S.runs)) return "";
    const visible = S.runs.filter((r) => ["qa_ready", "review_needed", "qa_blocked", "deployed", "rolled_back"].includes(r.status));
    return visible.map((r) => renderCard(pid, r)).join("");
  }

  async function runAction(pid, rid, endpoint, body, doneMsg, refresh) {
    if (S.busy.has(rid)) return;
    S.busy.add(rid);
    S.err[rid] = "";
    refresh(true);
    try {
      const res = await MB.api("POST", `/api/vc/projects/${encodeURIComponent(pid)}/studio/runs/${encodeURIComponent(rid)}/${endpoint}`, body);
      S.busy.delete(rid);
      S.confirm = null;
      if (res?.run && Array.isArray(S.runs)) {
        const i = S.runs.findIndex((x) => x.id === rid);
        if (i >= 0) S.runs[i] = res.run;
      }
      MB.toast?.(doneMsg);
      await refresh(false);
    } catch (e) {
      S.busy.delete(rid);
      S.err[rid] = String(e?.message || e || T("Action failed."));
      S.confirm = null;
      refresh(true);
    }
  }

  function onClick(btn, pid, refresh) {
    const act = btn?.dataset?.studio;
    const rid = btn?.dataset?.rid || "";
    if (!act || !pid) return false;
    if (act === "deploy" && rid) {
      S.confirm = { runId: rid, act: "deploy" };
      S.err[rid] = "";
      refresh(true);
      return true;
    }
    if (act === "rollback" && rid) {
      S.confirm = { runId: rid, act: "rollback" };
      S.err[rid] = "";
      refresh(true);
      return true;
    }
    if (act === "cancel") {
      S.confirm = null;
      refresh(true);
      return true;
    }
    if (act === "deploy-yes" && rid) {
      void runAction(pid, rid, "deploy", { confirm: "main" }, T("Deployed to main and SHA verified."), refresh);
      return true;
    }
    if (act === "rollback-yes" && rid) {
      void runAction(pid, rid, "rollback", { confirm: "rollback" }, T("Rolled back main and SHA verified."), refresh);
      return true;
    }
    return false;
  }

  MB.codeStudio = { load, renderHtml, hasRunForDecision, onClick };
})();
