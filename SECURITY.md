# Security

## How security is handled in this project
- Threat model and controls: `docs/design.md` (Section 3: Security).
- Every change passes automatic checks (secret hygiene, syntax/type checks, tests) before commit and full Rust/JS checks in CI.
- Anything that spends money, sends external communications, deletes permanently outside Undo, or opens financial accounts requires the owner's explicit on-screen approval card.
- All database changes are strictly additive (`CREATE TABLE IF NOT EXISTS`, `ALTER TABLE ADD COLUMN`) so rollback never breaks user data.

## Secrets
- Stored only in encrypted systemd credentials (`/etc/credstore.encrypted/superbot-*.cred`), encrypted app key storage (`$DATA_DIR/keys/`), or gitignored `.env` files — never in committed code, logs, or chat. See `.env.example` for variable names.

## Reporting a problem
Open a private security advisory in the repository. Please do not disclose issues publicly until fixed.
