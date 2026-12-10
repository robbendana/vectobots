#!/usr/bin/env bash
# End-to-end checks: builds, starts the dev server with the fake Claude Code, drives the web app
# with Playwright at 1280x800 and 390x844, stops the server, and prints a pass/fail/skip table.
#
#   scripts/e2e.sh                 # port 3112
#   scripts/e2e.sh --port 3120
#   E2E_FAST=1 scripts/e2e.sh      # skip the slow checks (the 75 second routine run)
#   E2E_SHOTS=/some/dir ...        # where screenshots go (default /mnt/project-files/screens-phase-a/e2e)
# Exit code: 0 if nothing failed (skips are fine), 1 if any check failed, 2 if the server didn't start.
set -uo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
PORT=3112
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

# The Spanish checks report their result at the end, as a failure: they never stop the other checks from running.
echo "Checking that every text has Spanish..."
i18n_rc=0
NODE_PATH="${NODE_PATH:-/opt/node22/lib/node_modules}" node "$root/scripts/i18n-extract.js" --check || i18n_rc=1
node "$root/tests/i18n-unit.js" || i18n_rc=1

echo "Building..."
(cd "$root/server" && cargo build -q) || { echo "Build failed." >&2; exit 2; }

# Skills folders for the checks live in a scratch folder, never in the real home.
skills_tmp="$(mktemp -d "${TMPDIR:-/tmp}/megabots-e2e-skills.XXXXXX")"
export SKILLS_CLAUDE_DIR="$skills_tmp/claude/skills" SKILLS_CODEX_DIR="$skills_tmp/codex/skills"
log="$(mktemp "${TMPDIR:-/tmp}/megabots-e2e-server.XXXXXX")"
unset KEEP
# A pretend GitHub, so the GitHub sign-in can be checked without an account.
fakegh="$(mktemp "${TMPDIR:-/tmp}/fake-github.XXXXXX")"
node "$root/scripts/fake-github.js" >"$fakegh" 2>&1 &
fakegh_pid=$!
for _ in $(seq 1 50); do [ -s "$fakegh" ] && break; sleep 0.1; done
export GITHUB_WEB_URL="$(node -p 'JSON.parse(require("fs").readFileSync(process.argv[1],"utf8")).url' "$fakegh")"
export GITHUB_API_URL="$GITHUB_WEB_URL"
# The practice host (Put it online) pretends; it makes no network call and costs nothing.
export VECTOBOTS_PRETEND_HOST=1
export GITHUB_GIT_URL="$(node -p 'JSON.parse(require("fs").readFileSync(process.argv[1],"utf8")).git' "$fakegh")"
[ -z "${E2E_REAL_TOKENS:-}" ] || export NO_DEV_TOKEN=1
# A pretend Vercel and PostHog (Deploy to Vercel, `botctl code analytics`). E2E_PLUGIN_KEY=1 also gives the server a plugins key,
# which the Vercel/PostHog check needs to store a pasted token (other checks run without one, as before).
fakeship="$(mktemp "${TMPDIR:-/tmp}/fake-ship.XXXXXX")"
node "$root/scripts/fake-ship.js" >"$fakeship" 2>&1 &
fakeship_pid=$!
for _ in $(seq 1 50); do [ -s "$fakeship" ] && break; sleep 0.1; done
export E2E_SHIP="$(cat "$fakeship")"
export AUTO_MODE_DEFAULT=0 # the old approval-card checks keep their meaning; auto mode itself is proven by the unit tests and the real Bot run
export VERCEL_API_URL="$(node -p 'JSON.parse(process.argv[1]).vercel' "$E2E_SHIP")"
export POSTHOG_API_URL="$(node -p 'JSON.parse(process.argv[1]).posthog' "$E2E_SHIP")"
if [ -n "${E2E_PLUGIN_KEY:-}" ]; then
  pluginkey="$(mktemp "${TMPDIR:-/tmp}/e2e-plugins-key.XXXXXX")"
  head -c 48 /dev/urandom | base64 >"$pluginkey"
  export PLUGINS_KEY_FILE="$pluginkey"
fi
MB_PUSH_ALLOW_HTTP=1 SCREEN_BASE="${SCREEN_BASE:-200}" PORT="$PORT" "$root/scripts/dev-server.sh" >"$log" 2>&1 &
server=$!

cleanup() {
  kill "$fakegh_pid" "$fakeship_pid" 2>/dev/null; rm -f "$fakegh" "$fakeship" "${pluginkey:-}"
  kill "$server" 2>/dev/null
  # The dev script execs the server, so its data folder is not removed on exit. Remove it here.
  data="$(sed -n 's/^Dev server: .* Data: //p' "$log" | head -1)"
  # Wait up to 6s for botd to run its own screen cleanup before forcing exit.
  for _ in $(seq 1 30); do kill -0 "$server" 2>/dev/null || break; sleep 0.2; done
  kill -9 "$server" 2>/dev/null
  if [ -n "${data:-}" ]; then pkill -f "$data" 2>/dev/null || true; fi
  case "$data" in */megabots-dev.*) rm -rf "$data" ;; esac
  [ -n "${KEEPLOG:-}" ] && cp "$log" "$KEEPLOG"; rm -f "$log"
}
trap cleanup EXIT

echo "Starting the dev server on port $PORT..."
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

# The server's data folder (the Code checks make a change in a repo copy there).
export E2E_DATA="$(sed -n 's/^Dev server: .* Data: //p' "$log" | head -1)"
# The dev server's update folder (the updates checks write the helper's status file there).
E2E_UPDATE_DIR="$(sed -n 's/^Dev server: .* Data: //p' "$log" | head -1)/update"
export E2E_UPDATE_DIR
# E2E_REAL_TOKENS=1 starts the server without the dev Bot token and tells the checks where its data is.
E2E_DATA_DIR="$(sed -n 's/^Dev server: .* Data: //p' "$log" | head -1)/data" E2E_PORT="$PORT" E2E_I18N_FAIL="$([ "$i18n_rc" -ne 0 ] && echo 1)" node "$root/tests/e2e/run.js"
code=$?
if [ "$i18n_rc" -ne 0 ]; then
  echo "FAIL  spanish texts: some English text has no Spanish yet. Add it to web/i18n/es.js (node scripts/i18n-extract.js lists them)." >&2
  [ "$code" -eq 0 ] && code=1
fi
exit "$code"
