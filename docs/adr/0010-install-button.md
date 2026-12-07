# 0010: The Install button pulls approved updates from GitHub

Status: accepted (Nov 22 2026)

## Context
Installs were done by hand through a laptop session: get the commit, back up, copy a program over, restart, look. Every step needs the owner's typed OK, so the owner is also the bottleneck for every small fix.

## Decision
- The approval is the owner's **Merge** of a pull request into the protected `approved` branch (Rob chose this on Nov 22 2026). The Install tap in the app is only "now". Bots run as the app's user and can write the request file, so the tap in the app is not a lock; the branch is. The helper allows only a few installs a day.
- The app only asks. A separate root service, `botupdate`, does the install and reads the approved head from GitHub itself. A merge must add nothing to the reviewed commit.
- The build runs as its own build user with its own tools; root installs only its own copies, and refuses to install unless the programs folder and units are root-owned and not writable by others.
- The trial runs the new app in a trial mode that starts nothing but the database step and the health check.
- The never-install list is compiled in and checked three times (app, request reader, install).
- Build on the server, try on a copy of the data, back up, swap, check, roll back by itself. Backups are kept (last 3). The vault key is never moved.
- The GitHub token is read-only, encrypted with `systemd-creds`, and only the helper has it.

## Why not
- Building in GitHub Actions and downloading the program: more moving parts, a second place for secrets. Revisit if the server's builds get too slow.
- Auto-install: against the owner's standing rule.
- The helper inside the app: the app would need root, and a bug in the app could break its own repair.

## Consequences
The first install that has the button is still by hand (it brings `botupdate`). After that, updates are one tap. The helper's own units are not updated by an update; `deploy/update/setup.sh` can be run again.
