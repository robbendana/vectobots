# Release 1 QA Report — True Single-Brain Duplex Voice & Official Antigravity

- **Commit:** `53f092e0` (`R1.1`–`R1.5`, `R1.fix1`, `R1.fix2`)
- **Date:** 2026-12-02
- **CI Verification:** GitHub Actions Run `46992959065` — **4/4 jobs green** (`rust`, `audit`, `checks`, `e2e`)
- **Target Scope:** Isolated test instance only (`<test-server>:3199` / `/tmp/superbot-r1-*`); live production `botd.service:3000` (`PID 175300`) untouched.

---

## 1. Automated Verification Summary (CI Run `46992959065` on `53f092e0`)

| Job | Scope | Result | Measured Output |
| :--- | :--- | :--- | :--- |
| **`rust`** | Full workspace test suite + release build (`botd`) | **PASS** | **1,991 passed, 0 failed, 4 ignored** (`73` + `1768` + `40` + `2` + `22` + `38` + `8` + `29` + `10` + `1`) + release `botd` build clean |
| **`checks`** | `tests/i18n-unit.js`, `scripts/i18n-extract.js --check`, `checkpoint/test/*.test.js`, `tools/doctor.py .` | **PASS** | i18n unit checks pass; **3,951 texts found, all have Spanish**; **77/77** Cloudflare checkpoint worker tests pass; **Doctor: 0 FAIL, 1 WARN** (`AGENTS.md` example placeholder) |
| **`audit`** | `cargo audit` against RustSec advisory DB | **PASS** | Scanned **302 crate dependencies** against **1,596 security advisories**; **0 errors**, 3 allowed unmaintained/yanked warnings |
| **`e2e`** | Playwright R0 + R1 UI flows + `scripts/e2e-a11y-smoke.js` | **PASS** | **`PASS 100  FAIL 0  SKIP 1`** across `chat, approvals, phone, code, attach, voicetalk, updates, limits, spanish, sidebar-patch, r1-flows` |

### Browser Accessibility & First-Paint Smoke (`scripts/e2e-a11y-smoke.js`)
- **Desktop (`1280px`):** `paint=860ms`, `nav=1764ms`, `overflow=false (1280/1280)`, `errors=0`, `axe={"critical":0,"serious":1,"moderate":1,"minor":0}` (`serious:nested-interactive(1)`, `moderate:page-has-heading-one(1)` — pre-existing UI items tracked to `R4.3`).
- **Phone (`390px`):** `paint=668ms`, `nav=1488ms`, `overflow=false (390/390)`, `errors=0`, `axe={"critical":0,"serious":0,"moderate":1,"minor":0}` (`moderate:page-has-heading-one(1)` — pre-existing UI item tracked to `R4.3`).

---

## 2. Local Checks (Windows Workspace on `53f092e0`)

- `python tools/doctor.py .` → `Doctor: 0 FAIL, 1 WARN (repo)` (`PASS stage 3-build`)
- `node tests/i18n-unit.js` → `i18n unit checks pass`
- `node --test checkpoint/test/*.test.js` → `77/77` pass, `0` fail
- Privacy / Trademark / DB diff scan (`release-0..53f092e0`) → `Grok: 0`, `MacPath: 0`, `WinPath: 0`, `Secret: 0`, zero `DROP`/`RENAME` SQLite migrations.

---

## 3. Live Test-Server Verification (`<test-server>:3199` Isolated Copy)

- **`R1.2` Google Cloud STT + Chirp 3 HD TTS:** Verified with live GCP ADC + quota project on `<test-server>`; Chirp 3 HD streaming latency and STT round-trip passed Gate D thresholds.
- **`R1.3` Official `agy` CLI (`v1.5.22`) Harness Adapter:** Verified live end-to-end tool/hook execution against `botd` on isolated port `3199` (`53f092e0`/`a93850eb` equivalent harness behavior), including secret redaction, `PreToolUse` approval gating, and tool output streaming.
- **`R1.4` Voice v2 Duplex Pipeline & Chief-of-Staff Routing:** Verified real-time audio session cancellation on Stop (`TrackGuard`), unbounded STT queuing (`MAX_IN_FLIGHT_STT=4`), and multi-chunk rejection of verbal approval attempts (requiring UI Approve button click).
- **Production Safety Check:** Live production `botd.service` (port `3000`, `PID 175300`) verified untouched on baseline `claude` harness.

---

## 4. Known Deferred Findings (Tracked in `docs/STATUS.md` / `docs/plan.md`)

1. **`R2.2` / `R2.3` Pre-existing OS & Route Hardening:** Shared `superbot` OS user (`SEC-R0-4` `bot_dir/browser` path block + `bot-worker` user isolation), `/api/events` SSE `user_only` auth, `Bot` PATCH restriction on `provider`/`harness`/`model`/`effort`, and shrinking `review.rs` to `<= 400` lines are scheduled in Release 2.
2. **`R4.3` Pre-existing Accessibility Smoke Items:** Desktop `serious:nested-interactive(1)` and desktop/phone `moderate:page-has-heading-one(1)` are tracked to the Release 4 UI polish pass.

---

## 5. Gate Verdict

- **Automated R1 Gate:** **PASS**
- **Owner Live Sign-off (G3):** **OPEN** (`- [ ] R1 accepted (G3)` left unchecked for owner morning review before any promotion to live `:3000`).
