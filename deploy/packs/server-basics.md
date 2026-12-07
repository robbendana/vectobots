---
name: Server basics
version: 1.0
needs: Ubuntu 22.04 or 24.04, 1 GB memory, 3 GB free disk
time: about 8 minutes (estimate)
disk: about 150 MB plus backups (estimate; backups start near 1 GB and grow, the pack keeps 7)
cost: $0 a month
upkeep: none
level: free
---
Locks the doors on your server, guards against login guessing, keeps security updates coming and backs up your VectoBots data every night. Undo puts back the settings this pack changed. It cannot take back updates already installed, and it keeps the backups already made. All numbers here are estimates until they are measured on a fresh server.

## Step 1: Check the server
risk: safe
ask: I will look at your system, memory, free disk and which doors are open. Nothing changes.
run:
  . /etc/os-release
  echo "System: $PRETTY_NAME"
  free -m
  df -h /
  ss -tln
check: test -r /etc/os-release
undo: none

## Step 2: Turn on security updates
risk: needs-ok
ask: I will turn on the system's own tool that installs security updates by itself.
backup: /etc/apt/apt.conf.d/20auto-upgrades
run:
  apt-get install -y unattended-upgrades
  printf '%s\n' 'APT::Periodic::Update-Package-Lists "1";' 'APT::Periodic::Unattended-Upgrade "1";' > /etc/apt/apt.conf.d/20auto-upgrades
check: grep -q 'Unattended-Upgrade "1"' /etc/apt/apt.conf.d/20auto-upgrades
undo:
  if [ -e "$VB_BACKUP_DIR/etc/apt/apt.conf.d/20auto-upgrades" ]; then
    cp -a "$VB_BACKUP_DIR/etc/apt/apt.conf.d/20auto-upgrades" /etc/apt/apt.conf.d/20auto-upgrades
  else
    rm -f /etc/apt/apt.conf.d/20auto-upgrades
  fi

## Step 3: Guard against login guessing
risk: needs-ok
ask: I will install a guard that blocks an address for one hour after 5 wrong login tries. If you mistype your login 5 times, you wait one hour.
backup: /etc/fail2ban/jail.d/vectobots-ssh.local
run:
  dpkg -s fail2ban >/dev/null 2>&1 || touch "$VB_BACKUP_DIR/installed-by-pack"
  apt-get install -y fail2ban
  printf '%s\n' '[sshd]' 'enabled = true' 'maxretry = 5' 'findtime = 10m' 'bantime = 1h' > /etc/fail2ban/jail.d/vectobots-ssh.local
  systemctl enable --now fail2ban
  systemctl restart fail2ban
check: systemctl is-active --quiet fail2ban && test -s /etc/fail2ban/jail.d/vectobots-ssh.local
undo:
  rm -f /etc/fail2ban/jail.d/vectobots-ssh.local
  if [ -e "$VB_BACKUP_DIR/etc/fail2ban/jail.d/vectobots-ssh.local" ]; then
    cp -a "$VB_BACKUP_DIR/etc/fail2ban/jail.d/vectobots-ssh.local" /etc/fail2ban/jail.d/vectobots-ssh.local
  fi
  if [ -e "$VB_BACKUP_DIR/installed-by-pack" ]; then
    systemctl disable --now fail2ban || true
    apt-get remove -y fail2ban
  else
    systemctl restart fail2ban || true
  fi

## Step 4: Close unused doors
risk: needs-ok
ask: I will turn on the firewall. Only your login door and the web doors (22, 80 and 443) stay open. If the VectoBots installer already closed the login door (22) for public web use, I leave it closed and open only 80 and 443. If you cannot reach the server afterwards, it switches back by itself in 5 minutes. Tap "I can still connect" to keep it.
backup: /etc/ufw/ufw.conf /etc/default/ufw /etc/ufw/user.rules /etc/ufw/user6.rules
confirm-within: 5 minutes
run:
  apt-get install -y ufw
  ufw default deny incoming
  ufw default allow outgoing
  if [ ! -e /etc/vectobots/caddy.env ]; then
    for p in $(sshd -T | awk '$1=="port"{print $2}'); do ufw allow "$p/tcp"; done
    ufw allow 22/tcp
  fi
  ufw allow 80/tcp
  ufw allow 443/tcp
  ufw --force enable
check: ufw status | grep -q "Status: active" && ufw status | grep -q "443"
undo:
  ufw --force disable
  for f in ufw.conf user.rules user6.rules; do
    if [ -e "$VB_BACKUP_DIR/etc/ufw/$f" ]; then cp -a "$VB_BACKUP_DIR/etc/ufw/$f" "/etc/ufw/$f"; fi
  done
  if [ -e "$VB_BACKUP_DIR/etc/default/ufw" ]; then cp -a "$VB_BACKUP_DIR/etc/default/ufw" /etc/default/ufw; fi
  if grep -q '^ENABLED=yes' /etc/ufw/ufw.conf; then ufw --force enable; fi

## Step 5: Set up the nightly backup
risk: needs-ok
ask: I will add a nightly job that saves your VectoBots data folder to a private backup folder on this server and keeps the last 7 copies. I will also make the first copy now.
backup: /usr/local/sbin/vectobots-backup /etc/cron.d/vectobots-backup
time-limit: 30 minutes
run:
  apt-get install -y sqlite3
  install -d -m 0700 /var/backups/vectobots
  cat > /usr/local/sbin/vectobots-backup <<'SCRIPT'
#!/bin/sh
# Nightly VectoBots backup. Keeps the last 7. Written by the Server basics pack.
set -eu
PATH=/usr/sbin:/usr/bin:/sbin:/bin
S=/home/superbot/data
D=/var/backups/vectobots
umask 077
OUT="$D/data-$(date +%F).tar.gz"
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
if [ -f "$S/app.sqlite" ]; then
  sqlite3 "$S/app.sqlite" ".backup '$T/app.sqlite'"
  tar -czf "$OUT.tmp" --exclude=./app.sqlite --exclude=./app.sqlite-wal --exclude=./app.sqlite-shm -C "$S" . -C "$T" app.sqlite || [ "$?" -eq 1 ]
else
  tar -czf "$OUT.tmp" -C "$S" . || [ "$?" -eq 1 ]
fi
mv -f "$OUT.tmp" "$OUT"
ls -1t "$D"/data-*.tar.gz | tail -n +8 | xargs -r rm -f --
SCRIPT
  chmod 0755 /usr/local/sbin/vectobots-backup
  printf '%s\n' '17 2 * * * root /usr/local/sbin/vectobots-backup' > /etc/cron.d/vectobots-backup
  /usr/local/sbin/vectobots-backup
check: test -x /usr/local/sbin/vectobots-backup && tar -tzf "$(ls -1t /var/backups/vectobots/data-*.tar.gz | head -1)" > /dev/null
undo:
  rm -f /etc/cron.d/vectobots-backup /usr/local/sbin/vectobots-backup

## Step 6: Turn off password login
risk: never-automatic
ask: Turning off password login is something only you should do, and only after you have tested logging in with your key. I will show you how and then check it. If you have not tested your key yet, do not do this.
check: sshd -T | grep -qi '^passwordauthentication no'
undo: none

## Step 7: Final check
risk: safe
ask: I will check what is set up and show you a short report.
run:
  ufw status || true
  systemctl is-enabled unattended-upgrades || true
  systemctl is-active fail2ban || true
  ls -l /var/backups/vectobots || true
check: test -r /etc/os-release
undo: none
