#!/usr/bin/env bash
# SuperBot (VectoBots & VectoCode) 5-minute pure self-hosted Linux bootstrap.
# Installs the non-commercial personal build (saas feature off by default) behind
# loopback + bot-worker OS isolation, using encrypted systemd credentials only.
set -Eeuo pipefail

DRY_RUN=0
FROM_BIN=""
DATA_DIR="/home/superbot/data"
WORKSPACE_DIR="/home/superbot/workspace"
PORT="3000"
APP_USER="superbot"
WORKER_USER="bot-worker"
OPT_BIN="/opt/superbot/bin"
CRED_DIR="/etc/credstore.encrypted"
REPO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

usage() {
  cat <<'EOF'
Usage: deploy/install-selfhost.sh [options]
  --dry-run               Print actions without modifying the host
  --from-bin <dir>        Install prebuilt botd/botctl from <dir> instead of cargo build
  --data-dir <dir>        Data directory (default: /home/superbot/data)
  --workspace-dir <dir>   Shared Bot workspace (default: /home/superbot/workspace)
  --port <port>           Loopback HTTP port (default: 3000)
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --dry-run) DRY_RUN=1; shift ;;
    --from-bin) FROM_BIN="${2:-}"; shift 2 ;;
    --data-dir) DATA_DIR="${2:-}"; shift 2 ;;
    --workspace-dir) WORKSPACE_DIR="${2:-}"; shift 2 ;;
    --port) PORT="${2:-}"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Unknown option: $1" >&2; usage >&2; exit 2 ;;
  esac
done

run() {
  if [[ "$DRY_RUN" -eq 1 ]]; then
    printf '[dry-run] %s\n' "$*"
  else
    "$@"
  fi
}

if [[ "$DRY_RUN" -eq 0 && "$(id -u)" -ne 0 ]]; then
  echo "Run as root (e.g. sudo bash deploy/install-selfhost.sh) or pass --dry-run." >&2
  exit 1
fi

if [[ "$DRY_RUN" -eq 0 ]]; then
  for cmd in sqlite3 systemd-creds systemctl install head; do
    command -v "$cmd" >/dev/null || { echo "Missing required command: $cmd" >&2; exit 1; }
  done
  if [[ -z "$FROM_BIN" ]]; then
    command -v cargo >/dev/null || { echo "Missing cargo (install Rust or pass --from-bin <dir>)." >&2; exit 1; }
  fi
fi

say() { printf '==> %s\n' "$*"; }

say "1/6 Ensure unprivileged $APP_USER and $WORKER_USER accounts"
if [[ "$DRY_RUN" -eq 1 ]] || ! id "$APP_USER" >/dev/null 2>&1; then
  run useradd --system --create-home --shell /bin/bash "$APP_USER"
fi
if [[ "$DRY_RUN" -eq 1 ]] || ! id "$WORKER_USER" >/dev/null 2>&1; then
  run useradd --system --create-home --shell /bin/bash "$WORKER_USER"
fi

say "2/6 Prepare isolated data, keys, backups, and writable workspace directories"
run install -d -o "$APP_USER" -g "$APP_USER" -m 0750 "/home/$APP_USER"
run install -d -o "$APP_USER" -g "$APP_USER" -m 0755 "$DATA_DIR" "$DATA_DIR/bots"
run install -d -o "$APP_USER" -g "$APP_USER" -m 0700 "$DATA_DIR/keys" "/home/$APP_USER/backups"
run install -d -o "$APP_USER" -g "$WORKER_USER" -m 2775 "$WORKSPACE_DIR"
run install -d -o root -g root -m 0755 "$OPT_BIN" "/opt/superbot"
run install -d -o root -g root -m 0700 "$CRED_DIR"

say "3/6 Build or stage pure self-hosted binaries (default personal build, saas=off)"
if [[ -n "$FROM_BIN" ]]; then
  run install -o root -g root -m 0755 "$FROM_BIN/botd" "$FROM_BIN/botctl" -t "$OPT_BIN/"
else
  run env CARGO_INCREMENTAL=0 cargo build --manifest-path "$REPO_DIR/Cargo.toml" --release -p botd
  run install -o root -g root -m 0755 "$REPO_DIR/target/release/botd" "$REPO_DIR/target/release/botctl" -t "$OPT_BIN/"
fi
run install -o root -g root -m 0644 "$REPO_DIR/deploy/starter-bots.json" "/opt/superbot/starter-bots.json"

say "4/6 Initialize encrypted systemd credentials (never plaintext .env)"
if [[ "$DRY_RUN" -eq 1 ]]; then
  echo "[dry-run] generate encrypted plugins_key -> $CRED_DIR/superbot-plugins.cred if missing"
  echo "[dry-run] prompt for encrypted auth_password -> $CRED_DIR/superbot-auth.cred if missing"
else
  if [[ ! -s "$CRED_DIR/superbot-plugins.cred" ]]; then
    head -c 32 /dev/urandom | systemd-creds encrypt --name=plugins_key - "$CRED_DIR/superbot-plugins.cred"
    chmod 0600 "$CRED_DIR/superbot-plugins.cred"
  fi
  if [[ ! -s "$CRED_DIR/superbot-auth.cred" ]]; then
    if [[ -n "${BOTD_ADMIN_PASSWORD:-}" ]]; then
      printf '%s' "$BOTD_ADMIN_PASSWORD" | systemd-creds encrypt --name=auth_password - "$CRED_DIR/superbot-auth.cred"
    else
      echo "Enter your new SuperBot web sign-in password (input hidden):"
      systemd-creds encrypt --name=auth_password - "$CRED_DIR/superbot-auth.cred"
    fi
    chmod 0600 "$CRED_DIR/superbot-auth.cred"
  fi
fi

say "5/6 Install loopback-only systemd unit with bot-worker OS isolation"
if [[ "$DRY_RUN" -eq 1 ]]; then
  echo "[dry-run] write /etc/systemd/system/botd.service (HOST=127.0.0.1 PORT=$PORT BOT_WORKER_USER=$WORKER_USER)"
else
  cat >/etc/systemd/system/botd.service <<EOF
[Unit]
Description=SuperBot server (botd)
After=network-online.target
Wants=network-online.target

[Service]
User=$APP_USER
Group=$APP_USER
WorkingDirectory=/home/$APP_USER
ExecStart=$OPT_BIN/botd
AmbientCapabilities=CAP_SETUID CAP_SETGID CAP_KILL
CapabilityBoundingSet=CAP_SETUID CAP_SETGID CAP_KILL
Environment=BOT_WORKER_USER=$WORKER_USER
Environment=HOST=127.0.0.1
Environment=PORT=$PORT
Environment=DATA_DIR=$DATA_DIR
Environment=WORKSPACE_DIR=$WORKSPACE_DIR
Environment=STARTER_BOTS=/opt/superbot/starter-bots.json
Environment=PATH=/home/$APP_USER/.local/bin:/usr/local/bin:/usr/bin:/bin
LoadCredentialEncrypted=auth_password:$CRED_DIR/superbot-auth.cred
LoadCredentialEncrypted=plugins_key:$CRED_DIR/superbot-plugins.cred
Restart=always
RestartSec=5
KillSignal=SIGTERM
TimeoutStopSec=15
ProtectSystem=full

[Install]
WantedBy=multi-user.target
EOF
  systemctl daemon-reload
  systemctl enable --now botd
fi

say "6/6 Verify health endpoint on http://127.0.0.1:$PORT/healthz"
run curl -sf "http://127.0.0.1:$PORT/healthz"
echo "SuperBot self-host setup complete. Put Caddy or Tailscale Serve in front of http://127.0.0.1:$PORT."
