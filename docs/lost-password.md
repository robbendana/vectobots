# I lost my password

Short version: your Bots, notes, Library, Vault and AI keys are kept apart from the sign-in password.
Resetting the password only replaces the sign-in. It never opens or changes them.

There are two ways back in. Use the first one if you can.

## 1. You have your recovery code

1. Open your address and choose **Forgot password** (under the Sign in button).
2. Choose **Use my recovery code**.
3. Type the recovery code (spaces and dashes do not matter) and choose a new password.
4. You get a NEW recovery code. Download or print it, tick "I saved it", and the app opens.

Everyone else is signed out. The sign-in page shows "The password for this server was reset on <date>." How it was reset shows only after sign-in. Spanish date: 22 nov 2026.
If that was not you, someone has your recovery code: reset again and keep the new code private.

## 2. You lost the recovery code too

You need the web console of the company that hosts your server. This is the one place a terminal appears.
It is two short steps. Nothing here needs a password you do not have.

1. Open your server company's website, sign in, and open your server.
2. Open its **web console** (some companies call it "console", "recovery console" or "VNC").
3. If the console asks for a system password you do not have, use the company's own button to
   **reset the root password** (the wording differs per company, see the list below). Then sign in on the console.
4. Type this one line and press Enter (copy and paste works):

   ```
   sudo -u superbot botd reset-link --url https://<your-address>
   ```

   If it says `botd: command not found`, use the full path your installer put it at (often `/opt/superbot/bin/botd`).
   If it says the folder is not found, add `--data-dir <the data folder>`. Your installer or the setup page
   told you the folder. If the console says you are already root, `sudo -u superbot` still works.
5. It prints a link that starts with your address and ends in `/reset#` and a long code. Open it in your browser.
   It works **once** and stops working after **30 minutes**. If it expires, run the command again.
6. Choose a new password, save the new recovery code, and the app opens.

The link is made only on the screen where you installed it. Nobody can ask for it from the website.
If the command refuses ("run this in a terminal"), you are not in a terminal: use the console, or `ssh -t`.

### Where to find the console and the root password button (placeholders)

Wording and screens change often. Check each company's own help page. Do not trust this list as exact.

| Company | Web console | Reset the root password |
|---|---|---|
| `<server company 1>` | `<where its console is>` | `<name of its reset button>` |
| `<server company 2>` | `<where its console is>` | `<name of its reset button>` |
| `<server company 3>` | `<where its console is>` | `<name of its reset button>` |

(Filled in per company when the setup page guides are written. Each row gets a date and a "report a problem" link.)

## Things that will not help

- Asking VectoBots support: there is no account, so nobody on our side can reset your server, by design.
- Deleting your data to start over: not needed, and it would lose your Bots and notes.

## For builders

- `botd reset-link [--data-dir DIR] [--url ADDRESS]` writes `reset-link.json` (the hash of the link only, 0600,
  owned by the data folder's owner) and prints the link. Single use, 30 minutes, a new link replaces an old one.
- Using it clears the sign-in lockout and signs every device out, same as the recovery code route.
- It refuses inside a Bot's environment (`BOT_TOKEN`, `BOT_ID`, `BOT_API` set) and without a terminal.
  `BOTD_RESET_LINK_NO_TTY=1` lifts the terminal check (tests only).
- Run as root (provider consoles often start as root) it still works safely: the file is given to the data folder's owner with
  `fchown` on the open temp file BEFORE the rename, and the rename replaces whatever is at the final name (a planted symlink included)
  instead of following it. A test plants a link to a root-owned file and checks it is left alone.
- Sign-in lockout, claim mode only: `/login` is locked per client address (4 free tries, then 30 s doubling up to 1 h), charged before
  the password is read. Basic auth is off in claim mode. The server-wide ceiling is only a flood guard (1000 tries, then 30 s up to 5 min),
  so strangers guessing from other addresses cannot lock the owner out; per address is the real guard.
- fail2ban: every failed web sign-in and every Basic attempt in claim mode writes exactly one line to stderr (journald):
  `claim-login-failed ip=<client-ip>`. Filter: `failregex = ^.*claim-login-failed ip=<HOST>$`. The client address is the connection's own,
  or, only when the connection comes from this same machine (our Caddy), the `X-Forwarded-For` the proxy sent (the last entry, the one
  the proxy itself added; Caddy replaces whatever a client sends). A connection from anywhere else cannot choose its own address.
  A server with a credential password logs no such line and behaves exactly as before.
