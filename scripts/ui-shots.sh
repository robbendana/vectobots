#!/usr/bin/env bash
# Fills a throwaway dev server with demo data and screenshots every screen (see tests/ui-shots.js).
#
#   scripts/ui-shots.sh [--port 3150] [--out DIR] [--sizes 1280x800,390x844] [--dsf 1|auto]
# --dsf auto: pixel density 1.5 on a laptop size and 2 on a phone size (default 1).
# Default out dir: $TMPDIR/megabots-ui-shots. Builds nothing: target/debug/botd and botctl must exist.
set -uo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
PORT=3150
OUT="${TMPDIR:-/tmp}/megabots-ui-shots"
SIZES="1280x800,390x844"
DSF=1
while [ $# -gt 0 ]; do
  case "$1" in
    --port) PORT="${2:?--port needs a number}"; shift 2 ;;
    --port=*) PORT="${1#--port=}"; shift ;;
    --out) OUT="${2:?--out needs a folder}"; shift 2 ;;
    --out=*) OUT="${1#--out=}"; shift ;;
    --sizes) SIZES="${2:?--sizes needs WxH,WxH}"; shift 2 ;;
    --sizes=*) SIZES="${1#--sizes=}"; shift ;;
    --dsf) DSF="${2:?--dsf needs 1 or auto}"; shift 2 ;;
    --dsf=*) DSF="${1#--dsf=}"; shift ;;
    *) echo "Unknown option: $1" >&2; exit 64 ;;
  esac
done

if curl -s -o /dev/null "http://127.0.0.1:$PORT/healthz" 2>/dev/null; then
  echo "Something is already listening on port $PORT. Pick another with --port." >&2
  exit 2
fi
for b in botd botctl; do
  [ -x "$root/target/debug/$b" ] || { echo "Missing target/debug/$b. Build it first (cargo build)." >&2; exit 2; }
done

log="$(mktemp "${TMPDIR:-/tmp}/megabots-shots-server.XXXXXX")"
unset KEEP
# dev-server.sh runs "cargo build -q" itself; that is a no-op when the binaries are up to date.
FAKE_CLAUDE_DEMO=1 PORT="$PORT" "$root/scripts/dev-server.sh" >"$log" 2>&1 &
server=$!

cleanup() {
  kill "$server" 2>/dev/null
  # The dev script execs the server, so its data folder is not removed on exit. Remove it here.
  data="$(sed -n 's/^Dev server: .* Data: //p' "$log" | head -1)"
  sleep 0.5
  kill -9 "$server" 2>/dev/null
  case "$data" in */megabots-dev.*) rm -rf "$data" ;; esac
  rm -f "$log"
}
trap cleanup EXIT

ready=""
for _ in $(seq 1 120); do
  if curl -su x:dev -o /dev/null "http://127.0.0.1:$PORT/healthz" 2>/dev/null; then ready=1; break; fi
  kill -0 "$server" 2>/dev/null || break
  sleep 1
done
if [ -z "$ready" ]; then
  echo "The dev server did not come up. Its log:" >&2
  cat "$log" >&2
  exit 2
fi

SHOTS_PORT="$PORT" SHOTS_OUT="$OUT" SHOTS_SIZES="$SIZES" SHOTS_DSF="$DSF" node "$root/tests/ui-shots.js"
exit $?
