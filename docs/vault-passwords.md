# Vault: the password manager

Plan: `plans/2026-11-20-vault-password-manager.md`. Separate from Apps. Free for everyone.

- Entries (name, site, user name, password, note) are sealed with XChaCha20-Poly1305 and bound to their own id. The store is `passwords.sqlite` in the data folder.
- The key comes only from the systemd credential `vault_key` (32 or more characters), or the file named by `VAULT_KEY_FILE`. No fallback. Without it, and until an app password exists, the Vault stays locked.
- Set it up once on the server (the key never goes in the data folder, so a backup alone is useless):
  `head -c 48 /dev/urandom | base64 | sudo systemd-creds encrypt --name=vault_key - /etc/credstore.encrypted/superbot-vault.cred`
  then add `LoadCredentialEncrypted=vault_key:/etc/credstore.encrypted/superbot-vault.cred` to `botd.service` and restart. Back this credential up: without it the entries cannot be opened.
- Showing, changing a password or note, and exporting need the app password again (5 minutes). Rate limited.
- Bots: `botctl vault-new` (the server makes the password), `botctl vault-list` (names and sites) and `botctl vault-login "<name or site>" ["<user name>"]`. A Bot never reads, shows, changes or deletes a password.
- Sign-in with Vault entries (Rob's choice, Nov 27: ALL entries, automatic, no per-entry switch or first-use card): `vault-login` does the whole sign-in on the server's side, only when used: it copies that one entry into the browser tool's sign-in store under a throwaway name (password by pipe), runs `agent-browser auth login` on the Bot's own screen, and deletes the copy at once. The Bot never runs the sign-in and never sees the password. Two entries with one name: the Bot adds the user name as a second argument. The tool-call review blocks the ways around it (see docs/logins.md).
- Caveat: Bots run as the same Linux user as the server today, so these are guardrails against mistakes and tricked Bots, not a hard wall; the separate-user wall is still to do. During the few seconds of a sign-in the entry sits in the browser tool's own store, next to its key.
- CSV import: header-matched (Google/Chrome/Edge, Apple, 1Password, Bitwarden, LastPass, Firefox, KeePass, Dashlane) or a column picker. Previewed first. The file is never stored. Delete your copy afterwards.
- Export is Google's format. Passwords are exact, so open it in a text editor, not a spreadsheet.
- Not yet (slice 2): per-Bot switches, a first-use card and Lock everything (Rob chose automatic access for all entries on Nov 27), checkup, history. Waits for Bots running as a separate Linux user.
