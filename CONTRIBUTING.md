# Contributing to VectoBots

Thank you for helping improve VectoBots.

## Principles
- **Rust first:** Keep server, harness adapters, CLI helpers (`botctl`), and runtime security logic in Rust. Keep browser JavaScript thin and dependency-free inside `web/`.
- **Harness agnostic:** Put harness-specific behavior only inside its adapter under `server/src/adapters/` (or corresponding CLI shim in `server/src/cli/`).
- **Additive database migrations only:** Never drop or rename SQLite tables or columns (`CREATE TABLE IF NOT EXISTS`, `ALTER TABLE ... ADD COLUMN`), so owners can roll back safely with the in-app **Go back** updater.
- **Privacy and secret hygiene:** Never commit real server IPs, domains, emails, local paths (`/Users/...`, `/home/...`), API keys, or credentials. Keep local scratch notes gitignored in `private/`.
- **Bilingual UI (EN/ES):** Every user-facing string in `web/` must have a matching translation in `web/i18n/es.js`.

## Local Checks Before Opening a PR

Run these from the repository root:

```bash
# Rust tests across the entire workspace
cargo test --workspace --no-fail-fast

# Verify optional SaaS compilation paths remain green
cargo check -p botd --features saas

# Frontend syntax & static analysis
node scripts/js-check.js

# Translation parity check (EN <-> ES)
node scripts/i18n-extract.js --check

# Privacy and secret-leak scan
node scripts/privacy-check.js
```

## Reporting Security Issues

Please do **not** report security vulnerabilities in public GitHub issues. Follow the private disclosure instructions in [SECURITY.md](SECURITY.md).
