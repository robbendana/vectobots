#!/usr/bin/env bash
# Proof that a server with a CREDENTIAL password (Rob's live server) behaves as it did before the claim module existed.
# It starts the REAL botd binary with a credential password and none of the claim files, drives the real auth() middleware, /login and
# Basic auth over a socket, prints one line per answer, and compares them with the answers the code gave BEFORE the claim module
# (recorded from a build of commit 70d58d1, the last commit without it).
#
#   scripts/e2e-credential.sh                       # test the binary built from this checkout (cargo build)
#   BOTD_BIN=/path/to/botd scripts/e2e-credential.sh --print   # just print the transcript (used to record it from an old build)
#   scripts/e2e-credential.sh --port 3160
# Exit code: 0 same as before, 1 different, 2 the server did not start.
set -uo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
PORT=3160
PRINT=""
while [ $# -gt 0 ]; do
  case "$1" in
    --port) PORT="${2:?--port needs a number}"; shift 2 ;;
    --port=*) PORT="${1#--port=}"; shift ;;
    --print) PRINT=1; shift ;;
    *) echo "Unknown option: $1" >&2; exit 64 ;;
  esac
done
if curl -s -o /dev/null "http://127.0.0.1:$PORT/healthz" 2>/dev/null; then echo "Something is already listening on port $PORT." >&2; exit 2; fi
if [ -z "${BOTD_BIN:-}" ]; then
  (cd "$root/server" && cargo build -q) || { echo "Build failed." >&2; exit 2; }
  BOTD_BIN="${CARGO_TARGET_DIR:-$root/target}/debug/botd"
fi

work="$(mktemp -d "${TMPDIR:-/tmp}/megabots-cred.XXXXXX")"
mkdir -p "$work/bin" "$work/data" "$work/workspace"
ln -sf "$root/scripts/fake-claude" "$work/bin/claude"
head -c 48 /dev/urandom | base64 > "$work/vault.key"
PW="rob-live-credential-password"
BOT="dev-bot-token-0123456789"
log="$work/server.log"
cd "$work"
# No CLAIM, no claim hash file, no claim.json, no auth.json: exactly a server with a systemd credential (here AUTH_PASSWORD) and nothing else.
PATH="$work/bin:$PATH" PORT="$PORT" HOST=127.0.0.1 AUTH_PASSWORD="$PW" VAULT_KEY_FILE="$work/vault.key" CLAIM_HASH_FILE="$work/none.hash" INSTALL_STAGE_FILE="$work/none" \
DATA_DIR="$work/data" WORKSPACE_DIR="$work/workspace" WEB_DIR="$root/web" STARTER_BOTS="$root/deploy/starter-bots.json" USER_NAME="Rob" \
BOTD_DEV_BOT_TOKEN="$BOT" RUN_TIMEOUT_MINUTES=5 TZ="America/Mexico_City" \
  "$BOTD_BIN" >"$log" 2>&1 &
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

B="http://127.0.0.1:$PORT"
basic() { printf 'Authorization: Basic %s' "$(printf 'x:%s' "$1" | base64 -w0)"; }
# One line per answer: number, request, status, and the headers that matter (the cookie's VALUE is never printed).
n=0
show() { # show "<label>" <curl args...>
  n=$((n + 1)); local label="$1"; shift
  local hdr; hdr="$(curl -s -o "$work/body" -D - "$@" | tr -d '\r')"
  local status loc www ck ct
  status="$(printf '%s\n' "$hdr" | sed -n '1s/^HTTP\/[0-9.]* \([0-9]*\).*/\1/p')"
  loc="$(printf '%s\n' "$hdr" | sed -n 's/^[Ll]ocation: //p' | head -1)"
  www="$(printf '%s\n' "$hdr" | sed -n 's/^[Ww]ww-[Aa]uthenticate: //p' | head -1)"
  ck="$(printf '%s\n' "$hdr" | sed -n 's/^[Ss]et-[Cc]ookie: \([A-Za-z_]*\)=.*/\1/p' | sort | tr '\n' ',')"
  ct="$(printf '%s\n' "$hdr" | sed -n 's/^[Cc]ontent-[Tt]ype: \([^;]*\).*/\1/p' | head -1)"
  local body; body="$(head -c 60 "$work/body" | tr '\n' ' ')"
  # Pages and long JSON are not compared byte for byte (the login page gained a link): only that they are pages / JSON.
  case "$ct" in text/html) body="(html)" ;; application/json) [ "$status" = 200 ] && body="(json)" ;; esac
  printf '%02d %-46s %s loc=[%s] www=[%s] cookies=[%s] type=[%s] body=[%s]\n' "$n" "$label" "$status" "$loc" "$www" "$ck" "$ct" "$body"
}
cookie_of() { curl -s -o /dev/null -D - "$@" | tr -d '\r' | sed -n 's/^[Ss]et-[Cc]ookie: \(mb_session=[^;]*\).*/\1/p' | head -1; }

out="$work/transcript"
{
  show "GET /healthz" "$B/healthz"
  show "GET /api/state (no credentials)" "$B/api/state"
  show "GET /api/state (Basic, wrong password)" -H "$(basic nope)" "$B/api/state"
  show "GET /api/state (Basic, right password)" -H "$(basic "$PW")" "$B/api/state"
  show "GET /api/state (Bot token)" -H "Authorization: Bearer $BOT" "$B/api/state"
  show "GET /api/state (wrong Bot token)" -H "Authorization: Bearer nope" "$B/api/state"
  show "GET / (no credentials)" "$B/"
  show "GET /login" "$B/login"
  show "POST /login (wrong)" -d "password=wrong&next=%2F" "$B/login"
  show "POST /login (right)" -d "password=$PW&next=%2F" "$B/login"
  c="$(cookie_of -d "password=$PW&next=%2F" "$B/login")"
  show "GET /api/state (session cookie)" -H "Cookie: $c" "$B/api/state"
  show "GET / (Basic right: becomes a session)" -H "$(basic "$PW")" "$B/"
  show "GET /api/settings (session cookie)" -H "Cookie: $c" "$B/api/settings"
  for i in 1 2 3 4 5 6; do show "POST /login (wrong) #$i, no lockout" -d "password=wrong$i&next=%2F" "$B/login"; done
  show "POST /login (right, after many wrong)" -d "password=$PW&next=%2F" "$B/login"
  show "GET /api/state (Basic right, after many wrong)" -H "$(basic "$PW")" "$B/api/state"
  show "POST /logout (cookie)" -X POST -H "Cookie: $c" "$B/logout"
  show "GET /api/state (signed-out cookie)" -H "Cookie: $c" "$B/api/state"
} >"$out" 2>&1

# The settings answer must not carry the claim flags on a credential server, for the user or for a Bot.
c2="$(cookie_of -d "password=$PW&next=%2F" "$B/login")"
settings_user="$(curl -s -H "Cookie: $c2" "$B/api/settings")"
settings_bot="$(curl -s -H "Authorization: Bearer $BOT" "$B/api/settings")"

if [ -n "$PRINT" ]; then cat "$out"; exit 0; fi

expected="$root/tests/e2e/credential-mode.expected"
rc=0
if ! diff -u "$expected" "$out"; then echo "FAIL  answers differ from the ones recorded before the claim module" >&2; rc=1; else echo "PASS  $(wc -l <"$out") answers identical to the pre-claim server"; fi
# New routes are off here, and nothing claim-related is logged or shown.
for p in /claim /forgot /reset /setup-status /claim/status /claim/notice; do
  s="$(curl -s -o /dev/null -w '%{http_code}' "$B$p")"
  case "$s" in 404|303|401) ;; *) echo "FAIL  $p answered $s on a credential server" >&2; rc=1 ;; esac
done
s="$(curl -s -o /dev/null -w '%{http_code}' -X POST -H 'content-type: application/json' -d '{}' "$B/claim")"
case "$s" in 404|401|405) echo "PASS  POST /claim answers $s (off)" ;; *) echo "FAIL  POST /claim answered $s on a credential server" >&2; rc=1 ;; esac
# The sign-in page of a credential server has no recovery link and no claim script, and every claim route refuses (no form).
login_page="$(curl -s "$B/login")"
case "$login_page" in
  *"Use my recovery code"*|*"Forgot password"*|*"recovery code"*|*"/forgot"*|*"/claim/notice"*|*"reset-notice"*) echo "FAIL  the sign-in page of a credential server shows a recovery link or claim script" >&2; rc=1 ;;
  *'name="password"'*) echo "PASS  sign-in page has no recovery link and no claim script" ;;
  *) echo "FAIL  the sign-in page did not come back" >&2; rc=1 ;;
esac
for p in /claim/forgot /claim/reset /claim; do
  s="$(curl -s -o "$work/refused" -w '%{http_code}' -X POST -H 'content-type: application/json' -d '{"code":"AAAA-BBBB-CCCC-DDDD","token":"x","password":"a long enough password 12"}' "$B$p")"
  case "$s" in
    404|403) if grep -q '<form\|recovery_code' "$work/refused"; then echo "FAIL  POST $p answered with a form or a code" >&2; rc=1; else echo "PASS  POST $p refused ($s)"; fi ;;
    *) echo "FAIL  POST $p answered $s on a credential server (wanted 404 or 403)" >&2; rc=1 ;;
  esac
done
if grep -q "claim-login-failed" "$log"; then echo "FAIL  the claim log line appeared on a credential server" >&2; rc=1; else echo "PASS  no claim-login-failed lines (credential mode logs nothing new)"; fi
case "$settings_user$settings_bot" in *recovery_check_due*|*password_reset_at*) echo "FAIL  claim flags in settings on a credential server" >&2; rc=1 ;; *) echo "PASS  no claim flags in /api/settings" ;; esac
for f in claim.json auth.json reset-link.json; do [ -e "$work/data/$f" ] && { echo "FAIL  $f was created on a credential server" >&2; rc=1; }; done
[ $rc = 0 ] && echo "credential-mode: PASS" || echo "credential-mode: FAIL"
exit $rc
