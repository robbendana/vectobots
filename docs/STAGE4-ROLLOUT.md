# Stage 4 Rollout Kit: 5-Minute Check & Live Switch

_Applies to: SuperBot (`VectoBots & VectoCode`) · Release baseline: `R0`–`R4` + Option 1 Pre-Launch Hardening · Mode: pure self-hosted, single-owner personal build (`saas` off)._

> **Hard safety rules before anything changes:**
> - **Never touch live `<live-service>:3000`** or `<live-bin-dir>` without the owner's explicit spoken or typed confirmation after Part 1 passes.
> - **Never delete backups** in `<backups-dir>`, never copy `deploy/botd.service` over the live unit/drop-ins, and never run `deploy/install-memory.sh` or `deploy/update/setup.sh`.
> - **Replace `<placeholders>` locally during execution.** Keep private hostnames, IPs, credentials, and emails out of git.

---

## Part 1 — Owner 5-Minute Guided Check (Isolated Test Copy `<test-url>`)

Sign in to your **isolated test copy** first (your live workspace on `<live-url>` stays completely untouched during this check):

1. **Voice v2 in English & Spanish (~2 min)**
   - Open any Bot -> tap **Call**.
   - Ask one question in **English** -> confirm quick single-brain answer (no filler loop).
   - **Interrupt mid-sentence** -> confirm speech stops immediately with zero leftover summary.
   - Ask one follow-up in **Spanish** -> confirm natural Spanish reply.
   - Ask Chief of Staff to take an external or paid action -> confirm the **approval card** appears in Today and **never approves by voice**.
2. **VectoCode Isolated Build & Deploy (~1 min)**
   - Open a scratch project in **VectoCode**.
   - Start a small edit -> confirm structured task brief, isolated worktree run, **Preview** render, and clean approval gate (cancel or approve only if intended for that test repo).
3. **Spanish UI & 390px Phone Layout (~1 min)**
   - Switch interface language to **Español** -> open Today, sidebar, and Bot chat.
   - Resize to phone width (or open on your phone): confirm clean margins, big tap targets, and zero cropped text.
   - Open **Settings**: confirm commercial **Plan / Seats / License** tabs are completely hidden.
4. **Data, Limits & Security Parity (~30 sec)**
   - Confirm test Bot chats/memories load cleanly and **Costs / Limits** render properly.
   - Sign-out / sign-in works with your password (and commercial claim recovery clutter stays off).

### Owner Decision Gate
- **If everything looks right:** Explicitly confirm **`G3` (accept R1–R4)** and **`G4` (go ahead with Part 2 live switch)**.
- **If anything feels off:** Stop before Part 2. Live stays untouched while we fix the test copy.

---

## Part 2 — Stage 4 Live Switch Checklist (Run ONLY After Explicit Owner `G3` + `G4` OK)

### 2.1 Pre-Flight & Reverse-Proxy Boundary Check
1. **Confirm a quiet window:** Zero active live voice calls and zero active Bot/VectoCode runs on `<live-url>`.
2. **Confirm disk headroom (`>= 65 GB` free):**
   - `df -h /home/superbot /opt/superbot`
   - _If temporary build caches (`<temp-build-dirs>` such as test-build `target/` directories or leftover `.bundle` files) temporarily push free space below `65 GB`, reclaim only those temporary build directories **with explicit owner confirmation** (never deleting `<backups-dir>` or `/var/backups/botd`) before or immediately after the swap to restore `>= 65 GB` free._
3. **Verify the Medium loopback trust boundary (self-hosted VPS posture):**
   - Confirm `botd.service` binds **loopback only** (`HOST=127.0.0.1`, `PORT=3000`).
   - Confirm encrypted **`auth_password`** systemd credential is loaded (`PASSWORD` set), so no unauthenticated loopback caller can act without credentials.
   - Confirm TLS + private network boundary (`tailscaled` + Caddy reverse proxy on `/etc/caddy/Caddyfile`) is healthy and `3000` is **not** exposed on public interfaces (`ss -tulpn | grep 3000`).
4. **Verify OS isolation (`bot-worker`):**
   - Confirm `id bot-worker` exists and `botd.service` can spawn under it.
   - Spot-check permissions: `bot-worker` cannot read `<data-dir>/passwords.sqlite`, `<data-dir>/keys`, `<credstore-dir>`, or `<backups-dir>`, while Bot workspaces remain writable.

### 2.2 Unique Pre-Swap Backups (Never Overwrite)
```bash
DATE_TAG="$(date -u +%Y%m%d-%H%M)"
mkdir -p <backups-dir>
# 1) Full data backup with unique timestamp
tar -czf "<backups-dir>/data-${DATE_TAG}-r4-preswap.tar.gz" -C <data-parent> data workspace
# 2) Preserve previous binary & web assets for instant rollback
mkdir -p "<opt-dir>/bin.bak-${DATE_TAG}"
cp -a <live-bin-dir>/* "<opt-dir>/bin.bak-${DATE_TAG}/"
```
Verify both backup archives/directories exist and are non-empty before stopping `botd`.

### 2.3 Binary & Web Build + Swap
```bash
cd <build-repo-dir>
git fetch origin && git checkout main && git pull --ff-only
BUILD_SHA="$(git rev-parse HEAD)"
CARGO_INCREMENTAL=0 cargo build --release -p botd
test -x target/release/botd && test -x target/release/botctl

sudo systemctl stop botd
sudo install -o root -g root -m 755 target/release/botd target/release/botctl -t <live-bin-dir>/
# Sync static web/ directory if service WEB_DIR points outside repo (preserve ownership)
sudo systemctl start botd
```

### 2.4 Immediate Post-Swap Smoke Verification
1. `/healthz` check: `curl -sf http://127.0.0.1:3000/healthz` -> `"ok": true` and `"commit"` matches `$BUILD_SHA`.
2. Commercial-off check: `/api/state` reports `"saas": false`; `/api/seats` and `/api/license` return `404`.
3. Cross-site defense check: unauthenticated/cross-site `POST /login` with `-H "Sec-Fetch-Site: cross-site"` returns `403`.
4. Voice readiness check: `/api/voice/v2/status` reports `"ready": true`.
5. Data integrity check: all 4 live Bots, message counts, memories, Vault access, GitHub links, and monthly spend limits match pre-swap counts, and `journalctl -u botd -n 100` shows zero errors or panics.

### 2.5 30-Minute Stability Watch
Check at **+5 min**, **+15 min**, and **+30 min**:
- `systemctl status botd`: same `MainPID`, `NRestarts=0`.
- Memory & disk: RSS stays well under server headroom; free disk stays `>= 65 GB`.
- Owner completes one real EN/ES test check against `<live-url>`.

### 2.6 Instant One-Command Rollback (Safe via Additive-Only SQLite)
If **anything** fails at 2.4 or 2.5:
```bash
sudo systemctl stop botd
sudo install -o root -g root -m 755 "<opt-dir>/bin.bak-${DATE_TAG}/botd" "<opt-dir>/bin.bak-${DATE_TAG}/botctl" -t <live-bin-dir>/
sudo systemctl start botd
curl -sf http://127.0.0.1:3000/healthz
```
Because every database migration from `R0`–`R4` is strictly additive (`CREATE TABLE IF NOT EXISTS` / `ADD COLUMN` only), the earlier binary starts cleanly on existing data without restore downtime unless explicitly requested.
