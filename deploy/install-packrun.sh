#!/bin/sh
# Installs packrun, the root helper that runs the shipped setup packs (docs/packs.md).
#
#   sudo deploy/install-packrun.sh [--allow-same-user-sudoers] [user that runs botd]   (default: superbot)
#
# What it does
#   1. Copies the program to /opt/superbot/bin/packrun (root-owned, not writable by the app user).
#      It refuses a program, or a folder it copies from, that is not owned by root or that anyone
#      else can write to: the program runs as root, so whoever can change it owns the server.
#   2. Copies the Desktop pack's installer to /opt/superbot/deploy (same rule).
#   3. Makes the folders the helper keeps its records in (root only).
#   4. ONLY WITH --allow-same-user-sudoers: writes ONE sudoers file that lets the app user run the
#      exact packrun commands (no wildcards). The file is checked with `visudo -cf` first.
#
# WHY STEP 4 NEEDS A FLAG
#   Today the Bots run as the same operating-system user as the app (superbot). Whatever the app
#   may do through sudo, a Bot can do too. The one-time approval codes stop an old or copied
#   request from being replayed. They do NOT stop a Bot that asks sudo for a code itself and then
#   uses it. So with the sudoers file in place, anything a pack can do, a Bot can do. Until Bots
#   run as their own operating-system user, leave the flag off (the packs then stay switched off)
#   or pass it only on a server you accept that for. Safe to rerun.
#
# Build first:  cargo build --release -p packrun     (this script refuses a build with test hooks)
# Set PACKRUN_BIN to use a program from somewhere else.
#
# Tests only: VB_INSTALL_ROOT=<folder> installs under that folder and skips the checks that need
# the real system (user lookup, root, the live sudoers check).
set -eu

ALLOW_SUDOERS=no
BOT_USER=
for a in "$@"; do
  case "$a" in
    --allow-same-user-sudoers) ALLOW_SUDOERS=yes ;;
    -h|--help)
      sed -n '2,/^set -eu/p' "$0" | sed '$d' | sed 's/^# \{0,1\}//'
      exit 0 ;;
    -*) echo "Stopped: unknown option '$a'. Try --help." >&2; exit 1 ;;
    *) [ -z "$BOT_USER" ] || { echo "Stopped: only one user name, please." >&2; exit 1; }
       BOT_USER=$a ;;
  esac
done
BOT_USER=${BOT_USER:-superbot}
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=${VB_INSTALL_ROOT:-}
BIN_SRC=${PACKRUN_BIN:-$HERE/../target/release/packrun}
APP="$ROOT/opt/superbot"
BIN_DST="$APP/bin/packrun"
SUDOERS_DIR="$ROOT/etc/sudoers.d"
SUDOERS_FILE="$SUDOERS_DIR/vectobots-packs"
SUDOERS_TMP="$SUDOERS_DIR/.vectobots-packs.new"   # sudo ignores names with a dot

die() { echo "Stopped: $*" >&2; rm -f "$SUDOERS_TMP" "$BIN_DST.new" 2>/dev/null || true; exit 1; }

# A file or folder belongs to root, is not a link, and nobody else can write to it.
# (A folder that does not exist yet passes: it is made with the right owner below.)
owner_ok() {
  [ -e "$1" ] || [ -L "$1" ] || return 0
  [ ! -L "$1" ] || return 1
  info=$(stat -c '%u %a' "$1")
  [ "${info%% *}" = 0 ] || return 1
  [ $(( 0${info#* } & 022 )) -eq 0 ]   # no write for group or others
}

# --- Checks before anything changes -----------------------------------------------------
if [ -z "$ROOT" ]; then
  [ "$(id -u)" -eq 0 ] || die "run this as root: sudo deploy/install-packrun.sh"
  id "$BOT_USER" >/dev/null 2>&1 || die "there is no user called '$BOT_USER'. Give the user that runs botd."
fi
case "$BOT_USER" in
  ""|[!a-z_]*|*[!a-z0-9_-]*) die "'$BOT_USER' is not a plain user name." ;;
esac
[ "$BOT_USER" = root ] && die "the app user must not be root."
command -v visudo >/dev/null 2>&1 || die "visudo is missing. Install sudo first (apt install sudo). Nothing was changed."
[ -f "$BIN_SRC" ] && [ -x "$BIN_SRC" ] || die "no program at $BIN_SRC. Build it: cargo build --release -p packrun"

# The program and the folders it is copied from must be root's. This runs BEFORE the program is
# run or copied: root is about to trust these bytes.
BIN_DIR=$(cd "$(dirname "$BIN_SRC")" && pwd)
owner_ok "$BIN_SRC" || die "$BIN_SRC must belong to root and not be writable by group or others (and not be a link). Fix: sudo chown root:root '$BIN_SRC' && sudo chmod 755 '$BIN_SRC'"
owner_ok "$BIN_DIR" || die "$BIN_DIR must belong to root and not be writable by group or others, or the app could swap the program while it is copied."
owner_ok "$HERE" || die "$HERE must belong to root and not be writable by group or others, or the app could swap the installer files."
owner_ok "$HERE/install-computer.sh" || die "$HERE/install-computer.sh must belong to root and not be writable by group or others (and not be a link)."
if [ -e "$HERE/computer" ]; then
  owner_ok "$HERE/computer" || die "$HERE/computer must belong to root and not be writable by group or others (and not be a link)."
  bad=$(find "$HERE/computer" \( -type l -o ! -user root -o -perm /022 \) -print -quit)
  [ -z "$bad" ] || die "$bad must belong to root, not be writable by group or others, and not be a link (it is inside $HERE/computer)."
fi

# The install folders must belong to root and not be writable by anyone else, or the app user could
# swap the helper for something else.
owner_ok "$APP" || die "$APP must belong to root and not be writable by others, or the app could replace the helper. Fix: sudo chown root:root /opt/superbot && sudo chmod 755 /opt/superbot"
owner_ok "$APP/bin" || die "$APP/bin must belong to root and not be writable by others."
[ ! -L "$BIN_DST" ] || die "$BIN_DST is a link. Remove it first."

# --- The program ---------------------------------------------------------------------------
echo "== packrun program"
install -d -o root -g root -m 0755 "$APP" "$APP/bin"
install -o root -g root -m 0755 "$BIN_SRC" "$BIN_DST.new"
# Look at the root-owned copy, not the original, so what is checked is what gets installed.
if grep -aq VB_PACKRUN_TEST_ROOT "$BIN_DST.new"; then
  die "$BIN_SRC was built with the test hooks. Build a release program: cargo build --release -p packrun"
fi
"$BIN_DST.new" --version | grep -q '^packrun ' || die "$BIN_SRC is not packrun."
mv -f "$BIN_DST.new" "$BIN_DST"

# The Desktop pack runs the installer that ships with VectoBots, so it must also be root-owned.
if [ -f "$HERE/install-computer.sh" ] && [ -d "$HERE/computer" ]; then
  echo "== desktop installer (for the Desktop pack)"
  rm -rf "$APP/deploy.new"
  install -d -o root -g root -m 0755 "$APP/deploy.new"
  cp -r "$HERE/install-computer.sh" "$HERE/computer" "$APP/deploy.new/"
  chown -R root:root "$APP/deploy.new"
  chmod -R go-w "$APP/deploy.new"
  chmod 0755 "$APP/deploy.new/install-computer.sh"
  rm -rf "$APP/deploy.old"
  [ ! -e "$APP/deploy" ] || mv "$APP/deploy" "$APP/deploy.old"
  mv "$APP/deploy.new" "$APP/deploy"
  rm -rf "$APP/deploy.old"
else
  echo "Note: deploy/install-computer.sh or deploy/computer not found beside this script. The Desktop pack will refuse until they are installed." >&2
fi

# --- Folders the helper keeps its records in (root only) -----------------------------------
echo "== folders"
install -d -o root -g root -m 0755 "$ROOT/var/lib/vectobots" "$ROOT/var/log/vectobots"
install -d -o root -g root -m 0700 "$ROOT/var/lib/vectobots/pack-state" "$ROOT/var/lib/vectobots/pack-backups" \
  "$ROOT/var/lib/vectobots/pack-results" "$ROOT/var/lib/vectobots/pack-approvals"

# --- The one sudoers file (only on request) ------------------------------------------------
if [ "$ALLOW_SUDOERS" != yes ]; then
  echo "== sudoers: NOT written (packs stay switched off)"
  cat >&2 <<'MSG'
The program is installed, but the app is NOT yet allowed to run it through sudo.
Reason: Bots run as the same operating-system user as the app. With the sudoers file in place,
a Bot could ask sudo for an approval code itself and use it, so the approval codes cannot stop a
Bot. They only stop replayed requests. Until Bots run as their own user, leave this off, or run
again with --allow-same-user-sudoers on a server where you accept that.
MSG
  if [ -f "$SUDOERS_FILE" ]; then
    echo "Note: an older $SUDOERS_FILE is still there. Remove it to switch the packs off: sudo rm $SUDOERS_FILE" >&2
  fi
  echo "Done (program only)."
  exit 0
fi

echo "== sudoers: $BOT_USER may run only the exact packrun commands"
echo "Warning: Bots share the user '$BOT_USER', so a Bot can use these commands too. See --help." >&2
install -d -o root -g root -m 0755 "$SUDOERS_DIR"
rm -f "$SUDOERS_TMP"
"$BIN_DST" sudoers "$BOT_USER" > "$SUDOERS_TMP" || die "packrun could not write the sudoers text."
chown root:root "$SUDOERS_TMP"
chmod 0440 "$SUDOERS_TMP"
visudo -cf "$SUDOERS_TMP" >/dev/null || die "the sudoers text did not pass visudo. Nothing was changed in $SUDOERS_DIR."
if [ -f "$SUDOERS_FILE" ] && cmp -s "$SUDOERS_TMP" "$SUDOERS_FILE"; then
  rm -f "$SUDOERS_TMP"
  echo "sudoers file already up to date"
else
  mv -f "$SUDOERS_TMP" "$SUDOERS_FILE"
  if [ -z "$ROOT" ]; then
    # Check the whole live configuration. If anything is wrong, take our file out again.
    if ! visudo -c >/dev/null 2>&1; then
      rm -f "$SUDOERS_FILE"
      die "the live sudoers configuration did not pass visudo with our file. The file was removed."
    fi
    grep -Eqs '^[#@]includedir[[:space:]]+/etc/sudoers.d' /etc/sudoers || \
      echo "Warning: /etc/sudoers does not include /etc/sudoers.d, so the file has no effect." >&2
  fi
  echo "sudoers file written"
fi
if [ -z "$ROOT" ]; then
  visudo -cf "$SUDOERS_FILE" >/dev/null || { rm -f "$SUDOERS_FILE"; die "the installed sudoers file did not pass visudo and was removed."; }
fi

echo "Done. The app can now run: sudo -n /opt/superbot/bin/packrun list"
echo "Every run is logged in plain text at /var/log/vectobots/packs.log"
