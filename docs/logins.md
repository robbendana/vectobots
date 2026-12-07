# Logins for Bots (agent-browser)

The Vault is now a password manager of its own: see `vault-passwords.md`. This page covers the older Bot-only logins, which show in the Vault under "Saved for Bots only".

Bots sign in to websites without ever seeing your passwords.

## How it works

- Logins live in agent-browser's own encrypted vault (`agent-browser auth`, AES-256-GCM), shared by all Bots.
- A Bot signs in with `agent-browser auth login <name>`. agent-browser opens that login's own site and types the user name and password there only.
- `agent-browser auth list` shows names and sites, never passwords.

## Vault passwords (the Vault page)

- Passwords added on the Vault page live in their own sealed store (`passwords.sqlite`), apart from agent-browser's sign-in vault.
- A Bot runs `botctl vault-login "<name or site>" ["<user name>"]` with the site's page open. The server finds that entry, copies it into the sign-in vault under a throwaway name (the password goes through a pipe, never a command line), runs `agent-browser auth login` on the Bot's own screen, and removes the copy again, whatever happens. The copy exists for seconds. The Bot never runs the sign-in itself and never sees the password.
- Banks, brokers and payment apps: `vault-login` refuses them (same list as the look-only rule). The user signs in there; the Bot may look afterwards. Bots that write `B=/path/botctl; $B ...` are blocked by the program-name rule; they recover by writing the full path.
- If two entries match, the Bot is told the names and user names and runs again with the user name as a second argument. Entries with no user name or password are skipped. Team-member (seat) runs are blocked, like the rest of the Vault.
- Guards in the tool-call review (`review.rs`): a Bot may run only `auth list` and `auth login <name>` (name only, no options, no prefixes) for logins saved through the form or 1Password; reading a password field's value, `network har`, `network route`, `get cdp-url`, `connect`, `inspect`, `plugin`, options that point the browser elsewhere (`--cdp`, `--proxy`, `--init-script`, `--extension`, `--executable-path`, `--args`, `--config`) and `AGENT_BROWSER_*` or `env` prefixes are blocked; `bash -c` text is reviewed again; the `.agent-browser` folder is a secret path. `eval` still asks a card. These are guardrails against mistakes and tricked Bots, not a hard wall (see below).

## Adding a login

- **Private form:** the Bot runs `botctl login-form "<name>" "<https login page>"`. You get a form card in the chat. The password goes from your browser to the server once and is piped straight into the vault. It is not saved in the chat, the database, a log, or a command line. Only the browser login can fill the form; a Bot's token can't.
- **1Password:** the Bot runs `botctl login-1password "<item name>"`. The server reads that one item from your read-only Bots vault with the `op` CLI and saves it into the browser vault. The service account token is a systemd credential that only the server reads; Bots never get it.

## Guardrails

- The approval rules block Bots from reading the vault files, the encryption key, server credentials, and from using `op` directly. Bots also run without the server's credential variables.
- Limit: all Bots run as the same Linux user as the server, so these are guardrails against mistakes and tricked Bots, not a hard wall. The stronger fix is running the Bots as a separate Linux user that can't read the vault at all. That is a later server step.
