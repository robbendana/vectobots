# Updates: the Install button

One tap in the app installs a version that was approved on GitHub. It builds it, tries it on a copy of your data, backs up, installs, checks, and goes back by itself if anything is wrong.

## Who decides what (read this first)

- **The approval is the Merge on GitHub.** The coordinator opens a pull request from the signed-off commit into the `approved` branch. Its text carries the pictures and what is not included. The owner taps **Merge**. That is the approval. The Install tap in the app is then only "now".
- **The lock is the `approved` branch.** Whoever can move it decides what root installs after one tap. Before the one-time setup runs, protect it on GitHub: no direct push, no force push, no delete, a pull request required, only the owner can merge, no bypass for apps or admins, merge commits only (no squash). Never connect this repository to the app's own GitHub sign-in for VectoCode: that sign-in only refuses the default branch.
- **A Bot can ask, but only for what you already approved.** Bots run as the app's user, and that user can write the request file in the inbox. So the Install tap in the app is NOT a lock. The worst a Bot can do is install, at a bad moment, the version you already merged, or go back one version. The helper allows at most 4 installs or go-backs a day (`UPDATE_MAX_PER_DAY`). A Bot can use up those tries, and then Rob's own tap is refused until the next day; a go-back that has nothing to go back to does not count.

## How it works

Two programs, so the app never needs the power to replace itself.

- **`botd` (the app)** shows what is ready (Settings > Computer > Updates) and drops a small request file into the inbox. Bot tokens are refused by the app, but see above.
- **`botupdate` (the helper)** is its own service, running as root. It wakes when the inbox is not empty, does the work, and writes `status.json`, which the app shows. It checks everything again itself: it asks GitHub which version is approved and it refuses the never-install list.

## What an install does

1. **Locked down?** Before anything: the programs folder, its parent, `botupdate` and the other programs, the four units, the helper's folders and the backups folder must belong to root and not be writable by anyone else. If not, it stops and says so.
2. **Get it.** Fetches the `approved` branch two commits deep (read-only token). It must be exactly the version tapped. If the head is a merge, the merge must add nothing: its content must equal the content of the commit merged in (the reviewed one). The page shows that reviewed commit. The never-install list is checked on both ids.
3. **Build it** as a separate build user (`botbuild`) that nothing else uses, with its own Rust tools, in a folder only it owns, at the lowest priority and half the cores, with a clean environment (nothing from root). Then **root copies** the three programs (and the voice worker, straight from GitHub's copy) into its own folder. Everything after this uses only those copies.
4. **Try it on a copy.** Copies the databases (the safe SQLite way; the live app keeps running) and starts the new app on another port in **trial mode** (`BOTD_TRIAL=1`): it opens the data, runs its database step and answers the health check, and starts nothing else (no queued Bot work, no routines, no Slack, no screens). It gets only a few plain settings (time zone, default harness and provider, names, PATH) and an empty home folder. It must answer, say the right version, keep every row, and the data must stay sound. This proves the new app starts and the database step is safe. It does not prove the vault, the voice or a Bot run.
5. **Back up.** Stops the app, then saves the whole data folder (the database, the brain tables, `data/vault`, everything) as a private `.tar.gz`, plus the old programs, the old voice worker and a copy of the vault key file. The last 3 backups are kept (`UPDATE_KEEP`).
6. **Install.** Replaces `botctl`, `botupdate` and `botd` in the programs folder, and the voice worker where it already lives. The unit file and its drop-ins are never touched.
7. **Check.** Starts the app. It must answer, say it is the new version, and stay up for 20 seconds without restarting.

If the backup fails after the app was stopped, the old app is started again and checked. If step 6 or 7 fails, it puts the old programs and worker back and starts the old app. If even that does not start, it also puts the old data back (the current data is kept beside it as `data.failed-<time>`). If that fails too, the page says so plainly and where the backup is.

**Go back** puts the earlier programs back and keeps the data. It relies on the rule in AGENTS.md that database changes only add. It is offered for 7 days (`UPDATE_UNDO_DAYS`).

The page tells the true times: how long the last build took and how long the app was off, from `status.json`.

## What it never does

- Install by itself. The hourly check only looks.
- Install `ba1dbe3`, `b6ef886`, `bef7c3d`, `ca001ea`, `d9de24b` or `4904148`. The list is in `server/src/update.rs` and is checked in the app, in the request reader and again in the install (on the head and on the reviewed commit). It blocks those exact commits, not versions built on top of them.
- Run `deploy/install-memory.sh`, copy `deploy/botd.service`, change the unit's drop-ins, move or delete the vault key (if it is missing, nothing installs), or update the laptop helper.
- Change the voice's Python parts. If a version needs different ones (`deploy/speech/requirements.txt` changed), it refuses and says to set the voice up again first.

## A version's notes

A file `deploy/update-notes.json` in the commit says what is in the update, in plain words:

```json
{ "title": "Tidy pass and freeze fixes",
  "notes": ["Every screen tidied", "The phone no longer freezes"],
  "notIncluded": ["Voice calls", "The Today feed"] }
```

Without the file, the reviewed commit's title is shown.

## One-time setup on the server (needs the owner's OK)

1. Protect the `approved` branch on GitHub as above, and create it.
2. Create a **read-only** GitHub token (fine-grained, this repository only, Contents: read).
3. Install a version that contains `botupdate` (it ships next to `botd` and `botctl`; copy all three the first time).
4. As root: `sudo deploy/update/setup.sh`. It reads the app's user and folders from `botd`'s own unit, asks for the repository address and the token (stored encrypted with `systemd-creds`, never a plain file), creates the build user and its Rust tools, **locks down the programs folder** (root owns it, nobody else can write), makes the folders, and installs four small units with this server's settings in a drop-in. It also makes the voice folder (`SPEECH_DIR`, `/opt/kokoro` by default) root's, because root copies the worker in and out of it, and writes `ExecStart` for the helper from the programs folder it read. It does not touch `botd.service`.
5. In the app: Settings > Computer > Updates > Check now.

## Settings of the helper (environment of `botd-update.service`)

`UPDATE_DIR`, `UPDATE_REPO_URL` (no default), `UPDATE_REF` (default `approved`), `UPDATE_APP_USER`, `UPDATE_BUILD_USER`, `UPDATE_PATH`, `UPDATE_OWNER_UID`, `BIN_DIR`, `DATA_DIR`, `UPDATE_BACKUPS`, `SPEECH_DIR`, `VAULT_CRED` (`none` on a server without a vault), `UPDATE_KEEP`, `UPDATE_MAX_PER_DAY`, `UPDATE_UNDO_DAYS`, `UPDATE_TEST_PORT`, `UPDATE_MIN_FREE_MB`, `UPDATE_HEALTH_URL`, `UPDATE_HEALTH_SECS`, `UPDATE_STABLE_SECS`, `UPDATE_BUILD_MINUTES`.

## Logs and recovery

Every run writes `/var/lib/botd-update/logs/<time>.log`. `journalctl -u botd-update`. Backups: `/var/backups/botd/<time>-<version>/` (`data.tar.gz`, `bin/`, `speech/`, `vault.cred`, `manifest.json`). To restore by hand: stop `botd`, copy `bin/*` back to the programs folder, unpack `data.tar.gz` over a moved-aside data folder, start `botd`.

## Tests

`cargo test --bin botupdate` runs the whole flow for real with a local git folder as GitHub, a fake `cargo` and a fake `systemctl`: a good install, a failed build, a trial that loses rows, an app that will not start (automatic rollback), the data restore, go-back (and too old), the never-install list, a stale ask, a missing vault key, changed voice parts, the programs folder not locked down, the daily brake, a merge that adds nothing and one that adds something, the trial's settings, a hostile inbox, a run that died half way. `cargo test --test trial_mode` starts the real app and proves queued work and due routines do not run in trial mode (and do without it). `cargo test updates` covers the app's side. `E2E_ONLY=updates scripts/e2e.sh` covers the page.

The helper never writes as root inside a folder the app's user can write: the old data is moved aside and unpacked AS the app's user (root only feeds it the file). The voice folder is the opposite: it must be root's (checked before every install and go-back), and root copies the worker in and out of it.
