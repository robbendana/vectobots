## Summary
Briefly describe what changed and why.

## Checklist
- [ ] Keeps Rust-first architecture and isolates any harness specifics inside its adapter
- [ ] SQLite changes are strictly additive (no `DROP` or `RENAME`)
- [ ] All user-facing UI strings have Spanish translations in `web/i18n/es.js`
- [ ] Added or updated automated tests covering the fix or feature
- [ ] Verified locally (`cargo test --workspace`, `cargo check -p botd --features saas`, `node scripts/js-check.js`, `node scripts/i18n-extract.js --check`, `node scripts/privacy-check.js`)
- [ ] No private hosts, emails, paths, or credentials introduced
