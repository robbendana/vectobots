#!/usr/bin/env bash
# Runs botd locally for development and tests, with a throwaway data folder and the fake
# Claude Code (scripts/fake-claude) and a fake read-aloud voice (scripts/fake-speech.py),
# so no AI account or voice model is needed. Set SPEECH_PYTHON/SPEECH_WORKER for a real voice.
#
#   scripts/dev-server.sh            # http://127.0.0.1:3100, password "dev"
#   PORT=3105 scripts/dev-server.sh  # another port (one per parallel worktree)
#   KEEP=1 ...                       # keep the data folder (printed at start)
#   NO_DEV_TOKEN=1 ...               # start without the dev Bot token, so only each Bot's own token works (like a real server)
#
# Act as a Bot from a shell (botctl talks to this server):
#   export BOT_API=http://127.0.0.1:$PORT BOT_TOKEN=dev-bot-token-0123456789 BOT_ID=<bot id>
#   target/debug/botctl help
# Bot ids: curl -su x:dev http://127.0.0.1:$PORT/api/bots
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
PORT="${PORT:-3100}"
(cd "$root/server" && cargo build -q)
data="$(mktemp -d "${TMPDIR:-/tmp}/megabots-dev.XXXXXX")"
mkdir -p "$data/bin" "$data/data" "$data/workspace" "$data/update/inbox"
ln -sf "$root/scripts/fake-claude" "$data/bin/claude"
ln -sf "$root/scripts/fake-agy" "$data/bin/agy"
# A Vault key for testing only. A real server gets it from a systemd credential.
head -c 48 /dev/urandom | base64 > "$data/vault.key"
[ -n "${KEEP:-}" ] || trap 'rm -rf "$data"' EXIT
echo "Dev server: http://127.0.0.1:$PORT (password: dev). Data: $data"
cd "$data"
[ -n "${NO_DEV_TOKEN:-}" ] || export BOTD_DEV_BOT_TOKEN="dev-bot-token-0123456789"
PATH="$data/bin:$PATH" \
PORT="$PORT" HOST=127.0.0.1 AUTH_PASSWORD=dev VAULT_KEY_FILE="$data/vault.key" \
UPDATE_DIR="$data/update" DATA_DIR="$data/data" WORKSPACE_DIR="$data/workspace" WEB_DIR="${WEB_DIR:-$root/web}" \
STARTER_BOTS="$root/deploy/starter-bots.json" USER_NAME="Rob" \
BOTD_FEED_PICS="${BOTD_FEED_PICS:-0}" BOTD_ASSUME_SIGNED_IN=1 RUN_TIMEOUT_MINUTES=5 \
SPEECH_PYTHON="${SPEECH_PYTHON:-$(command -v python3)}" SPEECH_WORKER="${SPEECH_WORKER:-$root/scripts/fake-speech.py}" \
VOICE_V2_MOCK="${VOICE_V2_MOCK:-1}" \
TZ="${TZ:-America/Mexico_City}" \
  exec "$root/target/debug/botd"
