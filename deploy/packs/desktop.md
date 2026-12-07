---
name: Desktop
version: 1.0
needs: Ubuntu 24.04, 4 GB memory, 8 GB free disk
time: about 25 minutes (estimate)
disk: About 6 GB with the Bots' tools (1.5 GB for the desktop alone).
cost: $0 a month
upkeep: none
level: member
---
Puts a real desktop on your server instead of a black screen: a taskbar, a file manager, a browser and the folders the Bots work in. It runs the installer that ships with VectoBots, so it also installs the Bots' browser and toolkit. Undo removes the desktop programs. It keeps the browser, the Bots' tools and every file. All numbers here are estimates until measured on a fresh server.

## Step 1: Check the server
risk: safe
ask: I will check that this server can run a desktop: system version, memory and free disk. Nothing changes.
run:
  . /etc/os-release
  [ "$VERSION_ID" = "24.04" ] || { echo "The desktop needs Ubuntu 24.04." >&2; exit 1; }
  [ "$(awk '/MemTotal/{print $2}' /proc/meminfo)" -ge 3500000 ] || { echo "The desktop needs about 4 GB of memory." >&2; exit 1; }
  [ "$(df -k --output=avail / | tail -1)" -ge 8000000 ] || { echo "The desktop needs 8 GB of free disk." >&2; exit 1; }
  test -x /opt/superbot/deploy/install-computer.sh || { echo "The desktop installer is missing. Reinstall the packrun helper." >&2; exit 1; }
  free -m
  df -h /
check: test -x /opt/superbot/deploy/install-computer.sh
undo: none

## Step 2: Install the desktop
risk: needs-ok
ask: I will install the desktop, the browser and the Bots' tools. This downloads programs from the internet and runs their installers with full administrator rights, adds the browser's software source and takes a while. Your files are not touched. Only say yes if you trust this server's connection.
backup: /etc/apparmor.d/agent-browser-chrome /etc/default/earlyoom /etc/apt/sources.list.d/google-chrome.list
time-limit: 2 hours
run:
  sh /opt/superbot/deploy/install-computer.sh superbot
check: command -v bot-desktop && command -v agent-browser && command -v google-chrome-stable
undo:
  apt-get remove -y lxpanel pcmanfm lxterminal mousepad gpicview openbox tint2 xvfb
  rm -f /usr/local/bin/bot-desktop /usr/local/bin/bot-desktop-open
  rm -f /usr/share/applications/bot-files.desktop /usr/share/applications/bot-browser.desktop /usr/share/applications/bot-terminal.desktop

## Step 3: Restart VectoBots
risk: never-automatic
ask: VectoBots must restart once to start using screens. Do it yourself when no Bot is working: run "sudo systemctl restart botd". I will check that it came back.
check: systemctl is-active --quiet botd
undo: none

## Step 4: Final check
risk: safe
ask: I will check that the desktop programs are in place and show you a short report.
run:
  command -v bot-desktop
  command -v agent-browser
  command -v google-chrome-stable
  systemctl is-active botd || true
check: command -v bot-desktop
undo: none
