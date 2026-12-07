# Release 4 QA Report — SaaS Feature Pruning, Contextual Prompts & UI/JS Polish

- **Commit:** `dcc3b912` (`R4.1` `372dc750`, `R4.2` `cf430e48`, `R4.3` `dcc3b912`)
- **Date:** 2026-12-02
- **CI Verification:** GitHub Actions Run `47035487006` (`dcc3b912`) — **4/4 jobs green** (`checks` 21s, `audit` 15s, `e2e` 12m21s, `rust` 14m33s); plus `R4.1` Run `47032798247` (`372dc750`) and `R4.2` Run `47034123271` (`cf430e48`) green
- **Target Scope:** Isolated test instance only (`<test-server>:3199`); live production `botd.service:3000` (`PID 175300`) verified untouched.

---

## 1. Automated Verification Summary (CI Run `47035487006` on `dcc3b912`)

| Job | Scope | Result | Measured Output |
| :--- | :--- | :--- | :--- |
| **`rust`** | Default workspace tests + `--features saas` compile check + release `botd` build | **PASS** | **1,811 passed, 0 failed, 4 ignored** (`75` + `1586` + `40` + `2` + `22` + `38` + `0` + `8` + `29` + `10` + `1` + `0`) + `cargo check -p botd --features saas --tests` pass + release `botd` build clean |
| **`checks`** | `scripts/js-check.js`, `tests/i18n-unit.js`, `scripts/i18n-extract.js --check`, `checkpoint/test/*.test.js`, `tools/doctor.py .` | **PASS** | **203 JS files clean** (`0` syntax errors, `0` high-signal semantic bugs); i18n unit checks pass; **3,967 texts found, all have Spanish**; **77/77** Cloudflare checkpoint worker tests pass; **Doctor: 0 FAIL, 1 WARN** (`AGENTS.md` example placeholder) |
| **`audit`** | `cargo audit` against RustSec advisory DB | **PASS** | Loaded **1,596 security advisories**; **3 allowed warnings**, **0 unignored errors** (`RUSTSEC-2026-0543` / `RUSTSEC-2026-0555` / yanked baseline under `.cargo/audit.toml`) |
| **`e2e`** | Playwright flows + tightened EN/ES `scripts/e2e-a11y-smoke.js` | **PASS** | **`PASS 100  FAIL 0  SKIP 1`** across `chat,approvals,phone,code,attach,voicetalk,updates,limits,spanish,sidebar-patch,r1-flows` |

### Browser Accessibility, First-Paint & Tap-Target Smoke (`scripts/e2e-a11y-smoke.js`, CI Run `47035487006`)
- **`desktop-en` (`1280x800`):** `paint=856ms` (`nav=1648ms`), `overflow=false (1280/1280)`, `axe={"critical":0,"serious":0,"moderate":0,"minor":0}`, `rules=none`, `errors=0`.
- **`phone-en` (`390x844`):** `paint=532ms` (`nav=1307ms`), `overflow=false (390/390)`, `axe={"critical":0,"serious":0,"moderate":0,"minor":0}`, `rules=none`, `errors=0`, visible phone header/new controls `>= 47px`.
- **`desktop-es` (`1280x800`):** `paint=668ms` (`nav=1337ms`), `overflow=false (1280/1280)`, `axe={"critical":0,"serious":0,"moderate":0,"minor":0}`, `rules=none`, `errors=0`, `hasSaasTabs=false`.
- **`phone-es` (`390x844`):** `paint=604ms` (`nav=1309ms`), `overflow=false (390/390)`, `axe={"critical":0,"serious":0,"moderate":0,"minor":0}`, `rules=none`, `errors=0`, `hasSaasTabs=false`.

---

## 2. Targeted Release 4 Measurements (`<test-server>` Isolated Copy)

- **`R4.1` Cargo `saas` Feature Flag (`372dc750`):**
  - Default personal suite: **`1,810 passed, 0 failed, 4 ignored`** across workspace (`preserve_saas_tables_keeps_all_saas_tables_in_default_build` verifies all 10 tables: `seats`, `seat_invites`, `seat_sessions`, `seat_shares`, `seat_threads`, `seat_messages`, `seat_audit`, `seat_costs`, `seat_artifacts`, `license_waiting` remain present on disk).
  - Optional `--features saas` suite (`-p botd --features saas`): **`1,902 passed, 0 failed, 4 ignored`** (`75 + 1785 + 40 + 2`).
  - Release `botd` binary size comparison: **`35,129,080` bytes** (`dcc3b912`, default personal build) vs **`36,918,904` bytes** (`8d169a52`, R3 build) -> **`-1,789,824` bytes (`-1.71 MiB`, `-4.85%`)**.
  - UI menu & route checks on `:3199`: `/api/state` returns `"saas": false`, `/api/license` -> `404`, `/api/seats` -> `404`, `Plan` & `Seats` tabs hidden with zero console/page errors.
- **`R4.2` Contextual `Feature::prompt()` Pruning (`cf430e48`):**
  - Pre-trim measured baseline (`features::prompt_tests`): `primary = 17,500 bytes`, `standard = 13,247 bytes`.
  - Post-trim measured size (`standard_chat_prompt_drops_at_least_40_percent_and_injects_contextually`):
    - **Primary bot:** `17,500B -> 9,831B` (**`-43.8%`**, clears `>= 40%` target).
    - **Standard bot:** `13,247B -> 7,076B` (**`-46.6%`**, clears `>= 40%` target).
  - Contextual re-injection verified when artifacts or routines exist; inactive VectoCode, Sprint, Group, Laptop, and Voice sections omitted; `lanes.rs`, `memory.rs`, and core safety/approval instructions preserved.
- **`R4.3` UI/A11y, Spanish Templates & Static JS Checks (`dcc3b912`):**
  - `node tests/layout/no-pills-grep.js`: `74` round/oversize radii in `web/`, every one on the allowed exact-selector list (fixed `.vc-v2 .vc-hold` pill corner in `web/features/voice.css:288`).
  - `node scripts/js-check.js`: **`203` JS files clean** (`0` syntax errors, `0` high-signal semantic bugs; caught and fixed real shadowed `busy` key bug in `web/seat.js:16,45`).
  - Isolated `:3199` release deploy (`PID 649445`): `/healthz` returns `{"commit":"dcc3b91293d4323052edb3ddc5e97d0c85f3b088","ok":true}`, `/api/voice/v2/status` returns `ready: true`; live `botd.service:3000` (`PID 175300`) verified `active` and untouched.

---

## 3. Gate Verdict

- **Automated R4 Gate:** **PASS**
- **Owner Sign-Offs (`G3` / `G4`):** **OPEN** (`- [ ] R1..R4 accepted (G3)` and `- [ ] G4 Launch approved` left open for owner review before any promotion to live `:3000`).
