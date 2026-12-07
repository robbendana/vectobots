---
name: Server care
version: 1.0
needs: Ubuntu 22.04 or 24.04
time: about 1 minute for the checkup (estimate)
disk: none. The checkup writes a few small result files.
cost: $0 a month
upkeep: none. Run the checkup now and then. Scheduled checkups are done by the app.
level: free
---
A checkup for your server. Steps 1 to 9 only look: they never change or delete anything, and they write a short JSON report the app can show ("Disk 62% full. 4.1 GB can be freed"). Steps 10 to 12 clean up, and each one asks for your OK every time. A cleanup can only touch fixed temp, old log and package download folders. It can never touch your VectoBots data or database, the Vault and keys, your notes and Library files, your backups, the app itself, home folders, or system folders. The helper refuses any step that would. Deleted files do not come back, so look at the report first. All numbers here are estimates until measured.

## Step 1: Disk use by folder
kind: audit
risk: safe
ask: I will look at how full the disk is and which top folders are biggest. Nothing changes.
run:
  {
    printf '{"disk":{'
    df -k --output=size,used,avail,pcent / | tail -1 | awk '{gsub("%","",$4); printf "\"total_kb\":%s,\"used_kb\":%s,\"free_kb\":%s,\"used_percent\":%s",$1,$2,$3,$4}'
    printf '},"folders":['
    du -xk --max-depth=1 / 2>/dev/null | sort -rn | head -12 | awk -F'\t' 'BEGIN{f=1} $2!="/"{if(!f)printf ","; f=0; p=$2; gsub(/\\/,"\\\\",p); gsub(/"/,"\\\"",p); printf "{\"path\":\"%s\",\"kb\":%s}",p,$1}'
    printf ']}\n'
  } > "$VB_RESULT_DIR/disk.json"
  cat "$VB_RESULT_DIR/disk.json"
check: test -s "$VB_RESULT_DIR/disk.json"
undo: none

## Step 2: Biggest files
kind: audit
risk: safe
ask: I will list the biggest files on the disk, so you can see what takes space. I do not look inside your home folders, so their file names stay private. Nothing changes.
time-limit: 5 minutes
run:
  big=$(find / -xdev \( -path /root -o -path /home -o -path /var/lib/vectobots \) -prune -o -type f -size +50M -printf '%s\t%p\n' 2>/dev/null | sort -rn | head -15 | awk -F'\t' 'BEGIN{printf "{\"big_files\":["} {if(NR>1)printf ","; p=$2; gsub(/\\/,"\\\\",p); gsub(/"/,"\\\"",p); printf "{\"bytes\":%s,\"path\":\"%s\"}",$1,p} END{printf "]}\n"}')
  printf '%s\n' "$big" > "$VB_RESULT_DIR/big-files.json"
  cat "$VB_RESULT_DIR/big-files.json"
check: test -s "$VB_RESULT_DIR/big-files.json"
undo: none

## Step 3: Temp files
kind: audit
risk: safe
ask: I will measure the temp folders and how much is old (not changed for 7 days). Nothing changes.
run:
  t=$(du -sk /tmp 2>/dev/null | cut -f1)
  v=$(du -sk /var/tmp 2>/dev/null | cut -f1)
  o=$(find /tmp /var/tmp -xdev -type f -mtime +7 -printf '%s\n' 2>/dev/null | awk '{s+=$1;n++} END{printf "%d %d",n+0,s+0}')
  printf '{"temp":{"tmp_kb":%s,"var_tmp_kb":%s,"old_files":%s,"old_bytes":%s}}\n' "${t:-0}" "${v:-0}" "${o% *}" "${o#* }" > "$VB_RESULT_DIR/temp.json"
  cat "$VB_RESULT_DIR/temp.json"
check: test -s "$VB_RESULT_DIR/temp.json"
undo: none

## Step 4: Old logs
kind: audit
risk: safe
ask: I will measure old rotated logs (older than 30 days) and the system journal. Nothing changes.
run:
  o=$(find /var/log -xdev -type f -not -path "/var/log/vectobots/*" -mtime +30 \( -name "*.gz" -o -name "*.old" -o -name "*.[0-9]" \) -printf '%s\n' 2>/dev/null | awk '{s+=$1;n++} END{printf "%d %d",n+0,s+0}')
  j=$(journalctl --disk-usage 2>/dev/null | grep -o '[0-9.]*[KMGT]' | head -1)
  printf '{"logs":{"old_files":%s,"old_bytes":%s,"journal":"%s"}}\n' "${o% *}" "${o#* }" "${j:-unknown}" > "$VB_RESULT_DIR/logs.json"
  cat "$VB_RESULT_DIR/logs.json"
check: test -s "$VB_RESULT_DIR/logs.json"
undo: none

## Step 5: Package downloads
kind: audit
risk: safe
ask: I will measure the old package downloads the system keeps. Nothing changes.
run:
  k=$(du -sk /var/cache/apt/archives 2>/dev/null | cut -f1)
  printf '{"apt_cache":{"kb":%s}}\n' "${k:-0}" > "$VB_RESULT_DIR/apt-cache.json"
  cat "$VB_RESULT_DIR/apt-cache.json"
check: test -s "$VB_RESULT_DIR/apt-cache.json"
undo: none

## Step 6: Memory and CPU hogs
kind: audit
risk: safe
ask: I will look at memory use and which programs use the most. Nothing changes.
run:
  m=$(free -m | awk '/^Mem:/{printf "\"total_mb\":%s,\"used_mb\":%s,\"available_mb\":%s",$2,$3,$7}')
  p=$(ps -eo pid,pcpu,pmem,rss,comm --sort=-rss --no-headers | head -8 | awk 'BEGIN{f=1}{if(!f)printf ","; f=0; n=$5; gsub(/\\/,"",n); gsub(/"/,"",n); printf "{\"pid\":%s,\"cpu\":%s,\"mem_percent\":%s,\"rss_kb\":%s,\"name\":\"%s\"}",$1,$2,$3,$4,n}')
  l=$(cut -d' ' -f1-3 /proc/loadavg)
  printf '{"memory":{%s,"load":"%s","top":[%s]}}\n' "$m" "$l" "$p" > "$VB_RESULT_DIR/hogs.json"
  cat "$VB_RESULT_DIR/hogs.json"
check: test -s "$VB_RESULT_DIR/hogs.json"
undo: none

## Step 7: Pending updates
kind: audit
risk: safe
ask: I will count the updates waiting to be installed, using the list the system already has. Nothing changes.
run:
  all=$(apt-get -s -o Debug::NoLocking=1 upgrade 2>/dev/null | grep -c '^Inst' || true)
  sec=$(apt-get -s -o Debug::NoLocking=1 upgrade 2>/dev/null | grep '^Inst' | grep -c -i security || true)
  printf '{"updates":{"waiting":%s,"security":%s}}\n' "${all:-0}" "${sec:-0}" > "$VB_RESULT_DIR/updates.json"
  cat "$VB_RESULT_DIR/updates.json"
check: test -s "$VB_RESULT_DIR/updates.json"
undo: none

## Step 8: Backup age
kind: audit
risk: safe
ask: I will look at when the newest nightly backup was made. Nothing changes.
run:
  f=$(ls -1t /var/backups/vectobots/data-*.tar.gz 2>/dev/null | head -1 || true)
  if [ -n "$f" ]; then
    age=$(( ( $(date +%s) - $(stat -c %Y "$f") ) / 3600 ))
    kb=$(( $(stat -c %s "$f") / 1024 ))
    printf '{"backup":{"found":true,"age_hours":%s,"size_kb":%s}}\n' "$age" "$kb" > "$VB_RESULT_DIR/backup.json"
  else
    printf '{"backup":{"found":false}}\n' > "$VB_RESULT_DIR/backup.json"
  fi
  cat "$VB_RESULT_DIR/backup.json"
check: test -s "$VB_RESULT_DIR/backup.json"
undo: none

## Step 9: Put the report together
kind: audit
risk: safe
ask: I will put the results of steps 1 to 8 into one short report and add up how much a cleanup could free. Nothing changes.
run:
  num() { grep -o "\"$2\":[0-9]*" "$VB_RESULT_DIR/$1.json" 2>/dev/null | head -1 | cut -d: -f2; }
  a=$(num temp old_bytes)
  b=$(num logs old_bytes)
  c=$(num apt-cache kb)
  freed=$(( (${a:-0} + ${b:-0}) / 1024 + ${c:-0} ))
  {
    printf '{"checked_at":"%s","can_free_kb":%s,"parts":[' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$freed"
    sep=
    for f in disk big-files temp logs apt-cache hogs updates backup; do
      if [ -s "$VB_RESULT_DIR/$f.json" ]; then
        printf '%s' "$sep"
        tr -d '\n' < "$VB_RESULT_DIR/$f.json"
        sep=,
      fi
    done
    printf ']}\n'
  } > "$VB_RESULT_DIR/report.json"
  cat "$VB_RESULT_DIR/report.json"
check: test -s "$VB_RESULT_DIR/report.json"
undo: none

## Step 10: Clear old temp files
kind: cleanup
risk: needs-ok
ask: I will delete files in the temp folders that nobody has changed for 7 days. Deleted files do not come back.
run:
  find /tmp -xdev -type f -mtime +7 -delete
  find /var/tmp -xdev -type f -mtime +7 -delete
check: test -d /tmp
undo: none

## Step 11: Trim old logs
kind: cleanup
risk: needs-ok
ask: I will delete old rotated log files (older than 30 days) and trim the system journal to 30 days. Deleted files do not come back.
run:
  find /var/log -xdev -type f -not -path "/var/log/vectobots/*" -mtime +30 \( -name "*.gz" -o -name "*.old" -o -name "*.[0-9]" \) -delete
  journalctl --vacuum-time=30d
check: test -d /var/log
undo: none

## Step 12: Clean package downloads
kind: cleanup
risk: needs-ok
ask: I will delete the old package files the system keeps after installing. They download again if ever needed. Deleted files do not come back.
run:
  apt-get clean
check: test -d /var/cache/apt/archives
undo: none
