# Distribution: SuperBot (VectoBots & VectoCode)

**Track:** personal (single-owner self-hosted system)

## Packaging and delivery
- **Source of truth:** Private GitHub repository, with `main` always matching the verified clean baseline.
- **How updates reach the server:**
  1. Work is tested locally and verified green on GitHub Actions CI (`ubuntu-latest`).
  2. Owner explicitly approves pushing and testing on the server.
  3. Server builds a release binary (`BOTD_BUILD_COMMIT` embedded in `/healthz`), creates a fresh timestamped backup tarball in `/home/superbot/backups`, verifies on an isolated test copy, checks that no voice call or Bot run is active, and swaps binaries atomically with automatic rollback on health failure.
- **Client access:** Android Chrome PWA installed on phone and desktop web browser over private Tailscale HTTPS (`Caddy`), plus Windows `laptop-helper` paired via the app.

## Hosting and running cost
- **Runs on:** Single Ubuntu 24.04 server (2 CPU cores, 8 GB RAM, 96 GB disk with >=65 GB free disk floor enforced) behind Tailscale.
- **Monthly cost:** Existing server + Claude/ChatGPT/Google AI subscriptions + owner-capped pay-per-use API & Google Cloud voice (~9 cents per 10-min call), enforced by `all_limits`.
- **Backups:** Daily automated `botd-backup.timer` plus unique pre-install tarballs in `/home/superbot/backups` (never deleted).

## Feedback loop
- Issues and ideas noticed during daily use go directly into `docs/decisions.md` (Parking lot) or `docs/STATUS.md` (Noticed) and go through `change-request` before adding scope.

## Distribution tasks for the release plan

| Task | Release | Budget |
| --- | --- | --- |
| Reset `main`, add `/healthz` commit embed, and enable GitHub Actions CI | R0 | Included in R0 |
| Verify real voice calls on test copy before live swap approval | R1 | Included in R1 |
| Verify `bot-worker` Linux setup & test-copy upgrade script compatibility | R2 | Included in R2 |
| Update README/runbook for personal self-hosted deploy & rollback | R4 | Included in R4 |
