# R9 Code & Architecture Review Report — Autonomous VectoCode Studio

**Commit range:** `35242490..c7e077f4` (E2E follow-up `6da4e786`)  
**Verdict:** `APPROVE` (`0` Critical, `0` High, `0` Medium open findings; 1 non-blocking Low note)

## Architecture & Standards Audit (`AGENTS.md` & `docs/plan.md`)
- **Rust-first architecture:** All orchestration, git plumbing (`merge-tree --write-tree`, `commit-tree`, `GIT_INDEX_FILE`), diff security scanning, state machine locking, deploy verification, and rollback live in Rust; browser code is a thin `213L` `code-studio.js` panel + `14L` CSS rules.
- **Module size & panic/lock safety:** All new/modified Rust modules are `<= 400` lines (`code_studio.rs` `390L`, `code_studio_qa.rs` `276L`, `code_studio_audit.rs` `196L`, `code_studio_tests.rs` `249L`, `code_worktree.rs` `250L`, `code_brief_checks.rs` `149L`). Zero `.unwrap()`/`.expect()`/`panic!` in production paths; per-run `run_lock` drops `std::sync::Mutex` before `.await` and uses `WalPool` synchronous closures.
- **Additive-only SQLite:** `vectocode-studio.sqlite` adds `vc_studio_runs` + `idx_vc_studio_runs_proj` cleanly (`CREATE TABLE IF NOT EXISTS`), with zero `DROP` or `RENAME`, preserving Install "Go back" compatibility.
- **Harness-agnostic, zero trademark & zero `.pill`:** Zero harness leaks, zero `"Grok"` references, `privacy-check` clean across `941` files, `node --check` clean, `i18n-unit` & `i18n-extract` (`4,215/4,215`) pass.

## Round 1 Findings Resolved (`3a1f8680..c7e077f4`)
1. **Critical #1 (Unpinned integration `HEAD` & `studio-*` reservation):** Reserved `studio-*` across `code_worktree`, `code_build`, `code_tools`, and `code_studio::create_api`; extracted clean `before` + `after` trees in `qa_api`; pinned `deploy_run_internal` to clean worktree + `HEAD == integration_sha == security.diff_sha` and forced `bring_in: false`.
2. **High #2 (Visual QA loopback SSRF & subprocess safety):** Scoped Playwright requests strictly via `new URL(u)` to exact ephemeral `allowedOrigin` (no userinfo) + aborted WebSockets via `routeWebSocket`, conditional `--no-sandbox` when `uid === 0`, hardened `extract_tree` via `hood::git_cmd` + timeouts + `kill_group`, and `env_clear()` + `process_group(0)` + `kill_on_drop(true)` + sanitized errors on `node`.
3. **High #3 (Fail-open Security Diff Audit):** Validated SHAs upfront, failed closed on git errors / `was_cut()` / `>5,000` lines, blocked `.env`/`.env.*` across all segments, enforced `hood::redact_strict`, and gated `warn` runs on distinct Reviewer/Red-Team sign-off (`review_needed` / `review_api`).
4. **High #4 (State machine & concurrency):** Added per-run `run_lock`, strict allowed pre-QA state guards in `integrate_api`/`qa_api`/`review_api`, and atomic `WHERE project_id = ? AND id = ? AND status = ?` updates.
5. **Medium #5–#8 & Low/Notes:** Added pinned-`base_sha` diffing (`summarize_diff_from` / `run_free_checks_from`), rollback `remote == deploy_sha` verification, existing worktree/branch refusal + `JoinSet` rollback cleanup, decision sync on re-audit/reject, Studio cleanup in `code::remove_project`, split `code_studio_audit.rs`, `T(f.message)` localization, `height: auto` mobile buttons, removed duplicate `es.js` keys, and serialized `STUDIO_QA_SCRIPT` env var tests with `ENV_LOCK` + expanded Rust & E2E coverage.

## Non-Blocking Note
- `code_studio.rs:34`: `run_lock` key uses raw `run_id` prior to `validate_task_id` trimming (mitigated by URL path routing and atomic `WHERE ... AND status = ?` SQL guards).
