---
name: Memory
version: 1.1
needs: Any server that runs VectoBots, 50 MB free disk
time: about 1 minute (estimate)
disk: about 1 MB a month of notes (estimate)
cost: $0 a month
upkeep: a tidy-up every few months
level: free
---
Gives your Bots a notes folder of plain text files, so they remember things next time. The files stay small and stay yours, and you can open the folder in Obsidian. Every step runs as the VectoBots user, never as the server's main account, so nothing outside the notes folder can be touched through it. Undo removes the folder only if it is empty: your notes are kept until you delete them yourself. All numbers here are estimates until measured.

## Step 1: Make the notes folder
risk: safe
ask: I will make a notes folder inside your VectoBots data folder. I do it as the VectoBots user.
run:
  test -d /home/superbot/data || { echo "Start VectoBots once first, so its data folder exists." >&2; exit 1; }
  runuser -u superbot -- mkdir -p -m 0750 /home/superbot/data/vault
check: test -d /home/superbot/data/vault
undo:
  if ! runuser -u superbot -- rmdir /home/superbot/data/vault 2>/dev/null; then
    echo "Your notes are still in the folder, so I left it. They are yours to delete."
  fi

## Step 2: Add a welcome note
risk: safe
ask: I will add one short note that explains the folder. If you already have one, I leave it alone. I write it as the VectoBots user.
run:
  runuser -u superbot -- sh -c 'F=/home/superbot/data/vault/Welcome.md; test -e "$F" || printf "%s\n" "# Welcome" "" "Your Bots keep plain text notes in this folder. They stay small and they stay yours." > "$F"'
check: test -s /home/superbot/data/vault/Welcome.md
undo:
  runuser -u superbot -- sh -c 'F=/home/superbot/data/vault/Welcome.md; if printf "%s\n" "# Welcome" "" "Your Bots keep plain text notes in this folder. They stay small and they stay yours." | cmp -s - "$F"; then rm -f "$F"; fi'

## Step 3: Check it works
risk: safe
ask: I will check that the notes folder belongs to VectoBots and can be written to.
run:
  runuser -u superbot -- ls -ld /home/superbot/data/vault
  runuser -u superbot -- du -sk /home/superbot/data/vault
check: test "$(stat -c %U /home/superbot/data/vault)" = superbot
undo: none
