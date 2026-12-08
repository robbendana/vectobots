#!/usr/bin/env bash
# VectoBots first-boot installer.
#
# Runs ONCE as root on a fresh Ubuntu 22.04 or 24.04 server, started by cloud-init
# (see deploy/cloud-init.template.yaml). Safe to run again: every step checks first.
# Full story and what Rob must do himself: docs/plug-and-play-setup.md.
#
# What it does, in this order:
#   1. Server basics, BEFORE anything is open: firewall (only 80 and 443), SSH closed,
#      login-guess guard, automatic security updates, system password login off.
#   2. Downloads the FINISHED program (no building) and checks a signed sha256 list.
#      If the check fails it stops and installs nothing of ours.
#   3. Installs botd, botctl, packrun, Caddy and the service. Passwords and keys live in
#      systemd encrypted credentials. There is no plaintext .env.
#   4. Asks the address service for a name (it never guesses one), starts the app, THEN
#      starts Caddy, so the claim screen is up before any certificate is requested.
#   5. Measures the server and sets how many Bot screens it can carry.
#   6. Blocks the cloud metadata address and removes the first-boot text from disk.
#
# NEVER here: the AI key (it is typed into Settings only), the web password (starts unset;
# the app shows the claim screen), and the claim code in any log (only its hash; the code
# itself goes to the server console, and only when this script had to make it).
#
# The variables come from /etc/vectobots/install.env, written by cloud-init (0600):
#   RELEASE_URL     folder that holds SHA256SUMS, SHA256SUMS.sig and the files
#   CHECKPOINT_URL  the address service
#   INSTALL_ID      random id made by the setup page (it finds the address with it); optional
#   CLAIM_HASH      sha256 of the claim code made in the setup page (optional)
#   MIN_VERSION     oldest release this text accepts (rollback guard); optional
#   READY_TIMEOUT   seconds to wait for the secure address (default 900)
set +x
set -Eeuo pipefail

# ---------------------------------------------------------------------------------------
# RELEASE SIGNING PUBLIC KEY (ed25519, PEM).
# PLACEHOLDER: the release process replaces this block with the real PUBLIC key before the
# installer is published and its sha256 is pinned in the cloud-init text. While it is a
# placeholder the installer refuses to install. There is no switch to skip the check.
# Make the key pair (private half stays offline): see docs/plug-and-play-setup.md.
# BEGIN-PUBKEY
PUBKEY_PEM='-----BEGIN PUBLIC KEY-----
<release-signing-public-key-placeholder>
-----END PUBLIC KEY-----'
# END-PUBKEY
# ---------------------------------------------------------------------------------------

LOG=/var/log/vectobots-install.log
STATE=/var/lib/vectobots
STATUS_DIR=$STATE/setup-status
CONF_DIR=/etc/vectobots
CRED_DIR=/etc/credstore.encrypted
APP_USER=superbot
APP_HOME=/home/$APP_USER
WORKER_USER=bot-worker
WORKER_HOME=/home/$WORKER_USER
OPT=/opt/superbot
METADATA_IP=169.254.169.254
CURRENT_STAGE=starting
HARDENED=0
DL=""
RELEASE_URL=""
CHECKPOINT_URL=""
CLAIM_HASH=""
INSTALL_ID=""
READY_TIMEOUT=900
MIN_VERSION=""
SITE=""
BOTD_CHANGED=0

umask 022
[ -e "$LOG" ] || install -m 0640 /dev/null "$LOG"
exec > >(tee -a "$LOG") 2>&1

say() { printf '%s %s\n' "$(date -u +%FT%TZ)" "$*"; }

# Only fixed words ever reach the public status file. Never a secret.
stage() {
  CURRENT_STAGE=$1
  mkdir -p "$STATUS_DIR"
  chmod 0755 "$STATE" "$STATUS_DIR"
  printf '{"stage":"%s"}\n' "$1" >"$STATUS_DIR/status.json.new"
  chmod 0644 "$STATUS_DIR/status.json.new"
  mv -f "$STATUS_DIR/status.json.new" "$STATUS_DIR/status.json"
  say "stage: $1"
}

# The server console is the only place a made-up claim code is ever shown.
console() {
  if [ -w /dev/console ]; then
    printf '%s\n' "$*" >>/dev/console 2>/dev/null || return 1
  else
    return 1
  fi
}

stop_with() { # stop_with <stage-word> <one plain sentence>
  stage "$1"
  say "STOPPED: $2"
  console "VectoBots setup stopped: $2" || true
  exit 1
}

# shellcheck disable=SC2329  # used by the trap below
on_error() {
  local rc=$? line=$1
  case "$CURRENT_STAGE" in failed*) ;; *) stage failed || true ;; esac
  say "STOPPED: something went wrong (line $line, exit $rc). The details are in $LOG."
}
# Cloud servers hand the first-boot text (and so the claim hash in it) to anyone on the
# server who can reach this address. After first boot it is shut.
block_metadata() {
  if ufw status 2>/dev/null | grep -q "$METADATA_IP"; then return 0; fi
  ufw insert 1 deny out to "$METADATA_IP" >/dev/null
  say "the cloud metadata address is now blocked."
}
# shellcheck disable=SC2329  # used by the trap below
cleanup() {
  if [ -n "$DL" ]; then rm -rf "$DL"; fi
  if [ "$HARDENED" = 1 ]; then block_metadata || true; fi
}
trap 'on_error $LINENO' ERR
trap cleanup EXIT

[ "$(id -u)" = 0 ] || { say "STOPPED: run this as root."; exit 1; }

# --- 0. variables ---------------------------------------------------------------------
stage starting
# shellcheck source=/dev/null
OS_NOW=$(. /etc/os-release && printf '%s:%s' "${ID:-}" "${VERSION_ID:-}")
case "$OS_NOW" in
  ubuntu:22.04|ubuntu:24.04) ;;
  *) stop_with failed "this server is not Ubuntu 22.04 or 24.04. Create the server again with one of those." ;;
esac

LINE_RE="^[[:space:]]*([A-Z_]+)='([^']*)'[[:space:]]*(#.*)?\$"
load_vars() {
  local f="" line k v
  if [ -f "$CONF_DIR/install.env" ]; then f="$CONF_DIR/install.env"
  elif [ -f "$CONF_DIR/install.conf" ]; then f="$CONF_DIR/install.conf"
  else stop_with failed "the setup text did not arrive on this server. Paste it again when you create a new server."
  fi
  while IFS= read -r line || [ -n "$line" ]; do
    if [[ $line =~ $LINE_RE ]]; then
      k=${BASH_REMATCH[1]}; v=${BASH_REMATCH[2]}
      case "$k" in
        RELEASE_URL|CHECKPOINT_URL|INSTALL_ID|CLAIM_HASH|MIN_VERSION|READY_TIMEOUT) printf -v "$k" '%s' "$v" ;;
      esac
    fi
  done <"$f"
}
load_vars

url_ok() { # https, or http only to this very machine (the address service and release can be local)
  [[ $1 =~ ^https://[A-Za-z0-9._~:/-]+$ ]] || [[ $1 =~ ^http://(127\.0\.0\.1|localhost)(:[0-9]+)?(/[A-Za-z0-9._~/-]*)?$ ]]
}
RELEASE_URL=${RELEASE_URL%/}
CHECKPOINT_URL=${CHECKPOINT_URL%/}
url_ok "$RELEASE_URL" || stop_with failed "the setup text has no valid download address. Get the setup text again from the setup page."
url_ok "$CHECKPOINT_URL" || stop_with failed "the setup text has no valid address-service address. Get the setup text again from the setup page."
if [ -n "$CLAIM_HASH" ]; then
  CLAIM_HASH=${CLAIM_HASH#sha256:}
  [[ $CLAIM_HASH =~ ^[0-9a-f]{64}$ ]] || stop_with failed "the claim code check value in the setup text is not valid. Get the setup text again."
fi
[[ $READY_TIMEOUT =~ ^[0-9]{1,5}$ ]] || READY_TIMEOUT=900
if [ -n "$MIN_VERSION" ] && ! [[ $MIN_VERSION =~ ^[0-9]+(\.[0-9]+){0,3}$ ]]; then
  stop_with failed "the minimum version in the setup text is not valid. Get the setup text again from the setup page."
fi

# --- 1. Server basics, before anything is open ---------------------------------------------
stage hardening
export DEBIAN_FRONTEND=noninteractive NEEDRESTART_MODE=a
apt_install() {
  for _ in 1 2 3; do
    if apt-get -o DPkg::Lock::Timeout=300 -qq update && \
       apt-get -o DPkg::Lock::Timeout=300 -y -qq --no-install-recommends install "$@"; then return 0; fi
    sleep 5
  done
  return 1
}
apt_install ufw fail2ban unattended-upgrades curl ca-certificates openssl python3 iproute2

install -d -m 0755 "$CONF_DIR" "$STATE"
install -d -m 0700 "$CRED_DIR"

# Firewall: only 80 and 443 (443 also for UDP: HTTP/3). SSH (22) is closed. The way in for
# emergencies is the server company's own web console. Port 22 is an expert option later.
ufw --force default deny incoming >/dev/null
ufw --force default allow outgoing >/dev/null
ufw allow 80/tcp >/dev/null
ufw allow 443/tcp >/dev/null
ufw allow 443/udp >/dev/null
ufw delete allow OpenSSH >/dev/null 2>&1 || true
ufw delete allow 22/tcp >/dev/null 2>&1 || true
ufw --force enable >/dev/null
HARDENED=1

# System password login off. The key-only SSH setting matters only if port 22 is opened later.
if [ -d /etc/ssh/sshd_config.d ]; then
  printf '%s\n' '# VectoBots: no password logins over SSH.' \
    'PasswordAuthentication no' 'KbdInteractiveAuthentication no' 'PermitRootLogin prohibit-password' \
    >/etc/ssh/sshd_config.d/00-vectobots.conf
  if command -v sshd >/dev/null 2>&1 && ! sshd -t 2>/dev/null; then rm -f /etc/ssh/sshd_config.d/00-vectobots.conf; fi
  systemctl reload ssh >/dev/null 2>&1 || systemctl reload sshd >/dev/null 2>&1 || true
fi
passwd -l root >/dev/null 2>&1 || true   # the server company's reset button can set a new one

# The app's own user. No password, so nobody can log in as it.
if ! id -u "$APP_USER" >/dev/null 2>&1; then
  useradd --create-home --home-dir "$APP_HOME" --shell /bin/bash "$APP_USER"
fi
passwd -l "$APP_USER" >/dev/null 2>&1 || true

# Unprivileged worker account that executes Bot harnesses and workspace shell commands.
if ! id -u "$WORKER_USER" >/dev/null 2>&1; then
  useradd --system --home-dir "$WORKER_HOME" --create-home --shell /bin/bash "$WORKER_USER"
fi
passwd -l "$WORKER_USER" >/dev/null 2>&1 || true
usermod -aG "$WORKER_USER" "$APP_USER"
chmod 0700 "$WORKER_HOME"
chmod 0711 "$APP_HOME"
[ -d "$APP_HOME/.local" ] && chmod 0755 "$APP_HOME/.local" || true
[ -d "$APP_HOME/.local/bin" ] && chmod 0755 "$APP_HOME/.local/bin" || true

# Login-guess guard: bans an address after repeated failed sign-ins (SSH if it is ever opened,
# and the app's own "claim-login-failed" log line, read from botd's journal).
mkdir -p /etc/fail2ban/jail.d /etc/fail2ban/filter.d
# File names (packs that add their own settings must use OTHER file names and must not touch these):
#   /etc/fail2ban/filter.d/vectobots-claim-login.conf   /etc/fail2ban/jail.d/vectobots-front-door.local
# botd writes exactly one line for every failed sign-in: "claim-login-failed ip=<client address>"
# (the address is the real client: Caddy puts it in X-Forwarded-For and botd takes the last entry).
cat >/etc/fail2ban/filter.d/vectobots-claim-login.conf <<'EOF'
# One botd log line per failed sign-in (claim mode): claim-login-failed ip=203.0.113.9
[Definition]
failregex = ^.*claim-login-failed ip=<HOST>(?:\s.*)?$
ignoreregex =
EOF
cat >/etc/fail2ban/jail.d/vectobots-front-door.local <<'EOF'
[DEFAULT]
ignoreip = 127.0.0.1/8 ::1
bantime = 1h
findtime = 10m
maxretry = 8

[sshd]
enabled = true
backend = systemd

[vectobots-claim-login]
enabled = true
port = http,https
filter = vectobots-claim-login
backend = systemd
journalmatch = _SYSTEMD_UNIT=botd.service
EOF
rm -f /etc/fail2ban/jail.d/vectobots.local /etc/fail2ban/filter.d/vectobots-login.conf
mkdir -p /var/log/caddy
[ -e /var/log/caddy/access.log ] || : >/var/log/caddy/access.log
systemctl enable fail2ban >/dev/null 2>&1 || true
systemctl restart fail2ban >/dev/null 2>&1 || true

# Automatic security updates.
printf '%s\n' 'APT::Periodic::Update-Package-Lists "1";' 'APT::Periodic::Unattended-Upgrade "1";' \
  >/etc/apt/apt.conf.d/20auto-upgrades

# --- 2. download the finished program and verify it -------------------------------------------
stage downloading
ARCH=$(uname -m)
case "$ARCH" in x86_64|aarch64) ;; *) stop_with failed "this kind of server ($ARCH) is not supported yet." ;; esac
REQUIRED=("botd-linux-$ARCH" "botctl-linux-$ARCH" "caddy-linux-$ARCH" starter-bots.json Caddyfile.public botd.public.service VERSION)
OPTIONAL=("packrun-linux-$ARCH")   # another builder's program; installed when the release has it
DL=$(mktemp -d "$STATE/dl.XXXXXX")
chmod 0700 "$DL"

fetch() { curl -fsSL --retry 5 --retry-delay 3 --connect-timeout 20 --max-time 900 -o "$DL/$1" "$RELEASE_URL/$1"; }
fetch SHA256SUMS || stop_with failed "the download address did not answer. Check your internet and try again."
fetch SHA256SUMS.sig || stop_with failed "the download address did not answer. Check your internet and try again."

die_verify() { stop_with failed_verify "the download could not be checked, so nothing was installed. Try again later, or report a problem."; }

# Pick out exactly one line per wanted file from the list (the list is checked below).
: >"$DL/subset"
WANT=()
for f in "${REQUIRED[@]}"; do
  line=$(awk -v n="$f" '$2==n {print; c++} END{exit c!=1}' "$DL/SHA256SUMS") || die_verify
  printf '%s\n' "$line" >>"$DL/subset"; WANT+=("$f")
done
for f in "${OPTIONAL[@]}"; do
  if line=$(awk -v n="$f" '$2==n {print; c++} END{exit c!=1}' "$DL/SHA256SUMS"); then
    printf '%s\n' "$line" >>"$DL/subset"; WANT+=("$f")
  else
    say "optional file $f is not in this release; skipped."
  fi
done
for f in "${WANT[@]}"; do fetch "$f" || stop_with failed "a file could not be downloaded. Check your internet and try again."; done

# --- 3. verify, BEFORE installing anything of ours -----------------------------------------
stage verifying
case "$PUBKEY_PEM" in
  *placeholder*) stop_with failed_verify "this installer has no release signing key yet, so it refuses to install anything." ;;
esac
printf '%s\n' "$PUBKEY_PEM" >"$DL/pub.pem"
openssl pkeyutl -verify -pubin -inkey "$DL/pub.pem" -rawin -in "$DL/SHA256SUMS" -sigfile "$DL/SHA256SUMS.sig" >/dev/null 2>&1 || die_verify
(cd "$DL" && sha256sum -c --strict --quiet subset >/dev/null 2>&1) || die_verify
REL_VERSION=$(tr -d '\n' <"$DL/VERSION")
[[ $REL_VERSION =~ ^[0-9]+(\.[0-9]+){0,3}([-+][A-Za-z0-9.]+)?$ ]] || die_verify
if [ -n "$MIN_VERSION" ]; then
  oldest=$(printf '%s\n%s\n' "$MIN_VERSION" "${REL_VERSION%%[-+]*}" | sort -V | head -n 1)
  [ "$oldest" = "$MIN_VERSION" ] || stop_with failed_verify "this download is older than the setup text allows, so nothing was installed. Get the setup text again from the setup page."
fi
say "release signature and checksums are good (version $REL_VERSION)."

# --- 4. install the program ------------------------------------------------------------------
stage installing
put() { # put <src> <dest> <mode> [owner:group]  (atomic; sets BOTD_CHANGED when botd or its unit changes)
  local src=$1 dest=$2 mode=$3 own=${4:-root:root}
  if [ -f "$dest" ] && cmp -s "$src" "$dest"; then chmod "$mode" "$dest"; chown "$own" "$dest"; return 0; fi
  install -m "$mode" -o "${own%:*}" -g "${own#*:}" "$src" "$dest.new"
  mv -f "$dest.new" "$dest"
  case "$dest" in "$OPT"/bin/botd|/etc/systemd/system/botd.service) BOTD_CHANGED=1 ;; esac
}
install -d -m 0755 "$OPT" "$OPT/bin"
put "$DL/botd-linux-$ARCH" "$OPT/bin/botd" 0755
put "$DL/botctl-linux-$ARCH" "$OPT/bin/botctl" 0755
if [ -f "$DL/packrun-linux-$ARCH" ]; then put "$DL/packrun-linux-$ARCH" "$OPT/bin/packrun" 0755; fi
ln -sf "$OPT/bin/botctl" /usr/local/bin/botctl
put "$DL/starter-bots.json" "$OPT/starter-bots.json" 0644
put "$DL/VERSION" "$OPT/VERSION" 0644
put "$DL/caddy-linux-$ARCH" /usr/local/bin/caddy 0755
install -d -m 0711 -o "$APP_USER" -g "$APP_USER" "$APP_HOME/data"
install -d -m 0700 -o "$APP_USER" -g "$APP_USER" "$APP_HOME/data/keys" "$APP_HOME/backups"
install -d -m 2770 -o "$APP_USER" -g "$WORKER_USER" "$APP_HOME/workspace" "$APP_HOME/data/bots"
# Small inbox folder for the app (empty at install). State dir the app writes (e.g. "claimed").
install -d -m 0750 -o "$APP_USER" -g "$APP_USER" "$STATE/inbox" "$STATE/state"
# The front door (Caddy, user caddy) must be able to see the "claimed" marker, so it lives in its own
# folder: 0755, owned by superbot. It holds nothing secret. botd writes it (CLAIMED_MARKER in the unit).
install -d -m 0755 -o "$APP_USER" -g "$APP_USER" "$STATE/pub"

# Claim code. Normal case: the setup page made it and passed only its HASH. If there is no
# hash (an expert ran this by hand), make a code here and show it ONLY on the server console.
# The hash file is read by the app: root-owned, group superbot, mode 0640.
if [ -e "$STATE/pub/claimed" ] || [ -e "$STATE/state/claimed" ]; then
  say "this server is already claimed; the claim hash was not touched."
elif [ -n "$CLAIM_HASH" ]; then
  printf 'sha256:%s\n' "$CLAIM_HASH" >"$CONF_DIR/claim.hash.new"
  chown "root:$APP_USER" "$CONF_DIR/claim.hash.new"; chmod 0640 "$CONF_DIR/claim.hash.new"
  mv -f "$CONF_DIR/claim.hash.new" "$CONF_DIR/claim.hash"
  say "claim code check value stored (hash only)."
elif [ ! -f "$CONF_DIR/claim.hash" ]; then
  if ! [ -w /dev/console ]; then
    stop_with failed "this server has no screen to show a claim code on. Use the setup page text, which carries its own claim code."
  fi
  # The code is built and shown inside this one function and is never printed to the log.
  made_claim_code() {
    local code hash
    code=$(python3 - <<'PY'
import secrets
alphabet = "23456789ABCDEFGHJKMNPQRSTUVWXYZ"   # no 0 O 1 I L
print("-".join("".join(secrets.choice(alphabet) for _ in range(4)) for _ in range(4)))
PY
)
    hash=$(printf '%s' "${code//-/}" | sha256sum | cut -d' ' -f1)
    printf 'sha256:%s\n' "$hash" >"$CONF_DIR/claim.hash.new"
    chown "root:$APP_USER" "$CONF_DIR/claim.hash.new"; chmod 0640 "$CONF_DIR/claim.hash.new"
    mv -f "$CONF_DIR/claim.hash.new" "$CONF_DIR/claim.hash"
    console "VectoBots claim code (write it down, it is not saved anywhere): $code" || return 1
  }
  made_claim_code || stop_with failed "the claim code could not be shown on the screen where you installed it."
  say "a claim code was made and shown on the screen where you installed it only (hash stored)."
fi

# Encrypted credentials. No plaintext .env. (systemd-creds needs the server's own key.)
if [ ! -f "$CRED_DIR/vectobots-plugins.cred" ]; then
  head -c 32 /dev/urandom | systemd-creds encrypt --name=plugins_key - "$CRED_DIR/vectobots-plugins.cred"
  chmod 0600 "$CRED_DIR/vectobots-plugins.cred"
fi

# --- 5. the name (the address service answers; this script never guesses) ------------------------
stage naming
public_ip() {
  ip -4 route get 1.1.1.1 2>/dev/null | awk '{for(i=1;i<=NF;i++) if($i=="src"){print $(i+1); exit}}'
}
IPV4=$(public_ip || true)
[ -n "$IPV4" ] || IPV4=$(hostname -I 2>/dev/null | awk '{print $1}')
[[ ${IPV4:-} =~ ^[0-9]{1,3}(\.[0-9]{1,3}){3}$ ]] || stop_with failed_name "this server's own address could not be found."

if ! [ -s "$STATE/install_id" ]; then
  if [[ $INSTALL_ID =~ ^[0-9a-f-]{32,40}$ ]]; then printf '%s\n' "$INSTALL_ID" >"$STATE/install_id"
  else cat /proc/sys/kernel/random/uuid >"$STATE/install_id"; fi
fi
chmod 0600 "$STATE/install_id"
INSTALL_ID=$(cat "$STATE/install_id")
SECRET_CRED=$CRED_DIR/vectobots-name-secret.cred

name_unreachable() {
  stop_with failed_name "the address service could not be reached or gave no usable name, so the installer stopped. Nothing was guessed. Try again in a few minutes."
}
# The address service answers {name, host, secret}: "name" is the short label, "host" the full
# address (label + our customer domain). The label goes in PUT /v1/name/<label>; the host is the address.
if [ -s "$STATE/name" ] && [ -s "$STATE/host" ] && [ -f "$SECRET_CRED" ]; then
  LABEL=$(cat "$STATE/name"); SITE=$(cat "$STATE/host")
  say "reusing the name from the first run."
else
  body=$(python3 -c 'import json,sys; print(json.dumps({"install_id": sys.argv[1], "ip_hint": sys.argv[2]}))' "$INSTALL_ID" "$IPV4")
  resp=$(printf '%s' "$body" | curl -4 -fsS --max-time 30 --retry 3 --retry-delay 3 \
    -H 'Content-Type: application/json' -d @- "$CHECKPOINT_URL/v1/name") || name_unreachable
  # Prints label, host and secret on three lines only if all three are well formed and agree.
  parsed=$(printf '%s' "$resp" | python3 -c '
import json, re, sys
d = json.load(sys.stdin)
n, h, s = d.get("name", ""), d.get("host", ""), d.get("secret", "")
lab = r"[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?"
ok = (isinstance(n, str) and isinstance(h, str) and isinstance(s, str)
      and re.fullmatch(lab, n) and re.fullmatch(lab + r"(\." + lab + r"){1,3}", h)
      and h.startswith(n + ".") and re.fullmatch(r"[A-Za-z0-9_.~-]{16,200}", s))
sys.exit(0) if not ok else print(n + "\n" + h + "\n" + s)
' 2>/dev/null) && [ -n "$parsed" ] || name_unreachable
  LABEL=$(printf '%s\n' "$parsed" | sed -n 1p)
  SITE=$(printf '%s\n' "$parsed" | sed -n 2p)
  printf '%s\n' "$parsed" | sed -n 3p | systemd-creds encrypt --name=name_secret - "$SECRET_CRED"
  chmod 0600 "$SECRET_CRED"
  unset parsed resp
  printf '%s\n' "$LABEL" >"$STATE/name"
  printf '%s\n' "$SITE" >"$STATE/host"
fi
say "address: $SITE"

# Service settings from measuring this server.
MEM_MB=$(awk '/^MemTotal:/ {print int($2/1024)}' /proc/meminfo)
CORES=$(nproc)
if   [ "$MEM_MB" -lt 6000 ];  then SIZE=lite
elif [ "$MEM_MB" -lt 12000 ]; then SIZE=recommended
else SIZE=studio; fi
SCREENS_ON=on
MAX_SCREENS=$(( (MEM_MB - 3500) / 1500 ))
[ "$MAX_SCREENS" -gt "$CORES" ] && MAX_SCREENS=$CORES
[ "$MAX_SCREENS" -gt 12 ] && MAX_SCREENS=12
if [ "$MAX_SCREENS" -lt 1 ]; then SCREENS_ON=off; MAX_SCREENS=1; fi
say "server size: $SIZE ($MEM_MB MB, $CORES cores) -> screens $SCREENS_ON, up to $MAX_SCREENS"

put "$DL/botd.public.service" /etc/systemd/system/botd.service 0644
install -d -m 0755 /etc/systemd/system/botd.service.d
dropin=$(mktemp "$DL/dropin.XXXXXX")
cat >"$dropin" <<EOF
# Written by deploy/install.sh from what it measured. A re-run rewrites this file.
[Service]
Environment=PUBLIC_URL=https://$SITE
Environment=APP_URL=https://$SITE
Environment=SERVER_SIZE=$SIZE
Environment=SCREENS=$SCREENS_ON
Environment=MAX_SCREENS=$MAX_SCREENS
EOF
if ! cmp -s "$dropin" /etc/systemd/system/botd.service.d/10-install.conf 2>/dev/null; then
  install -m 0644 "$dropin" /etc/systemd/system/botd.service.d/10-install.conf; BOTD_CHANGED=1
fi

# --- 6. start the app FIRST, then the front door ------------------------------------------------
stage starting_app
systemctl daemon-reload
systemctl enable botd >/dev/null 2>&1 || true
if [ "$BOTD_CHANGED" = 1 ]; then systemctl restart botd; else systemctl start botd; fi
up=0
for _ in $(seq 1 60); do
  if curl -s -o /dev/null --max-time 3 http://127.0.0.1:3000/; then up=1; break; fi
  sleep 1
done
[ "$up" = 1 ] || stop_with failed "the app did not start. Details are in the install log on the server."

# Point the name at this server only now, when the claim screen is already answering locally.
hdr=$(mktemp "$DL/hdr.XXXXXX")
(umask 077; printf 'Authorization: Bearer %s\n' "$(systemd-creds decrypt --name=name_secret "$SECRET_CRED" -)" >"$hdr")
# No address in the body: the checkpoint points the name at the address this request comes from.
printf '%s' '{}' | curl -4 -fsS --max-time 30 --retry 3 --retry-delay 3 -X PUT \
  -H @"$hdr" -H 'Content-Type: application/json' -d @- "$CHECKPOINT_URL/v1/name/$LABEL" >/dev/null || name_unreachable
rm -f "$hdr"


# Later check-ins (keeps the name alive and follows an address change) are done by a ROOT timer, never by
# botd or a Bot. The name secret is a systemd credential of that one service (/run/credentials/
# vectobots-checkin.service, root only) and the encrypted file is root-only 0600 in a 0700 folder.
# Bots run as the app user and cannot read it, so none of them can point the owner's name elsewhere.
install -d -m 0755 /usr/local/lib/vectobots
cat >/usr/local/lib/vectobots/checkin.sh <<'EOF'
#!/bin/bash
# Run by vectobots-checkin.service (root). Tells the address service this server is still here.
# The address service points the name at the address this request comes from; nothing is sent in the body.
set -euo pipefail
url=$(sed -n "s/^CHECKPOINT_URL='\([^']*\)'.*/\1/p" /etc/vectobots/install.conf | head -n 1)
label=$(cat /var/lib/vectobots/name)
[[ $url =~ ^https?://[A-Za-z0-9._~:/-]+$ ]] && [[ $label =~ ^[a-z0-9-]+$ ]]
hdr="${RUNTIME_DIRECTORY:?}/hdr"
(umask 077; printf 'Authorization: Bearer %s\n' "$(cat "${CREDENTIALS_DIRECTORY:?}/name_secret")" >"$hdr")
trap 'rm -f "$hdr"' EXIT
printf '%s' '{}' | curl -4 -fsS --max-time 30 --retry 3 --retry-delay 5 -X PUT \
  -H @"$hdr" -H 'Content-Type: application/json' -d @- "${url%/}/v1/name/$label" >/dev/null
EOF
chmod 0755 /usr/local/lib/vectobots/checkin.sh
cat >/etc/systemd/system/vectobots-checkin.service <<'EOF'
[Unit]
Description=VectoBots address check-in (root only)
After=network-online.target
Wants=network-online.target

[Service]
Type=oneshot
User=root
LoadCredentialEncrypted=name_secret:/etc/credstore.encrypted/vectobots-name-secret.cred
RuntimeDirectory=vectobots-checkin
RuntimeDirectoryMode=0700
ExecStart=/usr/local/lib/vectobots/checkin.sh
NoNewPrivileges=true
PrivateTmp=true
ProtectHome=true
EOF
cat >/etc/systemd/system/vectobots-checkin.timer <<'EOF'
[Unit]
Description=VectoBots address check-in, every few hours

[Timer]
OnBootSec=3min
OnUnitActiveSec=6h
RandomizedDelaySec=10min
Persistent=true

[Install]
WantedBy=timers.target
EOF
systemctl daemon-reload
systemctl enable vectobots-checkin.timer >/dev/null 2>&1 || true
systemctl start vectobots-checkin.timer >/dev/null 2>&1 || true

# Caddy: the public front door. The name reaches it as an environment value, never as text in the file.
id -u caddy >/dev/null 2>&1 || useradd --system --home-dir /var/lib/caddy --create-home --shell /usr/sbin/nologin caddy
install -d -m 0755 -o caddy -g caddy /var/log/caddy /var/lib/caddy
install -d -m 0755 /etc/caddy
put "$DL/Caddyfile.public" /etc/caddy/Caddyfile 0644
printf 'VECTOBOTS_NAME=%s\n' "$SITE" >"$CONF_DIR/caddy.env"; chmod 0644 "$CONF_DIR/caddy.env"
cat >/etc/systemd/system/caddy.service <<'EOF'
[Unit]
Description=Caddy, the public front door of VectoBots
After=network-online.target botd.service
Wants=network-online.target

[Service]
Type=notify
User=caddy
Group=caddy
EnvironmentFile=/etc/vectobots/caddy.env
ExecStart=/usr/local/bin/caddy run --environ --config /etc/caddy/Caddyfile
# No reload: Caddy's admin interface is off (any Bot could use it), so changes are applied with a restart.
TimeoutStopSec=5s
LimitNOFILE=1048576
PrivateTmp=true
ProtectHome=true
ProtectSystem=full
AmbientCapabilities=CAP_NET_ADMIN CAP_NET_BIND_SERVICE
Restart=on-failure

[Install]
WantedBy=multi-user.target
EOF
VECTOBOTS_NAME=$SITE /usr/local/bin/caddy validate --config /etc/caddy/Caddyfile >/dev/null 2>&1 \
  || stop_with failed "the front-door settings did not check out. Report a problem."
stage certificate
systemctl daemon-reload
systemctl enable caddy >/dev/null 2>&1 || true
systemctl restart caddy

ready=0
waited=0
while [ "$waited" -lt "$READY_TIMEOUT" ]; do
  answer=$(curl -fsS --max-time 10 "https://$SITE/setup-status" 2>/dev/null || true)
  case "$answer" in *'"stage"'*) ready=1; break ;; esac
  sleep 5; waited=$((waited + 5))
done
[ "$ready" = 1 ] || stop_with failed_certificate "the secure address did not come up in time. The server is installed; try the setup page again."

# --- 7. last: remember what is needed to re-run, scrub what must not stay -------------------------
printf "RELEASE_URL='%s'\nCHECKPOINT_URL='%s'\n" "$RELEASE_URL" "$CHECKPOINT_URL" >"$CONF_DIR/install.conf"
chmod 0644 "$CONF_DIR/install.conf"
rm -f "$CONF_DIR/install.env"
# The first-boot text (it carried the claim hash) must not stay on disk.
for f in /var/lib/cloud/instance/user-data.txt /var/lib/cloud/instance/user-data.txt.i \
         /var/lib/cloud/instance/cloud-config.txt /var/lib/cloud/instance/scripts/runcmd \
         /run/cloud-init/instance-data-sensitive.json; do
  [ -f "$f" ] && : >"$f"
done
# Not touched on purpose: /var/lib/cloud/instances/*/obj.pkl (cloud-init's own cache; emptying it can make the
# next boot look for the provider again). It is root-only. See docs/plug-and-play-setup.md.
for f in /var/lib/cloud/instances/*/user-data.txt /var/lib/cloud/instances/*/user-data.txt.i \
         /var/lib/cloud/instances/*/cloud-config.txt /var/lib/cloud/instances/*/scripts/runcmd \
         /var/lib/cloud/instances/*/scripts/*; do
  [ -f "$f" ] && : >"$f"
done

block_metadata   # also runs on exit; doing it here makes the order plain
date -u +%FT%TZ >"$STATE/install.done"
stage ready
console "VectoBots is ready. Open https://$SITE on your phone or laptop and enter your claim code." || true
say "done. Open https://$SITE"
exit 0
