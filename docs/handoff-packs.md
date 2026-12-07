# Handoff: piece A, `packrun` and the five setup packs

Branch: `worktree-agent-a94161b2d05dd51c8` (built on the combined-install branch; the lead rebases
onto `claude/final-monday`). Developer notes: `docs/packs.md`.

## What is in it

- `packrun/` (new crate, std plus `sha2`): pack format parser and checker, protected list,
  the root helper's rules, the helper binary, sudoers generator, and a client for the app.
- `deploy/packs/`: `server-basics`, `memory-lite`, `knowledge-work`, `desktop`, `server-care`.
  They are compiled into the binary with `include_str!`.
- `deploy/install-packrun.sh`: root, idempotent installer.
- `server/src/packs.rs`: thin wrapper (`list()`, `check_all()`, `pack_plan(name)`, `paste_text()`,
  `helper()`), with a test that every shipped pack passes the checker.
- `docs/packs.md`, this file.

## Shared files touched (each is a few lines)

| File | Change |
|---|---|
| `Cargo.toml` | `members = ["server", "packrun"]` |
| `server/Cargo.toml` | `packrun = { path = "../packrun" }` |
| `server/src/main.rs` | `mod packs;` (one line) |
| `Cargo.lock` | new `packrun` entry (cargo wrote it; `sha2` was already locked) |

No change to `web/app.js`, `index.html`, `styles.css`, or any other shared file.

## Fixes after the Opus review of 083b8a3

| Review point | Result |
|---|---|
| Must 1: no root chown or write inside app-owned folders | Fixed. `memory-lite` runs every step as the app user (`runuser -u superbot --`). New checker rule refuses root writes under `/home` and `/var/lib/vectobots`. Real planted-link test. |
| Must 2: approval codes cannot stop a Bot | Not fixable here (same OS user). Documented plainly (below and in `docs/packs.md`). Installer refuses unowned or group/world-writable sources, and writes no sudoers file without `--allow-same-user-sudoers`. |
| Should 1: fail2ban jail and port 22 | Fixed. `server-basics` uses its own `vectobots-ssh.local`, leaves the installer's `vectobots-login` jail alone, and skips port 22 when `/etc/vectobots/caddy.env` exists. |
| Should 10: unused `Reply` and `Action` imports | Fixed (`server/src/packs.rs`). |
| Should 14: audit leaks file names | Fixed. The big-files audit skips `/root`, `/home` and `/var/lib/vectobots`. |
| Caddy admin API | Not mine (the installer's job). |

## Rules from the review request

- **Routes:** none added, so no route test. The wrapper adds no route. Later work that adds
  one must say who may call it and test with a Bot's token. A Bot must never start a pack: it is
  the person's Allow tap.
- **Database:** no change.
- **New words through `t()`:** no UI in this piece. The `ask:` lines in the packs are short,
  plain sentences, written to be translated. The app must pass them through `t()` when it shows them
  (they are the English source text). Messages the helper prints are English sentences for the
  app to map or show.
- **Can be left out:** yes. Remove `packrun` from `members`, delete `server/src/packs.rs`, the
  `mod packs;` line and the `packrun` dependency line. Nothing else refers to it. The helper is
  inert until `deploy/install-packrun.sh` is run by hand on a server.
- **Nothing takes a note or file without a yes:** `memory-lite` undo leaves any note the person
  touched (it removes the welcome note only when it is byte-for-byte unchanged, and the folder only
  when empty). Cleanup steps ask every time and say deleted files do not come back.
- **Money / accounts / DNS / installs on Rob's server:** none done. Nothing was run on the host
  except `cargo`. Real runs were in a throwaway Ubuntu 24.04 rootfs in `/tmp`.
- **Pictures at 412x915 and 1280x633:** none. There is no screen in this piece.

## What is NOT proven

- **Nothing was run on a real server.** All real runs were in an Ubuntu 24.04 chroot with no
  systemd and no firewall support in the kernel. Ubuntu 22.04 was never run (only the
  `/etc/os-release` check accepts it, in a unit test).
- **Not tested on a real server:** the firewall step (`ufw`, the `sshd -T` port lookup, enabling
  it), the 5-minute `systemd-run` safety timer firing and reverting on its own, `systemctl
  enable/restart fail2ban`, a real cron firing the nightly backup, `journalctl --vacuum-time`
  (the rootfs has no journal), the `desktop` pack (`install-computer.sh` through the helper), a
  real `fail2ban` ban, and a real lock-out/recovery. The timer and firewall logic is tested
  only through the recorder (order, 300 s timer started before the change, confirm cancels,
  unconfirmed reverts, a timer that cannot start changes nothing). A real failure of the
  timer start was seen in the chroot ("Nothing was changed").
- **Disk and time numbers are estimates.** `knowledge-work` has a step that measures the real
  disk used, but it was not run (it would install about 1 GB). The `desktop` pack says "About 6 GB with the
  Bots' tools (1.5 GB for the desktop alone)." because `install-computer.sh` also installs the Bots' toolkit. Fable chose this wording.
- **The static checks are guard rails, not a proof.** The checker looks for forbidden words and
  paths in shell text. The real limit is that packs are fixed, reviewed text inside a root-owned
  binary. Cleanup steps are the exception: they must match a closed list of command shapes.
- **No "remove one package the user picked"** cleanup step (the plan mentions it). It would need a
  step with an argument, which `packrun` refuses by design. Left out on purpose.
- **Audit JSON** is built with shell and `awk`. File names with control characters or a newline
  can break one fragment. Report text is escaped for quotes and backslashes only.
- **FOR FABLE AND ROB, READ THIS: approval codes cannot stop a Bot.** Bots run as the same
  operating-system user as the app (`superbot`). Whatever the app can run through `sudo`, a Bot
  can run too, and it can ask for its own approval code and use it. The codes only stop replay of
  an old or copied request. So once the sudoers file is installed, a Bot can run any shipped step
  (firewall change, `apt` installs, the cleanup steps, the desktop installer) without a person
  tapping Allow. What it still cannot do: run text outside the shipped steps, run steps out of
  order, run a never-automatic step, or pass arguments. The real fix is to run Bots as their own
  operating-system user. That is not in this piece. What this piece does about it:
  `deploy/install-packrun.sh` installs the program but writes NO sudoers file unless given
  `--allow-same-user-sudoers` (the help text says why), so the packs are off by default; it
  refuses a program, folder or Desktop-installer file that is not root-owned or that group or
  others can write to. Whoever turns the flag on is accepting this risk for that server.
- **The `desktop` pack trusts downloads, as root.** Step 2 runs `install-computer.sh`, which
  downloads and runs other installers (apt sources, a browser signing key, release binaries, and
  `rustup` piped into `sh` when `cargo` is missing). The pack's `ask` now says so in plain words,
  but the script itself is not mine to change here. It should pin and verify what it downloads.
- **The nightly backup runs as root over the app's data folder** (cron, `sqlite3 .backup`, `tar`).
  It only reads there and writes under `/var/backups/vectobots`, but it does not drop to the app
  user. Not changed.
- **The "no root writes into app folders" rule is a guard rail, not a proof.** The checker looks
  for write commands that name `/home` or `/var/lib/vectobots` (or a variable set to them) and
  insists on `runuser -u <user> --`. A shell trick it does not see would get past it. The shipped
  packs are reviewed text, and `packrun/tests/symlink.rs` plants a real link as proof for
  `memory-lite`. The test needs root, `runuser` and the `nobody` user, and prints "skipped"
  without them.
- **The sudoers file lists every command** (about 160 lines of arguments, one `Cmnd_Alias`, one
  grant line) instead of one wildcard line, because Ubuntu 22.04's sudo (1.9.9) has no regex
  arguments. It is rewritten by every run of the installer. If a pack is added and the installer is
  not rerun, the app cannot run the new pack (it fails closed).
- **Needs a person on a real server before shipping** (the plan's own condition): three runs on
  fresh Ubuntu 22.04 and 24.04 servers, including a deliberate "cannot connect" test of the
  firewall revert.

## How to check it yourself

```
cargo test -p packrun              # 86 tests (one needs root + runuser, else it says "skipped")
cargo test -p botd packs           # 3 tests (the wrapper)
cargo build --release -p packrun   # then deploy/install-packrun.sh --allow-same-user-sudoers as root on a test server (read the help text first)
```
