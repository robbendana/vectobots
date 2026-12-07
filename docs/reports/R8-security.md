# R8 Security & Privacy Gate Report — Living Memory & Self-Improving Playbooks

**Commit range:** `4caf4ae1..9359b184`  
**Verdict:** `PASS` (`0` Critical, `0` High, `0` Medium, `0` Low open findings)

## Security & Privacy Controls Verified
1. **Authorization & CSRF boundaries (`same_site_only`, `Caller::User`, `owner_card`):**
   - All Notion Sync, Playbook, and owner Living Memory mutations enforce `Caller::User` + `same_site_only`.
   - `runner.rs:1127` gates `q["playbook"] == true` inside `owner_card` (`!by_user -> 403`, single-answer `409`, canonical option label).
   - `runner.rs:1075` exempts `notionSyncBatch` & `notionConflictPage` cards from `take_approval` while keeping owner-only single-answer gating.
   - `living_memory.rs:266` (`old_bot.as_deref() != bot_id || old_nid.is_some()`) blocks cross-Bot record overwrites (`403 Forbidden`), and `update_api` (`376`) passes `None` (owner authority) without overwriting `bot_id`.
2. **Path traversal & Vault write safety:**
   - All Vault mirrors sanitize slugs/filenames (`slugify`, `folder_of`, `clean_page_id`, `<slug>-<id8>.md`), strip frontmatter newlines, and write via `notes::real_path` (symlink refusal) + `notes::LOCK` + `notes::write_atomic`.
3. **Secret filtering & prompt safety:**
   - `recall::looks_secret` enforced on all Living Memory fields (`title`, `summary`, `rationale`, `tags`, `relatedEntities`, `raw_slug`, `slug`, `notionPageId`), Notion sync pulls/ops (redacting secret titles in `notion_sync_log`), and Playbook corrections/topics/rules.
   - Living Memory prompt injection is bounded (`PROMPT_CAP = 800`), Bot-scoped, and suppressed during seat runs (`seats::in_seat_run`).
4. **Fail-closed Notion Index-first & conflict preservation:**
   - Batch approval requires synced Index (`has_synced_index > 0`), zero bad Index rows, and zero non-applied Index ops in batch; conflict pre-flight checks cover `conflict` status, empty `base_remote_hash` vs existing remote, and hash drift; inbound pull preserves dirty local state (`local_dirty`).
5. **Frontend XSS & Privacy hygiene:**
   - All user/server strings escaped (`MB.esc` / `MB.u`) and IDs cast to `Number(...)`; `privacy-check.js` clean (`931` files, `0` findings); `0` `"Grok"` references or leaked private values.
