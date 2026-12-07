# R8 QA Gate Report — Living Memory & Self-Improving Playbooks

**Commit range:** `4caf4ae1..9359b184` (`[skip ci]` Option 1 isolated verification)  
**Verdict:** `PASS` (`0` Critical, `0` High, `0` Medium open findings)

## Scope Verified
- **R8.1 Structured Living Memory & Safe Index-First Two-Way Notion Sync:**
  - `server/src/features/living_memory.rs` (`390L`), `living_memory_tests.rs` (`103L`)
  - `server/src/features/notion_sync.rs` (`366L`), `notion_sync_apply.rs` (`280L`), `notion_sync_tests.rs` (`154L`)
  - `web/features/living-memory.js` (`343L`), `web/features/memory.js`, `web/features/memory.css`
- **R8.2 Self-Improving Playbooks from Repeated Owner Edits:**
  - `server/src/features/playbooks.rs` (`345L`), `playbooks_classify.rs` (`91L`), `playbooks_tests.rs` (`97L`)
  - `server/src/features/drafts.rs` (`382L`), `memory.rs`, `cards.rs`, `waiting.rs`, `runner.rs`
  - `web/features/waiting.js`, `web/features/cards.js`, `web/i18n/es.js`
  - `tests/e2e/r8-memory-playbooks.js` (`159L`)

## Round 1 + Delta Findings Closed
1. `runner.rs:1075`: Exempted `notionSyncBatch` & `notionConflictPage` from `take_approval` while keeping owner-only single-answer gating.
2. `runner.rs:1127`: Added `q["playbook"] == json!(true)` to `owner_card` (`!by_user -> 403`, replay `409`, canonical option label, zero LLM tokens).
3. `notion_sync_apply.rs`: Enforced strict Index-first precondition (`has_synced_index > 0 && bad_index == 0 && non_applied_idx == 0`), atomic batch conflict pre-flight, empty `base_remote_hash` guard, and complete conflict card resolution for both `"Keep Notion"` and `"Keep local (queue sync)"`.
4. `living_memory.rs` & `notion_sync.rs`: Vault atomic writes under `notes::LOCK` + `notes::real_path`, `in_seat_run` suppression + `bot_id` scoping, cross-Bot overwrite `403`, `update_api` owner authority fix, `409` cross-kind slug collision guard, Recall archive sync, dirty local preservation (`local_dirty`).
5. Frontend & i18n: Honest mode chip (`Connected via Notion MCP` / `Local staging snapshot`), inline `#ns-register-form` (no `window.prompt`), monotonic `state.req` race guard, `#lm-form`/`#ns-register-form` SSE preservation, dedicated `"playbook"` Today card with inline 5-line `.pb-lines` and `VERB.playbook`, `44px` mobile touch targets, `4,101/4,101` EN/ES coverage.

## Verification Evidence (`9359b184` in isolated `/tmp/superbot-ci` with `SCREENS=off`)
- **Checks:** `js-check` (`210` files clean), `i18n-unit` pass, `i18n-extract --check` (`4,101` EN/ES texts), `checkpoint/test` pass, `privacy-check` (`931` files, `0` findings), `no-pills-grep` pass, `install-selfhost.sh` syntax + `--dry-run` pass, `tools/doctor.py` pass.
- **Rust Workspace (`cargo test --workspace` on `9359b184`):** `76 + 1,610 (4 ignored) + 40 + 2 + 22 + 38 + 8 + 29 + 10 + 1 = 1,836` passed, `0` failed, `4` ignored + `cargo check -p botd --features saas --tests` + `cargo build -p botd`.
- **Browser E2E & Accessibility (`9359b184` + `7c61f5f3` full 17-group CI run):**
  - `7c61f5f3` CI 17-group E2E: `PASS 110 / FAIL 0 / SKIP 1` (`r8-memory-playbooks` 2/2, `r7-boardroom-briefing` 2/2, `r6-bridge` 1/1, `r5-*`, `r1-flows`, `code`, `spanish`, `phone`, `approvals`).
  - `9359b184` targeted regression E2E (`approvals,today,r7-boardroom-briefing,r8-memory-playbooks`): `PASS 13 / FAIL 0 / SKIP 0`.
  - `9359b184` EN/ES accessibility smoke (`e2e-a11y-smoke.js`): `4/4` (`desktop-en`, `phone-en`, `desktop-es`, `phone-es`), `axe={"critical":0,"serious":0,"moderate":0,"minor":0}`, `overflow=false`, `errors=0`.
