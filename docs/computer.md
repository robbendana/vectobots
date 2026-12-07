# Computer: each Bot's screen

Each Bot gets its own screen on the server, with a real browser. You can watch it live in the web app and take over.

## How it works

- **Screen:** a virtual display (Xvfb) with a desktop and its own D-Bus session. `botd` starts it on a Bot's first task and stops it after `SCREEN_IDLE_MINUTES` without use. Code: `server/src/screen.rs`.
- **Browser:** regular Google Chrome from Google's apt repository (updates with the system), driven by [agent-browser](https://github.com/vercel-labs/agent-browser). Each Bot has its own session and Chrome profile in `DATA_DIR/bots/<id>/browser`, so sign-ins persist. Chrome runs headed on the Bot's screen.
- **Shared sign-ins:** sign in once, on any Bot's screen, and every Bot is signed in. Each Bot keeps its own browser so they can work in parallel; botd copies sign-in cookies between them through `DATA_DIR/shared-logins.json` (owner-only; Bots are blocked from reading it). It saves a Bot's cookies after each task and when you give a screen back, and loads them into a Bot's browser before its next browser command and when you take control. Cookies only, so signing out in one Bot doesn't sign the others out. `SHARED_LOGINS=off` turns it off. Code: `server/src/shared_logins.rs`.
- **Desktop apps:** [agent-desktop](https://github.com/vercel-labs/agent-desktop) reads apps through the screen's accessibility bus.
- **Live view:** [voxl](https://github.com/tembo/voxl) streams each screen. `GET /api/bots/<id>/screen` returns `/screen/<port>/?token=...`. Open it with **Screen** in the chat header, **Watch** next to a working Bot, or the Computer row in the Bot's details. It opens beside the chat; the arrows button makes it big (almost the whole window), and the corners button uses the browser's full screen. Phones always get the big view.
- **Take control:** the pill under the screen says **Watching** and offers **Take control** (or click anywhere on the screen). Then you have the mouse and keyboard, the screen gets a blue edge, and the pill says **You're in control** with **Give back**. See "Who drives the screen" below.
- **Handoff:** Bots try saved logins, then 1Password, then the private login form first. Only when those can't work (a CAPTCHA, passkey, 2FA code, QR code, payment check), a Bot runs `botctl handoff "<what it needs>"`. You get a card with **Take control of the screen** and **Done**. The button opens the screen big with control already yours; **Give back** also answers the card with "Done". In Slack, the handoff message links to `APP_URL/#screen=<Bot id>`, which opens that screen big, so it works from a phone.
- **Desktop:** each screen looks and works like a laptop, so you can find things when you take control. `bot-desktop` (in `deploy/computer/desktop`) starts it: a wallpaper and folder icons (PCManFM), a taskbar at the bottom with a Start menu, Files, Web browser and Terminal buttons, open windows, a clock and Show desktop (lxpanel), and windows with minimize, maximize and close buttons (Openbox). Double-click a file to open it: text in Mousepad, pictures in GPicView, Word, Excel and PowerPoint files in LibreOffice, PDFs and web pages in the Bot's own Chrome. The taskbar has a Writer button; Calc and Impress are in Start > Office. Delete moves files to the Trash and asks first. "Web browser" opens a new tab in the Bot's Chrome, with its sign-ins. Each desktop keeps its settings and Trash in `DATA_DIR/bots/<id>/desktop`. Without `bot-desktop`, a screen gets plain Openbox and, if installed, the small `tint2` taskbar.
- **Bot folders:** each Bot has its own folder, `WORKSPACE_DIR/Bots/<name>`, with `Desktop`, `Downloads`, `Documents` and `Projects`. The file manager opens there, and the desktop has shortcuts to them and to the shared workspace. The browser saves downloads into the Bot's `Downloads` (`AGENT_BROWSER_DOWNLOAD_PATH`). The system prompt tells Bots to keep the folder tidy: clear out `Downloads` after a task, finished files in `Documents`, work in `Projects/<project>`. Renaming a Bot starts a new folder; move the old one's files over in the file manager.

## Who drives the screen

- `POST /api/bots/<id>/control` with `{"take": true}` or `{"take": false}`. Only the user can call it; Bots get 403.
- While you have control, the approval hook holds the Bot's screen commands (`agent-browser`, `agent-desktop`, `xdotool`, browser MCP tools) for up to 30 seconds, then turns them away with "keep doing work that doesn't need the screen". The Bot keeps working on files, email and research. When it needs the screen again it runs `botctl wait-screen`, which waits until you give it back (up to 9 minutes).
- After you give control back, the Bot's next screen command is turned away once with "take a fresh snapshot first, and redo a half-done form step", because the page it remembers may have changed. Snapshots, screenshots, and `get url` go through.
- Control is a lease. The open page renews it every 20 seconds. Closing the screen, switching Bots, or closing the tab gives control back. If the page just disappears, control goes back after 5 minutes.
- This needs the approval hook, so today it works on the Claude Code harness.

All tools are plain CLIs, so this works the same on every harness. The Bot's system prompt explains them.

At most `MAX_SCREENS` run at once. When all are in use, the least recently used screen of an idle Bot is stopped.

Screens are work surfaces, not security boundaries. All Bots run as one Linux user.

## Install

On Ubuntu 24.04 or later, as root:

```sh
deploy/install-computer.sh <user that runs botd>
```

Then add `AGENT_BROWSER_SKILLS_DIR=/opt/computer/share/agent-browser-skills` to botd's environment and restart it. It prints `Screens: on.`

The script also adds 4 GB of swap and earlyoom, which kills the biggest Chrome before the server runs out of memory.

## Proxy

The live view needs `/screen/<port>/` routed to that local voxl port. With Caddy:

```
@screen path_regexp screen ^/screen/(69[0-9][0-9])/
handle @screen {
	uri strip_prefix /screen/{re.screen.1}
	reverse_proxy 127.0.0.1:{re.screen.1}
}
```

Ports are `6800 + SCREEN_BASE + slot`: 6901, 6902, ... by default. voxl checks its own token, so the route needs no extra login.

## Toolkit

`deploy/computer/toolkit.sh` (run by `install-computer.sh`) installs what Bots need for everyday work, about 4 GB of disk and no memory until used:

- Documents and PDFs: LibreOffice, pandoc, poppler-utils, qpdf, ghostscript, ocrmypdf (English and Spanish).
- Python 3 with python-docx, openpyxl, python-pptx, pandas, matplotlib, reportlab, pypdf, Pillow, duckdb; csvkit; the DuckDB command line.
- Pictures, diagrams and slides: ImageMagick, Inkscape, Graphviz, Mermaid CLI, Marp CLI, Lucide icons (`/opt/computer/share/icons-lucide`), design fonts (Inter, Roboto, Open Sans, Lato, IBM Plex, Fira Code, JetBrains Mono, Carlito, Caladea).
- Audio and video: ffmpeg, yt-dlp, `transcribe` (faster-whisper, small model, CPU; about 1 GB of RAM while it runs).
- Code: Node.js LTS (in `/opt/node`), Playwright with Chromium, git, jq, sqlite3, ripgrep, zip, 7z.

Bots learn about these tools from one shared guide, `deploy/computer/toolbox.md` (installed to `/opt/computer/share/toolbox.md`, or `TOOLBOX_FILE`). botd reads it fresh for every task and adds it to every Bot's system prompt, new Bots included; edit that one file to change what they're told. `toolbox` lists each tool and whether it is installed.

`page-shot <file or URL>` saves full-page screenshots at 1280 and 390 px with Playwright's headless Chromium. Mermaid and Marp render with the Bots' Chrome through `bot-chrome`; botd sets `PUPPETEER_EXECUTABLE_PATH` and `CHROME_PATH` for them.

## Sizing

One Bot with Chrome open uses about 0.5 to 1 GB of RAM. The desktop adds about 130 MB per open screen. Streaming a busy screen uses about one CPU core. A 2 CPU, 8 GB server handles about 3 screens at once.

## Reply rules (BOT.md)

How Bots write to the user lives in `deploy/computer/BOT.md`. It is compiled into botd, so a Bot always has it. To try another version without a rebuild, point `BOT_FILE` at a file. botd reads it fresh for every task and puts it ahead of the House rules, which win on style. Codex fixes its instructions when a session starts, so after BOT.md changes each Codex Bot starts a fresh session at its next job.
