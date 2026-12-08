#!/usr/bin/env bash
# shellcheck disable=SC2016,SC1091,SC2153,SC2329,SC2086  # test scripts: bash -c strings are single-quoted on purpose
# Runs deploy/install.sh inside a throwaway Ubuntu rootfs (chroot in private namespaces) with:
#   - the release served from a local python http.server, signed with a TEST key made here
#   - the address service mocked by tests/plug-and-play/mock-address.py
#   - systemctl, systemd-creds, ufw and the final https check shimmed (a chroot has no PID 1, no firewall)
# The committed deploy/install.sh holds a placeholder public key; the test makes a COPY with the test key.
# Needs root. Usage: tests/plug-and-play/install-chroot.sh [rootfs-dir]   (default /tmp/vm/pieceb-rootfs)
set -euo pipefail
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
REPO=$(cd "$HERE/../.." && pwd)
R=${1:-/tmp/vm/pieceb-rootfs}
WORK=/tmp/vm/pieceb-work
REL_PORT=18081; CP_PORT=18082
[ -d "$R/etc" ] || { echo "no rootfs at $R (extract /tmp/vm/ub.tgz there and install python3 openssl curl iproute2)"; exit 2; }

rm -rf "$WORK"; mkdir -p "$WORK/www"; : >"$WORK/console.txt"; : >"$WORK/mock.log"
cd "$WORK"

# ---- test signing keys (ed25519): the good one, and a stranger's ----
openssl genpkey -algorithm ed25519 -out good.key 2>/dev/null
openssl pkey -in good.key -pubout -out good.pub 2>/dev/null
openssl genpkey -algorithm ed25519 -out evil.key 2>/dev/null

# ---- a fake "finished program" release ----
mkrel() { # mkrel <dir> <signing-key>
  local d=$WORK/www/$1 key=$2
  mkdir -p "$d"
  cat >"$d/botd-linux-x86_64" <<'EOF'
#!/usr/bin/env python3
# fake botd: answers on 127.0.0.1:3000 like a claim screen would
from http.server import BaseHTTPRequestHandler, HTTPServer
class H(BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200); self.end_headers(); self.wfile.write(b"claim screen")
    def log_message(self, *a): pass
HTTPServer(("127.0.0.1", 3000), H).serve_forever()
EOF
  printf '#!/bin/sh\necho botctl fake\n' >"$d/botctl-linux-x86_64"
  printf '#!/bin/sh\necho packrun fake\n' >"$d/packrun-linux-x86_64"
  cat >"$d/caddy-linux-x86_64" <<'EOF'
#!/bin/sh
# fake caddy: "validate" checks the name arrived by environment and the file uses it
case "$1" in validate) [ -s /etc/caddy/Caddyfile ] && { ! grep -q 'VECTOBOTS_NAME' /etc/caddy/Caddyfile || [ -n "$VECTOBOTS_NAME" ]; } ;; *) exit 0 ;; esac
EOF
  cp "$REPO/deploy/starter-bots.json" "$REPO/deploy/Caddyfile.public" "$REPO/deploy/botd.public.service" "$d/"
  echo "1.0.0" >"$d/VERSION"
  (cd "$d" && sha256sum botd-linux-x86_64 botctl-linux-x86_64 packrun-linux-x86_64 caddy-linux-x86_64 starter-bots.json Caddyfile.public botd.public.service VERSION >SHA256SUMS)
  openssl pkeyutl -sign -inkey "$key" -rawin -in "$d/SHA256SUMS" -out "$d/SHA256SUMS.sig"
}
mkrel rel-good good.key
mkrel rel-badsig evil.key          # signed by someone else
mkrel rel-tamper good.key          # signed right, then one file is changed
echo "evil" >>"$WORK/www/rel-tamper/botd-linux-x86_64"

# ---- the installer copy that trusts the TEST key ----
python3 - "$REPO/deploy/install.sh" "$WORK/good.pub" "$R/root/install-test.sh" <<'PY'
import re, sys
src, pub, dst = sys.argv[1:]
s = open(src).read()
key = open(pub).read().strip()
s2, n = re.subn(r"PUBKEY_PEM='.*?'\n# END-PUBKEY", "PUBKEY_PEM='" + key + "'\n# END-PUBKEY", s, flags=re.S)
assert n == 1
open(dst, "w").write(s2)
PY
cp "$REPO/deploy/private-mode.sh" "$R/root/private-mode.sh"
cp "$REPO/deploy/install.sh" "$R/root/install-real.sh"     # unchanged: placeholder key

# ---- the variables files, made by the real generator (web/setup/setup.js) like cloud-init would write them ----
CODE=$(node -e 'const S=require(process.argv[1]);process.stdout.write(S.randomCode(b=>require("crypto").randomFillSync(b)))' "$REPO/web/setup/setup.js")
mkenv() { # mkenv <name> <release-dir> <checkpoint-port> <with-hash:1|0> <install-id> [min-version]
  CODE="$CODE" node -e '
    const S=require(process.argv[1]); const c=require("crypto");
    const [rel,port,hash,iid,minv]=process.argv.slice(2);
    const t=S.buildCloudInit({releaseUrl:"http://127.0.0.1:'$REL_PORT'/"+rel,checkpointUrl:"http://127.0.0.1:"+port,
      installSha256:"a".repeat(64),installId:iid,minVersion:minv||"",
      claimHash:c.createHash("sha256").update(S.normalizeCode(process.env.CODE)).digest("hex")});
    process.stdout.write(t)' "$REPO/web/setup/setup.js" "$2" "$3" "$4" "$5" "${6:-}" >"$WORK/ci-$1.yaml"
  python3 -I - "$WORK/ci-$1.yaml" "$4" >"$R/root/env-$1.env" <<'PY'
import sys, yaml
doc = yaml.safe_load(open(sys.argv[1]))
txt = doc["write_files"][0]["content"]
if sys.argv[2] == "0":      # the "expert ran it by hand" case: no claim hash given
    txt = "".join(l + "\n" for l in txt.splitlines() if not l.startswith("CLAIM_HASH"))
# An old setup text may still carry a license key line. The installer must ignore it and write nothing.
sys.stdout.write(txt + "LICENSE_KEY='LK-old-text-0123456789'\nREADY_TIMEOUT='10'\n")
PY
}
# one install id per scenario: the real address service never gives a second secret for the same id
mkenv good rel-good $CP_PORT 1 0123456789abcdef0123456789abcdef 1.0.0
mkenv nohash rel-good $CP_PORT 0 fedcba9876543210fedcba9876543210
mkenv badsig rel-badsig $CP_PORT 1 aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa
mkenv tamper rel-tamper $CP_PORT 1 bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb
mkenv oldver rel-good $CP_PORT 1 cccccccccccccccccccccccccccccccc 2.0.0
mkenv down rel-good 18999 1 dddddddddddddddddddddddddddddddd

# ---- shims (a chroot has no PID 1, no firewall, no TPM) ----
mkdir -p "$R/opt/shim" "$R/etc/ssh/sshd_config.d" "$R/run"
cat >"$R/opt/shim/systemctl" <<'EOF'
#!/bin/bash
echo "systemctl $*" >>/var/log/shim-calls.log
case "$1 $2" in
  "start botd"|"restart botd")
    if [ "$1" = restart ] && [ -f /run/fake-botd.pid ]; then kill "$(cat /run/fake-botd.pid)" 2>/dev/null; sleep 0.3; rm -f /run/fake-botd.pid; fi
    if [ ! -f /run/fake-botd.pid ] || ! kill -0 "$(cat /run/fake-botd.pid)" 2>/dev/null; then
      nohup /opt/superbot/bin/botd >/dev/null 2>&1 &
      echo $! >/run/fake-botd.pid
    fi ;;
esac
exit 0
EOF
cat >"$R/opt/shim/systemd-creds" <<'EOF'
#!/bin/bash
# NOT encryption: base64 with a header, so the test can tell a "credential file" from plaintext.
echo "systemd-creds ${*:1:2}" >>/var/log/shim-calls.log
case "$1" in
  encrypt) name=${2#--name=}; { printf 'TESTCRED:%s:' "$name"; base64 -w0; } >"$4" ;;
  decrypt) cut -d: -f3- "$3" | base64 -d ;;
esac
EOF
cat >"$R/opt/shim/ufw" <<'EOF'
#!/bin/bash
echo "ufw $*" >>/var/log/shim-calls.log
S=/var/lib/shim-ufw; mkdir -p $S; touch $S/rules
case "$1" in
  status) echo "Status: active"; cat $S/rules ;;
  insert) shift 2; echo "$*" >>$S/rules ;;
  allow|deny) echo "$*" >>$S/rules ;;
  delete) shift; grep -vxF "$*" $S/rules >$S/rules.new; mv $S/rules.new $S/rules ;;
esac
exit 0
EOF
cat >"$R/opt/shim/tailscale" <<'EOF'
#!/bin/bash
# Records what was asked; checks the auth key arrives as a file (never on the command line).
echo "tailscale $*" >>/var/log/shim-calls.log
case "$1" in
  up) for a in "$@"; do case "$a" in --auth-key=file:*) f=${a#--auth-key=file:}; { [ -s "$f" ] && echo "keyfile mode $(stat -c %a "$f") readable" >>/var/log/shim-calls.log; } || exit 1 ;; esac; done ;;
  ip) echo 100.64.0.7 ;;
  status) echo '{"Self":{"DNSName":"srv.tail1234.ts.net."}}' ;;
esac
exit 0
EOF
cat >"$R/opt/shim/curl" <<'EOF'
#!/bin/bash
# Real curl, except the last "is the https address up" check (no real certificate in a chroot).
echo "curl $*" >>/var/log/shim-curl-argv.log
for a in "$@"; do
  if [[ "$a" == https://*/setup-status ]]; then cat /var/lib/vectobots/setup-status/status.json; exit 0; fi
done
exec /usr/bin/curl "$@"
EOF
chmod +x "$R"/opt/shim/*
cp "$HERE/inner-install.sh" "$R/root/inner.sh"; chmod +x "$R/root/inner.sh"

# ---- servers on loopback ----
python3 -m http.server $REL_PORT --bind 127.0.0.1 --directory "$WORK/www" >"$WORK/www.log" 2>&1 &
P1=$!
# CHECKPOINT=real (default): the real createApp from checkpoint/ with its test fakes. CHECKPOINT=mock: tests/plug-and-play/mock-address.py.
CP_MODE=${CHECKPOINT:-real}
if [ "$CP_MODE" = mock ]; then
  python3 "$HERE/mock-address.py" $CP_PORT "$WORK/mock.log" >/dev/null 2>&1 &
else
  node "$HERE/real-checkpoint-server.mjs" $CP_PORT "$WORK/mock.log" >"$WORK/cp.out" 2>&1 &
fi
P2=$!
echo "== address service in this run: $CP_MODE"
trap 'kill $P1 $P2 2>/dev/null || true' EXIT
sleep 1

# ---- run everything inside the rootfs ----
echo "== rootfs: $(. "$R/etc/os-release"; echo "$PRETTY_NAME"), openssl in rootfs: $(chroot "$R" openssl version | cut -d' ' -f1-2)"
unshare -m -p -f --mount-proc="$R/proc" bash -c '
  R="$1"; WORK="$2"
  mount -t tmpfs tmpfs "$R/dev"
  for d in null zero urandom random tty; do touch "$R/dev/$d"; mount --bind "/dev/$d" "$R/dev/$d"; done
  ln -s /proc/self/fd "$R/dev/fd"; ln -s /proc/self/fd/0 "$R/dev/stdin"; ln -s /proc/self/fd/1 "$R/dev/stdout"; ln -s /proc/self/fd/2 "$R/dev/stderr"
  touch "$R/dev/console"; mount --bind "$WORK/console.txt" "$R/dev/console"
  mount -t tmpfs tmpfs "$R/tmp"
  mkdir -p "$R/mocklog"; mount --bind "$WORK" "$R/mocklog"
  exec chroot "$R" env -i HOME=/root TERM=dumb CODE="$3" CP_MODE="$4" /bin/bash /root/inner.sh
' _ "$R" "$WORK" "$CODE" "$CP_MODE"
