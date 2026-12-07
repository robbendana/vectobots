# Artifacts: showing visual work for approval

Bots make visual work: dashboards, landing pages, websites, Kanban boards, project plans, mockups, logos, documents, presentations. They show it to you in the **Review** page. You approve it, reject it, or ask for changes with a comment. The comment goes back to the Bot, which publishes a new version.

## What you see
- **Review** in the sidebar, with a number for what waits on you.
- A gallery: title, Bot, type, version, status. Filters: Waiting for you, Approved, All.
- A page for each artifact: a big preview, a Desktop and Phone switch (phone is a 390 px wide frame), "Open full screen", the list of versions with the Bot's notes and your comments, and the buttons Approve, Request changes (a comment is required) and Reject (a comment is optional).
- A card in the Bot's chat for every version, with "Open review".
- One item on **Waiting on you** for each artifact that waits for you. It closes when you decide.
- Link to one artifact: `#view=review&a=<id>`. Review has no menu item; it opens from the chat card, the waiting item and this link.
- For other pages: `GET /api/artifacts/{id}/v/{n}/preview` (user only) serves the preview picture (404 if none); the list and get JSON carry `preview` (true/false) and `thumb` (URL or null). In the web app, `MB.review.open(id)`, `MB.review.thumb(id)` and `MB.review.recent(n)` do this for any page, and the `reviewList` event says the list changed.

Only the newest version can be decided. A new version always starts as "waiting for you".

## What the Bot does
```
botctl artifact publish --file <path> --title "<title>" [--type dashboard] [--note "<what is in it>"] [--id <artifact id>] [--preview <png/jpg/webp>]
botctl artifact list
botctl artifact guide [type]
```
- `publish` reads the file from the Bot's working folder (same safety rules as `botctl share`: nothing outside the folder, no secrets). It returns at once. The decision arrives later as a new message, for example: *Rob requested changes on artifact 12 "Q4 dashboard" v2: show revenue per client. Make the changes and publish a new version with `botctl artifact publish --id 12 ...`*
- `--id` publishes a new version of the same artifact.
- `--preview <file>` adds a picture of the page (png, jpg or webp, at most 2 MB, same safe path rules as `--file`). The design guide says to make it with `page-shot page.html shot` and publish `--preview shot-1280.png`. The user sees it as the small picture on the Today page and in Library. Without it, image artifacts still get a picture; others show no picture.
- Formats for the visual kinds: html, svg, md, png, jpg, webp, gif. At most 5 MB. Kind `file` takes any file, up to 25 MB. Types: dashboard, landing-page, website, kanban, project-plan, mockup, logo, document, presentation, other.
- `guide` prints the design rules (`server/src/features/artifacts_guide.md`): one self-contained HTML file, Tailwind and Chart.js from a CDN, data embedded as JSON, works at 1280 px and 390 px, and notes for each type.
- To keep a data dashboard fresh, a routine rebuilds the file and publishes a new version with the same `--id`.

## One review system: kinds, states, files (A3)
Every result is reviewed with the same four tools: Comment, Approve, Ask for changes, Reject. The server side is `review()` in `server/src/features/artifacts.rs`; the decide route and a future `POST /api/jobs/{id}/review` both call it.

**Kind.** `file` (found in the Library), `page`, `design`, `dashboard`, `whiteboard` (in Boards). A new artifact gets its kind from `--kind`, or from its old `type`: dashboard -> dashboard; mockup, logo, landing-page, website -> design; kanban, project-plan -> page; document, presentation, other -> file (a bare `other` HTML file -> page). Old rows were filled the same way. `type` is kept as before. A new version keeps the kind.

**State** (JSON `state`): `review` (stored `pending`), `approved`, `changes`, `rejected`. `status` still carries the stored word.

**Hand in a file.** `botctl hand-in <file> [--title] [--note] [--id N] [--job J] [--project P]` is `botctl artifact publish --kind file`. Any file type, 25 MB at most (the visual kinds keep 5 MB and the format list). Pictures, html, svg and md must really be what they say. Only these are shown in the page: html, svg, md, png, jpg, webp, gif (as before) and plain text (txt, log, csv, tsv, json, shown as `text/plain`). PDF, Office files and everything else are sent only with `Content-Disposition: attachment`, the CSP header and `nosniff`. `--job` and `--project` are stored as given; a job id is checked only if a `jobs` table exists.

**Checked.** The server measures facts when a version is published and stores them per version as `[{ "ok": true, "text": "..." }]`. Rules (counts and sizes only; never text from the file, the title or the Bot's note):
- 0 bytes: `ok:false` "the file is 0 bytes".
- Wrong bytes for the extension (png, jpg, gif, webp, pdf, svg, docx/xlsx/pptx/odt/ods/odp/epub/zip, old doc/xls/ppt): `ok:false` "the file isn't really a .docx". Otherwise "opens fine".
- Size: "36 bytes", "2.0 KB", "1.5 MB".
- Text (html, svg, md, txt, log, csv, tsv, json, xml): not readable as text is `ok:false`; else lines and words ("1,280 words").
- html and md: number of links (counted, never fetched).
- png, jpg, gif, webp: pixel size, "1600 x 900".
- pdf: page count from the `/Type /Page` objects, best effort (left out when none are found).

**List JSON** (`GET /api/artifacts`): the old fields plus `state`, `kind`, `version`, `versions` (how many), `openComments` (0 until comments exist), `jobId`, `projectId`, `checked` (of the newest version). `GET /api/artifacts/{id}` keeps `versions` as the full list (each with its own `checked`) and adds `versionCount`. Filters: `state=review|approved|changes|rejected`, `kind=`, `project=`, `job=`, `status=` (old), `bot=`, `trash=1`. `order=oldest` lists what waited longest first (the "To review" row).

**Verdicts, hold and Undo.** `review(app, result_id, action, text, comments)`: action `approve`, `changes`, `reject` (or `comment`, which answers 501 "comments come next"). `changes` takes the owner's draft `comments` (and a `view`); they go into the Bot's note as "- <text>" lines. The state changes at once, but the note to the Bot is held 10 seconds (setting `artifact_note_delay_ms`). `POST /api/artifacts/{id}/undo` (user only) takes the verdict back if it is under 15 seconds old (setting `artifact_undo_ms`) and the note has not gone yet; the artifact is "waiting for you" again and the Bot is never told. Otherwise 409. A verdict still held when the server stops is delivered at the next start.

## Where things are stored
Files: `<DATA_DIR>/artifacts/<id>/v<n>.<ext>` (any extension of letters and digits for kind `file`), and the preview picture `v<n>-preview.<ext>`. Tables: `artifacts` and `artifact_versions` (additive migrations).

## Security model
Bot-made HTML is untrusted code. It must never run with the app's privileges.
1. **Server header.** Every artifact response (`GET /api/artifacts/{id}/v/{n}`) has `Content-Security-Policy: sandbox allow-scripts allow-popups allow-popups-to-escape-sandbox; default-src 'none'; ...`. The `sandbox` directive gives the page an empty origin, even when opened in its own tab, so it can't read the app, its cookies or its API. `connect-src 'none'` and `form-action 'none'` block network calls and forms. Scripts load only from cdn.tailwindcss.com, cdn.jsdelivr.net, cdnjs.cloudflare.com and unpkg.com. `frame-ancestors 'self'` allows only this app to frame it.
2. **Frame.** The web app shows it in `<iframe sandbox="allow-scripts allow-popups allow-popups-to-escape-sandbox">`, never with `allow-same-origin`, and never with `srcdoc`.
3. **Other headers.** `X-Content-Type-Options: nosniff`, `Cache-Control: private, no-store`, `Referrer-Policy: no-referrer`, and the content type is set from the stored format, never from the file.
4. **Who can call what.** Reading, listing, deciding and the content endpoint are for the user only. A Bot can only publish, and only add versions to its own artifacts.
5. **Preview picture.** Served by its own user-only route with the same CSP, `X-Content-Type-Options: nosniff`, the image type from the stored format, and `Cache-Control: private, max-age=300`. It is checked like any image (right bytes, at most 2 MB).
6. **Files.** Type and size are checked (images must start with the right bytes), so a file named `.png` can't be HTML. Images and SVG are shown inside a small page as a data URI, so they can't run scripts.

Known limits: a malicious page can still load images from any `https:` address (`img-src https:`), so it could send out what it already knows, but it knows nothing from the app. Markdown is drawn by a pinned `marked` script from cdn.jsdelivr.net; if that can't load, the plain text is shown.

## Delete, Undo and the Trash

- The user can delete a review item (button in the Review page's side panel, with an in-page confirm) or a Library file (trash icon on its row). A toast offers Undo. The Library has a quiet **Trash** link that lists both kinds with Restore and the date they are gone for good.
- API (user only; a Bot gets 403): `DELETE /api/artifacts/{id}`, `POST /api/artifacts/{id}/restore`, `DELETE /api/files/{id}`, `POST /api/files/{id}/restore`. `?trash=1` on the list routes shows only deleted items (with `deletedAt`, `purgeAt`). Deleted items are left out of normal lists and their content, preview and download routes return 404.
- Deleting an artifact closes its "Waiting on you" item, marks its chat card "Deleted", and does not message the Bot. Restoring re-opens the item only if the current version is still pending. Deciding on a deleted artifact gives 409. A Bot publishing with `--id` of a deleted artifact gets: "Rob deleted that artifact; publish a new one."
- After 30 days an hourly task removes the rows and the stored files. For Library files, bytes are removed only if they live inside the botd data folder; anything in a Bot's working folder is never deleted.

## Live dashboards and pages (Make)

A dashboard or page can stay live after it is approved. The page itself stays sandboxed
(`connect-src 'none'`, and images and media only from the page itself, so it can't send its data
out in a picture's address): it loads `/kit/live.js` and draws inside
`MB.live(function (data) { ... })`. The server keeps the newest data for each artifact
apart from the HTML (table `live_data`), and the web app hands it to the frame with
`postMessage` whenever a `liveData` event arrives. A new version is never made for new data.

Where the data comes from, cheapest first (table `live_feeds`):

| Mode | Command | Cost |
|------|---------|------|
| push | `botctl artifact data <id> --json/--file/--set` | none |
| script | `botctl artifact feed <id> --script "<cmd>" --every 15m` | none. The command must pass the same safety check and rules as the Bot's own commands, and then waits for the user's OK on a card that shows it. botd runs it in the workspace, without server secrets, 60 s limit; its JSON output is the data. A changed command asks again |
| costs | `botctl artifact feed <id> --costs` | none. the app's own spending, refreshed after each task |
| bot | `botctl artifact feed <id> --bot "<what>" --every 1h --budget 1.00` | AI cost, counted per refresh and shown in Costs. Starts only after the user OKs the exact amount; a higher budget or a changed ask asks again. What was spent is kept across saves, and it pauses itself when the budget is spent. A refresh that never finishes is let go after 2 hours |

Each artifact can carry a job and project (`botctl artifact publish ... --job <id> --project <id>`).
Refresh cost is written to `usage` with that job id, and `GET /api/artifacts?job=<id>` returns
the job's results in the shape of the jobs contract (`docs/jobs-contract.md` on the rooms branch).

The Boards page (menu: Boards, code id `make`) lists the boards with live tiles and opens a
short form ("New board") that asks a Bot to build a Design or a Dashboard. Today shows the three
newest live tiles. A third "New board" kind, Whiteboard, asks a Bot for a diagram (see below).

## Whiteboard (kind `whiteboard`)
A diagram a Bot draws as a small JSON **scene** (`server/src/features/artifacts_board.rs`). The owner can comment with pins like on any board, and can edit it by hand. Every save is a new version.
- **Scene** (`v` 1): `dir` `down` (default) or `right`; `nodes` `[{ id, type: box|diamond|note|text, text, status: none|done|waiting|problem, x?, y?, w?, h? }]`; `edges` `[{ id?, from, to, text? }]`. Ids are 1 to 40 of `A-Za-z0-9_-` and unique; an arrow points at two different existing ids. Text is 200 characters at most (trimmed); x, y within 100000; w, h 24 to 800; x and y come together. Limits: 60 shapes, 120 arrows, 256 KB. Unknown fields are refused with a plain error; over a limit the Bot is told to split it into two boards. Shapes with no x, y are placed by the app.
- **Publish:** `botctl artifact publish --kind whiteboard --file flow.json --title "..."` (or `--type whiteboard`; `--id N` for a new version). The file must be `.json` for a whiteboard; the server validates it and stores a small HTML page (`scene_page`: the scene in a `<script type="application/json" id="scene">` with every `<` written as `\u003c`, then `/kit/whiteboard-1.js`), so pins, versions and the four buttons work with no special case. `botctl artifact template whiteboard` and `botctl artifact guide whiteboard` help the Bot.
- **Routes.** `GET /api/artifacts/{id}/whiteboard` (user only): `{ id, version, botId, title, status, scene }`. `POST /api/artifacts/{id}/whiteboard` (user only) `{ scene, baseVersion, force? }`: a new version by the maker Bot, note "Edited by you", status back to pending (waiting for a verdict, never approved), archive mark unchanged, and ONE line in the maker Bot's chat ("... edited the whiteboard ...: 2 moved, 1 renamed ..."). The line starts no run and is not queued for one, so the Bot does not see it unless it asks. To make this safe at no cost: when a Bot publishes a new version (`--id`) while the newest version is "Edited by you", the publish reply says so and tells it to read that version with `botctl artifact scene <id> --version N`, merge the changes and publish again; the guide tells the Bot to read the scene before it changes anything. If `baseVersion` is not the current version and `force` is not true: 409 `{ error, currentVersion }` and nothing is saved (the app asks "Keep mine as the newest" or "Drop mine"; Keep resends with `force: true`). A scene with no change makes no version (`changed: false`). A board of another kind: 400. `POST /api/artifact/scene` `{ from, id }` (Bot only, `botctl artifact scene <id>`): the newest scene of the Bot's own whiteboard as JSON; `--version N` reads an older version; another Bot's board or another kind is "not found". The server treats a whiteboard by `kind` only: `--type whiteboard` with another kind, or `--kind whiteboard` with another type, is refused.
- **Kit:** `/kit/whiteboard-1.js` (served like the other kit files, immutable, so the name carries the version).

## Board tools (same on every board)

Design, Dashboard and Whiteboard open in the same review frame with the same four buttons, in
this order: **Comment, Approve, Ask for changes, Reject**. A kind may add controls after them,
never remove or rename them.

- **Comment.** Press Comment, then tap a spot (or "Comment on the whole board"). A numbered pin
  in the owner's blue marks it; 500 characters at most. Drafts stay in the app until "Send N
  comments" (`POST /api/artifacts/{id}/comments` with `{version, view, comments:[{x,y,text}]}`),
  which sends them to the maker Bot as one note; or they go with Ask for changes (`decide` with
  `comments` and `view`). x and y are fractions of the frame box. Pins belong to a version and a
  view (desktop or phone); older versions' pins are grey and never moved. The Bot answers each
  with `botctl artifact reply <comment> "<answer>"` (60 words at most; only the maker Bot).
  Pins are drawn by the app over the frame. The board page never sees them.
- **Height.** `botctl artifact publish ... --height 2400 --phone-height 4200` gives the page's full
  height (200 to 20000). The frame is then drawn that tall with no scrolling inside, so a pin
  stays on its spot. Without it, the page scrolls inside the frame as before.
- **Reject.** An optional "why" (the note box). No run starts: the Bot reads it at its next task
  (the prompt lists boards rejected in the last 3 days). Any refresh stops at once. A rejected
  board leaves "Your boards"; the Rejected filter on the review list has **Restore**
  (`POST /api/artifacts/{id}/reopen`), which makes it ready to review again; its refresh stays
  paused until the owner resumes it.

## Library review (A3 web, spec 0.20)
- The Library's first row, "To review · n" (amber, oldest first), lists the file results waiting for the owner. It is `MB.review.queue()`, the same list the review page uses. Filters: To review, Approved, All (and Rejected, with Restore, when there are any), then kind, Bot and project.
- Opening a file result opens the Review page (same frame, same four buttons, same pins as a board). Text and .md are drawn by the app as a page, pictures at full size, any other kind as a card with Open and Download. Pins use view `p1`.
- Opened from "To review", the header says "1 of 3" with Previous and Next; after a verdict the next file slides in, after the last one "All reviewed". Keys on a laptop: A approve, C comment, H ask for changes, X reject, left/right arrows, Esc back to the Library. On a phone: swipe, and a 48 px bar at the bottom. An Undo toast stays 8 seconds.
- The "Checked" line is only the server's `checked` facts; the Bot's own note is beside it, marked as the Bot's words.
- For other pages: `MB.review.open(id, ids?)`, `files()`, `queue()`, `restore(id)`, `reload()`.

## Office files and PDFs as pages
PDF, Word (.docx) and PowerPoint (.pptx) open on the Boards review screen (Approve on top, one composer, Compare, Download and Delete in the menu), except inside a Library "To review" queue, which keeps the older page with "1 of N" and the keys. Excel, OpenDocument and epub keep the older page for now.
In the Library review, a PDF, .docx, .xlsx, .pptx, .odt, .ods, .odp or .epub is drawn as pages inside the same frame, so pins (`board_comments`, view `p<n>` per page, x/y as shares 0 to 1) and Approve / Ask for changes / Reject work on it. A pin sits on the page it was placed on; unsent pins can be on one page at a time.
- **Nothing is installed or bundled.** At start-up botd looks on `PATH` for `soffice`/`libreoffice`, `pdftoppm` (or `pdftocairo`), `pdftotext` and `pandoc`, and switches each conversion on only if its tool is there: PDF pages need poppler; Office files need LibreOffice and poppler; epub needs pandoc; "What changed" needs poppler's `pdftotext`. `GET /api/files/preview-support` (user only) says what is on (booleans, no paths). The start-up log has one line. `MEGABOTS_PREVIEW_TOOLS=off` (or a list such as `pdftoppm,pandoc`) limits the tools; the setting `preview_tools` = `off` turns it all off at run time.
- **Without a tool, or when a conversion fails** (bad file, 60 s timeout, over 50 MB): the frame shows "Can't preview this file. Open it or download it." with Open and Download (once), and the verdict buttons work as before. With no tools at all nothing changes from A3.
- **Safety.** The converter is a child process with a cleared environment, no network (`unshare -n`, or `-rn`, when it works here; else just no network flags), a 60 s wall-clock limit for all steps, memory (`ulimit -v`), CPU and output-size limits, and its own process group that is killed at the end. LibreOffice runs headless with a fresh throwaway profile with macros off and links never updated. The work happens in `<data_dir>/preview-tmp/`, deleted afterwards. A file must look like its type (a zip with an end record, or `%PDF-`) before any tool sees it. Office to PDF to PNG pages (`pdftoppm -scale-to 1300`, first 60 pages, each picture at most 1300 px on its long side); epub goes through `pandoc --sandbox` to one web page with its pictures inside and no raw HTML, shown in the sandboxed frame under the artifact CSP.
- **Routes** (user only, like the other artifact routes): `GET /api/artifacts/{id}/v/{n}/pages` (converts on first use; `{ state: "ready", kind: "pages" | "html", count }` or `{ state: "unavailable", reason }`), `.../pages/{k}.png`, `.../pages/page.html`, and `GET .../changes` (see below). They use the artifact id and version, since that is what the Library review opens, not the id of a chat file.
- **Cache:** `<data_dir>/preview-cache/<artifact>-<version>-<first 16 hex of the file's SHA-256>/` (page PNGs, `meta.json`, for Office files the converted `doc.pdf`, and `text.txt`). Never in a Bot's workspace. A failed conversion is remembered for 10 minutes. Folders unused for 30 days, and those of an artifact removed from the Trash, are deleted.
- **What changed:** for a version after the first, "Compare with the last version" in the menu shows the lines of text added and removed since the version before (text from `pdftotext` on the converted PDF; a line diff, at most 300 changes). It is about text only; a changed picture or layout is not listed.
