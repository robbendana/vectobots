# Setup on a Tailscale-only server

How to run SuperBot 24/7 on an Ubuntu 24.04 server that is reachable only over Tailscale, with no plaintext secrets. Each step that changes the server needs the owner's OK first.

Files: `deploy/botd.service` (systemd unit), `deploy/Caddyfile.example` (Tailscale-only front door), `deploy/install-computer.sh` (screens and browser).

## What you end up with

- `botd` runs as its own Linux user `superbot`, on `127.0.0.1:3000` only.
- Caddy publishes it on `http://<tailscale-ip>:8080`, plus the live screens. `tailscale serve` adds HTTPS in front: `https://<machine>.<tailnet>.ts.net`. Nothing listens on the public address.
- The web password is a systemd encrypted credential. No `.env` file.
- One Bot screen at a time to start (`MAX_SCREENS=1`).

## Before you start

- Check the ports are free: `ss -ltn | grep -E ':(3000|8080|69[0-9][0-9])\b'` should print nothing. If not, change `PORT` / the Caddy port, or `SCREEN_BASE`.
- Displays `:101` and up are used for screens (`SCREEN_BASE=100`). Check nothing else uses them.
- RAM: about 0.5-1 GB per open screen. Check `free -h`.
- Swap: `deploy/install-computer.sh` adds a 4 GB `/swapfile` if none exists **at that path**. If the server already has swap elsewhere (`swapon --show`), skip or edit that part so you don't add a second one.
- earlyoom: the script installs it and tells it to kill the biggest Chrome first when memory runs out. That can include other apps' Chrome. Decide if that is OK.

## Steps

1. **User.** `sudo adduser --disabled-password --gecos "" superbot`

2. **Build.** From a checkout of this repo (read-only deploy key), with Rust installed:
   ```sh
   cargo build --release
   sudo install -D -m 755 target/release/botd target/release/botctl -t /opt/superbot/bin/
   sudo install -m 644 deploy/starter-bots.json /opt/superbot/starter-bots.json
   ```
   Keep `botctl` next to `botd`.

3. **Screens and browser.** `sudo deploy/install-computer.sh superbot` (read "Before you start" first).

4. **Claude Code, subscription login.** Install it for the `superbot` user and sign in with the Claude plan (no API key):
   ```sh
   sudo -iu superbot bash -c 'curl -fsSL https://claude.ai/install.sh | bash'
   sudo -iu superbot claude    # then /login and pick the subscription
   ```
   Then the Anthropic API key (new Bots use it by default; set a monthly limit in the Anthropic console first):
   ```sh
   sudo mkdir -p /etc/credstore.encrypted
   read -rs K && printf '%s' "$K" | sudo systemd-creds encrypt --name=anthropic_api_key - /etc/credstore.encrypted/superbot-anthropic.cred; unset K
   ```
   No key yet? Set `DEFAULT_PROVIDER=claude-sub` and comment out the `anthropic_api_key` line in the unit.
   Optional, more AI providers (each Bot picks its own; see `docs/providers.md`): the Anthropic API
   key, DeepSeek, OpenRouter (keys as encrypted credentials), and the ChatGPT plan through Codex:
   ```sh
   sudo npm i -g @openai/codex
   sudo -iu superbot codex login   # pick "Sign in with ChatGPT"
   ```

5. **Web password, encrypted.** The owner types it; it is never shown or saved in plain text:
   ```sh
   sudo mkdir -p /etc/credstore.encrypted
   read -rs P && printf '%s' "$P" | sudo systemd-creds encrypt --name=auth_password - /etc/credstore.encrypted/superbot-auth.cred; unset P
   ```
   Keep the password in a password manager.

6. **Service.**
   ```sh
   sudo cp deploy/botd.service /etc/systemd/system/botd.service
   sudo systemctl edit botd     # add: [Service] / Environment=TZ=<your tz> / Environment=USER_NAME=<your name>
   sudo systemctl daemon-reload && sudo systemctl enable --now botd
   journalctl -u botd -n 20     # expect "Screens: on."
   ```

7. **Optional: 1Password, read-only.** In 1Password, make a vault just for the Bots (for example "PersonalBots") holding only logins they may use, and a service account with **read-only** access to that vault only. Install the 1Password CLI (`op`) on the server. Then store the token the same way as the password, and uncomment the two lines in the unit:
   ```sh
   read -rs T && printf '%s' "$T" | sudo systemd-creds encrypt --name=onepassword_token - /etc/credstore.encrypted/superbot-1password.cred; unset T
   sudo systemctl edit --full botd   # uncomment LoadCredentialEncrypted=onepassword_token... and OP_VAULT
   sudo systemctl restart botd
   ```

8. **Optional: Slack.** Follow [slack.md](slack.md).

9. **Front door on Tailscale.** `sudo apt install caddy`, copy `deploy/Caddyfile.example` to `/etc/caddy/Caddyfile`, replace `<tailscale-ip>`, then `sudo systemctl reload caddy`.

10. **HTTPS with `tailscale serve`.** The live screens need HTTPS: browsers only play their video on secure pages, so over plain `http://` the screen shows "voxl needs HTTPS or localhost". In the Tailscale admin console, turn on MagicDNS and HTTPS certificates (DNS page). Then:
    ```sh
    sudo tailscale serve --bg http://<tailscale-ip>:8080
    tailscale serve status   # shows https://<machine>.<tailnet>.ts.net
    ```
    It is reachable only inside the tailnet (that is `serve`, not `funnel`). Use that HTTPS address from now on, and set it as `APP_URL` if you use Slack.

## Test

1. Open `https://<machine>.<tailnet>.ts.net` from a device on the tailnet. The browser asks for a login: any username, the password from step 5.
2. Say hi to the primary Bot. It answers.
3. Ask it to open a website. Open its screen in the app (**Screen**), watch it live, click **Take control**, and type something. Click **Give back**.
4. Ask it to log in somewhere that needs you. Its card has **Take control of the screen**; you log in; click **Give back**. The Bot carries on.
5. Ask the other Bot to open the same site: it is signed in too (shared sign-ins).
6. `sudo systemctl restart botd`. Ask the same Bot to open that site again: it is still signed in.
7. Approvals: ask the Bot to click a "Send" button or run `git push`. A card asks you first; Deny stops it.
8. Logins: ask the Bot to sign in to a site it has no login for. It shows a private form; save it; it signs in. Restart and check it still can.
9. From outside the tailnet, the server's public IP on port 8080 or 3000 does not answer.

## Undo

`sudo systemctl disable --now botd` and remove the Caddy site. Other apps on the server are untouched. Data lives in `/home/superbot/data`.

## Replacing an older bot app on the same server

If the server runs another bot app you are replacing (its own services, browser and data), retire it only with the owner's OK, and back it up first:

1. List what it runs: `systemctl list-units --type=service | grep -i <app>` and its ports (`ss -ltnp`).
2. Back up its data and config to a dated archive the owner keeps (for example `tar czf ~/backup-<app>-$(date +%F).tgz <data dir> <config dir> /etc/systemd/system/<app>*`), and check the archive opens (`tar tzf ... | head`).
3. Stop and disable its services: `sudo systemctl disable --now <each service>`. Keep the files for a while; delete them later, with the owner's OK.
4. With the memory it frees, raise `MAX_SCREENS` (about 1 screen per free GB) in the drop-in and restart `botd`.
