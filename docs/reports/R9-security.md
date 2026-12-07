# R9 Security & Privacy Gate Report — Autonomous VectoCode Studio

**Commit range:** `35242490..c7e077f4` (E2E follow-up `6da4e786`)  
**Verdict:** `PASS` (`0` Critical, `0` High, `0` Medium open findings; 1 non-blocking Low defense-in-depth note)

## Round 1 Security Findings Closed (`3a1f8680..c7e077f4`)
- **C1 (Post-QA TOCTOU / Unpinned Commit):** `is_studio_task` / `validate_user_task_id` blocks `studio-*` IDs in `code_worktree::{create_api, delete_api}`, `code_build::{where_for, write, commit, send_work}`, and `code_studio::create_api`. `qa_api` extracts immutable `before` (`base_sha`) and `after` (`int_sha`) trees cleanly; `deploy_run_internal` holds `run_lock`, checks `valid_sha(int_sha) && security.diff_sha == int_sha`, verifies clean worktree + `HEAD == int_sha` under `copy_lock`, and disables `bring_in`.
- **H1 (`propose` Auto-Deploy Bypass):** `code_tools::clean_action` rejects both `studio-*` and any active Studio task ID (`code_studio::is_studio_task_id`); `code_tools::perform` verifies `status == "qa_ready"` and `(verdict == "pass" || reviewer_approved == true)` and delegates through `deploy_run_internal`.
- **H2 (Playwright Loopback SSRF / Userinfo / WebSockets / Sandbox):** `scripts/studio-visual-qa.js` parses `new URL(u)` and permits only exact `parsed.origin === allowedOrigin` with empty username/password (plus `about:blank` and `data:`), closes WebSockets via `page.routeWebSocket`, and restricts `--no-sandbox` to `process.getuid?.() === 0`.
- **H3 (Subprocess Hardening & Stderr Redaction):** `code_studio_audit.rs` invokes git via `hood::git_cmd` (`env_clear`, `-c core.symlinks=false`, `--`, 40-hex `sha`, isolated git config, 30s timeout + `kill_group`, guaranteed cleanup) and invokes `node` with `env_clear()`, minimal non-secret allowlist, `process_group(0)`, `kill_on_drop(true)`, 45s timeout + `kill_group`, and plain sanitized error messages.
- **M1 (Fail-Closed Diff Audit & Coverage):** Fails closed (`verdict = "block"`) on SHA errors, git diff failures, `was_cut()`, or `>5,000` lines; blocks `.env` and `.env.*` in all path segments; skips `+++ ` headers; scans added lines with `hood::redact_strict`.
- **M2 (Static QA Server `.git` / Dotfile Isolation):** `startStatic` validates URI decoding, blocks `\0`, `\`, and all dot-prefixed segments (`.git`, `.env*`), checks Windows/Unix case containment before and after `realpathSync`, sets `X-Content-Type-Options: nosniff`, and serves clean exported trees.
- **M3 (State Machine & Rollback Integrity):** Per-run `run_lock` + atomic `WHERE ... AND status = ?` transitions across `integrate`, `qa`, `review`, `deploy`, and `rollback`; `integrate_api` rejects post-QA states; `rollback_api` enforces `remote == deploy_sha`.
- **M4 (Warning Review Gate & Attribution):** `warn` runs enter `review_needed` (with no deploy card created) and require explicit sign-off via `review_api` (Owner or distinct non-Builder `reviewer`/`red_team` Bot), failing closed when no distinct Reviewer exists; `make_deploy_card` preserves actual creator `built_by`.
- **L1–L3:** `may_work` uses `super::from_bot` burst guards; `own_copy` enforced across Studio routes; `bot_hidden_values` redaction; validated `actor_opt` logged; `X-Content-Type-Options: nosniff` on `shot_api`.

## Verified Controls & Privacy
- **CSRF & Route AuthZ:** `same_site_only` on `code_studio::F`, `code::F`, `code_tools::F`; Owner-only (`Caller::User`, Bot `403`) on `deploy_api`, `rollback_api`, and `/vc/decisions/{did}/approve`.
- **XSS & Public-Repo Privacy:** All dynamic values HTML-escaped / URL-encoded in `web/features/code-studio.js`; `privacy-check.js` reports `941` files clean (`0` findings); zero secrets, private IPs, domains, or trademark issues in `35242490..6da4e786`.

## Non-Blocking Note
- `code_brief.rs:233` (outside R9 diff) uses `validate_task_id` instead of `validate_user_task_id`; not bypassable into Studio because `code_build` and `code_tools` enforce `is_studio_task` / `is_studio_task_id`.
