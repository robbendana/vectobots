#!/usr/bin/env bash
# The first-run claim scenario in a real browser: a server with a FRESH data folder, no password, CLAIM=on, and a claim code hash.
# Drives tests/e2e/claim-scenario.js (claim -> recovery code -> app -> sign out -> forgot password -> console reset link).
#
#   scripts/e2e-claim.sh                      # port 3140
#   scripts/e2e-claim.sh --port 3150
#   E2E_SHOTS=/some/dir scripts/e2e-claim.sh  # also save the pictures (412x915 and 1280x633, Normal and Larger text, light)
# Exit code: 0 if every step passed, 1 if any failed, 2 if the server did not start.
set -uo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
PORT=3140
while [ $# -gt 0 ]; do
  case "$1" in
    --port) PORT="${2:?--port needs a number}"; shift 2 ;;
    --port=*) PORT="${1#--port=}"; shift ;;
    *) echo "Unknown option: $1" >&2; exit 64 ;;
  esac
done
if curl -s -o /dev/null "http://127.0.0.1:$PORT/healthz" 2>/dev/null; then
  echo "Something is already listening on port $PORT. Pick another with --port." >&2
  exit 2
fi
echo "Building..."
(cd "$root/server" && cargo build -q) || { echo "Build failed." >&2; exit 2; }
bin="${CARGO_TARGET_DIR:-$root/target}/debug/botd"

work="$(mktemp -d "${TMPDIR:-/tmp}/megabots-claim.XXXXXX")"
mkdir -p "$work/bin" "$work/data" "$work/workspace" "$work/etc"
ln -sf "$root/scripts/fake-claude" "$work/bin/claude"
# A Vault key for testing only. A real server gets it from a systemd credential.
head -c 48 /dev/urandom | base64 > "$work/vault.key"
# A test claim code. The server only ever gets its hash, the same as on a real install.
code="K7QM-2WXB-9HTC-4DFN"
printf %s "$(printf %s "$code" | tr -d ' -' | tr 'a-z' 'A-Z')" | sha256sum | cut -d' ' -f1 > "$work/etc/claim.hash"
log="$work/server.log"
cd "$work"
PATH="$work/bin:$PATH" PORT="$PORT" HOST=127.0.0.1 CLAIM=on VAULT_KEY_FILE="$work/vault.key" CLAIM_HASH_FILE="$work/etc/claim.hash" INSTALL_STAGE_FILE="$work/etc/none" \
DATA_DIR="$work/data" WORKSPACE_DIR="$work/workspace" WEB_DIR="$root/web" STARTER_BOTS="$root/deploy/starter-bots.json" USER_NAME="Rob" \
BOTD_DEV_BOT_TOKEN="dev-bot-token-0123456789" RUN_TIMEOUT_MINUTES=5 TZ="America/Mexico_City" \
  "$bin" >"$log" 2>&1 &
server=$!
cleanup() { kill "$server" 2>/dev/null; sleep 0.5; kill -9 "$server" 2>/dev/null; rm -rf "$work"; }
trap cleanup EXIT

ready=""
for _ in $(seq 1 60); do
  if curl -s -o /dev/null "http://127.0.0.1:$PORT/healthz" 2>/dev/null; then ready=1; break; fi
  kill -0 "$server" 2>/dev/null || break
  sleep 1
done
if [ -z "$ready" ]; then echo "The server did not come up. Its log:" >&2; cat "$log" >&2; exit 2; fi
grep -q "not claimed yet" "$log" || { echo "Expected the server to start unclaimed. Log:" >&2; cat "$log" >&2; exit 2; }

E2E_PORT="$PORT" SERVER_LOG="$log" CLAIM_CODE="$code" DATA_DIR="$work/data" BOTD_BIN="$bin" SHOTS_DIR="${E2E_SHOTS:-}" node "$root/tests/e2e/claim-scenario.js"
rc=$?
# Then the same real binary with a CREDENTIAL password and no claim files: its answers must be the ones recorded before the claim module.
if [ -z "${E2E_SKIP_CREDENTIAL:-}" ]; then BOTD_BIN="$bin" "$root/scripts/e2e-credential.sh" --port "$((PORT + 20))" || rc=1; fi
exit $rc
