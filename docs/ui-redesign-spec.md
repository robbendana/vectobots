# MegaBots UI redesign spec (round 2, with the round 3 changes)

The product is now named VectoBots (see 0.18). This internal spec keeps the old name.

Date: 2026-11-16. Status: approved, ready to build. Scope: the web app in `web/`, plus two small
additions to the server's file list.

Round 1 of this spec was rated 7 out of 10. Round 2 goes further and was approved as a clickable
prototype. It is built in two steps:

- **Step one (this build):** the new look, Home, Waiting on you as a list with detail, the new
  take-control experience, and a place in the menu for Review.
- **Step two (later, not in this build):** live pictures of each Bot's screen, the All screens
  wall, and the timeline of the day. They need new server pieces. See Part 6.

**Round 3 (approved 2026-11-16) changes parts of this spec.** Part 0 lists those changes and wins
wherever it differs from Parts 1 to 7. Its reference is the prototype in `docs/ui-redesign/v3/` and
the pictures in `docs/ui-redesign/mockups-v3/`.

Where to look, in order of authority:

0. Part 0 of this text, then `docs/ui-redesign/v3/` for the screens Part 0 changes.

1. This text.
2. The prototype in `docs/ui-redesign/v2/` (open `index.html`; `proto.css` holds every value,
   `proto.js` the markup). Add `?s=<name>` for a screen and `&phone=1` for the phone layout.
3. The mockups in `docs/ui-redesign/mockups-v2/` (1280x800 and 390x844, made-up data).

`docs/ui-redesign/mock/` and `docs/ui-redesign/mockups/` are round 1 and are history only.

The prototype shows some step-two parts (screen thumbnails, the wall, the timeline) and a few
things that are not planned at all (Paste and Keys buttons, a cursor name tag, "Wake it up").
This text says what to build. When the prototype shows more than this text, leave it out.

Not in scope: the Bot's Ubuntu desktop, plugins, a light theme, replacing the browser's own
"Are you sure?" boxes, and the Review page itself (another branch builds it; see 5.8).

---

## Part 0. Round 3 changes (these win)

Rob approved round 3 on 2026-11-16: "Build Today now, Rooms next". The idea of round 3 is more
power through fewer things. Nothing a Bot can do is removed. Pages leave the menu, they do not
leave the app.

### 0.1 Three places

- The left column shows two page items, **Today** and **Library**, then the **Bots** block, then
  the footer (you and Settings). The tools group is gone from the column. Activity, Routines and
  Memory stay registered pages and are reached from the box (0.3), from Today, and from a Bot's
  About sheet (0.6).
- New optional `MB.view` option `nav: false`: the page is registered and opens by link, hash and
  the box, but has no item in the column or the phone bar. Activity, Routines and Memory set it.
  Review (other branch) will set it too.
- The search field in the column becomes an icon button in the brand row. It keeps the id
  `#search-btn` and opens the box.
- Bot rows are quiet: an idle Bot shows only its avatar and name (row height 38 px). The status
  line shows only while the Bot is working (its colour) or needs you (amber). No last-message
  time. The unread count stays.
- The footer shows spend only when the month's spend is at 80 % of the limit or more
  ("$144 of $180"). Otherwise it shows only the name and the Settings button.
- Phone bar: **Today, Bots, Library**. No More tab. Today's top bar on phone carries the search
  and Settings buttons.

### 0.2 Today (replaces Home in 5.2 and the Waiting page in 5.6)

Today is the page with id `waiting` (the id stays so links and tests keep working). Its title is
"Today". It lives in `web/features/waiting.js` and `waiting.css`. `features/home.js` and
`home.css` are deleted and removed from `WEB_FILES`. Layout `full`, one centred column, max width
720 px, 32 px gap between sections. Top to bottom:

1. **Greeting.** Mono eyebrow with the date and time, then "Good morning, <name>." (morning
   before 12, afternoon before 18, evening after). 32 px, weight 600.
2. **The box.** One 52 px field, "Ask for anything, or search", with "<main Bot> picks who" on
   the right (hidden on phone) and the send arrow. A click or a key press opens the box (0.3).
3. **Needs you.** Head: "Needs you", a mono "1 of N", previous and next buttons when N > 1.
   - **Order.** Items that block a Bot or another item first (`blocking`), then items with a
     deadline or expiry (soonest first), then money or job items (`moneyOrJob`), then oldest
     first.
   - **The card** (`.next.deck`, amber line, radius 16, padding 22 x 24): who (avatar 18 and
     name), the kind in amber mono caps, then on the right the time left when it expires, else
     "Unblocks <Bot>" in amber when `blocking` is set. Title 21 px. Then the content by kind:
     approval (the command or target in a mono block, the rule line, Approve as primary, Deny,
     and the server's extra options as quiet links), question and decision (the options as rows
     with key caps 1 to 9), handoff (one sentence and the amber "Take control"), login, deadline,
     alert, and artifact (0.5). The card uses the same answer calls the page uses today.
   - **Also needs you.** Under the card, a card of rows, one per other open item: avatar 22,
     title, a sub line "<Bot> · <kind>" plus "· Unblocks <Bot>" in amber, and for an approval
     the first line of the command in mono (the tests read it). On the right, quick buttons that
     answer in place: Approve and Deny for an approval, Take control for a handoff, Approve and
     Open for an artifact, Choose for anything with more than two options (it moves that item
     into the card). A click on the row itself moves the item into the card.
   - Keys on Today: J or right arrow next, K or left arrow previous, A approve, D deny, 1 to 9
     pick an option, Enter opens the item's chat.
   - **All clear.** With nothing open: the main Bot's avatar at 64 px with the bob motion,
     "All clear." at 26 px, and one sentence naming who is working.
4. **Teach line** (0.4), shown above the card right after an answer.
5. **Waiting on others** and **Parked**, each a closed disclosure row with its count. Opened,
   they show the existing rows and actions (Got it, Ask again, Reopen).
6. **Working now.** One row per working Bot: avatar with presence, name, the status line in the
   Bot's colour, a mono timer, and Watch (opens that chat with the screen).
7. **Earlier today.** The last five Activity lines in the feed style, with "Everything" on the
   right, which opens Activity. Hidden when the Activity module is missing.

`MB.waiting` keeps `data()`, `answer(item, k)`, `act(id, action)` and `open(item)`. The amber
count on the Today item in the column is the number of open items.

**Landing.** With no hash, open Today on a first visit (no stored time) and when the last visit
was more than two hours ago: Today is the home of the approved look. Back within two hours, open
the last chat. (The checks run as a returning owner; see `newPage` in `tests/e2e/helpers.js`.)

### 0.3 One box

The command bar, search, and "give a job" are one thing, called the box. Placeholder: "Ask for
anything, or search". Opened by Ctrl K or Cmd K, `#search-btn`, the field on Today, and
`MB.openPalette()`.

- With text typed, there is always a row "Tell <main Bot>: “<text>”" with the small line
  "<main Bot> picks who does it". Enter on it sends the text to the main Bot as a normal message
  and opens that chat. If the text starts with a Bot's name, the row reads "Tell <that Bot>: …".
- Where that row sits: first when the text is three words or more, or when nothing else matches.
  For one or two words that match a Bot, a place or an open item, the matches come first and the
  Tell row is last. A short word like "settings" must never start a run by accident.
- Then groups, filtered by the text: Needs you (open items; Enter shows the item on Today), Bots,
  Places (Today, Library, Everything that happened = Activity, Schedules = Routines, What your
  Bots know = Memory, Settings and its tabs), Do (New Bot and the registered commands).
- Up and down move, Enter opens, Esc closes. The foot says so in one quiet line (hidden on phone).

### 0.4 Teach by answering

After the owner approves an approval, a line appears above the card (and under the receipt in
chat): a green check, "Done.", the question "Always OK for <Bot> to <plain words>?", and two
buttons, "Yes, stop asking" and "Keep asking".

- "Yes" creates one enabled Allow rule through the existing `POST /api/rules`, scoped to that
  Bot and to the same kind and target as the approval just given, never wider.
- The server decides when teaching is safe, not the page. The approval card carries `teach`, one
  short plain sentence ("use “Calendar: respond to event”"), only when the rule's kind and target
  name exactly one thing the owner can picture. The page shows the line only when `teach` is
  there, and the question is "Always OK for <Bot> to <teach>?".
- In this build `teach` is set only for one connected tool (kind `connector_write`, target = that
  tool's exact name), for a command with a single action, when no rule of the owner's already
  speaks to it. It is never set for shell commands, pushes, deletes, deploys, websites, the
  desktop, or the always-ask kinds: there the server's target is a general word ("origin",
  "sudo"), so a rule would allow far more than the one answer. For those, "Approve all like this
  for this task" and "for 30 min" stay the way to move fast.
- "Keep asking" removes the line. The line also goes away with the next answer, after two
  minutes, and when the owner leaves the page.
- Settings: the Approval rules tab is titled "Rules". Its lead: "You teach your Bots by
  answering. When you say stop asking, it lands here in plain words." Rules made this way are
  ordinary rules (Edit, Delete, on and off). The always-ask kinds stay in their own card,
  "Always asks you first".

### 0.5 Things made for you (Review)

Review has no menu item. A waiting item of kind `artifact` shows on Today as a card: title, the
detail sentence, a small preview when `MB.review.thumb(artifactId)` gives a picture address, and
Approve, Ask for changes, and "Open it". "Open it" calls `MB.review.open(artifactId)`. When
`MB.review` is missing, the card shows only the title, the detail and "Open in chat". The Review
detail page keeps its layout from 5.8. Library shows a "Made for you" strip above Files when
`MB.review.recent()` exists (the other branch adds it).

### 0.6 Chat, About sheet, composer, Settings

- The Bot's name block in the chat top bar (`#bot-pill`) opens the Details panel. The separate
  Details icon button is hidden but keeps its id `#details-btn` and still works when called.
- The Details panel becomes one scrolling **About** sheet with no tabs, in this order: Its job
  (title, what it owns, Edit), On a schedule (the Bot's routines with switches, New), What it
  knows (the first three memory lines and "All N"), What you've taught it (the count of rules for
  this Bot, opens Settings > Rules), Runs on (harness and model, Change), Computer, then Hide and
  Delete as quiet buttons. `MB.detailsSection` keeps working: sections render in `order`, and
  `tab` is ignored.
- Composer: the model and effort selects stay (`#model-select`, `#effort-select`) and sit
  together in one quiet pill, "Opus · Medium" style, with a 1 px divider between them.
- The Bot's screen head has no All screens button. Paste and Keys were never built and stay out.
- Settings is redrawn in 0.9. Until 0.9 is built, it keeps its seven tabs and only the Approval
  rules tab changes its title and lead (0.4).

### 0.7 Not in this build

- The All screens wall and the day timeline (Part 6) are dropped, not postponed.
- Live pictures of each Bot's screen stay in step two.
- **Rooms** are the next phase and are not built here. See Part 8.

### 0.8 Work packages for round 3

Both run side by side after the review fixes are in.

- **T1. Shell** (`web/app.js`, `web/index.html`, `web/styles.css`, `web/features/polish.*`,
  `server/src/main.rs`, `tests/ui-shots.js`): 0.1, 0.3, 0.6, the landing rule, `nav: false`, and
  removing the home files.
- **T2. Today and Library** (`web/features/waiting.*`, `files.*`, `drafts.*`, plus one line each
  in `activity.js`, `routines.js`, `memory.js` for `nav: false`, and the tab title and lead in
  `rules.js`): 0.2, 0.4, 0.5, the draft and file cards from 5.3, and Library from 5.7 as a main
  page.

### 0.9 Settings (added 2026-11-16, after Rob's look)

Rob opened Settings in the round 3 prototype and found tabs with nothing to set. He was right.
Settings is now designed as a real screen. The prototype (`docs/ui-redesign/v3`, presets
`settings` and `set-*`) is the reference for wording and layout. Pictures are in
`docs/ui-redesign/mockups-v3` (`desktop-settings`, `desktop-set-*`, `phone-settings`,
`phone-set-ai`, `phone-set-safe`).

**Shape.** One overview and eight pages. On desktop a 200 px list sits on the left (Overview and
the eight names) and one 640 px column of cards on the right. On the phone the overview is the
index, and each page opens full width with a back arrow. No tabs.

**Overview is a health check.** One row per page. Each row says the current state in plain words
("Limit $180 a month, $41.20 used", "6 accounts, Slack needs you to sign in again") and turns
amber only when it needs Rob. A row opens its page. Nothing else is on the overview.

**Rules for every page.**
- A row is: a title, one plain sentence, and one control on the right (switch, picker, stepper or
  button). A change saves at once and answers with a short toast. No Save button.
- State is shown before controls. A page that only reports ("Signed in with your Claude
  subscription") is fine.
- A control appears only when the server can do what it says. Until then the row is left out, or
  it reports the state with no control. No dead switches.
- The box (0.3) finds every Settings row by its words ("backup", "limit", "quiet hours").

**The eight pages.**

| Page | What it holds | Server today |
|---|---|---|
| You | Name, time zone, language, quiet hours, "What every Bot knows about you" (house rules) | Yes: `/api/general`, `/api/house-rules`. Language is new. |
| AI accounts | Each AI and how it is signed in (subscription or key), "Add a key" inline, which AI, model and effort each Bot uses | Partly: a Bot's model and effort can change today. Keys from the web and sign-in state arrive with the AI providers work. |
| Spending | This month's spend against the limit, monthly limit, tell me at 80 %, what happens at the limit (pause or only warn), cap for one job, spend and cap per Bot | Partly: `/api/usage`, monthly limit, the 80 % and 100 % warnings. Pause at the limit, the job cap and per-Bot caps are new. |
| What Bots may do | "You taught them" (rules made by answering, each with Undo), "Always asks you first" (the kinds that can never be allowed), "Your own rules", "Try a command" | Yes: `/api/rules`, `/api/rules/preview`. |
| Connected accounts | Gmail, Calendar, Drive, Slack and so on: state, what the Bots may do there (read only, or read and write with asking), which Bots use it, Reconnect. | Saved logins only (`/api/logins`). The accounts arrive with connected accounts. |
| Notifications | Where (browser, Slack, email) and "Tell me when" (needs me, finished, failed, spending, morning brief) | Browser notifications and voice language exist. The rest is new. |
| Security and backups | Password, two-step sign-in, where you are signed in (with Sign out), "Pause all Bots", nightly backup, how long to keep, Back up now | No. All new. |
| Computer | Disk, the Bots' screens (restart), clean up, version | Yes: `/api/computer` and its two actions. |

The seven old tabs map like this: General and House rules become You, Rules becomes What Bots
may do, Usage becomes Spending, Logins moves under Connected accounts, Notifications and Computer
keep their names.

**Do not break.** Keep the `data-stab` attribute and the old tab ids (`general`, `house-rules`,
`rules`, `usage`, `notifications`, `computer`, `logins`) reachable, because the end-to-end tests
and `MB.settingsTab` callers use them. `MB.settingsTab` gains four optional fields: `page`
(`you`, `ai`, `spend`, `may`, `accounts`, `notify` or `computer`), `heading` (a title above the
section on its page), `words` (extra words the box searches) and `summary()` (the overview
sentence: a string, or `{ text, needs: true }` for amber, or a promise of either). A tab
registered without `page` shows on its own page at the end of the list.
`MB.openSettings("<tab id or page id>")` opens that page at that section, and the old ids land
on their new pages. A page with more than one section shows a quiet sub-row per extra section on
the overview, so every old tab id stays one click away.

**Build packages.**

- **S1. The frame and what works today** (built 2026-11-16; web only, no server change, goes
  into the new-look build): overview, You, Spending (limit and 80 % warning), What Bots may do, Notifications
  (browser only), Computer, Saved logins, and "Which AI each Bot uses" on AI accounts. Rows the
  server cannot back are left out.
- **S2. AI accounts** (with the AI providers work): sign-in state per AI, add and remove a key
  from the web. A key is typed once, stored by the server as a credential, and never shown again.
- **S3. Connected accounts** (with the connected accounts work): the account rows, levels, which
  Bots, Reconnect.
- **S4. Safety** (new server work): Pause all Bots, backups, change password, two-step sign-in,
  signed-in devices, pause at the limit, the job cap, per-Bot caps, Slack and email notices.

### 0.10 Work done (replaces the Activity feed; added 2026-11-16 after Rob used it)

Rob after real use: a line for every step is overwhelming and worth nothing to him. About a
hundred lines after very little work. What he wants is what each task cost. So the page stops
being a log and becomes a list of finished tasks with their cost. The steps are kept and shown
only on demand.

**A task** is one run of a Bot: it starts with a message (from the owner, a routine, another
Bot or a room) and ends finished, failed or stopped.

**Server** (`features/activity.rs`, additive only):
- `activity` gains two nullable columns, filled on the finish line from now on: `cost_usd REAL`
  and `ms INTEGER` (how long the run took). Old finish lines keep working: read the cost from
  the text (`Finished · $0.48`) when the column is empty.
- `GET /api/tasks?bot=&room=&failed=1&before=&limit=` returns, newest first:
  `{ items: [{ ref, botId, title, source, room, startedAt, finishedAt, ms, status, costUsd,
  plan, steps }], more, totals: { todayUsd, weekUsd, monthUsd, byBot: [{ botId, usd }],
  byRoom: [{ roomId, name, usd }] } }`.
  - `title` is what was asked, without the "Started:" style prefix, at most 140 characters.
  - `source` is `you`, `routine`, `bot`, `reply` or `room`. `room` is the room's name for room
    tasks.
  - `status` is `done`, `failed` or `running`. `plan` is true when the AI plan covered the run
    and no cost was reported. `steps` is the number of other activity lines of that Bot between
    the start and the finish.
  - Routine runs that found nothing new are grouped per routine and day into one item with
    `count` and the summed cost (`title`: the routine's line, `nothing: true`).
  - Totals come from the `usage` table (the owner's day, week starting Monday, and month, using
    the `offset` query value the usage page already sends). `byRoom` comes from the rooms
    module when it exists.
- `GET /api/tasks/{ref}/steps` returns the activity lines of that task, oldest first.
- `GET /api/activity` stays as it is (other code and tests use it).

**Page** (the view keeps its id `activity`; its title becomes "Work done"):
- Top: three figures, Today, This week, This month, then "By Bot" and "By room" as quiet rows
  with a small bar and the amount. No charts.
- Then the tasks, grouped by day. A day header has the date and the day's total on the right.
  A task is one row: time, the Bot's avatar, the title on one line, a quiet source ("Routine",
  the room's name), how long it took, and the cost on the right in the mono face. A covered run
  says "plan". A failed task has a red mark and its reason as the sub line. A running task shows
  the working dot and no cost.
- A row opens in place to show its steps (loaded on demand). Nothing else on the page shows
  steps.
- Filters: one Bot picker and "Only failed". The old kind filters go away.
- Lines that belong to no task (a Bot was created, a rule changed, a spending warning) sit behind
  one quiet link at the bottom, "Other changes", which opens the old feed.
- The "While you were away" strip stays.

**Today.** "Earlier today" lists today's last five finished tasks from `/api/tasks`, one row
each: the Bot, the title, the cost. No "Started" lines.

**Chat.** After a Bot finishes a task, the chat shows one quiet line under its last reply:
"Done in 2 min · $0.48" (or "· plan", or no amount when none was reported).

**The box and names.** The place is found by "work done", "activity", "cost" and "spend".

### 0.11 Fit and feel (added 2026-11-16 after Rob used the live app; corrected 2026-11-17)

Rob, after using the live app: it "feels too empty", the Bots in the left pane are "too small",
there is "lots of text", Library "could be more visual", it should be "more visual, less text",
and the Bots should move a little "so it feels more alive". Today is fine.

His real window, measured from his screenshots: a laptop at 150% display scaling, so the browser
gives the app about **1280 x 633 px** at device scale 1.5. (A 1920 px wide screenshot is not a
1920 px window. An earlier draft of this section got that wrong and proposed scaling the app up
on wide windows; that would have changed nothing for him and is dropped.) So the two sizes that
matter, and that every change is designed and checked at together, are **1280 x 633** and a
**390 x 844** phone. A change that only works at one of them is not done.

**1. Sized for a laptop.**
- No scaling tricks. The fixes are the left column and Bot rows (part 2), fewer words (part 3)
  and using the short window well.
- Chat message text is 15 px on the laptop and 16 px on the phone (was 14). Anything you tap is
  at least 36 px high on the laptop and 44 px on the phone.
- Pages use the width: Today, Settings pages, the room page and Costs are up to 880 px wide, chat
  messages up to 820 px. No large blank sides at 1280.
- The window is short. Today's date and greeting share one line, top bars are at most 48 px, and
  "All clear" is compact (about 150 px), so "Earlier today" shows without scrolling. A Settings page and a room page show their first control without scrolling. No
  fixed header is taller than 56 px. Dialogs, the box, the About sheet and menus fit 633 px and
  scroll inside themselves.

**2. Bots have presence.** (With many Bots the wall scrolls inside its own box on a laptop so Projects stay in view: see 0.14 part 3.)
- The left column is 300 px wide (was 248).
- A Bot row is always two lines: a 40 px face, the name at 15 px and weight 600 in the full
  text colour, and a second line at 13 px. The second line is what the Bot needs (amber),
  what it is doing (its colour), "You're driving" (blue), or, when idle, its job title in the
  quiet colour ("Chief of staff"). No job title: "Idle". Rows are about 60 px tall. The
  quiet one-line row is gone.
- Room rows match: the name at 15 px and a second line (needs you, paused, working, or
  "<Lead> leads").
- Today and Library in the menu are 15 px. The "Bots" and "Rooms" labels stay small caps.
- Phone: the Bots tab rows are 68 px with a 48 px face, the name at 16 px. Rows that need you
  sort to the top.

**3. Less to read.**
- No page shows a paragraph. Page leads are deleted, and so is any help sentence that only
  repeats its label. A Settings page shows zero or one sentence of help.
- Where a mistake would cost Rob, the sentence stays as a hint: an element with class `s-hint`,
  hidden, with a small "?" at the end of the row's label that opens it in place. One shared
  helper adds the "?" to any `s-hint`, so every module gets it by using the class. There is no
  page-wide switch. The state sentences on the Settings overview stay: they are data, not help.
- "Always asks you first" becomes one row of short chips (Sending, Posting, Paying, Going live,
  Pushing to main, Passwords and safety). The full sentences are hints.
- "What every Bot knows about you" shows four lines and an Edit button, not the whole text.
- The room page's rules paragraph sits behind a quiet "How rooms work" link.
- "All clear" keeps its two words and one short line: "Nothing needs you."
- A rule, a decision and a note stay full sentences. They are the content.

**4. Library is a grid.** (Built by the review gallery thread, which owns the Library files.)
- Tiles in a grid (`repeat(auto-fill, minmax(200px, 1fr))`), each with a 4:3 preview and two
  lines under it: the name, then the Bot's small face, its name and the day.
- The preview: the picture itself for images; the first lines of the text for text and
  Markdown files, small and faint; for everything else a large type mark on a tinted panel
  (documents blue, sheets green, PDFs red, other grey) with the file ending.
- A switch between grid and list, kept per browser. The grid is the default.
- "Made for you" stays a strip of previews above the files.

**5. Bots feel alive.** Small, slow, and never a distraction. CSS only (transform and opacity),
no timers, nothing shifts the layout, and all of it is off when the device asks for less motion.
- Blink: every Bot's eyes close for a moment every 4 to 7 seconds. Each Bot has its own rhythm
  (from its id), so they never blink together.
- Working: the face bobs gently and the eyes drift left and right, like reading. The pulsing dot
  stays.
- Needs you: the amber dot pulses once, then still. No hop: it pulls the eye from the work.
  Amber never loops; nagging is noise.
- You're driving: still. Just finished: one nod.
- Pointing at a Bot, or reaching it with the keyboard: it blinks once.
- Small faces (22 px and under, and faces stacked on a room) only blink.

**6. Steps fold in a chat.** The lines for a Bot's single steps in one task fold into one quiet
chip, "4 steps · $0.30", shut by default. Raw command text shows only when the chip is open. A
card that still needs an answer is never folded.

**7. Apps and Costs are their own places** (Rob approved 2026-11-17).
- "Work done" is called **Costs**. It sits in the left menu: Today, Library, Costs. The monthly
  limit and what is used sit at its top, moved from Settings.
- **Apps** (0.12) opens from an icon at the foot of the left column, beside the gear, as a window
  over the work on the laptop and a full screen on the phone.
- Settings has five pages: You, AI accounts, What Bots may do, Notifications, Computer.
- Phone: Costs, Apps and Settings are under Rob's picture at the top right. The tabs at the
  bottom stay Today, Bots, Library.
- For modules: a settings tab registered with page "accounts" is shown by `MB.openApps()`, not
  in Settings; `MB.openSettings("accounts")` opens Apps.

### 0.12 Apps (Connected accounts, redesigned 2026-11-17)

Rob: the connections screen "needs to be re-engineered; it doesn't look right". Today it is a
stack of tall cards and forms: each account with its sign-in, a folded "Who can use it", an
"Add an account" form, and the Google and Slack key forms with their steps, all on one long
page. The new page is a grid you can read at a glance. Built by the connected accounts thread,
which owns `web/features/accounts.js` and `.css`. No server change is needed.

**The place (Apps; see 0.11 part 7 for where it opens).**
- A grid of tiles: two columns from 700 px of page width, one column below (phone). A tile is
  64 px tall: the app's mark (40 px, rounded square), its name (15 px, 600), one quiet line, and
  the state at the right. The whole tile is one button.
- One tile per account, not per service. A Google account is one tile ("Google · Work") with
  the small marks of its services inside (Gmail, Calendar, Drive, Docs, Sheets, Slides), lit
  when connected and dim when not. Rob has several Google accounts; a tile per service would be
  six look-alike tiles for each. The sheet lists the services, each with its own state and
  "Connect". (Signing in to all of an account's services in one step would need a server
  change; that is the accounts thread's call.)
- The quiet line: the account it is signed in to ("rob@..."), or nothing. Never a sentence.
- The state: "Connected" in green text; a "Connect" button when it is not; "Needs setup" in
  amber when it cannot connect yet (Google or Slack without its app key, or the server not
  ready).
- Two groups with small labels: "Your apps" (added, connected first) and "More apps" (the rest
  of the catalogue). The last tile is "Add by address" for any other MCP server.
- "Connect" on a catalogue tile adds the app and starts the sign-in in one step. An app that
  takes a pasted key opens its sheet on the key field instead.
- One amber line at the top only when the server is not ready for accounts. No other text on
  the page. The sentence about access levels is a hint (class `s-hint`, see 0.11 part 3).

**The app's sheet** (a dialog on desktop, a full sheet on the phone; opens from a tile).
- Head: the mark, the name, the account and the state.
- "Who can use it": one row per Bot with its face and name, and four choices as one segmented
  control: Off, Read, Draft, Change. A last row, "New Bots". It saves on change. On the phone
  the four choices stay on one line under the name.
- Foot: "Sign in again", "Sign out", "Add another account" (asks for a label: Work, Personal),
  and "Remove" with the confirm drawn in place.
- Setup lives here, not on the page. A Google app without the app key shows "One-time setup":
  the two fields, and the steps behind "How to get it". Slack the same. Once a key is set it is
  one quiet row, "Google app key · Set", with "Change".

**Marks.** One mark per catalogue app, inlined as SVG (no remote images): a one-colour glyph on
a tile tinted from the app's own colour where a freely licensed glyph exists (Simple Icons,
CC0), else the app's first letter on a neutral tile. An app added by address gets the letter.

**Words.** It is called "Apps" everywhere (the button, the box, the heading). The box still finds it by "accounts", "plugins", "connect" and each app's name.

**Checks.** At 1280 x 633 six tiles show without scrolling. At 390 px one column, 44 px touch
targets, the sheet fills the screen and its foot buttons wrap. Keyboard: tiles in order, Enter
opens, Escape closes and returns focus to the tile.

### 0.13 Projects for Bots and rooms (groundwork, added 2026-11-17)

**Dropped 2026-11-17.** A Project (0.15) is the grouping, so separate project headings are
not built. The text below is kept for the record only.

Rob: grouping Bots and rooms under his own headings (Job Search, Coaching) can stay light for
now, "but the pipes should be built now". So the support is built, and the headings appear only
once a project exists.

**Server** (its own module, no change to the Bot or room tables).
- `projects`: id, name (unique, 1 to 40 characters), position. `project_members`: kind ("bot"
  or "room"), item id, project id; an item is in at most one project.
- Owner routes: `GET /api/projects` returns `{ projects: [{id, name, position}], bots:
  {botId: projectId}, rooms: {roomId: projectId} }`; `POST /api/projects {name}`; `PATCH
  /api/projects/{id} {name?, position?}`; `DELETE /api/projects/{id}` (its Bots and rooms become
  ungrouped; nothing else is deleted); `PUT /api/projects/assign {kind, id, projectId | null}`.
- Live event `{ "type": "projects" }` on any change. Rows for a deleted Bot or room are dropped.
- Not in this build: project budgets, a project page, spend by project. Costs can add "By
  project" later from these tables.

**Web.**
- No project: the left column looks as it does now.
- With projects: Bots and rooms sit under their project's name (small caps label, like "Bots"
  today), projects in their order; ungrouped Bots and rooms stay under "Bots" and "Rooms" after
  them. The main Bot stays first, above every heading.
- Assigning: "Project" in a Bot's About sheet and in a room's Edit dialog, a picker of the
  existing names plus "New sprint". Renaming, reordering and deleting a project: a small menu
  on its heading.
- Phone: the same headings in the Bots tab.

### 0.14 The Blocks look (added 2026-11-17; Rob: "Yes, build it", then "take it to the next level")

Rob picked the Blocks Bot faces (square poster tiles) and approved a whole-app look built on
them: "completely original", "make the app alive", "make every bot have its own personality",
"without going overboard". This section is that look. Where it differs from 0.1 to 0.12 it wins;
everything those sections say about what a screen does (actions, rules, data) still holds.

**The reference is `docs/blocks-look/prototype.html`.** It is one self-contained page with
pretend data. Open it at 1280 x 633 and 390 x 844. Sizes, colours, radii, timings and keyframes
in this section are the ones in that file; when in doubt, copy the file's values. It is a look
and motion reference only: the real app keeps its own data, routes, ids and features.

**The one rule for motion: nothing moves unless it means something.** Arrived, working, needs
you, done, you touched it. Only a Bot that is working or needs you loops. Everything stops under
`prefers-reduced-motion`.

**1. Faces (owned by the Bot faces work; this build only wires them in).**
- `web/faces.js` and `web/faces.css` are copied in unchanged from the faces work
  (`Faces.svg(shape, color, size, { state, seed })`, `Faces.shapeFor(stored)`). Do not edit
  them here; a change to how a face looks or moves comes from that work as its own commit.
- `avatar()` in `web/app.js` becomes a thin call to `Faces.svg`. The old shape drawings and
  `OLD_SHAPES` go away; stored shape ids are kept as they are and `shapeFor` maps them.
- `MB.avatarP(b, T, opts)` returns `<span class="fw STATE [sm]" data-bot data-temper
  style="--c; --tempo">…svg…[<i class="dot">]</span>`. `T` is the visible tile size in px; the
  svg is drawn at `round(T * 48 / 38)` with a negative margin of half the difference, so layout
  is by tile. `sm` under 32 px. `opts.still` wraps it in `.still` (no motion); `opts.state`
  forces a state; `opts.dot === false` leaves the amber dot off.
- Mood (corrected 2026-11-17 after the first review). The rules and their order live only in
  `Faces.moodOf`; `MB.moodOf(bot)` builds the list it reads and decides nothing itself. From
  what the app knows today: `needs` (a card waits on the owner), `working` (a run is going),
  `success` for 8 s after a run ends well, `fail` after a run fails (until the owner opens that
  chat or the Bot gets a new message; a stop by the owner is not a failure), `asleep` after 12
  hours with no activity (opening the Bot's chat wakes it), else `idle`. Three moments belong to
  the web alone: `listening` while the owner types to that Bot, `thinking` from send until the
  run's first event, `eureka` for 1.5 s on the Bot whose card the owner just answered.
- Live mood is shown where the face stands for the Bot's work: the wall, the chat header, Today
  cards, job rows and the job page. Where a face only says which Bot it is (member chips and
  stacks, project quilts, Costs, pickers, Settings, Library, Apps), it is the resting face,
  still (`opts.identity`).
- The faces files make every mood move a little (blink, glance, sway), by the owner's wish.
  The app's own loops (cell glow, running line) are only for working and needs you.
- New Bot offers the 8 Blocks shapes. Server: `SHAPES` in `server/src/main.rs` also accepts
  `visor, sunrise, corner, split, arch, slope, ring, bars`, and new Bots get one of those.

**2. Personality (temper).** Each Bot has a temper, one of `steady, eager, curious, playful,
precise, sleepy, calm, punctual`. It is a new optional field on a Bot (`temper`, stored next to
shape and colour, same allow-list rule, returned by `/api/state`, settable in New Bot and the
About sheet as a row of 8 faces). Default when unset, by shape: visor steady, sunrise eager,
corner curious, split playful, arch precise, slope sleepy, ring calm, bars punctual.
- It sets `data-temper` and `--tempo` on `span.fw` (the face motion reads both) and `--poke`
  on the Bot's cell: steady nod 1.25, eager hop 0.8, curious tilt 1, playful spin 1.1, precise
  snap 0.85, sleepy squash 1.7, calm sway 1.45, punctual tick 0.9.
- The poke plays once when the owner hovers, focuses or taps a Bot's cell and when its chat
  opens. It animates `span.fw` itself, never `.face` or anything inside it.

**3. Left column: a wall of Bots, not a list** (replaces the rows of 0.11 part 2).
- 300 px. Brand: a 2 x 2 quilt of coloured squares and the name. Then Today (with the amber
  count), Library, Costs as three equal pills. Footer: owner, Apps, Settings.
- The wall is a 2-column grid of cells, 8 px gap. Order: the main Bot, Bots that need you, Bots
  that are working, the rest. The main Bot is a wide cell (both columns, face 52 beside name and
  line, star). Other active Bots: face 52 on top, name 14.5/620, one status line of at most two
  lines in the state's colour (amber "Needs you: …", the Bot's colour while working, green
  "Done · $0.18"). A cell is tinted with its Bot's colour (17% into the card colour, fading).
- Resting Bots (idle with nothing to report, or asleep) keep the full tile (face 52, name, what
  the Bot is for) while the wall has room: six Bots or fewer beside the main one. On a fuller wall
  they are short cells: face 36 beside the name, no second line. A hidden Bot is always short.
  This keeps the wall inside a 633 px window for about 8 Bots. After that, on a
  laptop, the Bots (the wide main cell first, then the wall, then Hidden Bots) scroll inside their own
  box with a fade at its bottom edge, so the Projects heading and its first row (or its empty line and
  New sprint) and the footer stay on the screen at 1280 x 633, whatever the number of Bots. A Bot that
  needs you or works and is scrolled out of the box gets a small sign in the Bots heading row, between "Bots" and the plus button, never over a cell
  (an arrow and "2 need you" or "2 working", the full "2 need you below" in its label); pressing it
  scrolls to the first one. Keyboard focus scrolls a cell into view, and the scroll
  position survives a redraw. On the phone the Bots tab is one scrolling page and nothing changes.
- Rooms are wide cells: a 2 x 2 quilt of up to four member faces, the name, "2 working · 1
  needs you", and ten small pips for budget used. Project headings (0.13) sit above their cells
  as today's small caps labels.
- Selected cell: a ring in the Bot's colour. Needs-you cell: amber border.

**4. Today.** One line: greeting 24/680 with the date beside it. The box (54 px) with the
"picks who" token. "Needs you" cards in a grid (`auto-fit`, min 320 px), so two sit side by
side on a laptop: the Bot's still face, "Name wants to …", the cost so far, the question
17/620, an attachment chip, the buttons (the recommended one amber). A faint large poster of
the Bot's tile, without eyes, sits behind the top right corner of the open card (from 360 px of
card width, so it shows with two cards side by side on a 1280 px laptop; hidden on a phone). Everything a card can do today
stays (Deny, Park, approve-all, keyboard letters); the approve-all choices move behind a small
"More" control. No card: one line "All clear. Nothing needs you." "Earlier today" is rows:
time, still face, "**Name** what it did", cost; the day's total at the right of the label.

**5. Chat.** Header: live face 48, name 19/680, the status line in the state's colour with
today's cost, and the Bot's poster behind the right side on a band tinted with its colour. Bot
messages carry a still face (30) in the state that message was written in. Steps chip and "Done
in 2 min · $0.42" as in 0.11 part 6. The composer is the same box; its focus ring is the Bot's
colour.

**6. Costs.** Three figures (today, this week, this month with a 20-block meter against the
limit), then "By Bot, today" as rows with a bar in each Bot's colour. Day headers use the
server's `days` totals; the room filter passes the room id; "Load more" stays. One quiet
caption sits under the three figures, in the small quiet text style, on one line at both
sizes: "At API prices. On a subscription you are not charged this." The figures are worked
out from tokens at API prices; a Bot signed in with a subscription costs nothing extra. (A
meter of subscription limits comes in A2.)

**7. Library and Apps** keep their own builds (the gallery and the connected accounts work).
This look for them, to apply there: Library tiles get a preview tinted with the maker Bot's
colour and its still face in the caption; Apps tiles show the Bots that may use the account as
small faces, each with three pips for Read, Draft, Change, lit in the Bot's colour.

**8. Phone.** Top bar: quilt, name, Apps, the owner's picture (menu: Settings). Bottom tabs:
Today, Bots, Library, Costs. The Bots tab is the same wall at full width (faces 64, resting
faces 44). A chat hides both bars and shows a back arrow. Cards stack; buttons are 46 px and
share the row. Apps is full screen with two tiles per row.

**9. Motion** (names are the keyframes in the reference file).
- Arriving, once: on first load the quilt assembles, then pills, cells and cards pop in 45 ms
  apart (`pop`, 0.52 s); on changing place the new content fades up (`view`, 0.26 s) and its
  tiles pop in the same way. Never replay because of a live update.
- Working cell: a soft glow in the Bot's colour (`glow`, 3 s x tempo) and a line of light
  running along the bottom edge (`run`). Needs-you cell: the same glow in amber, 2 s.
- Answering a card: the chosen button turns green with a check (`stamp`), the others fade, the
  card leaves (`away`, 0.42 s), the Bot's cell flashes once (`flash`) and its face shows
  `eureka`. When the last card is answered every Bot hops once, 70 ms apart (`wave`).
- Finishing: twelve small blocks burst from the Bot's face (`fly`, under 1 s), the quilt
  blinks, the new "Earlier today" row slides in tinted with the Bot's colour (`rowin`), and
  money counts up over 0.8 s instead of jumping.
- Costs: bars grow, meter blocks fill one by one, figures count up, on entering the page only.
- Talking: the send arrow takes off (`launch`); while the Bot thinks its reply bubble shows
  three blocks in its colour taking turns (`think`).
- Posters drift a few degrees over 16 s. Buttons press in to 0.94.
- Nothing here may animate `.face` or its children, restart on a live event, or delay a tap.

**Do not break.** Every id, `data-` attribute and class the end-to-end tests and other modules
use stays (see Part 7), including `.mb-nav-item[data-view]`, `#apps-btn`, `[data-phone-menu]`,
the approval card's actions and letters, the steps fold, and `MB.avatar` / `MB.avatarP` for
other modules (they keep working with the old arguments). If a check has to change because a
control moved, stop and report it; do not edit a test to make it pass.

**Work packages.** B1 server: shape allow-list, `temper` field, tests. B2 web: faces wiring,
tokens, the wall, Today, chat, motion, laptop and phone. B3 web: Costs, temper pickers, the
phone tabs, `tests/ui-shots.js`. Then a review with pictures at 1280 x 633 and 390 x 844.

### 0.15 Projects and Jobs, step A1 (added 2026-11-17)

Rob wants MegaBots to work the way his Claude Code projects do: a project, a lead, one job per
task, and states he can read at a glance. This step changes words and adds the job page. It
stores nothing new. The shared contract is `docs/jobs-contract.md`; this section is the build
for the routes and screens marked A1 there. Lead Bot chat, "Ready to review", checklist and
cost per job are A2 and are not built here.

**Renamed 2026-11-18: on screen the work run is a "Sprint", never "Project".** Read "project" as "sprint" in every row of the table below and everywhere else in this spec that names an on-screen word. "Huddle" is reserved for the new group chat. Code, API paths, ids and CSS keep their old names. The words check (tests/e2e/words.js) fails on the whole word project or projects in visible text, titles, aria-labels and placeholders (chat bubbles and the Google setup guide are exempt).

**2026-11-22: in Code, a "project" is a GitHub repo.** The GitHub screen (Apps, GitHub tab, class `.gh`) says "project" (Rob's approved Code design; "proyecto" in Spanish). The words check allows that one word there and nowhere else; "room" and "piece" still fail there. A Sprint is never called a project.

**1. Words.** On screen, a room is a Project and a plan piece is a Job. The words "room" and
"piece" must not appear anywhere the owner can read: labels, titles, tooltips, `aria-label`s,
toasts, empty states, banners, the command bar, Today chips, Costs, hints.

| Was | Now |
|---|---|
| Rooms (left column label, command bar group) | Projects |
| New room, Edit room, Open room (button) | New project, Edit project, Start project |
| Room controls, Close room, Close this room? | Project controls, Close project, Close this project? |
| This room stopped at its $5 budget / at 150 notes | This project stopped at ... |
| You paused this room | You paused this project |
| Room paused. Room is working again. Room closed. | Project paused. Project is working again. Project closed. |
| Room opened. X is writing the plan. | Project started. X is planning the jobs. |
| The plan | Jobs |
| No plan yet. X writes it first. | No jobs yet. X plans them first. |
| Room notes | Notes |
| Tell the room something. X reads it first. | Tell the project something. X reads it first. |
| Give the room a name. Say what the room is for. | Give the project a name. Say what the project is for. |
| Room note (line in a Bot's chat) | Project note |
| Open the room (chip tooltip) | Open the project |
| Unblocks N jobs | stays |
| By room (Costs) | By project |

- Sentences the server writes for the owner follow the same table: the propose card and its
  rule name, pause and budget alerts, Today item titles, Costs lines, error sentences returned
  to the owner's own actions. Sentences sent to Bots, the CLI (`botctl room`, `piece`), routes,
  table names, ids, classes, `data-` attributes, view ids and the `#room/...` address stay.
- A server sentence that a test asserts word for word: list it and stop for a decision. Do not
  edit a test to make it pass.

**2. Server** (`server/src/features/rooms.rs`, read only on the existing tables).
- `status`, `line` and the other Job fields on every entry of `pieces`, by the A1 table in the
  contract. `state` and today's fields stay as they are.
- `"jobs": Counts` in the project summary (list and page).
- `GET /api/jobs` and `GET /api/jobs/{id}` as in the contract. `results` lists `file` results:
  the distinct files that notes about the job link to, newest first, `title` the file name.
- `"job"` on each Bot in `GET /api/bots` and in the `bot` event, by the "most urgent job" rule.
  The rooms module fills it through a hook; no change to the Bot table.
- Tests: the status table row by row, counts with a parked card, `GET /api/jobs` filters, the
  job page for a job with a note, a decision, a card and a linked file, a job id that does not
  exist (404), a Bot in two projects gets its most urgent job, a Bot with none gets `null`.

**3. Left column.** The Projects label sits under the Bot wall (the wall lists every Bot once,
whether it is in no project or in several). A project row: the stack of member faces, the name,
and one line from the counts: "1 needs you · 2 working" (needs you first, in amber), else
"2 working", else "3 of 5 done", else "<Lead> leads". A paused project says "Paused".
A Bot's cell in the wall shows its most urgent job as its second line: the job title, in amber
when it needs you. No job: today's line.

**4. Project page** (the room page, same layout and controls). Section order: banner if paused,
goal and members, Needs you, Jobs, Decided without you, Notes, the tell box.
- Jobs: one row per job: #n, title, owner face, the status as a chip (Working, Needs you,
  Parked, Not started, Waiting on #n, Done, Stopped), and the result line when done. The row
  is a button that opens the job. Order: needs you, working, stopped, queued, done.
- Header counts: "2 working · 1 needs you · 3 of 6 done".

**5. Job page.** View id `job`, address `#job/<id>`, opened from a job row, from "Working now"
and from a Today chip. Laptop: it opens in the work area with a back arrow to its project.
Phone: full screen with a back arrow.
- Head: the owner Bot's face at 56 (the big face, mood from the job), the title, "#2 in
  <Project>" as a chip that opens the project, the status chip, and "Changed 5 min ago".
- Needs you: this job's open cards, answerable in place, the same quick rows as Today.
- Results: the result line if there is one, then the files, each a row that opens it in the
  Library. Nothing made yet: one quiet line, "Nothing made yet."
- Notes: the notes about this job, newest last, the last four with "Show all".
- Decisions about this job, with Reopen, when there are any.
- No composer and no cost on this page in A1. Do not show an empty cost or checklist.
- A job that no longer exists: "This job is gone." and a button back to Today.

**6. Today.** A "Working now" section between Needs you and Earlier today, shown only when
something is working. One row per working job: the owner's face (working), the job title, the
project name as a chip, "5 min" since it last changed. Then one row per Bot that is working
outside any project: its face, "Working on your request". The row opens the job, or the Bot's
chat. At most five rows, then "and 3 more" opening the first project in the list.

**7. Faces.** The mood rules live only in `Faces.moodOf` (`web/faces.js`). `MB.moodOf(bot)` is a
thin adapter: it builds the list that function reads and holds no order or timing of its own. It
adds `bot.job` to the list with its `status` and `stopReason`; `Faces.moodOf` decides (only a
stop with `error` is a failure; owner, budget and notes stops are calm). The chat-derived
entries (0.14) stay for Bots with no job. Thinking, stuck and eureka from jobs are A2. A check
covers a Bot with one job stopped by budget and one working: its face shows working and its
cell's line names the working job, so the face and the words agree.

**8. Phone.** The Bots tab shows the wall, then Projects with the same rows. The project page
and the job page are full screen. "Working now" rows are 56 px tall with the chip under the title.

**Do not break.** Everything in 0.14's list, plus: the `room` view id and its hash, every
`data-rm`, `data-rid` and `rm-` hook, `/api/rooms` and its JSON fields, `botctl room`, the text
of notes sent to Bots (the end-to-end tests match `Room "<name>"` there), and `MB.on("room")`.

**Work packages.** P1 server (parallel with the Blocks web build; it touches only
`rooms.rs`, `runner.rs`'s Bot view hook and tests). P2 web, after the Blocks build lands: words,
left column, project page, job page, Today, phone, new end-to-end checks for the job page and
"Working now", and `tests/ui-shots.js` entries for both at both sizes. Then a review by someone
other than the builder, with pictures at 1280 x 633 and 390 x 844.

### 0.16 Projects and Jobs, step A2 (build spec, added 2026-11-17)

Built on its own branch stacked on the A1 branch, never merged into it. It builds to
`docs/jobs-contract.md` version 2; where this section and the contract differ, fix the contract first and
tell the faces and dashboards branches. A2 installs after A1, on the owner's word.

**What the owner gets.** A project is a chat with its lead Bot, with the jobs beside it. Every
job has one of five clear states (Working, Needs you, Ready to review, Done, Stopped), a
checklist, a cost, and the things it made, which he approves in one place.

**1. Stored on a job** (additive columns on `room_pieces`, old rows read as today):
`started_at`, `progress_at`, `finished_at`, `cost_usd`, `runs`, `stop_reason`, `stepped`
(0 until the owner Bot's first tool step; `planning` is `working` and not `stepped`). `state`
gains `review` and `stopped`. New table `job_checks` (piece id, text, done, position; 12 lines
of 80 characters at most). New table `room_events` (room id, piece id, kind, text, time): one
row per change of a job's status, per decision, and per pause or resume of the project, with
the sentence already written in on-screen words. No model call writes these.

**2. Status changes, enforced by the server.**
- A run is tied to a job when the note that started it names the job. On its start: set
  `started_at` once; a `todo` job whose owner is the runner becomes `working`.
- Progress: a tool step or usage report in a tied run, a note about the job, a checklist tick or
  a new result sets `progress_at`, at most once every 10 seconds per job, and sets `stepped`.
- On a tied run's end: add its cost to `cost_usd`, add one to `runs`. If it ended with an
  error and the job is `working`: `stopped` with reason `error`.
- Done: the owner Bot's `room piece set --state done` (as today). If the job has a result in
  `review`, it becomes `review` instead and turns `done` when the last result is approved.
- Review: `POST /api/jobs/{id}/review`. Approve marks the result approved. "Request changes"
  marks it `changes`, moves the job to `working` and sends the owner Bot one note from the
  owner with the text. Both go through the gallery's own approve and change calls when that
  module is present, so there is one review system.
- Stop and resume one job: `POST /api/jobs/{id}/stop` stops its live run and stores `stopped`
  with reason `owner`; `/resume` sets `working` and sends the owner Bot one note, "Carry on
  with #n." A paused project still shows its jobs as stopped by derivation, as in A1.
- Hooks for the results branch: `current_job(bot id)` gives the job of the Bot's live run, so
  a page or dashboard made in that run is filed under it; `result_changed(job id)` recomputes
  `review` and `done`. Refresh cost tagged with a job id is included in the job's `costUsd`.
- Bots: `botctl room check "<room>" --job N add "<text>" | done K | undo K`, owner Bot only.
  The checklist is in the plan text a Bot reads, one line per item.
- Live event `job` as in the contract. `bot.job` follows every change.

**3. Chat with the lead Bot.**
- The owner writes in the project's box (today's "tell"). The lead is woken as today.
- The lead answers the owner with `botctl room note "<room>" --to owner --type answer --re
  <note id> --text "..."`: lead only, 120 words at most, one answer per owner note. Anything
  else to the owner is still a needs-you note, for what cannot be undone. No new note type.
- `GET /api/rooms/{id}/chat?before=<id>&limit=50` returns one list, oldest first: `you` (the
  owner's notes), `lead` (the lead's answers), `card` (every open or answered needs-you card
  of the project, with the card data), `event` (rows of `room_events`). Each has `id`, `at`,
  `text`, and `botId`, `jobId`, `replyTo` when they apply.
- Unread: the project summary carries `unread` (lead answers and events since the owner last
  opened the project); `POST /api/rooms/{id}/seen` clears it.

**4. Web.**
- Project page, laptop: the chat in the work area, composer at the bottom, and the details
  zone (320 px) on the right with three tabs: Jobs (default, with the counts and the budget
  meter), Decisions, Notes. Phone: the chat full screen, a strip under the header with the
  counts that opens Jobs as a sheet.
- Chat rows: the owner's bubble, the lead's bubble with its face, cards answerable in place,
  and events as one quiet line with the owner Bot's small face ("Scribe finished #2: Draft the
  invite"). While the lead runs on the owner's note, a thinking bubble in its colour.
- Job page adds: the checklist with ticks, "$0.42 · 3 runs", results as tiles with Approve
  and Request changes on the ones in review, Stop or Resume, and the job's events as a
  timeline. Hide what is empty.
- Today adds "Ready to review" between Needs you and Working now: one card per job in
  `review`, with the first result's picture, Approve, Request changes and Open.
- Left column: a project row's line gains "1 to review" after needs you, and an unread dot.
- Faces: the adapter adds `planning` and `progressAt` from `bot.job`, so thinking, stuck and
  eureka appear. It re-checks stuck once a minute while a Bot is working.
- Costs: inside a project, "By job" rows from `costUsd`.
- Costs: the 30-day view comes back, beside the usage meter (decided 2026-11-17; A1 hides it,
  see 0.23). Spend per day for the last 30 days from `/api/usage` (`days`, already served), one
  small chart with the total in words for a screen reader. Both sizes, no sideways scroll. When
  it installs it becomes a row of the keep-list in 0.23 and of the essentials test.

**5. Checks.** Rust tests for every status change above, the 120-word and one-answer limits,
cost and runs per job, the checklist limits, the chat list order and paging, unread and seen.
End-to-end: the owner writes to a project and the lead's answer shows in the chat; a job goes
working, review, approved, done; request changes sends it back; stop and resume; the checklist
shows a tick. Pictures of the project chat, the job page and Today at 1280 x 633 and 390 x 844.

### 0.17 Requests become jobs, and one card, step B (build spec, added 2026-11-17)

Built on its own branch stacked on the A2 branch, to `docs/jobs-contract.md` version 2.
Installs after A2, on the owner's word.

**What the owner gets.** Anything he asks a Bot to do shows up as a job with a status, a cost
and results, whether or not it is in a project. Every question from every Bot looks and works
the same.

**1. Direct requests become jobs.**
- Each Bot gets one hidden project of its own (a room row marked `kind = 'solo'`, the Bot as
  lead and only member, no note limit, budget checks off). It is never listed as a project and
  never named on screen. Its jobs are sent with `projectId` and `project` set to `null`.
- A job is made when a run started by the owner's message, or by a routine, takes its first
  tool step. A plain answer with no tool step is not a job. Title: the request's first line,
  80 characters, written by the server; the Bot may change it with `botctl job title "<text>"`.
  `source` is `you` or `routine`.
- While that Bot has an open job from the owner (`working`, `needs_you`, `review`), a new
  message from the owner continues it. Otherwise the next run that takes a tool step makes a
  new job.
- Status follows the same rules as A2: `needs_you` while a card is open, `review` when a
  result waits, `done` when the run ends well with nothing waiting, `stopped` with `error` when
  it fails. Cost, runs, progress, checklist and results work as in A2.
- Handing work to another Bot: the main Bot uses `botctl job give --to "<Bot>" --title "..."
  --text "..."` (40 words, a file for more). It makes a job in that Bot's own hidden project and
  wakes it with one note. Big work for several Bots is still a proposed project.
- Today's "Working now", the wall's second line, Costs and the job page need no change beyond
  showing "For you" where a project name would be.

**2. One card for every question.**
- `GET /api/cards` returns every open question for the owner in one shape, whatever made it
  (approval, question, hand-over, review, project proposal, needs-you note): `{ id, kind,
  title, detail, options, botId, jobId, projectId, parked, frees, at }`. Answers keep going
  through the routes that exist; the list says which with `answerVia`.
- One web component, `MB.card(card, { size })`, draws it everywhere: Today, a Bot's chat, the
  project chat, the job page, the phone. The separate card and quick-row code in the waiting,
  rooms and chat modules is replaced by it. Sizes: `row` (one line with buttons), `card`
  (title, detail, buttons), `hero` (Today's first card). Same order of buttons, same keys, same
  answered animation, same "stop asking for this" offer after an approval.
- Every card names its job. Opening it goes to the job.

**3. Checks.** Rust tests: a tool step makes a job and a plain answer does not; a follow-up
continues the open job; a routine run makes a `routine` job; `job give`; the hidden project
never appears in `/api/rooms`; `/api/cards` covers each kind. End-to-end: ask a Bot for work
and see the job under Working now, then Done with a cost; each card kind answers from Today
and from the chat with the same control. Pictures at 1280 x 633 and 390 x 844.

### 0.18 The name (added 2026-11-17)

The owner chose the product name **VectoBots** (one word, capital V and capital B, as he typed
it). It ships with A1, because the phone app keeps the name it is installed with. Where a name
must be lower case (an address, a file name) it is `vectobots`.

- One source: a constant on the server. Bot prompts, `botctl` help, page titles and every
  sentence the server writes use it. The first load carries it to the web as `product`; the web
  reads `MB.product` and spells the name nowhere itself. Static pages get it from a placeholder
  the server fills when it serves them.
- Every branch reads the name from there: the phone app's manifest and sign-in page, read
  aloud, the review gallery, result pages, A2 and B.
- Not renamed: the repo, branches, `botd`, `botctl`, data folders, environment variables,
  addresses, cookie and storage keys, classes, ids, the `MB` object, and the code words "room"
  and "piece". Internal specs keep the old name.
- The mark is the four-square quilt of the Blocks look, with the word beside it. Nothing borrowed.
- A check fails if the old name, or the name in any other spelling ("Vectobots", "Vecto Bots"),
  shows on any screen at either size, or in a Bot's prompt.

### 0.19 Library and Boards (added 2026-11-17, the owner's words)

How this was settled, so nobody reopens it by accident. The owner first asked for "Library" to
be renamed "Make" and for a separate place for "data, dashboards, and whiteboards", which he
named **Boards**. Looking at the mockup he then said: "I got confused. [It] was called library
because it is a repository of all the files, sheets, docs, pptx, pdf, .md and .text, epub. So
it is not a place to make things, it is a place to review what the bots made." He chose
**Library** again on a decision card (2026-11-17, 02:33). The menu words now hold still until
after install A1.

**Words**

| On screen | What it holds |
|---|---|
| **Library** | Every file the Bots made or were given: documents, sheets, slides, PDFs, text, pictures. A shelf to open and review. Nothing is made there |
| **Boards** | Three kinds of live page: Design (mockups and pages), Dashboard (refreshes by itself), Whiteboard. The owner: "It's not only design, it's boards, design mockups, dashboards that refresh in real time, and whiteboards." |

- "Make" is not a place and not a menu word. The Library has no "Make something new" row and
  no link to Boards; Boards has no link to the Library. To have something made, the owner
  tells a Bot (the one box, a chat, a project).
- Which place? By how a thing opens: a file you keep is in the Library; a live page you look
  at, comment on and approve is a board. So a design mockup is a board.
- Result kinds (jobs contract): `file` is found in the Library; `page`, `design`, `dashboard`
  and `whiteboard` in Boards. Each still belongs to exactly one job, and "Ready to review"
  stays one list on Today.
- The idea of three kinds of board comes from Anthropic's tools ("completely inspired by how
  Anthropic does it"); the look is ours (Blocks). Nothing of theirs is copied: no product
  names, no icons, no layout.
- In code the dashboards work's page keeps its id `make`; no route, id, class or file name is
  renamed anywhere.

**Menu**

| Install | Laptop pills | Phone tabs |
|---|---|---|
| A1 | Today, Library, Costs (unchanged) | Today, Bots, Library, Costs (unchanged) |
| A2 | Today, Library, Costs (unchanged) | Today, Bots, Library, Costs (unchanged) |
| A3 on | Today, Library, Boards, Costs | Today, Bots, Library, Boards, Costs |

- A1 and A2 change nothing here: no rename, no new row, no new check.
- Boards is in the menu only when the server has the feature, so there is never an empty place.
- Four pills share the one row at equal width: label only, Today keeps its count. Five phone
  tabs keep the 44 px tap height; labels stay on one line at 390 px.
- Boards icon: a 2 by 2 grid with one tall cell, drawn from the Blocks squares.

**Boards (A3 on)**: one page, which is the dashboards work's page under its new name. Top row
"New board" with three tiles: Design, Dashboard, and Whiteboard (B; shown only when
installed). Under it, the boards as live tiles in the Blocks style (maker's face, title,
kind, live state, last change), newest change first, with a filter by kind. Pinning a board
to Today stays as the dashboards work built it. Its safety rules do not change.

**One set of tools on every board (A3 on; the owner: "these 3 things should have the same
functionality: notes, comments directly to the bot, approvals, rejections")**

Design, Dashboard and Whiteboard open in the same frame with the same bar, in the same order,
on laptop (top right of the board header) and phone (a bar at the bottom, 48 px buttons):
**Comment**, **Approve**, **Ask for changes**, **Reject**. A kind may add its own controls after
these (laptop or phone preview, pin to Today, add a note on a whiteboard); it never removes or
renames one of the four.

- **Comment.** Press Comment, then a spot on the board; or just type, for a comment about the
  whole board. A numbered pin in the owner's blue marks the spot. Text up to 500 characters.
  Comments wait as drafts and go to the Bot that made the board in ONE note when the owner
  presses "Send 3 comments" (or together with Ask for changes), so three comments cost one
  run, not three. The Bot answers under each pin in at most 60 words and may publish a new
  version. A pin is closed by the owner, or by the Bot when a new version deals with it; pins
  of an older version stay readable, greyed.
- **Approve.** The board is accepted. A dashboard that refreshes becomes live.
- **Ask for changes.** One box, "What should change?", sent with any draft comments. The job
  goes back to working.
- **Reject.** One optional line, "Why?". It never starts a run: the Bot reads it at its next
  one. Any refresh and its cost stop at once, and the board leaves "Your boards" (a "Rejected" filter shows it; Restore brings it
  back). If nothing else is open in the job, the job is stopped by the owner (calm face).
- Every action is tied to the board's job: it shows in the job's notes, the Bot's reply runs
  count in the job's cost, and "Ready to review" on Today is cleared by Approve, Ask for
  changes or Reject alike.
- The board stays in its sandbox and gets no new way to talk to the app. Pins are drawn by the
  app on top of the frame, never by the board's own code, and a pin's place must not depend on
  anything the board says about itself. The dashboards work proposes how (for example a frame
  the app sizes and scrolls itself, with the size given when the Bot publishes).
- One review system. Approve, Ask for changes and Reject already live in the review gallery's
  module; the board tools extend that module and comments are stored there. The jobs work
  only links them to the job. Nothing is built twice.
- Sending comments is always the owner's own tap, never automatic per comment. The note it
  sends starts a Bot run that counts in the job's cost and stops at the job's budget like any
  other run.
- Checks: the four buttons exist with the same words and order on all three kinds at both
  sizes; three draft comments make one note and one run; Reject stops a refreshing dashboard
  before its next refresh; a board cannot read, move or fake a pin.

**Checks (A3 on)**
- "Make" does not show as a menu word, tab, heading or button anywhere.
- With no Boards feature on the server, the menu has no Boards item and `#view=make` (the
  dashboards page id) does not open an empty page.
- The Library page has no control that starts or links to a board.


### 0.20 Library: check and review (A3, and one later piece; added 2026-11-17, the owner's words)

The owner: "design a great check and review workflow for the user when they interact with the
library. It should borrow the flows and dynamics of the boards tab." So a file is reviewed
exactly like a board: the same frame, the same four buttons, the same pins, the same one note
to the Bot. One review system (0.19), nothing built twice. A1 keeps the Library as it is.

**1. The Library opens on what waits for you**
- First row, only when something waits: "To review · 3", in amber (amber means it needs you).
  The waiting files as tiles, oldest first. Under it, "Everything", as today.
- Every tile carries one small state mark, top left, the same marks as on boards: amber dot
  "Review", green check "Approved", grey arrow "Changes asked". A file nobody asked you to
  review has no mark and is never a chore: it is just on the shelf.
- Filters, one row: To review, Approved, All; then kind, Bot, project. Search stays.
- Only a file a Bot hands in for review waits for you (result state `review`). A Bot hands in
  what needs taste or a decision; notes and scratch files do not.

**2. Opening a file is the review**
- Same frame as a board. Header: the maker Bot's face, title, kind, "v2 of 2", the job and
  project it belongs to (one tap to the job page), when, and the job's cost so far.
- The file itself, readable without leaving the app. In A3: text and .md as a clean page and
  pictures at full size. Any other kind gets a clear "Open" and "Download" instead, never a
  blank frame, and can still be approved, commented on as a whole, or rejected. Phone: one
  page wide, pinch to zoom.
- **Office files as pages (its own piece, see 0.21):** PDF, docs, sheets, slides and epub
  shown as pages, with pins on a page (page number and place).
  - It installs nothing. It uses the office and PDF tools the Bot computer toolkit already
    has (`deploy/computer/toolkit.sh`: LibreOffice, pandoc, poppler), which the Bots need
    anyway to make such files. The owner: "Asking a user to download 500 MB of precious VPS
    space is not a good look." No preview feature may add a download of its own.
  - On a server without those tools (a slim self-hosted setup) the feature is off by a check
    at start, and the A3 behaviour above applies. Nothing breaks and nothing nags.
  - Because it opens files on the server: the converter runs with no network, a time and
    memory limit, macros and outside links off, in a throwaway folder, under a file-size cap.
    A failed or slow conversion shows "Can't preview. Open the file." and never blocks review.
- The four buttons, same words and order as on boards: **Comment**, **Approve**, **Ask for
  changes**, **Reject**. Comment pins to a spot on a page (page number and place) or to the
  whole file. Drafts go to the Bot as one note when the owner presses "Send 3 comments".
- Under the header, one quiet line, "Checked": facts the server measured, never the Bot's own
  claims. For example "Opens fine · 4 pages · 1,280 words · 2 links, both answer". A fact
  that fails is amber and says what: "1 link does not answer", "page 3 is empty", "the file is
  0 bytes". The Bot's own one-line result sits beside it, marked as the Bot's words.

**3. One after another**
- Opened from "To review", the header shows "1 of 3" with Previous and Next. After Approve,
  Ask for changes or Reject the next file slides in by itself; after the last one, a quiet
  "All reviewed" with the Blocks check, and the Library behind it has no amber row.
- Keys on the laptop (shown once as a hint): A approve, C comment, H ask for changes, X
  reject, arrow keys for previous and next, Esc back to the Library. A verdict key asks
  nothing more for Approve; Ask for changes and Reject open their one box first.
- Phone: swipe left or right between files; the four buttons are a bar at the bottom (48 px).
- An Undo toast for 8 seconds after each verdict. Nothing is sent to the Bot until it passes.

**4. Versions**
- When the Bot answers a change request, the file comes back to "To review" as the next
  version. The header offers "What changed": for text, the changed lines marked on the page
  and a count ("12 lines changed, 1 page added"); for pictures and pages, Before and After
  side by side on the laptop, a toggle on the phone.
- Older pins stay with their version, greyed, with the Bot's answer under each, so the owner
  sees at once whether each comment was dealt with.

**5. After the verdict**
- Approve: the mark turns green, the job moves on (done when it was the last thing open), and
  the header gains Download and, where an account is connected, "Open in Google".
- Reject: the file leaves the shelf to a "Rejected" filter with Restore, as on boards.
- Today's "Ready to review" list and the Library's "To review" row are the same list.

**6. Later (B or the plugins phase)**: "Second opinion": a reviewer Bot on a different AI
reads the file and adds its own comments as pins in another colour. Not in A3.

**Checks**
- The four buttons have the same words, order and behaviour on a file and on a board.
- Three files to review, reviewed with keys only, end on "All reviewed" with three verdicts
  recorded and at most one note per file sent.
- A file kind the server cannot show still opens the frame, with Open and Download, and can
  still be approved, commented on as a whole, or rejected.
- The "Checked" line never shows text that came from the file or the Bot as if it were a
  measured fact.
- Both sizes: 1280 x 633 and 390 x 844, no sideways scroll, the bar never covers the last
  line of a page.

### 0.21 Which install each part belongs to (re-set 2026-11-17 by the roadmap owner)

The owner: the Nov 21 date no longer matters; build it all in the next three days. The date
is gone, the order and the checks are not. This table wins over any stage word elsewhere in
this file and in `docs/jobs-contract.md` (where "A2" on a board, comment or Library review
field now reads A3). The one roadmap is the first table of the strategy doc; this is its
copy for builders.

| Install | What | Spec |
|---|---|---|
| A1 (closed, no date) | Blocks look and faces, Projects and Jobs words and screens, Costs, Apps, phone app, read aloud, Library tiles and Trash, the name | 0.11 to 0.15, 0.18 |
| A2 (day 2) | Lead Bot chat, six statuses, checklist and cost per job, usage meter, AI providers, "Build my team" | 0.16, 0.22 |
| A3 (day 3) | Boards (Design, Dashboard) with the four tools and pinned comments; Library "To review" with the same buttons for text, .md and pictures | 0.19, 0.20 |
| B (built by day 3, checked after) | Requests become jobs, one card, Whiteboard | 0.17 |
| After A3, own step | Office files as pages with pins, and "What changed" | 0.20 |
| Later, not promised | Memory per project, search, research, knowledge base, playbooks, reviewer Bot, "Second opinion" | Part 6 |

- A1 is closed: no date is not a reason to add to it.
- A3 stacks on A2, because every board and every reviewed file belongs to a job.
- One install at a time, each after the six-point check and the owner's typed OK.
- Menu words are frozen. New ideas go on the roadmap owner's parking list.
- The office-files piece is never a dependency of A3: A3 must pass with it absent.
- "Library by project" is the Project filter of 0.20 part 1, built with A3. No new screen.
- Every stage after A1 is built like A1: by the combined-build script from pinned commits,
  named by its tree hash, on top of the previous stage's checked hash.
- Every new feature installs by script alone: no hand steps, no download of its own. The
  owner wants a one-command, plug and play install for people who host it themselves.
- Parking list (public launch), from the owner: a buyer's checklist with the recommended
  server (today's reference: 8 GB memory, 2 processors, 100 GB disk), and a one-command
  installer with a slim and a full choice (the Bot computer toolkit is about 5 GB).

### 0.22 Build my team (A2; added 2026-11-17, the owner's idea, placed by the roadmap owner)

The owner: the main way to make Bots should be to set a chief Bot and ask it to create the
team from the project and the priorities. He wants speed.

**Checked against the code.** The engine exists: `botctl bot create` (`bot_create` in
`server/src/features/lanes.rs`) lets only the main Bot propose a Bot, and the owner approves
on a card under the built-in rule "creating a Bot needs your OK". What is missing: a door on
screen, one card for a whole team instead of one card per Bot, and faces by rule (today a
new Bot gets a random colour and shape).

**Words.** On screen the chief is "the main Bot", shown by its name (the Bot with the star),
as everywhere else in this file. No new word. "Lead Bot" stays the word for a project's lead.

**1. The door**
- The New Bot window (the + beside BOTS, and "New Bot" in the box) opens on two choices.
  First and filled: **"Let <main Bot> build it"**, with one box, "What is the team for? Name
  the project and what matters most.", and the button "Build my team". Second and quiet:
  "Make one by hand", which opens today's form unchanged.
- The New sprint window gets the same first choice: "Let <main Bot> pick the team".
- Phone: the same two choices as a full sheet, the box first, the button in thumb reach.
- The text is sent to the main Bot as a normal message and the app opens that chat, so the
  history and the cost are in one place. No hidden second channel.

**2. The talk**
- The main Bot asks at most three short questions, one at a time, as question cards with
  tap answers. It may ask none. Then it proposes ONE team card. It never creates a Bot
  before the card is approved.

**3. The team card** (a needs-you card of its own kind, `team`; shows in the chat and on Today)
- Title: "Build this team?" and one line saying what it is for.
- When it is for a project: one row with the project's name (editable), its goal in one line,
  and which Bot leads it (a choice among the rows; the main Bot may lead).
- 2 to 4 rows, one per Bot: its face as it will look (still), name (editable), role in at most
  60 characters, its lane in one line, and the AI it runs on as a chip (a menu of the AIs
  this server has). A small x removes a row.
- Buttons: **Approve** ("Creates 3 Bots and the project") and **Deny**. One approval creates
  everything on the card as edited; Deny creates nothing. There is no per-Bot approval after.
- Laptop: with 4 rows and a project the whole card and its buttons fit in 633 px without
  scrolling. Phone: rows take two lines each; the buttons stay in view as a bar while the
  card scrolls.
- After Approve: the new Bots arrive on the wall once (the existing arrival motion), the main
  Bot says in one short message who does what, and the app opens the new project if one was
  made. A Bot costs nothing until it works; the card says so in one quiet line.

**4. Server**
- One batch door beside the single one (`botctl bot team`, same module): the project part
  (optional) and 1 to 4 Bots, each with name, role, lane, soul, AI and temper. Only the main
  Bot. Same built-in rule, so it always asks and can never be set to "stop asking".
- Hard caps: 4 Bots a request, one open team card at a time, and no more than 12 visible Bots
  in all; over a cap the Bot gets a plain sentence back, not a card.
- The owner's edits (names, removed rows, the lead) come back with the approval and the
  server checks them again: names unique and within length, at least one Bot left.
- All or nothing: the Bots and the project are made together or not at all. An expired card
  makes nothing.
- Everything on the card is a Bot's text: it is shown as text, cut to its limits, never run.

**5. Faces.** Each new Bot gets its colour, shape and temper by the faces rules (owned by the
faces work), not at random: a colour from the Blocks set that is not yet on the wall, shapes
that differ within the team, and the temper the main Bot proposed for the role. The card
shows exactly the face the Bot will have.

**6. Not now.** A first-run setup for new users is parked for the public launch.

**Who builds it.** The A2 work builds the server door, the card and the two windows; the
faces work gives the rule for the next colour and shape; this spec's owner reviews it at both
sizes.

**Checks**
- One Approve on a card with 3 Bots and a project creates exactly those, with the edited
  names and the chosen lead; Deny, or an expired card, creates none.
- Removing a row creates the rest. A fifth Bot, a second open card, a name already taken and
  a Bot other than the main Bot are each refused in a plain sentence.
- A name or role holding markup shows as text.
- No new Bot has a colour already on the wall while a free one exists.
- Both sizes: 1280 x 633 and 390 x 844, no sideways scroll, Approve never out of reach.

### 0.23 What must keep working (every install; added 2026-11-17 after the spec review)

The owner: "make sure we are not missing essentials". Every section above says what is added.
This one says what must still be there after each install. It came out of the roadmap owner's
review of the night's changes (`docs/reviews/2026-11-17-spec-review.md` on its own branch),
which found nothing lost, and found that nothing would have caught a loss.

**Rule.** No install may remove, hide or make unreachable an item of this list, unless this
section names it under "Removed on purpose" first. A redesign that moves an item changes the
"Where" column in the same commit. A new feature that the owner comes to rely on gets a row
when it installs.

**The keep-list.**

| Essential | Where it opens | From |
|---|---|---|
| Bot computer: Watch, the screen panel, Take control; on a laptop also Make big and Full screen | The Watch button in every Bot chat; "Computer" in About this Bot | base |
| Chat: send, attach a file, voice typing, Stop, the model and effort choice | Bot chat | base |
| Today: what needs you, approvals with their buttons, handoffs ("needs your action") | Today | base |
| The one box: search, and tell the main Bot | Top of the page | base |
| Bots: New Bot with title, lane, soul, colour and shape; rename; hide; delete | New Bot; About this Bot | base |
| Projects: new, lead, members, budget, pause, close; the job page | Today, a project, a job | base |
| Library: every file type opens | Library | base |
| Costs: today, week and month figures; the monthly limit and "Change limit"; cost per task; by Bot; by project; the "Only failed" and per-Bot filters | Costs | base |
| Routines: list, new, pause, Run now; templates | About this Bot, "Routines"; the Routines page | base |
| Triggers: webhook, GitHub, Slack mention, email, with the address and key to copy | About this Bot, "Event triggers"; each row of the Routines page | base |
| What Bots may do: rules, undo a rule, test a command | Settings | base |
| Memory: what a Bot knows, the journal, the owner's profile | About this Bot; Settings, You | base |
| Vault window | Vault | base |
| Connected accounts as a grid of apps, Google and Slack with their key forms | Apps | accounts branch |
| Notifications, quiet hours, time zone, voice language | Settings | base |
| Computer page: disk space, clean up | Settings | base |
| Library tiles, the review gallery, Delete and Trash | Library | Library branch |
| Voice typing on every box where the owner writes sentences | The one box, New Bot, New sprint, New routine, New rule | voice |
| Read aloud under a Bot's reply | Bot chat | read-aloud branch |
| Phone: install as an app, stay signed in, the bottom bar | Phone | phone branch |
| The Blocks faces and their moods | Everywhere a Bot shows | faces branch |
| More AI providers per Bot | New Bot; About this Bot, "Runs on" | A2 |
| The 30-day view of spending | Costs, beside the usage meter | A2 |
| Projects: the chat with the lead, Jobs, Decisions and Notes | A project (phone: the Jobs strip opens the sheet) | A2 |
| Job statuses, checklist, cost and runs, Stop and Resume | The job page | A2 |
| Plan limits (usage meter) | Costs | A2 |
| Build my team: ask, edit, Approve or Deny | New Bot; New sprint | A2 |
| Boards: New board (Design, Dashboard); the four board tools Comment, Approve, Ask for changes, Reject, with pins and the Bot's answers under them; Undo on a verdict; the Rejected filter and Restore; live dashboards refresh | Boards in the menu (phone: the Boards tab); a board's review page | A3 |
| Mic on comment boxes | A file under review: pin box, whole-file box, Ask for changes box | A3 |

On the phone the Bot computer always fills the screen, so Make big and Full screen are not
shown there on purpose; the check asserts at 390 x 844 that the panel is as wide as the page.

"From" says which build first holds the item: `base` is the UI branch alone, a branch name
means the item is required only in a combined build that holds that branch, a stage means it
is required from that install on.

**Removed on purpose** (each needs a line here before it goes):

- The "Activity" step-by-step feed as a place. The owner found it noise (Nov 16). Steps stay
  on demand inside one task on Costs.
- "Usage" as a Settings page. Its limit controls open in place on Costs under "Change limit".
  Its own "By Bot" list is hidden there because Costs has "By Bot" and "By project".
- The "Last 30 days" spend chart, for A1 only. It was hidden when Costs replaced Usage and
  nothing took its place. **Decided by the roadmap owner (2026-11-17):** out of A1 (Costs keeps
  today, this week and this month); back in A2 as a 30-day view on Costs beside the usage
  meter (0.16). From A2 on it is a row of the keep-list. The code stays until then.
- The Routines page in the menu. It is reached from the one box and from a Bot's "On a
  schedule"; the menu is Today, Library, Boards, Costs.

**The check.** One end-to-end test, `tests/e2e/essentials.js`, opens every row at 1280 x 633
and at 390 x 844 by the click path a person would use (never by calling a function or typing
an address), and fails if a control is gone, hidden, or outside the screen with no way to
scroll to it.

- It runs with the other end-to-end tests, so it runs on every combined build, A1 to B.
- Rows whose "From" is a branch or a later stage are required when the build says it holds
  them (`ESSENTIALS_STAGE=a1`, `a2`, `a3`, `b`, set by whoever tests a combined build). On the
  UI branch alone they are reported as "not in this build", by name, never passed silently.
- A control that needs something a test server lacks (a live Bot screen, a Slack workspace)
  is checked for being present and enabled or for its plain "not connected" state. The test
  says which rows were checked that way.
- The list in the test and the table above are the same list. A row added to one without the
  other fails the test.

**Mockups.** A mockup shows new screens only. Its first line says so: "This shows what is
new. It is not the whole app." Nobody reads a missing thing in a mockup as a removed thing.

---

## Part 1. In plain words

### The idea

- **A dark frame with raised sheets.** The left column sits on the frame. The work (a chat, a
  page, a Bot's screen) sits on rounded sheets that look lifted off it. Two sheets side by side
  read as two things, so nothing fights for space.
- **Grey is furniture. Color always means something.**
  - Amber: something needs you.
  - A Bot's own color: that Bot is working.
  - Blue: you are driving a Bot's computer.
  - Green: done.
  No Bot gets amber as its color, and nothing else is colored.
- **One status language.** Every Bot avatar carries a small dot: pulsing in the Bot's color while
  it works, amber when it needs you, blue while you drive its computer, no dot when idle.
- **Home answers "what needs me?"** in one glance: a sentence, a box to give a job, the one thing
  to do first, and the team.
- **Things that need you are one kind of card** (approve, choose, use your hands). Once answered,
  the card folds to a one-line receipt.
- **Take control has a purpose.** A Bot that is stuck asks for your hands. The frame around its
  screen turns blue while you drive, and one button hands it back.

### What stays

All features, all wording unless noted, the Bot avatars, every keyboard shortcut, every address
(`#view=...`, `#screen=...`), and the `MB` registry that modules plug into.

---

## Part 2. Navigation

> Part 0.1 changes the menu: Today and Library only, and a phone bar of Today, Bots, Library.

```
Left column               Main sheet                        Side sheet (one at a time)
-----------               ----------                        --------------------------
MegaBots                  Home                              Details: Overview | Profile | Settings
Search or ask  (Ctrl K)   Chat with a Bot                   Screen: watch / take control
Home                      Waiting on you (list + detail)
Waiting on you  (count)   Review (when its module is in)
Review                    Activity
Activity                  Routines
Bots  [+]                 Library
  Anchor (main, star)     Memory
  other Bots...           Settings
  Hidden Bots · n
Routines
Library
Memory
You  · spent today  [Settings]
```

Rules:

- The left column is the only global navigation on desktop. Exactly one item is active: a page,
  a Bot, or Settings.
- Pages come in two groups. **Main** (above the Bots): Home, Waiting on you, Review, Activity.
  **Tools** (pinned under the Bots, above the footer): Routines, Library, Memory, and any page a
  future module adds. `MB.view` gains an optional `group: "main" | "tools"`. Without it, the ids
  `home`, `waiting`, `review` and `activity` go to main and everything else to tools.
- Search is one thing: the "Search or ask" button opens the Ctrl/Cmd K command bar. The old
  inline "Search Bots" box, and the dead "Apps" and "Share" buttons, are removed.
- New Bot is the "+" on the Bots label.
- The side sheet holds Details or the Screen, never both. Opening one closes the other.

Landing: opening the app with no `#...` in the address reopens the last chat. If the last visit
was more than two hours ago, or there is no stored time (a first visit), it opens Home instead.
Store the time of the last visit in `localStorage` (`mb.lastSeen`, updated on load and when the
tab is hidden).

Phone (760 px and under) has a bottom bar:

| Tab | Shows |
| --- | --- |
| Home | The Home page. |
| Bots | The Bot list, main Bot first. Tap a Bot to open its chat. |
| Waiting | Waiting on you, with the count on the tab. |
| Review | The Review page. If its module is missing, this tab is Activity instead. |
| More | Activity (when Review has the tab), Routines, Library, Memory, other pages, Settings. |

The bar is hidden inside a chat and while a Bot's screen is open. A chat, a waiting item, and
pages opened from More show a back arrow. The back arrow in a chat goes to the Bots tab.

---

## Part 3. Frame and layout

### Frame (desktop)

`body` is the frame (`--frame`). `.app` is a row with `gap: 8px` and `padding: 8px 8px 8px 0`.

| Region | Size | Notes |
| --- | --- | --- |
| Left column | 248 px | On the frame, no background of its own. Brand row 48, search button, a scrolling middle, tools group, footer 48. |
| Left column, folded ("rail") | 60 px | Icons only, tooltips from `title`. |
| Main sheet | flexible | `--bg-1`, 1 px `--line` border, radius 14, a faint top inner highlight. Top bar 56 px, then content. |
| Details sheet | 372 px | Same sheet style. |
| Screen sheet, docked | `flex: 1.5` | The chat sheet beside it is `flex: 1`, min 380, max 460. |
| Screen sheet, big | fixed, 8 px inset | Covers everything. |

### Breakpoints

| Width | Behavior |
| --- | --- |
| 1440 and up | Full left column, even with the Screen docked. |
| 1000 to 1439 | Full left column. It folds to the rail only while the Screen is docked beside the chat. |
| 761 to 999 | Left column is always the rail. Details opens as an overlay drawer on the right (372 px, shadow). The Screen opens big. |
| 760 and under | Phone: one pane at a time, sheets lose their border and radius, bottom bar. |

The left column never disappears on desktop. Do this with CSS (`:has()` and media queries).
The prototype marks the phone with a `.phone` class; in the app, write those rules inside
`@media (max-width: 760px)`.

### Content widths

- Home: one column, max 1080, padding 36 32 40.
- Pages: centered column, max 920, padding 24 32 48 (16 on phone).
- Chat: centered column, max 720, for the messages and the message box alike.
- Waiting on you and Review use the whole sheet (no padding). `MB.view` gains an optional
  `layout: "full"` for this.
- Spacing uses a 4 px grid. Nothing is positioned on top of other content except menus, the
  command bar, modals, drawers and toasts.

---

## Part 4. Design system

### 4.1 Tokens

Copy the `:root` block from `proto.css` into `web/styles.css` as it is. Summary:

| Token | Value | Use |
| --- | --- | --- |
| `--frame` | `#08090a` | App frame, left column, phone tab bar |
| `--bg-1` | `#0e0f11` | Sheets |
| `--bg-2` | `#141518` | Cards, message box, modals |
| `--bg-3` | `#1b1d21` | Hover, inputs, your chat bubble, active nav row |
| `--bg-4` | `#25282d` | Pressed, selected segment |
| `--line` `--line-2` `--line-3` | white at 6.5%, 11%, 19% | Hairlines; control borders; hover borders |
| `--text` `--text-2` `--text-3` | `#f1f2f4` `#a8acb5` `#7c818b` | Main, secondary, hints |
| `--signal` (+ `-soft`, `-line`) | `#f2a93b` | Needs you |
| `--you` (+ `-soft`) | `#5b9dff` | You are driving; focus ring; links |
| `--ok` (+ `-soft`) | `#4bc47f` | Done, switches that are on |
| `--danger` (+ `-soft`) | `#f0625a` | Errors, denied, delete |
| `--paper` | `#f4f5f7` | Things Bots made (Review previews) |
| `--r-sm` to `--r-full` | 6, 8, 12, 16, 999 | Chips and nav rows; buttons and inputs; cards; big cards and the message box; dots |
| `--fast` `--move` `--slow` | 120, 220, 380 ms | Hover; things that move; folding and color changes |
| `--shadow-pop` | see `proto.css` | Menus, modals, drawers, command bar |

Feature files use tokens only: no hex colors, no one-off radii or font sizes. Bot colors and the
New Bot swatches are data. A Bot's color reaches CSS as `--c` on the element (as the prototype
does), and is lightened for text with `color-mix(in srgb, var(--c) 78%, white)`.

Keep the old names as aliases until their uses are gone: `--bg-sidebar: var(--frame)`,
`--bg-main: var(--bg-1)`, `--bg-bubble: var(--bg-2)`, `--bg-hover: var(--bg-2)`,
`--bg-active: var(--bg-3)`, `--border: var(--line)`, `--text-dim: var(--text-2)`,
`--text-faint: var(--text-3)`, `--blue: var(--you)`, `--blue-dot: var(--you)`,
`--orange: var(--signal)`, `--red: var(--danger)`, `--green: var(--ok)`, `--radius: var(--r-lg)`.

The New Bot color list drops the amber swatch (`#e9a23b`), because amber means "needs you".
A Bot that already has it keeps it.

### 4.2 Type

Two fonts ship with the app, so no request leaves the server:

- **Inter** (variable, with optical size) for everything: `web/fonts/inter-latin-opsz-normal.woff2`.
- **Geist Mono** (variable) for numbers, times, counts, key caps and small all-caps labels:
  `web/fonts/geist-mono-latin-wght-normal.woff2`.

Both files are in `docs/ui-redesign/v2/`; copy them. Both are under the SIL Open Font License;
keep a license text for each in `web/fonts/`. Remove the two Inter `wght` files added earlier.
The server sends them (see Part 7).

| Role | Size / line / weight |
| --- | --- |
| Home greeting | 30 / 1.15 / 600, tracking -0.024em, `opsz` 32 |
| Detail title, Settings tab title | 21 / 1.25 / 600, `opsz` 28 |
| Empty state title | 17 / 600 |
| Next up title | 16 / 1.35 / 600 |
| Top bar title, card title in a chat | 15 / 600 |
| Chat message, message box | 15 / 1.6 / 400 |
| Body, row title | 14 or 13.5 / 1.45 / 400 to 500 |
| Buttons, inputs, tabs, section title | 13 / 500 to 600 |
| Secondary line | 12.5 / 400 |
| Chip | 12 / 500 |
| Eyebrow (small label) | Geist Mono 11 / 500, all caps, tracking 0.05em |
| Time, count, key cap | Geist Mono 10.5 to 11.5 / 500 |

All caps is allowed only for the mono eyebrow and status chips ("LIVE", "NEEDS YOUR ACTION").
On phone, body and control text grow by 1 px.

### 4.3 Presence

One function decides a Bot's state, used everywhere a Bot appears:

1. `mine` if you have control of its computer (`bot.control`).
2. `needs` if anything is waiting on you from this Bot.
3. `working` if `bot.working`.
4. `idle` otherwise.

The Waiting module tells the core how many items wait per Bot through a new hook,
`MB.needs(fn)` (`fn(bot)` returns a number). Without the module, no Bot is ever `needs`.

Avatars are drawn inside `.av` with a dot `.p`: `working` pulses in the Bot's color, `needs` is
amber, `mine` is `--you`, `idle` has no dot. The dot's ring takes the color of whatever is behind
it (`--ring`). The same state colors the Bot's status line: lightened Bot color while working
("Working…" or the live status text), amber for "Needs you", blue for "You're driving".

### 4.4 Components

Existing shared classes keep their names and get the round 2 look, so modules inherit it. The
right column names the prototype class to copy from.

| Component | App class | Copy from `proto.css` |
| --- | --- | --- |
| Button | `.mb-btn` (also `.nb-btn`). Variants `.primary` (white), `.ghost`, `.danger`, `.you` (blue), `.signal` (amber), sizes `.sm` 28, default 32, `.lg` 40. Phone: 44, `.sm` 36. One `.primary` per group. | `.btn` |
| Icon button | `.icon-btn`, 32 (26 `.sm`, 44 on phone). Always has `title` and `aria-label`. | `.icon-btn` |
| Key cap | `kbd` | `kbd` |
| Chip | `.mb-chip` with `.ok` `.warn` `.bad` `.info` (`.warn` uses signal, `.info` uses you), `.mono` | `.chip` |
| Count badge | `.mb-nav-badge`. Amber only on Waiting on you; neutral grey on other pages. | `.count`, `.count.signal` |
| Tabs | `.mb-tabs`, active `.on`. The active line is `--text`, not blue. One row, scrolls sideways on phone. | `.tabs` |
| Segmented filter | `.mb-seg` | `.seg` |
| Input, select, textarea | `.mb-field`, `.mb-input`. Height 36 (44 on phone), `--bg-1` inside cards and modals, border `--line-2`; focus border `--you` plus a 3 px `--you-soft` ring. Label above 12.5/500, hint below 12. | `.field`, `.input` |
| Search field | `.mb-search` | `.search` |
| Switch | `.switch`, on is `--ok` | `.switch` |
| Card | `.d-card` (also `.mb-card`), header `.mb-card-head` | `.card`, `.card-head` |
| Row | `.mb-row` | `.row` |
| Hover actions | `.mb-hover-acts`; always visible on touch screens | `.hover-acts` |
| Section title | `.mb-section-title`, `.d-section`: 13/600 with an optional link or button on the right | `.sec` |
| Toolbar | `.mb-toolbar` | `.toolbar` |
| Empty state | `.mb-empty`: the main Bot's avatar at 72 px bobbing gently, a title, one line, an optional button | `.empty` |
| Menu | `.mb-menu`: `--bg-2`, `--shadow-pop`, radius 8, items 32 px | none; follow the card style |
| Modal | `.modal`: `--bg-2`, radius 16, `--shadow-pop`, backdrop blurred 3 px. Head 56 and foot 60 stay put; only the body scrolls. Full-screen sheet on phone. | `.backdrop`, `.nb` |
| Toast | `.toast`: a light pill (`#f1f2f4`, dark text), **top center, 12 px under the top bar**, with a check icon or a red alert icon. It never covers the message box or a modal's buttons. `MB.toast(text, { kind: "error" })` replaces `alert()`. | `.toast` (but placed at the top) |
| Code block | `.approval-detail`, `pre`: mono 12.5, `--bg-1`, hairline, radius 8, wraps | `.mail` for the box style |
| Live dot, spinner | `.live-dot`, `.spin` | same |

Focus: `outline: 2px solid var(--you); outline-offset: 2px` on `:focus-visible`.

Motion: hover and press use `--fast`. New content rises 6 px and fades in (`.enter`, `--move`).
Answered cards fold with `--slow`. The state ring around a Bot's screen changes with `--slow`.
Buttons press to 97.5%. Everything stops under `prefers-reduced-motion`.

Icons: 16 px, 1.6 stroke, round caps. Take the drawings from `proto.js` (`ic.*`): Home, inbox
tray for Waiting, repeat loop for Routines, book for Memory, up arrow for Send, hand for Take
control, monitor for Watch.

---

## Part 5. Screens (step one)

### 5.1 Left column

Mockups: any desktop image. Folded: `desktop-chat-screen.png`.

Top to bottom:

- Brand row, 48 px: the mark and "MegaBots".
- "Search or ask" button with a `Ctrl K` key cap (`⌘K` on a Mac). It opens the command bar. It
  keeps the id `search-btn`.
- Main pages (32 px rows, 16 px icons, count on the right).
- "BOTS" eyebrow with the "+" button (`#new-btn`).
- The main Bot first (`#primary-bot`, with a small star after its name), then the others in
  `#bot-list` as `.bot-row`: avatar 28 with presence, name, one status line, and the time of the
  last message in mono on the right. Status line: live status while working, "Needs you" in amber,
  otherwise the last message preview.
- "Hidden Bots · n", only when n is above 0. It expands in place.
- Tools pages, pinned above the footer with a hairline on top.
- Footer, 48 px: your initial, your name with "$0.42 today" under it in mono (from the Usage
  data; left out when there is none), and the Settings button (`#settings-btn`).

Rail (60 px): mark, search icon, page icons with the badge on the corner, a short divider, Bot
avatars at 28 px on 40 px tiles, tools icons, your initial.

### 5.2 Home (new)

> Replaced by Part 0.2 (Today). Kept for the shared pieces it names.

Mockups: `desktop-home.png`, `desktop-home-full.png`, `phone-home.png`. New files
`web/features/home.js` and `home.css`, registered as `MB.view({ id: "home", title: "Home",
group: "main", order: 5 })`. No top bar on desktop; on phone a 52 px bar with the mark and a
search button.

1. **Greeting.** Eyebrow with the date and time ("MON 16 NOV · 9:31 AM", in the timezone from
   Settings). "Good morning, Rob." (morning before 12, afternoon before 18, then evening).
2. **Briefing sentence**, built from real counts, never invented:
   - "2 things need you." in amber, or "Nothing needs you." in white.
   - Then who is working: "Anchor and Scout are working." (one name: "Scout is working."; more
     than three: "4 Bots are working."; none: "Your Bots are idle.")
   - Then, when Activity is available: "7 tasks got done today." Left out at zero.
3. **Dispatch box**: a real text field, "Give the team a job, or ask anything", a Bot picker on
   the right (default: the main Bot; a menu of the visible Bots), and the round send button
   (white when there is text). Enter sends the text to the chosen Bot as a normal message and
   opens that chat.
4. **Two columns** (one on phone):
   - **Needs you** (with the amber count, and "Open the list" on the right).
     - The **Next up** card (`.next`): the first open item from `/api/waiting`. Amber outline,
       "NEXT UP" label, time left when it expires, title, "Bot · kind", the detail (code block for
       approvals, text otherwise), the rule line, then buttons. Buttons follow the item: the
       approval's own options (first one primary), "Take control" (amber) for a handoff, "Open
       the chat" otherwise. "Later" (ghost) skips to the next item without changing anything.
     - Under it, up to three more items as quiet rows (`.q-row`) that open Waiting on you with
       that item selected.
     - When nothing waits: the all-clear card (`.allclear`): green check, "All clear", "Nothing
       needs you right now."
     - After you act, the card folds to its receipt for a moment and the next item slides in.
   - **Your team** ("New Bot" on the right): one card per visible Bot (`.tcard`, two per row).
     Step one has no screen picture: avatar 36 with presence, name, role, the status line in
     its state color, time of the last message. A click opens the chat. A "Watch" icon button
     shows on hover and opens the chat with the Screen docked.
5. **Today** ("All activity" on the right): one card. A row of figures (`.stats`): tasks done
   today, routines that ran today, spent today, and share of this month's limit. Under it the
   five most recent Activity rows in the feed style. A figure whose data cannot be loaded is
   left out, not shown as zero.

Data: `/api/waiting`, `/api/activity`, `/api/usage`, the Bot list, and live events (`waiting`,
`activity`, `status`, `bot`). Home needs no new server API. The Waiting module exposes what Home
reuses as `MB.waiting` (`data()`, `answer(item, k)`, `act(id, action)`, `open(item)`), so the two
never disagree.

### 5.3 Chat

Mockups: `desktop-chat.png`, `desktop-chat-screen.png`, `desktop-details.png`, `phone-chat.png`.

| Part | Spec |
| --- | --- |
| Top bar | Left: one button (`#bot-pill`, styled as `.who-btn`) with avatar 30 and presence, name, and "role · state" under it. State text takes the state color. Click opens Details. Right: the **Watch** button (`#screen-btn`, styled as `.watch`): a monitor icon tile, "Watch", and a mono line "LIVE" with a blinking dot while the Bot works, "IDLE" otherwise; it reads "You're driving" in blue while you have control and looks pressed while the Screen is open. Then a Details icon button. |
| Messages | The Bot's text has no bubble. Yours is a `--bg-3` bubble, right aligned, max 80% wide, radius 16 with a 4 px bottom-right corner. Messages from other Bots get a 2 px left line and a "From Scout" label. Time stamps are centered mono eyebrows. Keep `.msg-row.user .bubble` and `.msg-row.bot .bubble` in the markup. |
| Ask cards | One shape (`.ask`) for every card that needs you. Head: amber mono label with the kind ("NEEDS YOUR APPROVAL", "YOUR CALL", "NEEDS YOUR ACTION", "PRIVATE FORM") and the time left on the right. Then the title, the detail, the rule line, and the actions. Approvals show their options as buttons in a row: first primary, second secondary, the rest ghost. Questions show their options as stacked rows with the letter key cap. A handoff shows "Take control" (amber) above its options. The card keeps the classes `.bubble.question`, `.option[data-k]`, `.approval-rule`, `.approval-expires`, `.approval-detail`. |
| Receipts | An answered card folds to one line: a check, what you chose in bold, the title, and the time in mono on the right ("Approved · Send the email to Lena · 9:14 AM"). A denial or an expiry uses a grey mark. Click the line to unfold the card and read it again. The folded content stays in the page (height zero), it is not removed. |
| Drafts, login form, create-Bot, file cards | Same card shell and buttons. An email draft shows To and Subject in a small header grid and the body under it (`.mail`). |
| Working | The typing bubble becomes the **work trail** (`.trail`): spinner in the Bot's color, "Working", a mono timer counting up from when it started, then "Watch" (`#watch`) and "Stop" (`#stop`) as ghost buttons. Under it, the last three status lines the Bot reported in this run, the newest one bright. The list is kept in the page only; it starts empty after a reload. |
| Message box | In the page under the messages (not floating): `--bg-2`, border `--line-2`, radius 16, max 720. A text area that grows to 6 lines; Enter sends, Shift+Enter makes a new line. Bottom row: Attach, model picker, effort picker on the left; Voice and Send on the right. Send is a 32 px circle with an up arrow, white when there is text. The "SuperBot · open source, self-hosted" line moves to the end of Settings, General. |
| Scroll button | 32 px circle, 12 px above the message box. |
| Empty chat | The Bot's avatar at 72 bobbing, "Message Anchor to get started", and up to three suggestion buttons (the existing prefills). |

### 5.4 Details sheet

> Part 0.6 turns this panel into one scrolling About sheet with no tabs.

Mockup: `desktop-details.png`. 372 px sheet. Head 56: avatar 30 with presence, name (click to
rename, as now), "role · runs on", close. Underline tabs:

- **Overview**: Computer card (state, what it is doing, opens the Screen), Routines with switches,
  Quick actions.
- **Profile**: Lane and Soul, each with an Edit link on its section title.
- **Settings**: Runs on, Notify me, Hide from the left column, and Delete Bot as a danger button
  at the bottom.

`MB.detailsSection` gains an optional `tab` ("overview" by default). Lane and Soul register with
`tab: "profile"`, Notify with `tab: "settings"`. Between 761 and 999 px it is a drawer; on phone
it is full screen with a back arrow.

### 5.5 The Bot's screen and Take control

Mockups: `desktop-chat-screen.png`, `desktop-hands.png`, `desktop-control.png`,
`desktop-hands-control.png`, `phone-hands-control.png`.

The Screen is a sheet (`#screen`) with four parts:

1. **Head**, 56 px: avatar 22, "Anchor's computer", a mono state chip, then the size, full
   screen and close buttons. The chip reads "LIVE" with a blinking dot while the Bot works,
   "IDLE" when not, "NEEDS YOUR ACTION" in amber, or "YOU'RE DRIVING · 0:42" in blue with a timer
   that counts from the moment you took control.
2. **The picture** (`.monitor`, radius 10) with a ring that shows the state: a thin ring in the
   Bot's color while it works, amber while it needs your action, and a 2 px blue ring with a soft
   6 px halo while you drive. A click or tap on the picture still takes control. The stream
   inside is unchanged.
3. **"What Anchor is doing"** (docked view only, and only when the Activity module is present):
   the live status line on top while the Bot works, then its six most recent Activity rows with
   times in mono. Loaded from `/api/activity?bot=<id>&limit=6` and kept fresh by `activity` and
   `status` events.
4. **Foot**, at least 64 px: one sentence and one button (`#screen-take`).

| State | Sentence | Button |
| --- | --- | --- |
| Watching, Bot working | "**Anchor is working.** Signing in to the portal" | "Take control", white, with the hand icon |
| Watching, Bot idle | "**Anchor is idle.** You can still use its computer." | "Take control", white |
| Needs your action | "**Do-it-all is waiting for you.** It stopped at a step only you can do." | "Take control", amber |
| You are driving | "**You have the mouse and keyboard.** Anchor is paused and takes a fresh look when you hand back." | "Give back control", blue |
| You are driving, after a handoff | Same sentence | "Done, hand back", blue |

**Needs your action.** A Bot asks for your hands with a handoff question (it exists today:
`question.handoff`). While one is open for the Bot on screen and you are not driving, an amber
banner sits above the picture: "**Do-it-all needs your action.**" plus the handoff's title, with
its own amber "Take control" button. In the chat, the handoff's ask card has the same button.
Giving control back answers the handoff with "Done", as today.

State is never color alone: the chip, the sentence and the button all change together. Closing
the Screen gives control back, as today. Sizes (docked, big, browser full screen), the 20-second
keep-alive and every control call stay as they are.

Phone: the Screen is always big. Head 52 with a back arrow, the chip and nothing else; the
picture edge to edge; "What it is doing" under it; the foot above the safe area with a 44 px
full-width button.

### 5.6 Waiting on you: list and detail

> Replaced by Part 0.2 (Today). The answer calls and the row contents described here still apply.

Mockups: `desktop-waiting.png`, `desktop-waiting-decision.png`, `desktop-waiting-empty.png`,
`phone-waiting.png`, `phone-waiting-item.png`. Uses `layout: "full"`. The top bar shows the
title and "3 need you" or "All clear".

**List** (372 px, `.in-list`): mono section labels "NEEDS YOU · 2" (amber), "WAITING ON OTHERS ·
1", and "PARKED · 2" (collapsed until clicked). Row (`.in-row`): avatar 24, title, "Bot · kind",
and for approvals the first line of the detail in mono (cut with an ellipsis), then the time
on the right: time left in amber when it expires, otherwise how long ago.

**Detail** (`.in-detail`), for the selected row:

- Amber mono eyebrow with the kind, chips (Blocking, Money or job, the deadline), time left.
- Title, 21 px.
- "Scout asked 12 min ago", with "Open the chat" on the right.
- The detail: a code block for approvals, plain text otherwise, and the rule line ("Why it asks").
- A "what happens next" box (`.nextstep`), one fixed sentence per kind. Approval: "If you
  approve, {Bot} continues right away. If you deny, it stops and tells you." Handoff: "Take
  control, do the step, then hand back. {Bot} carries on from there." Question or decision:
  "{Bot} continues as soon as you choose." Others: none.
- **Action bar** pinned at the bottom (`.actbar`): for an approval, its options as buttons (the
  first primary with an `A` key cap, the second with `D`); for a handoff, "Take control" (amber),
  which opens that Bot's chat with the Screen big and control taken; for an item with a chat
  card, "Open the chat"; otherwise "Mark done". Then "Park" (ghost). On the right, a hint:
  `J` `K` next and previous. Waiting on others: "Got it". Parked: "Ask again" (expired
  approvals), "Bring back", "Done".

Keys (when no field has focus): `J` or Down, `K` or Up move the selection; `A` and `D` press the
first and second option of an approval; Enter opens the chat.

After an action the row is struck through for a moment, a toast confirms ("Approved"), and the
selection moves to the next item. With nothing selected or nothing open, the detail side shows
the empty state: "All clear. Nothing needs you right now. Your Bots will ask here when they need
a yes, a choice or your hands."

Phone: the list alone. Tapping a row opens its detail full screen with a back arrow and the
action bar above the safe area, buttons sharing the width.

### 5.7 Pages that keep their layout

These follow round 1's plan with the round 2 components. Mockups: `desktop-activity.png`,
`desktop-routines.png`, `desktop-library.png`, `desktop-memory.png`, `desktop-prefs.png`,
`desktop-new-bot.png`.

Shared: top bar with the title, an optional count in `--text-3`, and actions on the right (one
primary at most). `MB.view` gains an optional `subtitle()` for the count. A page that filters
starts with one toolbar row.

- **Activity.** One toolbar: a Bot select and one segmented filter for kinds. A card per day
  with a mono day label. Rows 40 px: mono time (58 px column), avatar 20, text 13.5 with the
  Bot's name in `--text`, chips on the right ("Denied" red, "Needs your OK" amber, cost in mono,
  "Routine", "File"). "While you were away" is one summary card on top with three figures. Raw
  tool text shows in mono, cut to one line, with the full text in `title`.
- **Routines.** Top bar: Templates (secondary) and New routine (primary). Grouped by Bot. Row:
  name, schedule and next run, a "last run" column, switch, "…" menu (Run now, Edit, History,
  Delete). The form is a standard modal; history is a drawer. A bad schedule shows the error
  under the field.
- **Library.** One toolbar: search, Bot select, type filter. Row: 32 px icon or thumbnail, name,
  "Bot · size · who sent it · when". Open, Download and Go to the chat are icon buttons that show
  on hover (always visible on phone). Clicking the row opens the file.
- **Memory.** Search on top. Underline tabs: Shared, then one per Bot (they keep `role="tab"`
  and the Bot's name). One card per section with a card header and "+". Pin, Edit and Delete show
  on hover; a pinned row always shows its pin in amber.
- **Settings.** Desktop: a 176 px side menu, content on the right. Phone: one underline tab row
  that scrolls sideways. Buttons keep `data-stab` and `.on`. Every tab starts with its title
  (21 px) and a one-line lead; `MB.settingsTab` gains an optional `lead`. A row is a label and
  hint on the left, the control on the right. Usage: three stat cards (spend against the limit
  with a 6 px meter, tasks done, busiest Bot), the By Bot table with mono right-aligned numbers,
  the 30-day chart, then the limit form. General ends with "SuperBot · open source, self-hosted".
- **New Bot.** 760 px modal, two columns. Left tile: preview 96, shapes in a 4-column grid of
  44 px tiles, colors as 20 px dots. Right: Name; Title and Runs on side by side; What it owns;
  Soul; Starting memory. Foot: "Let Anchor draft it" (ghost, left), Cancel, "Create Bot"
  (primary). Phone: full-screen sheet, one column. Keep every `#nb*` id; `#nb-error` stays a
  direct child of `.modal-body`.

### 5.8 Review (a place kept for it)

Mockups: `desktop-review.png`, `desktop-review-item.png`, `phone-review.png`. The Review page is
built on another branch. This build only makes room:

- A page registered with `id: "review"` lands in the main group after Waiting on you
  (`order: 15`) and gets the phone tab. With no such page, nothing shows: no dead link.
- Its count badge is neutral grey.
- The classes it needs (`.gallery`, `.gcard`, `.rv`, `.rv-stage`, `.rv-rail`, `.changes`,
  `.note`, `.vers`) are in `proto.css` for that branch to copy. Do not add them to the app here.

### 5.9 Command bar

> Part 0.3 turns the command bar into the box.

Mockup: `desktop-palette.png`. The existing Ctrl/Cmd K palette, restyled (`.palette`): 620 px,
radius 14, blurred backdrop, 52 px input with a search icon, rows 40 px grouped under mono
eyebrows (Bots, Pages, Settings, Commands), a 20 px avatar with presence on Bot rows, and a foot
with key hints (arrows, Enter, Esc). It lists every Bot (hidden ones marked "Hidden"), every
page, every Settings tab and every command. Expose `MB.openPalette()` for the left column's
button.

### 5.10 Phone summary

Mockups: `phone-*.png`.

- Top bar 52: title 17/600 on tab pages; back arrow, title and actions on inner pages.
- Bottom bar 56 plus the safe area, on `--frame`: icon 21, label 10.5/500; active is `--text`;
  Waiting carries the amber count.
- Bots list: rows 64 with avatars 40 and presence. Search and "+" are icon buttons in the top bar.
- Touch targets are at least 40 px; back arrows, tab buttons, and Take control are 44.
- Team cards on Home scroll sideways with snap. Nothing else scrolls the page sideways; only tab
  rows and segmented filters scroll inside themselves.
- Toasts sit under the top bar.

---

## Part 6. Step two (later, not in this build)

Each needs a server piece first, so each gets its own plan before it is built.

| Feature | What it adds | What it needs |
| --- | --- | --- |
| Live screen pictures | A small picture of each Bot's screen on the Home team cards, the chat's Watch button, and the Details computer card | The server saving a still of each awake Bot's screen every few seconds, and an address to fetch it |
| All screens | A wall of every Bot's screen with state rings (`desktop-screens.png`), reached from Home and the Screen head | The same stills |
| Timeline of the day | One lane per Bot on Home: blocks for work, amber marks where it needed you | Start and end times of each task from the server (Activity has the events; an API should pair them) |
| Work receipts in chat | A finished run stays in the chat as "Worked for 38 seconds · 6 steps · $0.02" and unfolds to its steps | The server keeping the steps, time and cost of each run with its message |
| Idle against asleep | A grey dot for a Bot whose computer is asleep | The Bot list reporting whether the computer is awake |

Until then: team cards have no picture, the Watch button shows an icon, and the Today card shows
figures and recent activity.

---

## Part 7. Build notes

### Do not break (the end-to-end tests and other modules rely on these)

- Ids: `#primary-bot` (contains the main Bot's name), `#bot-list` with `.bot-row` children,
  `#mb-nav` (see below), `#settings-btn`, `#search-btn`, `#new-btn`, `#view`, `#view-title`,
  `#view-body`, `#view-actions`, `#mb-tab-body`, `#messages`, `#input`, `#composer`,
  `#model-select`, `#effort-select`, every `#screen*` id, every `#nb*` id, `#details`, `#d-name`,
  `#toast`, `#watch`, `#stop`. Each id exists exactly once.
- `#mb-nav` wraps the whole middle of the left column: the main pages, the Bots block and the
  tools pages. Every page item inside it keeps `[data-view]`, and its badge keeps `.mb-nav-badge`.
- Classes: `.app.mobile-main`, `.msg-row.user .bubble`, `.msg-row.bot .bubble`,
  `.bubble.question`, `.option[data-k]`, `.approval-rule`, `.approval-expires`,
  `.mb-card[data-card]`, `[data-stab]` with `.on`, `[data-mobile-back]` (the first one in the
  page is the chat's back arrow, at least 36 px tall, and it leads to the Bot list).
- On a first visit at phone width the chat is showing and `#input` is visible; the Bot list is
  hidden while a chat is open.
- The Waiting on you page shows each approval's command text somewhere in `#view-body` without a
  click (the list row's mono line does this).
- Every page registered with `MB.view` shows some text and is taller than 40 px.
- Memory keeps `role="tab"` buttons named after each Bot. Draft cards keep "Send", "Edit" and
  "Discard" buttons, and Discard keeps the browser confirm box.
- `MB` registry calls keep working unchanged; every new option is optional.
- No error in the browser console on any screen.
- `scripts/e2e.sh` stays green: 28 pass and 1 slow skip with `E2E_FAST=1` before this work. Do
  not edit a test to make it pass.

### Server changes (the only ones)

In `server/src/main.rs`:

- Add `features/home.js` and `features/home.css` to `WEB_FILES`.
- Serve the two font files under `/fonts/` as `font/woff2` with a long cache time, embedded with
  `include_bytes!` and read from disk in the dev mode like the other web files. Only the listed
  names are served.

`cargo test` stays green. No new API, no new dependency.

### New `MB` options, all optional

`MB.view`: `group`, `layout`, `subtitle()`. `MB.settingsTab`: `lead`. `MB.detailsSection`:
`tab`. `MB.needs(fn)`. `MB.botState(bot)` returns `mine`, `needs`, `working` or `idle`.
`MB.avatarP(bot, size)` returns the avatar with its presence dot. `MB.toast(text, { kind })`.
`MB.openPalette()`. `MB.waiting` (from the Waiting module).

### Work packages

A1 goes first and alone. A2, B, C and D then run side by side, each in its own files.

- **A1. Foundation and frame** (`web/index.html`, `web/styles.css`, `web/app.js`, `web/fonts/`,
  `web/features/polish.*`, `server/src/main.rs`): tokens and aliases, fonts and their route, every
  component in 4.4, presence, the left column and rail, nav groups, top bars, sheets and
  breakpoints, modal and toast, the command bar, the phone bottom bar, the landing rule, the new
  `MB` options, and the page shell (`layout`, `subtitle`). Chat, Details and Screen must still
  work after A1, even if not yet restyled in full.
- **A2. Chat, Details, Screen** (`web/app.js`, `web/styles.css`, `web/index.html`): 5.3, 5.4,
  5.5, and New Bot's shell from 5.7.
- **B. Home and Waiting on you** (`home.*` new, `waiting.*`, `drafts.*`, `files.*`): 5.2, 5.6,
  the draft and file cards in 5.3, and Library from 5.7.
- **C. Activity, Routines, triggers, lanes** (`activity.*`, `routines.*`, `triggers.*`,
  `lanes.*`): their parts of 5.7, the Profile tab sections, and the New Bot fields.
- **D. Memory and Settings** (`memory.*`, `settings.*`, `rules.*`, `usage.*`): their parts of 5.7.

### Review checklist

A reviewer runs `scripts/ui-shots.sh` (demo data, every screen at 1280x800 and 390x844) and
compares each picture with its mockup in `mockups-v2/`, then checks 1024x768, 1440x900 and
1920x1080 by hand.

1. Nothing overlaps or is clipped at any size, with Details open and with the Screen docked.
2. The left column never disappears on desktop; it folds to the rail by the rules in Part 3.
3. Sheets have the 8 px gap and 14 px radius; top bars are 56 px (52 on phone).
4. Color rule: amber only where something needs you, blue only while you drive (plus focus rings
   and links), a Bot's color only for that Bot working, green only for done or on.
5. One primary button per group. Feature CSS has no hex colors and no font sizes off the scale.
6. Presence dots match the state everywhere a Bot appears.
7. Ask cards fold to receipts and unfold on click. Next up on Home advances after an action.
8. Take control: chip, sentence, button and ring change together; the timer runs; closing gives
   control back; a handoff shows the banner and "Done, hand back".
9. Waiting on you: J, K, A, D and Enter work; the detail matches the selected row.
10. Keyboard: Tab reaches every control, the focus ring shows, Esc closes menus, windows and
    sheets, Ctrl/Cmd K opens the command bar.
11. Phone: bottom bar and back arrows work, targets are 40 px or more, no sideways scroll.
12. Toasts never cover the message box or a window's buttons.
13. `scripts/e2e.sh` passes with the same counts as before, and `cargo test` passes.

---

## Part 8. Rooms

Approved as the phase after this redesign. The build spec is `docs/rooms-build-spec.md`; this
part is the design it follows. The decision record is `docs/adr/0006-rooms.md`. The reference is the room page in
`docs/ui-redesign/v3/` (`?s=room-notes`) and `docs/ui-redesign/mockups-v3/desktop-room-full.png`.

A room is a named group of Bots with one goal and one lead Bot. It exists so several Bots, each
on its own AI and key, can finish a project together without the owner, cheaply.

- **Where it lives.** A "Rooms" label and rows in the left column under Bots, like group chats
  next to direct chats. A room row shows up to three small avatars, the name, and a status line
  only when the room needs the owner or is working.
- **The page.** The goal as a headline, the members with the AI each runs on and who leads, then
  Needs you (the same quick rows as Today), The plan (pieces with one owner each and a state:
  needs you, working, waiting on another piece, done), Decided without you (one line each, with
  how it was decided, and Reopen), Room notes (the last four, "Show all"), and a field to tell
  the room something, which goes to the lead.
- **Guardrails, enforced by the server and not by prompts:**
  1. Bots write notes, not messages. A note has a type (Ask, Answer, Proposal, Objection,
     Decision, Done, Needs you) and at most 40 words. A longer note is refused. Long work goes
     into a file in the Library and the note links it.
  2. A note is sent to one Bot, and only that Bot is woken and reads it. Decisions go to the
     plan, not to everyone.
  3. No other note types exist. There is no way to post thanks or agreement. Silence is
     agreement.
  4. Bots read the plan (short) and the notes sent to them, never the whole history.
  5. A disagreement gets two rounds. Then the lead decides and records one line.
  6. Each room has a budget set by the owner. At the limit the room stops and asks.
  7. The room comes to the owner only for what cannot be undone: money, sending, posting,
     deleting, going live, going over budget, or changing the goal. The always-ask kinds and the
     owner's rules apply inside rooms too.
- **Starting one.** Ask for something big in the box and the main Bot proposes a room (name,
  members, plan, budget) for one approval. "New room" in the box does the same by hand.
- **Today.** Items from a room carry the room's name as a chip and "Unblocks N jobs".
- **To measure before promising anything:** words and cost per finished piece, with and without
  the guardrails, on the same task.
