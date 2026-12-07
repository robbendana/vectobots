# Release 3 Security Review (`R3.1` – `R3.fix1`)

_Date: 2026-12-02 · Range reviewed: `333f0cfe..8d169a52` · Reviewer: Automated Security Audit_

## Verdict: **PASS** (`0` Critical, `0` Open High Findings)

All Release 3 worktree isolation, `.git` worktree pointer validation, secret redaction in task briefs/logs, route authorization, and fail-closed deploy verification controls passed automated security testing in CI Run `47023430439`.

---

## 1. Security Control Matrix

| Control Area | Verdict | Evidence |
| --- | --- | --- |
| **Worktree path & `gitdir` containment (`R3.1`)** | **PASS** | `code_worktree::valid_task_id` enforces ASCII alphanumeric/`-`/`_` (`<= 48` chars, no `..`, `/`, or leading `-`). `code_hood::worktree_git_config` rejects symlinks and external `gitdir:` pointers outside `<copy>/repo/.git/worktrees/` or missing `commondir == "../.."`, verified by `spoofed_gitdir_pointer_outside_worktrees_is_refused`. |
| **Worktree route & Bot role enforcement (`R3.1`–`R3.3`)** | **PASS** | Worktree and brief endpoints enforce `code_env::same_site_only` + caller/role validation (`may_manage` / `may_edit`: Owner or assigned project `lead`/`builder` only; `list`/`show` require `hood::Reader`). Brief `submit` / `check` validate task ids and reject non-HTTP(S) `preview_url` schemes (`javascript:` tested & rejected). |
| **Secret detection & log redaction (`R3.2`–`R3.3`)** | **PASS** | Brief goals/scope/checks call `code_build::secret_free`; free automated checks run `hood::refuse_keys_in_unpushed` across unpushed commits; stored test logs are redacted through `hood::redact` against project secrets & token patterns (verified against `ghp_*` token leak in `code_brief_tests`). |
| **Adaptive escalation integrity (`R3.3`)** | **PASS** | `brief_cleared_for_deploy` permits lean Lead + Builder deploy cards ONLY when risk != `"high"`, `checks_passed == true`, and `status == "ready"`; high-risk, failed-check, `>= 400`-line, or sensitive-file (`auth`/`passwords`/`review`/`db`/`sqlite`/`migration`/`.env`/`license`/`sandbox`/`worker`) diffs require escalation to a non-Builder Reviewer. |
| **Fail-closed GitHub `main` SHA verification (`R3.3`)** | **PASS** | `code_land::verify_main_sha` re-queries remote `main` via `code_heal::read_main` after `push_main_commit` and refuses to settle or mark `deploy_history` `done` on mismatch (`verify_main_sha_fails_closed_when_github_main_does_not_match_pushed_commit`). |
| **Dependencies, DB immutability & public-repo privacy** | **PASS** | `cargo audit` PASS (`1,596` advisories, `0` unignored); zero `DROP`/`RENAME` DDL statements; diff scan across `333f0cfe..8d169a52` clean (zero private hosts, emails, paths, keys, or trademarks). |

---

## 2. Tracked Non-Blocking Items

- Pre-existing desktop `axe-core` `serious:nested-interactive(1)` (`D10`, Medium) and `page-has-heading-one(1)` (Low), plus loopback boundary note, remain scheduled for **`R4.3`** / `STAGE-4`.
