# Audit Pack: SuperBot (`VectoBots & VectoCode`) (2026-12-03)

For an external auditor or new developer. Everything needed to understand, rebuild, test, and assess this project (`R0`–`R4` + Option 1 pre-launch hardening, pure self-hosted personal build).

| Item | Where |
| --- | --- |
| What it does | [docs/plan.md](../plan.md) (summary), [docs/brief.md](../brief.md) |
| Scope and decisions | [docs/brief.md](../brief.md) (scope), [docs/decisions.md](../decisions.md) (`D1`–`D12`, `Q1`–`Q4`) |
| Architecture and data flows | [docs/design.md](../design.md) (§1 Architecture, Stack, Integrations) |
| Threat model, controls, privacy | [docs/design.md](../design.md) (§3 Security `T1`–`T7`), [SECURITY.md](../../SECURITY.md) |
| Test strategy and latest results | [docs/design.md](../design.md) (§2), GitHub Actions CI Run 47044243531 (`a24be5cf`, 4/4 green), [R0–R4 QA Reports](R4-qa.md) |
| Security reports and resolutions | [R0-security.md](R0-security.md), [R1-security.md](R1-security.md), [R2-security.md](R2-security.md), [R3-security.md](R3-security.md), [R4-security.md](R4-security.md), [LAUNCH-audit.md](LAUNCH-audit.md) |
| Accepted risks | `D9` (3 pre-existing breaking crypto advisories + 2 unmaintained `chrono` notices tracked in `.cargo/audit.toml`, `0` unignored `cargo audit` findings); pre-existing Medium loopback/reverse-proxy trust boundary mitigated by `HOST=127.0.0.1` + encrypted `auth_password` + Tailscale/Caddy proxy checks in [STAGE4-ROLLOUT.md](../STAGE4-ROLLOUT.md) §2.1 |
| Dependencies / SBOM | [Cargo.lock](../../Cargo.lock), [audit.toml](../../.cargo/audit.toml), `cargo audit`, `cargo tree` |
| Build and run from scratch | [README.md](../../README.md) (Owner Run Guide) |
| Change history | [CHANGELOG.md](../../CHANGELOG.md), [docs/STATUS.md](../STATUS.md), git tags (`archive/main-2026-11-18`, `release-0`) |
| Distribution and deployment | [docs/distribution.md](../distribution.md), [docs/STAGE4-ROLLOUT.md](../STAGE4-ROLLOUT.md) |

---

## Verified Release Baseline (`a24be5cf`)

| Release / Stage | Scope | Gate Reports | Key Measured Result |
| --- | --- | --- | --- |
| **R0** (`release-0`) | Clean `main`, 4 signed fixes, `/healthz` SHA, flaky test fixes, CI, `code_drive` & approval hardening | [R0-qa](R0-qa.md) · [R0-review](R0-review.md) · [R0-security](R0-security.md) · [R0-retro](R0-retro.md) | CI 4/4 green (`1,949` Rust tests, `96` E2E, `SEC-R0-1..3b` closed); **Owner G3 accepted** |
| **R1** | Single-brain duplex Voice v2 (`Google STT -> Brain -> Chirp 3 HD TTS`) + official `agy` adapter + `SEC-R1-1..7` | [R1-qa](R1-qa.md) · [R1-review](R1-review.md) · [R1-security](R1-security.md) | CI 4/4 green (`1,991` Rust, `100` E2E); live Gate D 16m calls (`1.95s` median first-chunk) + live `agy 1.5.22` |
| **R2** | SQLite WAL read/write pool, `bot-worker` Linux OS isolation, `review.rs` split (`<=400L`), SSE/`PATCH` auth | [R2-qa](R2-qa.md) · [R2-review](R2-review.md) · [R2-security](R2-security.md) | CI 4/4 green (`2,001` Rust); live `bot-worker` OS red-team `Permission denied` on Vault/keys/backups/bin |
| **R3** | VectoCode per-task git worktrees, structured task briefs, free checks + escalation, verified SHA receipts | [R3-qa](R3-qa.md) · [R3-review](R3-review.md) · [R3-security](R3-security.md) | CI 4/4 green (`2,010` Rust, `3,967` EN/ES strings); end-to-end isolated worktree build + SHA receipt |
| **R4 + Option 1** (`a24be5cf`) | Cargo `saas` flag (`default = []`), contextual prompt trimming, static JS checks, EN/ES a11y polish, login throttling & `Sec-Fetch-Site` `403`, `0` release warnings | [R4-qa](R4-qa.md) · [R4-review](R4-review.md) · [R4-security](R4-security.md) | CI Run `47044243531` 4/4 green: `1,815` default + `1,906` `--features saas` Rust tests, `100/101` E2E (`0` fail), EN/ES axe `0` critical/serious/moderate, `203` JS files clean, `3,967` Spanish strings, `77/77` checkpoint tests, `-43.8%` / `-46.6%` prompt bytes, `35,095,288B` release binary (`0` warnings) |
