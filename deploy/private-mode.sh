#!/usr/bin/env bash
# Private mode (Settings, tucked away): move the front door from the public address to Tailscale,
# and back. This is docs/personalbots-setup.md steps 9 and 10, automated.
#
#   printf '%s' "$TAILSCALE_AUTH_KEY" | sudo deploy/private-mode.sh on
#   sudo deploy/private-mode.sh off
#   sudo deploy/private-mode.sh status
#
# The Tailscale auth key is read from STDIN only: never from the command line, never logged,
# never kept. It reaches `tailscale up` through a 0600 file on a memory disk that is deleted at once.
#
# Honest trade-off (shown to the owner in the app): more private, but every phone and laptop
# needs the Tailscale app. Two things only the owner can do in the Tailscale admin console, and
# no key can do for them: turn on MagicDNS and HTTPS certificates (the live Bot screens need HTTPS).
#
# Order matters so nobody is locked out: the firewall changes LAST, only after Tailscale answers.
set -Eeuo pipefail
umask 022

STATE=/var/lib/vectobots
MARK=$STATE/private-mode
CADDYFILE=/etc/caddy/Caddyfile
SAVED_PUBLIC=/etc/caddy/Caddyfile.public-saved
DROPIN=/etc/systemd/system/botd.service.d/20-private.conf
KEYFILE=/run/vectobots-tskey
LOG=/var/log/vectobots-private-mode.log

say() { printf '%s\n' "$*"; }
log() { printf '%s %s\n' "$(date -u +%FT%TZ)" "$*" >>"$LOG"; }
die() { say "Private mode: $*"; log "STOPPED: $*"; exit 1; }
[ "$(id -u)" = 0 ] || die "run this as root."
cmd=${1:-status}
[ -e "$LOG" ] || install -m 0640 /dev/null "$LOG"
# shellcheck disable=SC2329  # used by the trap below
cleanup() { rm -f "$KEYFILE"; }
trap cleanup EXIT

install_tailscale() {
  command -v tailscale >/dev/null 2>&1 && return 0
  local codename
  # shellcheck source=/dev/null
  codename=$(. /etc/os-release && printf '%s' "${VERSION_CODENAME:-}")
  [ -n "$codename" ] || die "this server's Ubuntu version could not be read."
  say "Installing Tailscale from its own package repository..."
  install -d -m 0755 /usr/share/keyrings
  curl -fsSL "https://pkgs.tailscale.com/stable/ubuntu/$codename.noarmor.gpg" -o /usr/share/keyrings/tailscale-archive-keyring.gpg
  curl -fsSL "https://pkgs.tailscale.com/stable/ubuntu/$codename.tailscale-keyring.list" -o /etc/apt/sources.list.d/tailscale.list
  apt-get -o DPkg::Lock::Timeout=300 -qq update
  DEBIAN_FRONTEND=noninteractive apt-get -o DPkg::Lock::Timeout=300 -y -qq install tailscale
}

ts_ip() { tailscale ip -4 2>/dev/null | head -n 1; }
ts_name() { # the machine's https name, e.g. srv.tail1234.ts.net
  tailscale status --json 2>/dev/null | python3 -c 'import json,sys; print(json.load(sys.stdin)["Self"]["DNSName"].rstrip("."))' 2>/dev/null || true
}

write_private_caddyfile() { # $1 = tailscale ip
  cat >"$CADDYFILE.new" <<EOF
# Private mode (written by deploy/private-mode.sh). Reached only on the Tailscale address.
# "tailscale serve" puts HTTPS in front of this port. Undo: deploy/private-mode.sh off
{
	admin off
}
http://:8080 {
	bind $1

	@screen path_regexp screen ^/screen/(69[0-9][0-9])/
	handle @screen {
		uri strip_prefix /screen/{re.screen.1}
		reverse_proxy 127.0.0.1:{re.screen.1}
	}

	handle {
		reverse_proxy 127.0.0.1:3000 {
			flush_interval -1
		}
	}
}
EOF
  chmod 0644 "$CADDYFILE.new"
  mv -f "$CADDYFILE.new" "$CADDYFILE"
}

restart_front_door() {
  # The public Caddyfile takes the customer's name from this file (see deploy/install.sh).
  # shellcheck source=/dev/null
  if [ -f /etc/vectobots/caddy.env ]; then set -a; . /etc/vectobots/caddy.env; set +a; fi
  if ! /usr/local/bin/caddy validate --config "$CADDYFILE" >/dev/null 2>&1; then
    if [ "$cmd" = on ] && [ -f "$SAVED_PUBLIC" ]; then cp "$SAVED_PUBLIC" "$CADDYFILE"; fi
    die "the front-door settings did not check out. Nothing was changed on the firewall."
  fi
  systemctl restart caddy
}

case "$cmd" in
  status)
    if [ -f "$MARK" ]; then say "Private mode is ON. Address: https://$(cat "$MARK")"; else say "Private mode is OFF. The public address is in use."; fi
    ;;

  on)
    if [ -f "$MARK" ]; then say "Private mode is already on."; exit 0; fi
    [ -f "$CADDYFILE" ] || die "this server has no front door set up yet."
    if [ -t 0 ]; then printf 'Tailscale auth key (hidden): ' >&2; IFS= read -rs KEY; echo >&2; else IFS= read -r KEY || true; fi
    [[ ${KEY:-} =~ ^tskey-[A-Za-z0-9_-]{10,200}$ ]] || die "send a Tailscale auth key on standard input (it starts with tskey-)."
    (umask 077; printf '%s' "$KEY" >"$KEYFILE")
    unset KEY
    install_tailscale

    # 1. Join the tailnet. The key is read from the file, not from the command line.
    tailscale up --auth-key="file:$KEYFILE" --hostname="$(hostname -s)" >/dev/null
    rm -f "$KEYFILE"
    ip=""; for _ in $(seq 1 30); do ip=$(ts_ip || true); [ -n "$ip" ] && break; sleep 1; done
    [ -n "$ip" ] || die "Tailscale did not come up. Nothing was changed; the public address still works."
    name=$(ts_name)
    [ -n "$name" ] || name=$ip

    # 2. Keep the public door file, put the Tailscale one in its place (step 9).
    [ -f "$SAVED_PUBLIC" ] || cp "$CADDYFILE" "$SAVED_PUBLIC"
    write_private_caddyfile "$ip"
    restart_front_door

    # 3. HTTPS in front of it with tailscale serve (step 10). Inside the tailnet only: serve, not funnel.
    tailscale serve --bg "http://$ip:8080" >/dev/null || say "Could not start HTTPS yet. In the Tailscale admin console, turn on MagicDNS and HTTPS certificates, then run this again."

    # 4. The app learns its new address.
    install -d /etc/systemd/system/botd.service.d
    printf '[Service]\nEnvironment=PUBLIC_URL=https://%s\nEnvironment=APP_URL=https://%s\n' "$name" "$name" >"$DROPIN"
    systemctl daemon-reload
    systemctl restart botd

    # 5. Firewall LAST: allow the Tailscale interface, close 80 and 443 to the world.
    ufw allow in on tailscale0 >/dev/null
    ufw delete allow 80/tcp >/dev/null 2>&1 || true
    ufw delete allow 443/tcp >/dev/null 2>&1 || true
    ufw delete allow 443/udp >/dev/null 2>&1 || true
    printf '%s\n' "$name" >"$MARK"
    log "private mode on ($name)"
    say "Private mode is on. Open https://$name from a device that has Tailscale and is signed in to the same tailnet."
    say "The public address no longer answers. To go back: deploy/private-mode.sh off"
    ;;

  off)
    if [ ! -f "$MARK" ]; then say "Private mode is already off."; exit 0; fi
    # Open the public door first, then close the private one, so there is never a moment with no way in.
    ufw allow 80/tcp >/dev/null
    ufw allow 443/tcp >/dev/null
    ufw allow 443/udp >/dev/null
    if [ -f "$SAVED_PUBLIC" ]; then cp "$SAVED_PUBLIC" "$CADDYFILE"; else die "the saved public settings are missing. Nothing was changed."; fi
    restart_front_door
    rm -f "$DROPIN"
    systemctl daemon-reload
    systemctl restart botd
    if command -v tailscale >/dev/null 2>&1; then
      tailscale serve reset >/dev/null 2>&1 || true
      tailscale down >/dev/null 2>&1 || true
    fi
    ufw delete allow in on tailscale0 >/dev/null 2>&1 || true
    rm -f "$MARK" "$SAVED_PUBLIC"
    log "private mode off"
    say "Private mode is off. Your public address works again."
    ;;

  *)
    say "Usage: private-mode.sh on|off|status   (on: send the Tailscale auth key on standard input)"
    exit 2
    ;;
esac
