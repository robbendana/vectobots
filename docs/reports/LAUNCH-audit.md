# Pre-Launch Independent Audit: SuperBot (`VectoBots & VectoCode`)

- **Audit Date:** 2026-12-03
- **Audited Commit:** `a24be5cf80d4109292179cd0ef3afb05df030f6a` (`R0`–`R4` + Option 1 pre-launch hardening)
- **Audience & Mode:** Single-owner, pure self-hosted personal deployment (`track: personal`, `saas: false` by default) behind Tailscale + Caddy
- **Role:** Independent Pre-Launch Auditor (`playbooks/pre-launch-audit.md`, read-only inspection — zero code modified)

## Verdict: **ready with accepted risks** (and 2 pre-swap operational gates before touching live `:3000`)

The software baseline at `a24be5cf` passes every automated engineering, security, dependency, performance, and accessibility check (`4/4` CI jobs green, `0` Critical/High findings, `0` unignored vulnerabilities, live `:3199` isolated test copy healthy, and live `:3000` untouched).

**Before executing Part 2 of `docs/STAGE4-ROLLOUT.md` against live `:3000`, clear these 2 non-code operational gates:**
1. **Owner Sign-Off (`G3` + `G4`):** Complete the 5-minute guided check on `<test-url>` (`:3199`) and explicitly confirm `R1`–`R4` acceptance (`G3`) and launch approval (`G4`).
2. **Restore Disk Headroom (`>= 65 GB` floor):** `<test-server>` currently shows `48 GB` available (`50%` of `96 GB`). With explicit owner confirmation, reclaim only `~22–23 GB` of `<temp-build-dirs>` (never `<backups-dir>`) to restore `>= 65 GB` free before or immediately around the swap.

*(Auditor hygiene notes resolved prior to commit: converted `AUDIT-PACK.md` absolute local links to relative repository paths and updated `docs/STATUS.md` to cite CI Run `47044243531` on `a24be5cf`.)*

---

## 1. Release Gates, Blocking Findings & Accepted Risks

| Release | Scope | QA | Code Review | Security Review | Owner Gate (`G3`) |
| --- | --- | --- | --- | --- | --- |
| **R0** (`release-0`) | Clean `main`, 4 signed fixes, `/healthz` SHA, flaky tests, CI, `code_drive` & banner hardening | PASS (`R0-qa.md`) | APPROVE (`R0-review.md`) | PASS (`R0-security.md`) | **Accepted** |
| **R1** | Single-brain duplex Voice v2 (`Google STT -> Brain -> Chirp 3 HD TTS`), official `agy` adapter, `SEC-R1-1..7` | PASS (`R1-qa.md`) | PASS (`R1-review.md`) | PASS (`R1-security.md`) | Open (`G3`) |
| **R2** | SQLite WAL read/write pool, `bot-worker` Linux OS isolation, `review.rs` split (`<=400L`), SSE/`PATCH` auth | PASS (`R2-qa.md`) | PASS (`R2-review.md`) | PASS (`R2-security.md`) | Open (`G3`) |
| **R3** | VectoCode per-task git worktrees, structured briefs, free checks + escalation, verified `main` SHA receipts | PASS (`R3-qa.md`) | PASS (`R3-review.md`) | PASS (`R3-security.md`) | Open (`G3`) |
| **R4 + Option 1** (`a24be5cf`) | Cargo `saas` flag (`default = []`), contextual prompt trim, static JS checks, EN/ES a11y polish, login throttling & `Sec-Fetch-Site` `403`, `0` release warnings | PASS (`R4-qa.md` + CI `47044243531`) | PASS (`R4-review.md`) | PASS (`R4-security.md`) | Open (`G3` + `G4`) |

- **Blocking findings:** `0` Critical, `0` High, `0` Low (`SEC-R0-1..4`, `SEC-R1-1..7`, `CR-R0-1..8`, `REL-R1-1..2`, desktop `nested-interactive`, `page-has-heading-one`, and personal login/CSRF items are all closed).

### Accepted Risks Logged (with Reasons & Mitigations)
1. **`D9` — Pre-Existing Transitive Dependency Advisories (`.cargo/audit.toml`):** 3 breaking third-party crypto advisories (`RUSTSEC-2026-0387` `crypto-bigint 0.5.5`, `RUSTSEC-2026-0620` `curve25519-dalek 4.1.3`, `RUSTSEC-2023-0071` `rsa 0.9.10`) and 2 unmaintained notices (`RUSTSEC-2026-0543` `chrono`, `RUSTSEC-2026-0555` `chrono-tz`) inherited from the 2026-11-30 baseline. Accepted by owner in `docs/decisions.md` (`D9`) to avoid breaking upstream dependency upgrades during `R0`–`R4`.
2. **Pre-Existing Medium Loopback Trust Boundary (`server/src/main.rs`):** When `auth_password` is empty on loopback (`127.0.0.1`), local requests map to `Caller::User`. Mitigated on production by binding strictly to `HOST=127.0.0.1`, loading the encrypted `auth_password` systemd credential, and terminating TLS behind private Tailscale + Caddy (`docs/STAGE4-ROLLOUT.md` §2.1).
3. **`D12` & Minor Deferred Hygiene Items:** Group calls remain on the existing voice path through launch (`D12`, scheduled for `R6`), `voice_calls.tts_chars`/`stt_seconds` remain `0` on closed calls (`CODE-R1-2`), `WarmKey` does not key provider/system edits (`BUG-R1-1`), `scripts/fake-agy` reuses `step_index: 0` (`TEST-R1-1`), and `server/src/adapters/agy.rs` sits at `405` lines (`R2-review.md`). None impact safety or daily personal operation.
4. **Restore Drill Scope (Non-Destructive):** Today's backup check verified archive decompression (`gzip -t`) and DB contents (`tar -tzf`), while boot + additive-migration verification on `a24be5cf` ran on isolated `:3199` using a copy of live data rather than a fresh `tar -xzf` extraction of the 2026-12-03 archive into an empty directory.
5. **Pre-Existing Baseline Host/User Strings (`R5` Public Scrub):** Pre-existing baseline files (`docs/connect-google.md`, `server/src/features/laptop.rs` unit test lines, and `docs/HANDOFF-2026-12-01.md`) contain legacy Tailscale domain or admin-user examples. Acceptable while the repository stays private for personal use; must be scrubbed before switching visibility to Public in `R5` (`docs/ROADMAP-R5-R9.md` §2).

---

## 2. Clean-Install `check`, `e2e`, `audit`, and `build` Results

### GitHub Actions CI Run `47044243531` on `a24be5cf` (Clean `ubuntu-latest` Checkout)
All **4/4 jobs** finished `success`:

| Job | Command / Scope | Result | Measured Output |
| --- | --- | --- | --- |
| **`rust`** | `cargo test --workspace --no-fail-fast`, `cargo check -p botd --features saas --tests`, `cargo build --release -p botd` | **PASS** | `1,815` default workspace Rust tests pass + `1,906` `--features saas` tests checked + clean release `botd` build (`35,095,288` bytes, `0` compiler/manifest warnings) |
| **`audit`** | `cargo audit` | **PASS** | `0` unignored advisories (`D9` baseline entries ignored via `.cargo/audit.toml`) |
| **`checks`** | `js-check.js`, `i18n-unit.js`, `i18n-extract.js --check`, `checkpoint/test/*.test.js`, `tools/doctor.py .` | **PASS** | `203` JS files clean (`0` errors), i18n unit checks pass, `3,967` texts all have Spanish translations, `77/77` Cloudflare checkpoint worker tests pass, `doctor.py` `0 FAIL` |
| **`e2e`** | `scripts/e2e.sh` + `node scripts/e2e-a11y-smoke.js` | **PASS** | Playwright `100 PASS / 0 FAIL / 1 SKIP` (slow 75s routine skipped under `E2E_FAST=1`); EN/ES `e2e-a11y-smoke.js` `critical=0, serious=0, moderate=0` |

### Local Read-Only Verification (Auditor Run on 2026-12-03)
- `python tools/doctor.py .`: `Doctor: 0 FAIL, 1 WARN` (intentional placeholder rule in `AGENTS.md`) — **PASS**.
- `node tests/i18n-unit.js`: `i18n unit checks pass` — **PASS**.
- `node --test checkpoint/test/*.test.js`: `77/77` pass, `0` fail — **PASS**.
- `node scripts/js-check.js`: exits `0` locally (notes `The TypeScript package is needed` on Windows; full `tsc --checkJs` and `i18n-extract.js --check` verified in Ubuntu CI Run `47044243531`).

---

## 3. Threat Model Walk (`T1`–`T7`) & Top 3 Abuse Cases

All 7 threats in `docs/design.md` §3 remain covered:

| Threat | Control Summary | Verification Evidence |
| --- | --- | --- |
| **T1** (Bot reads Vault/keys or deletes backups) | `bot-worker` Linux user isolation (`worker.rs` + `CAP_SETUID`/`CAP_SETGID`/`CAP_KILL`); `code_drive::is_blocked_local_path` | **Live Probe PASS** (below) + `worker::tests`, `code_drive` (`12`) |
| **T2** (Legacy exposed Google key) | Owner confirmed deletion 2026-11-30 (`D7`); zero matches in active keys or repo | Verified in `R0` (`D7`) |
| **T3** (Bot approves own card or escalates model/provider) | Separate `Caller::Bot` vs `Caller::User`; voice auto-approval impossible; `PATCH /api/bots/{id}` provider/harness/model/effort locked to `Caller::User` | `route_auth_tests` (`2`), `review::tests`, `voice_v2` |
| **T4** (Prompt injection triggers external send/spend) | Mandatory `PreToolUse` / `botctl review` card gate (`review*.rs`) + banner `needsDetail` fail-closed + SSRF `url::Url` block | **Automated Gate PASS** (below) |
| **T5** (Cross-site CSRF / Bot SSE eavesdropping) | `Sec-Fetch-Site: cross-site` -> `403` on `/login`, `/logout`, and user mutations; login throttling (`429`); `/api/events` locked to `Caller::User` | **Live Probe PASS** (below) + `route_auth_tests` |
| **T6** (Runaway API/voice spend) | Deterministic `all_limits` monthly/daily caps checked before every LLM, voice, and dream run | `all_limits.rs` + `dream_tests` |
| **T7** (Secret leaked to git, `/healthz`, or logs) | `.gitignore`, secret redactor (`hide_secrets`/`hood::redact`), encrypted systemd creds, `git ls-files` scan | CI + repo privacy scan (see §6 & §8) |

### Top 3 Abuse Cases Verified
1. **Abuse Case T1 (`bot-worker` OS Isolation — Live Probe on `<test-server>`):**
   - `sudo -u bot-worker test -r <data-dir>/passwords.sqlite` -> **`DENIED_PASSWORDS`**
   - `sudo -u bot-worker test -r <data-dir>/keys` -> **`DENIED_KEYS`**
   - `sudo -u bot-worker test -w <backups-dir>` -> **`DENIED_BACKUPS`**
   - `sudo -u bot-worker test -w <live-bin-dir>` -> **`DENIED_BIN`**
2. **Abuse Case T5 (Cross-Site / CSRF on Sign-In & Logout — Live Probe on `:3199`):**
   - `POST /login` (`application/x-www-form-urlencoded`) with `Sec-Fetch-Site: cross-site` -> **`403`**
   - `POST /logout` with `Sec-Fetch-Site: cross-site` -> **`403`**
   - (`POST /login` with `application/json` is rejected earlier by Axum's `Form` extractor with **`415`**.)
   - `GET /api/seats` and `GET /api/license` return **`404`** (`saas: false`).
3. **Abuse Case T4 (Approval Card Safety & Voice Non-Approval — Automated Suite):**
   - `aetherflow_contract` (`110` tests), `review::tests` (`36` tests), `voice_v2::turns::reject_verbal_approval` (single- and multi-chunk speech), and Playwright `approvals` + `r1-flows` (`100/100` non-skipped E2E specs) verify risky actions always stop at an on-screen approval card and cannot be approved verbally or bypassed via quick banners.

---

## 4. Backup and Restore Verification

- **Automated Daily Backup (`2026-12-03`, `655M`):** `gzip -t` exited clean; `tar -tzf` confirmed `data/app.sqlite` and `data/passwords.sqlite` present inside the archive.
- **Pre-Install Backup (`2026-12-01`, `653M`):** `gzip -t` exited clean.
- **Isolated Copy & Additive Migration Proof:** Isolated test instance (`:3199`) runs cleanly on commit `a24be5cf` (`{"commit":"a24be5cf80d4109292179cd0ef3afb05df030f6a","ok":true}`) against a copy of live data while live `botd.service` (`127.0.0.1:3000`) stays active and untouched. All `R0`–`R4` schema changes are strictly additive (`CREATE TABLE IF NOT EXISTS` / `ALTER TABLE ADD COLUMN`, verified by `preserve_saas_tables_keeps_all_saas_tables_in_default_build`).
- **Gap Noted Honestly:** Destructive restore is intentionally not executed on production, and a separate clean-directory `tar -xzf` extraction + `BOTD_TRIAL=1` boot test specifically from the 2026-12-03 tarball was not re-executed today (only `gzip -t` + `tar -tzf` + `:3199` live-copy boot). Recommended before or right after Part 2 if desired, though low risk given additive-only SQLite and pre-swap backup verification in `docs/STAGE4-ROLLOUT.md` §2.2.

---

## 5. Performance and Accessibility Budgets

- **Accessibility & Layout (`scripts/e2e-a11y-smoke.js`, CI Run `47044243531` + `R4-qa.md`):**
  - Desktop (`1280x800`) and Phone (`390x844`) in **EN and ES**: `axe-core` **`critical=0, serious=0, moderate=0`** (`nested-interactive` and `page-has-heading-one` closed in `R4.3`).
  - Horizontal overflow: **`false`** (`1280/1280` desktop, `390/390` phone); phone primary controls **`>= 47px`**; console/page errors **`0`**; parked SaaS settings tabs hidden (`hasSaasTabs=false`).
- **First-Paint Budget (`< 2,000 ms` enforced by `e2e-a11y-smoke.js`):**
  - Passed CI gate in Run `47044243531` (`R4-qa.md` recorded `532ms–856ms` across all 4 EN/ES desktop/phone viewports).
- **UI Radius Hygiene:** `no-pills-grep.js` verified `74/74` radii on allowed list (`R4.3`).
- **Live Voice v2 Budget (Gate D on `<test-server>:3199`):**
  - Up to `16m` continuous calls (no 10-min cutoff), `0.40s` median STT, `0.59s` TTS, `1.95s` median first-chunk response (`< 2.5s` target), `< 50ms` barge-in flush, `100%` turn sync, `0` errors (`docs/STATUS.md`, `docs/decisions.md` `D12`).

---

## 6. Public Tracks, Privacy Policy Alignment & Third-Party Data Flows

- **Track & Licensing:** Configured as `track: personal` (`saas: false`, no multi-tenant signup or commercial billing active). `LICENSE` preserves `Copyright (c) 2026 David Ondrej` MIT text verbatim, and `README.md` prominently credits `davidondrej/superbot` (`docs/ROADMAP-R5-R9.md` §2).
- **Data Handling & Third-Party Flows (`docs/design.md` §1 & §3 vs. Code):**
  - **Chats, memories, `USER.md`:** Stored locally in `app.sqlite` and `bots/`; sent per turn only to the Bot's configured AI provider (`Anthropic`, `DeepSeek`, `OpenRouter`, `Gemini APIs`, `Claude`/`ChatGPT` subscriptions, or official `agy` CLI).
  - **Live Voice v2:** Mic audio and Bot reply text stream transiently to **Google Cloud STT** and **Chirp 3 HD TTS**; raw audio is not persisted permanently, while transcripts save in `app.sqlite`.
  - **Vault & Integrations:** Vault secrets live encrypted in `passwords.sqlite` via `vault_key` (unreadable by `bot-worker` and never shown to Bots); GitHub App, Google Workspace, and Notion obey `PreToolUse` / `review` approval gates.
- **Privacy Scan Results:**
  - All new/modified Stage 4 files (`README.md`, `CHANGELOG.md`, `docs/STAGE4-ROLLOUT.md`, `docs/reports/AUDIT-PACK.md`, `docs/reports/LAUNCH-audit.md`, `docs/STATUS.md`) use placeholders and relative repo links only.
  - **Pre-R5 Public Scrub Backlog:** Pre-existing baseline files (`docs/connect-google.md`, `server/src/features/laptop.rs:675,680`, `docs/HANDOFF-2026-12-01.md:178`) retain legacy `.ts.net` / admin-user strings; safe while private, mandatory to scrub in `R5` before making the repository public.

---

## 7. Deploy Plan (`docs/STAGE4-ROLLOUT.md`)

- **Secrets per Environment:**
  - **Production (`botd.service`):** Encrypted systemd credentials in `<credstore-dir>` (`auth_password`, `anthropic_api_key`, optional `vault_key` / `plugins_key`), `BOT_WORKER_USER=bot-worker`, `HOST=127.0.0.1`, `PORT=3000`.
  - **Isolated Test (`:3199`):** Separate directory, port (`127.0.0.1:3199`), and copied data; live `:3000` untouched.
  - **Local Dev:** `.env` gitignored; `.env.example` contains variable names only.
- **Disk Headroom Pre-Condition (`<test-server>`):**
  - Current `df -h /home/superbot /opt/superbot`: `96G` total, `48G` used, **`48G` available (`50%`)** — below the `>= 65 GB` rollout floor in `docs/STAGE4-ROLLOUT.md` §2.1.
  - Verified cause: `~22–23 GB` of reclaimable `<temp-build-dirs>` (test-build `target/` and `.git`, leftover CI `target/`, older build snapshot, `/tmp/*.bundle`), **not** backups or live data (`5.7 GB` preserved). Reclaim `<temp-build-dirs>` only with explicit owner confirmation to restore `>= 65 GB` free.
- **Backup, Swap, Smoke Test & Rollback:**
  - Unique timestamped pre-swap data tarball (`data-<DATE_TAG>-r4-preswap.tar.gz`) + preserved `<opt-dir>/bin.bak-<DATE_TAG>/` directory before stopping `botd`.
  - 5-point post-swap smoke verification (`/healthz` commit == `$BUILD_SHA`, `"saas": false` + `404` on `/api/seats` & `/api/license`, `POST /login` `Sec-Fetch-Site: cross-site` -> `403`, `/api/voice/v2/status` `ready: true`, live Bot/memory/limit counts + clean `journalctl -u botd -n 100`), followed by a `+5/+15/+30 min` stability watch.
  - **One-Command Rollback:** Reinstall preserved `<opt-dir>/bin.bak-<DATE_TAG>/botd` and `botctl` and restart `botd` — guaranteed safe on existing data by additive-only SQLite migrations.

---

## 8. `AUDIT-PACK.md` Completeness

`docs/reports/AUDIT-PACK.md` covers all required audit-pack entries (`plan`, `brief`, `decisions`, `design`, `SECURITY.md`, CI Run `47044243531`, `R0`–`R4` reports, `LAUNCH-audit.md`, `D9` + loopback accepted risks, `Cargo.lock`/`.cargo/audit.toml`, `README.md`, `CHANGELOG.md`, `docs/STATUS.md`, `docs/distribution.md`, `docs/STAGE4-ROLLOUT.md`), uses relative repository paths, and accurately summarizes the `a24be5cf` baseline.
