#!/bin/sh
# One-time setup of the Install button on the server. Run as root, ONLY after the owner says so:
#   sudo deploy/update/setup.sh
# It adds four small units (botd-update.*) and their settings, two folders, a build user with its own Rust tools, and one encrypted
# read-only GitHub token. It locks down the programs folder (root owns it; nobody else can write). It does not touch botd.service
# or its drop-ins, the vault key, the app's data, or the running app. Safe to run again.
# Needs the programs folder to hold botupdate (it comes with the first install that has the Install button).
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
STATE=${UPDATE_DIR:-/var/lib/botd-update}
BUILD_USER=${BUILD_USER:-botbuild}
CRED=/etc/credstore.encrypted/superbot-github-read.cred
SVC=${UPDATE_SERVICE:-botd}

[ "$(id -u)" = 0 ] || { echo "Run this as root (sudo)." >&2; exit 1; }

# What the app runs as, where its programs and data are: read from the app's own unit, never guessed.
APP_USER=$(systemctl show -p User --value "$SVC")
[ -n "$APP_USER" ] || { echo "Could not read which user $SVC runs as." >&2; exit 1; }
ENVLINE=$(systemctl show -p Environment --value "$SVC")
DATA_DIR=$(printf '%s\n' "$ENVLINE" | tr ' ' '\n' | sed -n 's/^DATA_DIR=//p' | head -1)
BIN_DIR=$(dirname "$(systemctl show -p ExecStart --value "$SVC" | sed -n 's/.*path=\([^ ;]*\).*/\1/p' | head -1)")
[ -n "$DATA_DIR" ] && [ -d "$BIN_DIR" ] || { echo "Could not read the data or programs folder from $SVC." >&2; exit 1; }
[ -x "$BIN_DIR/botupdate" ] || { echo "$BIN_DIR/botupdate is missing. Install a version that includes it first." >&2; exit 1; }
[ "$APP_USER" != "$BUILD_USER" ] || { echo "The build user must not be the app's user." >&2; exit 1; }

REPO=${REPO_URL:-}
if [ -z "$REPO" ]; then
  printf "Address of the GitHub repository (https://github.com/<owner>/<name>.git): "
  read -r REPO
fi
case "$REPO" in https://github.com/*.git) ;; *) echo "That is not a https://github.com/...git address." >&2; exit 1 ;; esac

echo "== Build user (builds only; owns nothing else)"
id "$BUILD_USER" >/dev/null 2>&1 || useradd --system --create-home --shell /usr/sbin/nologin "$BUILD_USER"
if [ ! -x "/home/$BUILD_USER/.cargo/bin/cargo" ]; then
  echo "Installing Rust for $BUILD_USER (needs the internet)"
  runuser -u "$BUILD_USER" -- env HOME="/home/$BUILD_USER" sh -c 'curl --proto =https --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal'
fi
# The app's user (and so every Bot) must not be able to write the build user's tools.
chmod go-w "/home/$BUILD_USER" "/home/$BUILD_USER/.cargo" "/home/$BUILD_USER/.cargo/bin" 2>/dev/null || true

echo "== Folders"
install -d -m 0755 "$STATE" /var/backups/botd
chmod 0700 /var/backups/botd
# The inbox is the only place the app's user can write. The helper moves each request out before it reads it.
# Anything a Bot can write there is only a request; the approval itself is the merge on GitHub (docs/updates.md).
install -d -m 0750 -o "$APP_USER" -g "$APP_USER" "$STATE/inbox"
[ -f "$STATE/status.json" ] || printf '{"state":"idle","updatedAt":0}\n' > "$STATE/status.json"
chmod 0644 "$STATE/status.json"

echo "== Locking down the programs folder"
chown root:root "$BIN_DIR" "$(dirname "$BIN_DIR")"
chmod go-w "$BIN_DIR" "$(dirname "$BIN_DIR")"
for f in "$BIN_DIR"/*; do [ -f "$f" ] && { chown root:root "$f"; chmod go-w "$f"; }; done
# The read-aloud voice folder: root copies the worker in and out of it, so it must be root's too (install-speech.sh already leaves it that way).
SPEECH_DIR="${SPEECH_DIR:-/opt/kokoro}"
if [ -d "$SPEECH_DIR" ]; then
  chown root:root "$SPEECH_DIR"; chmod go-w "$SPEECH_DIR"
  [ -f "$SPEECH_DIR/worker.py" ] && { chown root:root "$SPEECH_DIR/worker.py"; chmod go-w "$SPEECH_DIR/worker.py"; }
fi
if runuser -u "$APP_USER" -- test -w "$BIN_DIR"; then echo "$APP_USER can still write $BIN_DIR. Fix that first." >&2; exit 1; fi

echo "== GitHub token (read-only, this repository only)"
if [ ! -f "$CRED" ]; then
  printf "Paste the read-only GitHub token (nothing is shown) and press Enter: "
  stty -echo 2>/dev/null || true
  read -r T
  stty echo 2>/dev/null || true; echo
  [ -n "$T" ] || { echo "No token given." >&2; exit 1; }
  printf '%s' "$T" | systemd-creds encrypt --name=github_token - "$CRED"
  unset T
  chmod 0600 "$CRED"
else
  echo "Already there: $CRED"
fi

echo "== Units and this server's settings"
for u in botd-update.service botd-update.path botd-update-check.service botd-update-check.timer; do
  install -m 0644 -o root -g root "$HERE/$u" "/etc/systemd/system/$u"
done
for svc in botd-update botd-update-check; do
  case "$svc" in botd-update) ARG=run;; *) ARG=check;; esac
  install -d -m 0755 "/etc/systemd/system/$svc.service.d"
  cat > "/etc/systemd/system/$svc.service.d/local.conf" <<CONF
[Service]
ExecStart=
ExecStart=$BIN_DIR/botupdate $ARG
Environment=UPDATE_REPO_URL=$REPO
Environment=UPDATE_APP_USER=$APP_USER
Environment=UPDATE_BUILD_USER=$BUILD_USER
Environment=DATA_DIR=$DATA_DIR
Environment=BIN_DIR=$BIN_DIR
CONF
  chmod 0644 "/etc/systemd/system/$svc.service.d/local.conf"
done
systemctl daemon-reload
systemctl enable --now botd-update.path botd-update-check.timer

echo "Done. In the app, open Settings > Computer > Updates and tap Check now."
