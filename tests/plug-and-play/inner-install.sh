#!/bin/bash
# shellcheck disable=SC2016,SC1091,SC2153,SC2329,SC2086  # test scripts: bash -c strings are single-quoted on purpose
# Runs INSIDE the test rootfs (started by install-chroot.sh). Prints ok/FAIL lines and a summary.
export PATH=/opt/shim:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
export DEBIAN_FRONTEND=noninteractive
PASS=0; FAILN=0
ok()   { PASS=$((PASS+1)); echo "ok   - $1"; }
bad()  { FAILN=$((FAILN+1)); echo "FAIL - $1"; }
chk()  { local d=$1; shift; if "$@" >/dev/null 2>&1; then ok "$d"; else bad "$d"; fi; }
nchk() { local d=$1; shift; if "$@" >/dev/null 2>&1; then bad "$d"; else ok "$d"; fi; }
MOCK=/mocklog/mock.log
CONSOLE=/dev/console

reset() {
  pkill -f /opt/superbot/bin/botd 2>/dev/null; rm -f /run/fake-botd.pid
  rm -rf /opt/superbot /etc/vectobots /var/lib/vectobots /usr/local/bin/caddy /usr/local/bin/botctl /etc/caddy \
         /etc/systemd/system/botd.service /etc/systemd/system/botd.service.d /etc/systemd/system/caddy.service \
         /etc/credstore.encrypted /var/lib/shim-ufw /var/log/vectobots-install.log /var/log/shim-calls.log /var/log/shim-curl-argv.log \
         /var/lib/cloud /run/cloud-init /etc/ssh/sshd_config.d/00-vectobots.conf /usr/local/lib/vectobots /etc/systemd/system/vectobots-checkin.* \
         /etc/fail2ban/jail.d/vectobots-front-door.local /etc/fail2ban/filter.d/vectobots-claim-login.conf
  userdel -r superbot >/dev/null 2>&1; userdel caddy >/dev/null 2>&1
  : >"$MOCK"; : >$CONSOLE 2>/dev/null
  mkdir -p /var/lib/cloud/instance /etc/vectobots
  # what cloud-init leaves behind: the first-boot text, which holds the claim hash
  mkdir -p /var/lib/cloud/instances/i-1/scripts /run/cloud-init
  for f in /var/lib/cloud/instance/user-data.txt /var/lib/cloud/instances/i-1/scripts/runcmd /run/cloud-init/instance-data-sensitive.json; do
    printf 'write_files: CLAIM_HASH=sha256:%s\n' "$(printf x | sha256sum | cut -d' ' -f1)" >"$f"
  done
}
run() { # run <env-variant> <installer>
  cp "/root/env-$1.env" /etc/vectobots/install.env; chmod 600 /etc/vectobots/install.env
  bash "$2" >/root/last.out 2>&1; echo $? >/root/last.rc
}
rc() { cat /root/last.rc; }
status_word() { sed -n 's/.*"stage":"\([a-z_]*\)".*/\1/p' /var/lib/vectobots/setup-status/status.json; }
leak_scan() { # leak_scan <string>: files outside the test scaffolding that contain it
  grep -rIlF -e "$1" /var /etc /opt /home /usr/local /root /tmp /run 2>/dev/null | grep -v -e '^/root/env-' -e '^/root/inner.sh' -e '^/var/lib/apt' -e '^/var/cache' -e '^/var/lib/dpkg'
}
has_line() { grep -q "$1" "$2"; }
host() { cat /var/lib/vectobots/host; }
label() { cat /var/lib/vectobots/name; }
mock_json() { python3 -c "import json,sys; print(json.dumps([json.loads(l) for l in open('/mocklog/mock.log') if l.strip()]))"; }

echo "=== 0. rootfs: $(. /etc/os-release; echo $PRETTY_NAME); installer: $(wc -l </root/install-test.sh) lines; address service: $CP_MODE"

echo; echo "=== 1. Verification failures stop before anything of ours is installed"
for scenario in "badsig:install-test.sh:signed by a stranger's key" "tamper:install-test.sh:a file changed after signing" "good:install-real.sh:the unchanged installer (placeholder key)" "oldver:install-test.sh:release older than the setup text allows (rollback guard)"; do
  IFS=: read -r envv inst label <<<"$scenario"
  reset; run "$envv" "/root/$inst"
  chk "[$label] exits with an error" test "$(rc)" != 0
  chk "[$label] says one plain sentence" grep -Eq "STOPPED: (the download could not be checked, so nothing was installed|this installer has no release signing key yet|this download is older than the setup text allows)" /root/last.out
  chk "[$label] status word is failed_verify" test "$(status_word)" = failed_verify
  nchk "[$label] botd is not installed" test -e /opt/superbot/bin/botd
  nchk "[$label] caddy is not installed" test -e /usr/local/bin/caddy
  nchk "[$label] no service unit written" test -e /etc/systemd/system/botd.service
  nchk "[$label] the address service was never asked" test -s $MOCK
  nchk "[$label] no claim file written" test -e /etc/vectobots/claim.hash
  echo "      installer said: $(tail -2 /root/last.out | tr '\n' '|' | cut -c1-300)"
done

echo; echo "=== 2. Address service unreachable: stop, do not guess"
reset; run down /root/install-test.sh
chk "exits with an error" test "$(rc)" != 0
chk "status word is failed_name" test "$(status_word)" = failed_name
chk "plain sentence says nothing was guessed" grep -q "Nothing was guessed" /root/last.out
nchk "no name file was invented" test -s /var/lib/vectobots/name
nchk "the front door (Caddy config) was not started" test -e /etc/caddy/Caddyfile

echo; echo "=== 3. A good run"
reset; run good /root/install-test.sh
echo "      (installer output tail)"; tail -6 /root/last.out | sed 's/^/      /'
chk "exits 0" test "$(rc)" = 0
chk "status word is ready" test "$(status_word)" = ready
chk "status file holds ONLY a stage word" test "$(tr -d '\n' </var/lib/vectobots/setup-status/status.json)" = '{"stage":"ready"}'
chk "user superbot exists, password locked" bash -c 'id superbot && passwd -S superbot | grep -q " L "'
chk "botd, botctl, packrun installed (755 root)" bash -c 'for f in botd botctl packrun; do test "$(stat -c "%a %U" /opt/superbot/bin/$f)" = "755 root" || exit 1; done'
chk "starter-bots.json installed" test -s /opt/superbot/starter-bots.json
chk "caddy installed from the release, Caddyfile.public in place" bash -c 'test -x /usr/local/bin/caddy && grep -q VECTOBOTS_NAME /etc/caddy/Caddyfile'
chk "the address is the FULL host from the checkpoint (label + customer domain), not just the label" bash -c "$(declare -f host label); test \"\$(host)\" = \"\$(label).customers.example.test\" && grep -qE '^[a-z0-9]+$' /var/lib/vectobots/name"
chk "caddy gets the name as an environment value" grep -qx "VECTOBOTS_NAME=$(host)" /etc/vectobots/caddy.env
chk "botd unit installed, no web password, no AI key line" bash -c 'grep -q "^ExecStart=/opt/superbot/bin/botd" /etc/systemd/system/botd.service && ! grep -Eiq "^LoadCredentialEncrypted=(auth_password|anthropic)" /etc/systemd/system/botd.service'
chk "botd unit does NOT load the address secret, and points CLAIMED_MARKER at the folder Caddy can read" bash -c '! grep -q "^LoadCredentialEncrypted=name_secret" /etc/systemd/system/botd.service && grep -qx "Environment=CLAIMED_MARKER=/var/lib/vectobots/pub/claimed" /etc/systemd/system/botd.service'
chk "pub folder is 0755 superbot, and the user caddy can enter it and (once claimed) read the marker" bash -c 'test "$(stat -c "%a %U" /var/lib/vectobots/pub)" = "755 superbot" && runuser -u superbot -- touch /var/lib/vectobots/pub/claimed && runuser -u caddy -- test -r /var/lib/vectobots/pub/claimed; r=$?; rm -f /var/lib/vectobots/pub/claimed; exit $r'
chk "Caddyfile: admin interface off, claimed route reads the pub marker" bash -c 'grep -q "^	admin off" /etc/caddy/Caddyfile && grep -q "root /var/lib/vectobots/pub" /etc/caddy/Caddyfile && ! grep -q "admin localhost" /etc/caddy/Caddyfile && ! grep -q "state/claimed" /etc/caddy/Caddyfile'
chk "caddy unit has no reload (admin is off)" bash -c '! grep -q ExecReload /etc/systemd/system/caddy.service'
chk "size drop-in has PUBLIC_URL, MAX_SCREENS and SERVER_SIZE" bash -c "grep -q \"PUBLIC_URL=https://$(host)\" /etc/systemd/system/botd.service.d/10-install.conf" && bash -c 'true && grep -q "^Environment=MAX_SCREENS=[0-9]" /etc/systemd/system/botd.service.d/10-install.conf && grep -q "SERVER_SIZE=" /etc/systemd/system/botd.service.d/10-install.conf'
echo "      size measured: $(grep -h -e SERVER_SIZE -e MAX_SCREENS -e '=on' -e '=off' /etc/systemd/system/botd.service.d/10-install.conf | tr '\n' ' ')  (this machine: $(awk '/MemTotal/{print int($2/1024)}' /proc/meminfo) MB, $(nproc) cores)"
chk "credentials are made with systemd-creds (no plaintext)" bash -c 'head -c 9 /etc/credstore.encrypted/vectobots-plugins.cred | grep -q TESTCRED && head -c 9 /etc/credstore.encrypted/vectobots-name-secret.cred | grep -q TESTCRED'
chk "the address secret file is root 0600 in a 0700 folder, and the app user cannot read it" bash -c 'test "$(stat -c "%a %U" /etc/credstore.encrypted/vectobots-name-secret.cred)" = "600 root" && test "$(stat -c "%a" /etc/credstore.encrypted)" = 700 && ! runuser -u superbot -- cat /etc/credstore.encrypted/vectobots-name-secret.cred'
chk "install_id is 0600 root (not world readable)" test "$(stat -c %a /var/lib/vectobots/install_id)" = 600
chk "check-in is a ROOT timer unit with its own credential (the only place the secret is loaded)" bash -c 'grep -q "^User=root" /etc/systemd/system/vectobots-checkin.service && grep -q "^LoadCredentialEncrypted=name_secret:" /etc/systemd/system/vectobots-checkin.service && grep -q "OnUnitActiveSec" /etc/systemd/system/vectobots-checkin.timer && grep -q "enable vectobots-checkin.timer" /var/log/shim-calls.log && test "$(stat -c "%a %U" /usr/local/lib/vectobots/checkin.sh)" = "755 root"'
nchk "no plaintext .env anywhere on the server" bash -c 'find /etc /opt /home /var/lib/vectobots -name ".env" -o -name "*.env" ! -name caddy.env ! -name "install.env" 2>/dev/null | grep -q .'
chk "claim.hash is root:superbot 0640 and holds the hash only" bash -c 'test "$(stat -c "%a %U:%G" /etc/vectobots/claim.hash)" = "640 root:superbot" && grep -Eq "^sha256:[0-9a-f]{64}$" /etc/vectobots/claim.hash'
chk "the hash matches the claim code made by the setup page generator" bash -c 'h=$(printf "%s" "$(echo "$CODE" | tr -d -)" | sha256sum | cut -d" " -f1); test "$(cat /etc/vectobots/claim.hash)" = "sha256:$h"'
chk "no license key anywhere: an old setup text with a LICENSE_KEY line writes no file, the inbox is empty" bash -c 'test -d /var/lib/vectobots/inbox && test -z "$(ls -A /var/lib/vectobots/inbox)" && ! grep -rIlF "LK-old-text-0123456789" /etc /var/lib/vectobots /opt /var/log 2>/dev/null | grep -q .'
chk "the first-boot text on disk was emptied" test ! -s /var/lib/cloud/instance/user-data.txt
nchk "install.env (with the hash) is gone" test -e /etc/vectobots/install.env
chk "install.conf kept for re-runs holds no hash and no key" bash -c 'grep -q RELEASE_URL /etc/vectobots/install.conf && ! grep -Eq "CLAIM|LICENSE" /etc/vectobots/install.conf'
echo "      firewall calls:"; grep -E "^ufw (--force|allow|delete|insert)" /var/log/shim-calls.log | sed 's/^/        /'
chk "firewall: default deny in, allow 80 and 443 only, enabled" bash -c 'grep -q "default deny incoming" /var/log/shim-calls.log && grep -q "allow 80/tcp" /var/log/shim-calls.log && grep -q "allow 443/tcp" /var/log/shim-calls.log && ! grep -Eq "^ufw allow (22|ssh|OpenSSH)" /var/log/shim-calls.log && grep -q "ufw --force enable" /var/log/shim-calls.log'
chk "metadata address 169.254.169.254 blocked (rule written)" bash -c 'grep -q "ufw insert 1 deny out to 169.254.169.254" /var/log/shim-calls.log && grep -q 169.254.169.254 /var/lib/shim-ufw/rules'
chk "blocked AFTER the install, not before (last firewall call)" bash -c 'tail -1 <(grep "^ufw" /var/log/shim-calls.log | grep -v "ufw status") | grep -q "insert 1 deny out"'
chk "automatic security updates on (20auto-upgrades)" grep -q 'Unattended-Upgrade "1"' /etc/apt/apt.conf.d/20auto-upgrades
chk "system password login off (ssh drop-in, root locked)" bash -c 'grep -q "PasswordAuthentication no" /etc/ssh/sshd_config.d/00-vectobots.conf && passwd -S root | grep -q " L "'
chk "login-guess guard in its OWN files (packs must not overwrite them): jail on botd's journal" bash -c 'grep -q "vectobots-claim-login" /etc/fail2ban/jail.d/vectobots-front-door.local && grep -q "journalmatch = _SYSTEMD_UNIT=botd.service" /etc/fail2ban/jail.d/vectobots-front-door.local && test -f /etc/fail2ban/filter.d/vectobots-claim-login.conf && test ! -e /etc/fail2ban/jail.d/vectobots.local'
if command -v fail2ban-regex >/dev/null; then
  # botd's exact line (journal text), a normal line, a wrong-word line, and an IPv6 client
  printf '%s\n' 'Nov 22 10:00:00 srv botd[321]: claim-login-failed ip=203.0.113.9' \
    'Nov 22 10:00:01 srv botd[321]: claim-login-ok ip=203.0.113.10' \
    'Nov 22 10:00:02 srv botd[321]: listening on 127.0.0.1:8080' \
    'Nov 22 10:00:03 srv botd[321]: claim-login-failed ip=2001:db8::9' >/root/sample-botd.log
  chk "fail2ban filter matches botd's exact failed-login line (IPv4 and IPv6), not a good login or other lines" bash -c 'fail2ban-regex /root/sample-botd.log /etc/fail2ban/filter.d/vectobots-claim-login.conf 2>&1 | grep -q "Failregex: 2 total"'
  chk "fail2ban sees the REAL client address in that line (not the proxy)" bash -c 'fail2ban-regex -v /root/sample-botd.log /etc/fail2ban/filter.d/vectobots-claim-login.conf 2>&1 | grep -q "203.0.113.9"'
else
  bad "fail2ban-regex is not available in the test rootfs"
fi
chk "address service: POST /v1/name with install_id and ip_hint, answered 201" python3 - <<'PY'
import json
l=[json.loads(x) for x in open("/mocklog/mock.log")]
p=[x for x in l if x["method"]=="POST"]
assert len(p)==1 and p[0]["path"]=="/v1/name" and p[0]["body"]["install_id"]=="0123456789abcdef0123456789abcdef" and p[0]["body"]["ip_hint"] and p[0]["status"]==201
PY
chk "address service: PUT /v1/name/<bare label> with the right Bearer secret, answered 200, body carries no ip" python3 - <<'PY'
import json
l=[json.loads(x) for x in open("/mocklog/mock.log")]
u=[x for x in l if x["method"]=="PUT"]
lab=open("/var/lib/vectobots/name").read().strip()
assert len(u)==1 and u[0]["path"]=="/v1/name/"+lab and u[0]["status"]==200 and "." not in lab
assert "ip" not in (u[0]["body"] or {})
PY
# The root check-in unit, run by hand exactly as systemd would: credential directory + runtime directory.
SECRET=$(systemd-creds decrypt --name=name_secret /etc/credstore.encrypted/vectobots-name-secret.cred -); export SECRET
chk "a real secret was handed over by the address service" test "${#SECRET}" -ge 20
CD=$(mktemp -d); RD=$(mktemp -d); chmod 700 "$CD" "$RD"; printf '%s' "$SECRET" >"$CD/name_secret"
chk "check-in script (run as root, credential in its own folder) gets 200 from the address service" env CREDENTIALS_DIRECTORY="$CD" RUNTIME_DIRECTORY="$RD" /usr/local/lib/vectobots/checkin.sh
chk "check-in leaves no header file behind" test -z "$(ls -A "$RD")"
rm -rf "$CD" "$RD"
chk "the check-in PUT in the log: right path, 200, no ip in the body" python3 - <<'PY'
import json
l=[json.loads(x) for x in open("/mocklog/mock.log")]
u=[x for x in l if x["method"]=="PUT"]
assert len(u)==2 and all(x["status"]==200 for x in u) and all("ip" not in (x["body"] or {}) for x in u)
PY
CD=$(mktemp -d); RD=$(mktemp -d); printf 'wrong-secret' >"$CD/name_secret"
nchk "check-in with a wrong secret fails (the address service says 401)" env CREDENTIALS_DIRECTORY="$CD" RUNTIME_DIRECTORY="$RD" /usr/local/lib/vectobots/checkin.sh
rm -rf "$CD" "$RD"
chk "the app user (same user as every Bot) cannot read the secret by any route: not the file, not the unit, not the install folder" bash -c '! runuser -u superbot -- cat /etc/credstore.encrypted/vectobots-name-secret.cred && ! runuser -u superbot -- cat /var/lib/vectobots/install_id'
chk "the name secret was not on any curl command line" bash -c '! grep -qF "$SECRET" /var/log/shim-curl-argv.log'
chk "IPv4 only for the address service: the written check-in script uses curl -4, and the POST and both PUT calls (install and check-in) ran with -4" bash -c 'grep -c "curl" /usr/local/lib/vectobots/checkin.sh | grep -qx 1 && grep -q "curl -4 " /usr/local/lib/vectobots/checkin.sh && test "$(grep -c "/v1/name" /var/log/shim-curl-argv.log)" -ge 3 && ! grep "/v1/name" /var/log/shim-curl-argv.log | grep -qv -- " -4 " && grep "/v1/name" /var/log/shim-curl-argv.log | grep -q -- "-X PUT" && grep "/v1/name" /var/log/shim-curl-argv.log | grep -q -- "-d @-"'
chk "app started BEFORE the address was pointed and before Caddy started" bash -c 'a=$(grep -n "start botd\|restart botd" /var/log/shim-calls.log | head -1 | cut -d: -f1); c=$(grep -n "restart caddy" /var/log/shim-calls.log | head -1 | cut -d: -f1); test -n "$a" && test -n "$c" && test "$a" -lt "$c"'
chk "console got the ready message" grep -q "VectoBots is ready" $CONSOLE
echo; echo "=== 4. Secrets are in no log and no file"
nchk "claim code (with dashes) is in no file or log" bash -c "$(declare -f leak_scan); leak_scan \"\$CODE\" | grep -q ."
nchk "claim code (no dashes) is in no file or log" bash -c "$(declare -f leak_scan); leak_scan \"\$(echo \$CODE | tr -d -)\" | grep -q ."
nchk "claim code is not on the console either (the setup page made it)" grep -qF "$CODE" $CONSOLE
nchk "the address secret is in no log or plain file (only inside the root-only credential file, which is encoded)" bash -c "$(declare -f leak_scan); leak_scan \"\$SECRET\" | grep -q ."
echo "      install log lines with 'claim': $(grep -ci claim /var/log/vectobots-install.log)"; grep -i claim /var/log/vectobots-install.log | sed 's/^/        /'

echo; echo "=== 5. Second run is idempotent"
sum1=$(cd / && sha256sum /opt/superbot/bin/* /opt/superbot/starter-bots.json /etc/caddy/Caddyfile /etc/vectobots/claim.hash /etc/systemd/system/botd.service /etc/systemd/system/botd.service.d/10-install.conf /etc/credstore.encrypted/* /var/lib/vectobots/name /var/lib/vectobots/host /var/lib/vectobots/install_id /etc/systemd/system/vectobots-checkin.* /usr/local/lib/vectobots/checkin.sh /etc/fail2ban/filter.d/vectobots-claim-login.conf /etc/fail2ban/jail.d/vectobots-front-door.local | sha256sum)
restarts1=$(grep -c "restart botd" /var/log/shim-calls.log); rules1=$(grep -c 169.254.169.254 /var/lib/shim-ufw/rules)
run good /root/install-test.sh   # (an install.env is put back, but a real re-run would use install.conf)
rm -f /etc/vectobots/install.env; cp /etc/vectobots/install.conf /root/conf.bak
bash /root/install-test.sh >/root/last2.out 2>&1; echo $? >/root/last.rc
chk "re-run (from install.conf only) exits 0" test "$(rc)" = 0
chk "status is ready again" test "$(status_word)" = ready
sum2=$(cd / && sha256sum /opt/superbot/bin/* /opt/superbot/starter-bots.json /etc/caddy/Caddyfile /etc/vectobots/claim.hash /etc/systemd/system/botd.service /etc/systemd/system/botd.service.d/10-install.conf /etc/credstore.encrypted/* /var/lib/vectobots/name /var/lib/vectobots/host /var/lib/vectobots/install_id /etc/systemd/system/vectobots-checkin.* /usr/local/lib/vectobots/checkin.sh /etc/fail2ban/filter.d/vectobots-claim-login.conf /etc/fail2ban/jail.d/vectobots-front-door.local | sha256sum)
chk "every installed file, credential, name and claim hash is byte-for-byte the same" test "$sum1" = "$sum2"
chk "the app was not restarted (no change)" test "$(grep -c 'restart botd' /var/log/shim-calls.log)" = "$restarts1"
chk "no second metadata rule" test "$(grep -c 169.254.169.254 /var/lib/shim-ufw/rules)" = "$rules1"
chk "no second name requested (only the PUT is repeated)" python3 -c 'import json,sys; l=[json.loads(x) for x in open("/mocklog/mock.log")]; sys.exit(0 if sum(x["method"]=="POST" for x in l)==1 else 1)'
chk "claim code still in no file" bash -c "$(declare -f leak_scan); ! leak_scan \"\$CODE\" | grep -q ."

echo; echo "=== 5b. Private mode (Tailscale) on and off"
KEYT=tskey-auth-kTESTKEY1234567890
pubsum=$(sha256sum /etc/caddy/Caddyfile | cut -d' ' -f1)
nchk "'on' without a key is refused" bash -c 'bash /root/private-mode.sh on </dev/null'
nchk "'on' with a bad key is refused" bash -c 'echo notakey | bash /root/private-mode.sh on'
chk "nothing changed by the refused tries" test "$(sha256sum /etc/caddy/Caddyfile | cut -d' ' -f1)" = "$pubsum"
chk "'on' with the key on stdin succeeds" bash -c "printf '%s' $KEYT | bash /root/private-mode.sh on >/root/pm.out 2>&1"
echo "      private-mode said: $(tail -3 /root/pm.out | tr '\n' '|' | cut -c1-300)"
chk "tailscale was given the key as a 0600 FILE (--auth-key=file:)" bash -c 'grep -q "auth-key=file:/run/vectobots-tskey" /var/log/shim-calls.log && grep -q "keyfile mode 600 readable" /var/log/shim-calls.log'
nchk "the key is in no log, no command line, no file" bash -c "$(declare -f leak_scan); { grep -rIlF $KEYT /var/log; leak_scan $KEYT; } | grep -v '^/root/inner.sh' | grep -q ."
chk "the key file on the memory disk was deleted" test ! -e /run/vectobots-tskey
chk "front door is now Tailscale-only (bind to the 100.x address), public one saved" bash -c 'grep -q "bind 100.64.0.7" /etc/caddy/Caddyfile && test -f /etc/caddy/Caddyfile.public-saved'
chk "tailscale serve started (inside the tailnet, not funnel)" bash -c 'grep -q "tailscale serve --bg http://100.64.0.7:8080" /var/log/shim-calls.log && ! grep -q funnel /var/log/shim-calls.log'
chk "app told its new address (drop-in)" grep -q "PUBLIC_URL=https://srv.tail1234.ts.net" /etc/systemd/system/botd.service.d/20-private.conf
chk "firewall: tailscale0 allowed, 80 and 443 closed" bash -c 'grep -qx "allow in on tailscale0" /var/lib/shim-ufw/rules && ! grep -Eq "^allow (80|443)/" /var/lib/shim-ufw/rules'
chk "firewall was changed after tailscale came up (last step)" bash -c 'a=$(grep -n "^tailscale serve" /var/log/shim-calls.log | head -1 | cut -d: -f1); b=$(grep -n "^ufw allow in on tailscale0" /var/log/shim-calls.log | head -1 | cut -d: -f1); test "$a" -lt "$b"'
chk "status says ON" bash -c 'bash /root/private-mode.sh status | grep -q "ON.*srv.tail1234.ts.net"'
chk "a second 'on' does nothing" bash -c "printf '%s' $KEYT | bash /root/private-mode.sh on | grep -q 'already on'"
chk "'off' succeeds" bash /root/private-mode.sh off
chk "public front door file is back, byte for byte" test "$(sha256sum /etc/caddy/Caddyfile | cut -d' ' -f1)" = "$pubsum"
chk "firewall: 80 and 443 open again, tailscale0 rule gone" bash -c 'grep -qx "allow 80/tcp" /var/lib/shim-ufw/rules && grep -qx "allow 443/tcp" /var/lib/shim-ufw/rules && ! grep -q tailscale0 /var/lib/shim-ufw/rules'
chk "drop-in removed, serve reset, tailscale down" bash -c 'test ! -e /etc/systemd/system/botd.service.d/20-private.conf && grep -q "tailscale serve reset" /var/log/shim-calls.log && grep -q "tailscale down" /var/log/shim-calls.log'
chk "status says OFF, and a second 'off' does nothing" bash -c 'bash /root/private-mode.sh status | grep -q OFF && bash /root/private-mode.sh off | grep -q "already off"'

echo; echo "=== 6. Expert run by hand (no claim hash): the code is made here, shown on the console only"
reset; run nohash /root/install-test.sh
chk "exits 0" test "$(rc)" = 0
GEN=$(grep -o 'claim code (write it down[^:]*: [2-9A-Z-]*' $CONSOLE | sed 's/.*: //')
chk "a 4x4 code (16 characters) was shown on the console" bash -c "echo $GEN | grep -Eq '^([2-9A-HJKMNP-Z]{4}-){3}[2-9A-HJKMNP-Z]{4}\$'"
chk "claim.hash is the hash of that code" bash -c "h=\$(printf '%s' \"\$(echo $GEN | tr -d -)\" | sha256sum | cut -d' ' -f1); test \"\$(cat /etc/vectobots/claim.hash)\" = \"sha256:\$h\""
nchk "the made-up code is in no log or file" bash -c "$(declare -f leak_scan); leak_scan $GEN | grep -q ."
nchk "the made-up code is not in the installer output" grep -qF "$GEN" /root/last.out
chk "nothing in the inbox (no license key is ever written)" bash -c 'test -z "$(ls -A /var/lib/vectobots/inbox)"'

echo; echo "RESULT: $PASS passed, $FAILN failed"
exit $((FAILN > 0))
