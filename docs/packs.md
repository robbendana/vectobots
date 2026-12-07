# Setup packs and `packrun` (developer notes)

A pack is one Markdown file that says how to set up one thing on the user's server. `packrun`
is the small root program that runs the shipped packs, one fixed step at a time. The app never
gets admin rights itself. It asks `packrun` through one narrow `sudoers` file.

Plans: `setup-packs` (the format and the safety rules) and `setup-packs-admin-helper` (the
helper). This page is how it is built. All figures in the packs are estimates until measured on
a fresh server.

## Where things are

| What | Where |
|---|---|
| Pack format, checker | `packrun/src/pack.rs` |
| Protected list, cleanup rules | `packrun/src/protect.rs` |
| The helper's rules (order, lock, codes, backups, timers, log) | `packrun/src/engine.rs` |
| Runs the fixed text (cleared environment, time limit) | `packrun/src/runner.rs` |
| The `sudoers` text | `packrun/src/sudoers.rs` |
| What the app calls (through `sudo`) | `packrun/src/client.rs`, `server/src/packs.rs` |
| The packs | `deploy/packs/*.md` (compiled into the binary with `include_str!`) |
| Installer | `deploy/install-packrun.sh` |

The packs are compiled into the root-owned binary. That binary is the one trusted thing: there
is no separate hash list, and nobody can edit a pack on the server.

## The five packs

| Pack | Level | What it does |
|---|---|---|
| `server-basics` | Free | Firewall (22, 80, 443 only; 22 is left closed when `/etc/vectobots/caddy.env` exists, i.e. a public install), login-guess guard (its own jail file `vectobots-ssh.local`; the installer's `vectobots-login` jail is never touched), automatic security updates, nightly backup keeping 7. Turning off password login is never automatic. |
| `memory-lite` | Free | The notes folder (`vault/` in the data folder). |
| `knowledge-work` | Free | Office, PDF and scan tools. The last step measures the disk really used. |
| `desktop` | Member | The desktop on the server. Wraps `deploy/install-computer.sh`. |
| `server-care` | Free | Read-only audit steps that write a JSON report, then three cleanup steps that ask every time. |

## The pack format

```
---
name: Server basics
version: 1.0
needs: Ubuntu 22.04 or 24.04, 1 GB memory, 3 GB free disk
time: about 8 minutes (estimate)
disk: about 150 MB plus backups (estimate)
cost: $0 a month
upkeep: none
level: free            (free or member)
---
Three plain sentences. Must say the numbers are estimates.

## Step 4: Close unused doors
risk: needs-ok         (safe, needs-ok or never-automatic)
kind: change           (optional: change, audit or cleanup)
ask: The sentence the person sees. Short and plain. It is translated.
backup: /etc/ufw/ufw.conf /etc/ufw/user.rules     (files copied first)
confirm-within: 5 minutes                          (lock-out guard)
time-limit: 30 minutes                             (default 10 minutes, at most 2 hours)
run:
  the exact commands (any number of lines)
check: a command that proves it worked
undo:
  the exact commands that put it back (or: none)
```

A field starts at the left edge. Indented lines belong to the field above. Commands run with
`bash` and `set -eu`. They see `VB_PACK`, `VB_STEP`, `VB_RESULT_DIR` (where an audit writes its
JSON), and `VB_BACKUP_DIR` (where the copies of the settings files are, for `undo`).

## How a step runs

1. The app shows the plan and, for a needs-ok step, the exact sentence and commands.
2. The person taps Allow. The app calls `sudo packrun approve <pack> <step> run` and gets a
   one-time code (12 letters and digits, valid 10 minutes, for that one step and action, stored
   only as a hash, used up by any try).
3. The app calls `sudo packrun <pack> <step> run` with the code on **stdin** (not in the
   arguments). Exit codes: 0 ok, 1 refused, 2 step failed, 3 check failed, 4 time limit.
   Standard output is what the step printed (audit steps print JSON). Standard error is one
   plain sentence for the person.
4. `packrun` checks everything again, copies the `backup:` files, runs the step, then runs its
   `check`. A failed run or check stops the pack. Undo is offered. It never carries on.
5. Steps with `confirm-within` start a transient timer first
   (`systemd-run --on-active=5min ... packrun autoundo <pack> <step>`). If the timer cannot start,
   nothing changes. `packrun confirm <pack> <step>` ("I can still connect") cancels it. The
   timer belongs to the system, so it works even if botd is down. The pack is held until the
   step is confirmed.

Other commands: `list`, `status <pack>` (JSON), `<pack> <step> check`, `<pack> <step> skip`,
`<pack> <step> undo` (always needs a code), `check-packs`, `sudoers <user>`.

## What `packrun` enforces itself

- **Root only.** It reads `/proc/self/status` and refuses unless real and effective user are 0.
- **Never command text.** Arguments are a fixed shape: pack id (`a-z 0-9 -`), step number,
  action. Anything else is refused. The command text comes only from the compiled-in pack.
- **One step at a time.** A lock file (`flock`). A second call is refused.
- **Steps in order.** A step runs only when every earlier step is done or skipped. A step waiting
  for confirmation holds the pack. Undo goes from the last step back. Audit and cleanup steps
  (`kind: audit` and `kind: cleanup`) are repeatable and sit outside the order.
- **Never-automatic steps** are refused for `run`, `undo` and `approve`. The person does them;
  `check` then confirms.
- **Supported systems only.** `/etc/os-release` must say Ubuntu 22.04 or 24.04.
- **Cleared environment.** `env_clear`, fixed `PATH`, working folder `/`, no secrets passed.
- **Time limit** per step; the whole process group is killed.
- **Backups** of each `backup:` file to `/var/lib/vectobots/pack-backups/<pack>/<step>/`
  before a step changes anything. A retry keeps the first (untouched) copy.
- **Approval codes** for needs-ok steps and for every undo.
- **A log**, plain text, `/var/log/vectobots/packs.log`: every action, result and approval.
- **Checks again at run time.** Every action parses and checks the pack again. A pack that fails
  its own rules does not run.
- **No root writes into app-owned folders.** The checker refuses any step (run, undo or check)
  where root writes, chowns, chmods, installs or redirects into `/home` or `/var/lib/vectobots`,
  or into a variable that points there. The app user can swap any name in those folders for a
  link, and root's `chown` or `>` follows it. Such work runs as the app user:
  `runuser -u superbot -- ...` (one command per line, nothing chained to it). `memory-lite` does.
  Tests: unit tests in `packrun/src/pack.rs` and `packrun/tests/symlink.rs`, which plants a real
  link and shows root's old way follows it and the shipped steps do not.

## What this does NOT protect against (read this)

**Approval codes cannot stop a Bot.** Bots run as the same operating-system user as the app
(`superbot`). Anything the app may run through `sudo`, a Bot can run too, including asking for
an approval code itself and then using it. The codes stop an old or copied request from being
replayed. They are not a wall between a Bot and the server. What a Bot still cannot do through
`packrun`: run text that is not in a shipped pack, run steps out of order, run a never-automatic
step (the sudoers file does not list them), or pass an argument. What it can do is run any
shipped step, including the firewall, `apt` installs and the cleanup steps. The real fix is to
run Bots as their own operating-system user. Until then:

- `deploy/install-packrun.sh` installs the program but does **not** write the sudoers file unless
  it gets `--allow-same-user-sudoers`. Without the flag the packs stay switched off.
- The installer refuses to copy a program, a folder or a Desktop installer file that is not owned
  by root or that group or others can write to, because root is about to run it.
- The `desktop` pack runs `install-computer.sh` as root. That script downloads and runs other
  installers (apt sources, a browser signing key, release binaries, and `rustup` through
  `sh` when `cargo` is missing). The pack says so in its `ask`. It is a person's explicit Allow,
  but it trusts those downloads. Not fixed here: the script is not part of this piece.

### Protected list (cleanup steps)

`kind: cleanup` steps may only use a closed list of command shapes (`protect.rs`): `apt-get clean`,
`find` on `/tmp`, `/var/tmp` or old rotated logs in `/var/log` with `-xdev -type f -mtime +N
-delete`, `journalctl --vacuum-time`, and read-only `du`/`df`. Any other line is refused, and so
is any path in the protected list: VectoBots data and database, the Vault and credstore, notes
and Library, backups, the app (`/opt/superbot`), `/home`, system folders. This is checked when the
pack is checked (build and test) and again before the step runs. At run time the helper also
resolves the target folders and refuses one that is a link into a protected place.

Audit steps (`kind: audit`) are held to read-only commands and may only write under
`$VB_RESULT_DIR`.

These static checks are guard rails for pack authors. The real limit is that packs are fixed
text, reviewed by people, compiled into a root-owned program.

## Adding a pack

1. Write `deploy/packs/<id>.md`. The id is the file name, lower case with dashes.
2. Add it to `PACKS` in `packrun/src/lib.rs` (one line, `include_str!`).
3. `cargo test -p packrun`. The checker tells you in plain sentences what is wrong. A new pack is
   covered by the "every shipped pack passes" test and the `bash -n` syntax test.
4. Every step needs: `risk`, `ask`, `undo` (or `none`), and `run` + `check` unless it is
   never-automatic. Anything that changes a settings file under `/etc` needs a `backup:` line.
   Anything that touches the firewall or login needs `risk: needs-ok` and `confirm-within`.
   Anything inside `/home` or the data folders runs as the app user (`runuser -u superbot --`),
   never as root. The checker refuses it otherwise.
5. Reinstall: `deploy/install-packrun.sh --allow-same-user-sudoers` writes the `sudoers` file
   again from the packs (see "What this does NOT protect against").

## The sudoers file

`packrun sudoers <user>` prints it. It lists every exact command (for example
`/opt/superbot/bin/packrun server-basics 4 run`) as one `Cmnd_Alias` and grants it with one line:
`superbot ALL=(root) NOPASSWD: VECTOBOTS_PACKS`. No wildcards, so no extra argument can ride
along. (Sudo's regex arguments need version 1.9.10; Ubuntu 22.04 has 1.9.9, so the file lists the
exact commands instead.) The `autoundo` command is not in the file: only the system timer, which
runs as root, calls it.

## Tests

```
cargo test -p packrun            # 86 tests: parser, checker, every refusal, the CLI, sudoers, a planted link
cargo test -p botd packs         # the wrapper, and every shipped pack passes the checker
```

`cargo test` builds the binary with `--features test-hooks` (a self dev-dependency). With the
feature, `VB_PACKRUN_TEST_ROOT=<dir>` moves every path under `<dir>`, skips the root check and
swaps the shell for a recorder. The feature is not on in `cargo build --release`, and the
installer refuses a build that contains the hook name.

Not covered by these tests: real firewall, real `apt`, real timers on a real server. See the
hand-over notes.

## Rules for the app side (later work)

- Call it with `server/src/packs.rs` (`pack_plan`, `helper().approve`, `helper().step`).
- A route that starts a pack must say who may call it and have a test with a Bot's token
  (a Bot may never start a pack: it is the person's Allow tap).
- Never pass command text, a path or a pack from outside. Only ids from `packs::list()`.
