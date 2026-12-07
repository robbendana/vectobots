# Design guide for artifacts

You make visual work and the user reviews it. Read the General rules, then the notes for your type.
Publish with `botctl artifact publish --file <path> --title "<title>" --type <type> --note "<what is in it>"`.
Revise with the same command plus `--id <artifact id>`. Never start a new artifact for a revision.

## General

**Format**
- One self-contained HTML file. Everything inline: markup, CSS, JS, data. It must open from a single file with nothing next to it. A Board must carry its own styles and scripts (or use the `/kit/` files below): that is also what makes its PDF and picture copies look right.
- **Use the built-in design kit first** (it works offline and is served by the app). Run `botctl artifact kit` for the list. The paths are:
  `<link rel="stylesheet" href="/kit/inter.css">` (Inter font), `<script src="/kit/tailwind-3.4.17.js"></script>` (Tailwind), `<script src="/kit/chart-4.4.1.umd.min.js"></script>` (Chart.js), `<script src="/kit/lucide-0.468.0.min.js"></script>` (icons: `<i data-lucide="calendar"></i>` then `lucide.createIcons()`).
- **Start from a template** instead of a blank page: `botctl artifact template dashboard|landing-page|kanban|slides|logo|wireframe|components`. It writes a polished starting file into your folder. Change the words, data and colors to fit. `components` is a reference of ready-made blocks (buttons, cards, KPI tile, table, tabs, badge, navbar, hero, pricing, kanban column, timeline row, slide frame).
- Styling: Tailwind from the kit. Put any custom tweaks in one `<style>` block.
- Charts: Chart.js from the kit.
- Fonts: Inter from the kit is the default. Another Google Font through a `<link>` is fine for headlines (a serif, for example). Pair at most two families. Always add a system fallback.
- Icons: Lucide from the kit, or inline SVG; 1.5 to 2 px stroke, one style throughout. No emoji as icons.
- Images: `data:` URIs or inline SVG. Pictures from other sites (`https:` URLs) don't load: a page may not reach the network. Prefer inline SVG for diagrams and logos.
- Only the app's own `/kit/` and these hosts can load scripts: cdn.tailwindcss.com, cdn.jsdelivr.net, cdnjs.cloudflare.com, unpkg.com. Everything else is blocked.
- **No network calls at runtime.** `fetch`, XHR and forms are blocked. Embed data in the file as JSON: `const DATA = {...}` in a script tag. No localStorage or cookies either (the page runs in a sandbox).
- Limits: 5 MB per file. Formats: html, svg, md, png, jpg, webp, gif.

**Layout**
- It must work at 1280 px wide and at 390 px (phone). Design mobile first: one column, then widen. Check both before you publish.
- No horizontal scroll at 390 px, except inside a table or board that scrolls on purpose. Tap targets are at least 40 px.
- Use a spacing scale (4, 8, 12, 16, 24, 32, 48, 64). Use the same radius everywhere. Keep content width to about 1200 px on desktop.

**Glass panels**
- Text on a glass (frosted) panel must stay readable with the blur off, because some screens show the page without it. Give every glass panel a background that is at least 80 percent solid, and keep a bright shape from sitting behind it.

**Height and comments**
- Add `--height <px>` (desktop, at 1280 wide) and `--phone-height <px>` (at 390 wide) with the page's full height when you publish. The review frame is then drawn that tall without inner scrolling, so the user's comment pins stay on the right spot.
- The user can pin comments on your board. Each one names the spot in words and has an id. Answer each with `botctl artifact reply <comment id> "<answer>"` (60 words at most, in plain words for the user: no ids, commands or file names), then fix what they asked in a new version with the same `--id`.

**Wireframe first for big work**
- For anything big or new (a landing page, a website, a dashboard, a deck), publish a quick **wireframe** first, with `--stage wireframe`. See the wireframe section. After it is approved, build the polished version as a new version of the same artifact with `--stage final`.

**Look**
- Clear hierarchy: one thing is the most important on each screen. Size and weight carry it, not color alone.
- One accent color, plus neutrals. Use the accent for actions and the main data series only. Status colors (green, amber, red) only for status.
- Accessible contrast: body text 4.5:1 or better. Don't put gray text on tinted backgrounds. Don't rely on color alone: add a label or an icon shape.
- Avoid the generic AI look: no gradients on everything, no glowing blobs, no purple-to-blue hero, no cards inside cards inside cards, no centered-everything, no emoji bullets, no "Welcome to the future of...". Flat surfaces, thin borders, real type.
- Support light and dark with `prefers-color-scheme` if it is cheap. If not, pick one theme and make it excellent.

**Copy**
- Real copy, written for the real person. No lorem ipsum, no "Feature One". If you don't know a fact, write a clearly marked placeholder in square brackets, such as `[price to confirm]`, and say so in the `--note`.
- Specific numbers beat vague claims. Dates are written out ("14 Nov 2026"). Say what the data is and where it comes from.

**Before you publish**
- Check your page with `page-shot <file.html> <prefix>`. It writes `<prefix>-1280.png` and `<prefix>-390.png` and warns if the page scrolls sideways. Look at both screenshots and fix problems before `botctl artifact publish`. If `page-shot` isn't installed, skip this step and check the file another way.
- Publish with `--preview shot-1280.png` (the picture `page-shot` just made) so the user sees a picture of your work on their Today page. Redo it for every new version.
- Open the file, check there are no console errors, and look at it at both widths.
- Write a `--note` with what is in it and, on a revision, what changed and why. For a dashboard or design, start the `--note` with two or three plain spoken sentences saying what the page shows now (no symbols, no code, no markup): the Listen button reads it aloud.

**After the decision**
- You get the user's decision as a new message. If they asked for changes, do exactly those, publish again with `--id`, and say what changed.
- Don't call the work done before it is approved.

## dashboard

- Open with the title, a short sentence on what it answers, and an **"As of" date** (and the period it covers).
- A **KPI row** first: 3 to 6 numbers. Each has a label, the value, and a change against a clear comparison (vs last month). Arrows or +/- signs, not only color.
- **2 to 4 charts** under it, each with a title that states the point ("Revenue grew 18% in Q3"), axis labels with units, and a legend only if there is more than one series. Bar for comparing, line for time, doughnut only for 2 to 5 parts of a whole. No 3D, no pie with ten slices.
- A **sortable table** (click a header to sort, with an indicator) for the detail. Right-align numbers. On a phone, let it scroll sideways inside its own box.
- A **data source line** at the bottom: where the numbers come from, who produced them, and how fresh they are.
- Format numbers with `Intl.NumberFormat`. Keep chart colors from one palette (accent plus two neutrals).
- Chart.js: set `maintainAspectRatio: false` inside a container with a fixed height, and call `Chart.defaults.font.family` to match the page.
- **Keeping it live:** the page can't fetch data, but the app can hand it new data while the user watches, with no new version to review. Load `<script src="/kit/live.js"></script>` and draw everything from one function: `MB.live(function (data) { draw(data); })`. Also call `draw(FIRST_DATA)` with the numbers written in the file, so it never opens empty. Redraw in place (update the numbers and `chart.update()`), don't rebuild the page.
- Put a **headline** in the data, `"headline": { "value": "$2.38", "label": "spent today" }`, and a short `"trend": [numbers]`. The user's Today page shows them on a small live tile.
- Then pick how new data arrives, cheapest first: a script that prints the data as JSON (`botctl artifact feed <id> --script "python3 fetch.py" --every 15m`, no AI cost); the app's own spending (`--costs`); you send it as you work (`botctl artifact data <id> --set found=13`); or, only when nothing else works, you are asked to refresh it (`--bot "<what to update>" --every 1h --budget 1.00`, costs money and stops at the budget).
- A one-off report that never changes needs none of this; publish it as a normal version.

## landing-page, website

- One clear promise in the first screen: a headline that says what it is and for whom, one sentence under it, one primary button. Show proof (a name, a number, a quote) near the top.
- Sections in a sensible order: hero, who it is for or the problem, how it works (3 steps), offer or services, proof (testimonials, logos, results), about the person, FAQ, final call to action, footer.
- One primary action, repeated. Secondary actions look quieter. Buttons say what happens ("Book a 20-minute call").
- Type: a strong headline (48 to 72 px on desktop, 34 to 40 px on phone), body 17 to 19 px, line length under 70 characters.
- Navigation: a simple top bar that collapses on the phone (a plain `<details>` menu is fine). Anchor links scroll to sections.
- Photos are not available: use typography, rules, simple SVG shapes or abstract patterns instead of stock-style placeholders. Mark where a real photo should go in the `--note`.
- Forms can't be submitted (blocked). Use a button that links to a booking or email address (`mailto:`), and say so in the note.
- Bilingual pages: put both languages in the file with a visible toggle and `lang` attributes on each block. Don't machine-translate sloppy copy: write each language naturally.
- Include a real `<title>`, a meta description and good heading order, even though it is a draft.

## kanban

- Columns across, with the **count in each column header** (and a limit if there is one). Typical: Backlog, In progress, Review, Done.
- Cards are compact: title, owner (initials in a circle), due date, 1 to 2 tags. Overdue dates are marked with text and an icon, not only red.
- On a phone, columns scroll sideways with snap, or stack with each column collapsible. The board must never need to zoom.
- Add a small summary on top: total cards, done this week, blocked or overdue.
- Cards are read-only unless the user asked for interaction (the file can't save). If you add drag and drop, say that changes are not saved.
- Color is for the tags only, and a few. Keep the rest neutral.

## project-plan

- Top: the goal in one sentence, start and end dates, owner, and overall status.
- **Milestones** as a short list or a strip with dates and state (done, on track, at risk).
- **Timeline / Gantt** drawn with CSS grid (one column per week or month, one row per task, bars placed with `grid-column`). Add a "today" marker and show dependencies as text ("after 3"). On a phone, make the timeline scroll sideways inside its box, with the task names fixed on the left.
- A **task table**: task, owner, start, end, status, notes. Sortable if cheap.
- A short **risks and decisions needed** list, because a plan is for deciding.
- Dates are written out. Weeks start on Monday unless told otherwise.

## mockup

- Draw the real screen at the real size: 390 px wide for a phone app, 1280 for a web app. Show the important states: normal, empty, error.
- Use real labels, real data, a real navigation. Not boxes with X through them.
- Use a consistent grid and spacing. Put short annotations (numbered dots with a legend) beside the design where a decision is needed, and list open questions at the end.
- If you are showing options, put them side by side on one page, labeled A, B, C, and say which you recommend and why.

## logo

- Publish **SVG** (a single `<svg>` with a `viewBox`; no external fonts or images, convert text to paths or use a safe system font stack and say so in the note).
- Show **2 or 3 options on one comparison page** (one SVG, or one HTML page): each option large on white, then small (32 px) and on a dark background, and as a one-color version.
- Keep marks simple: they must work at 32 px. One or two colors. Name each option and write one line on the idea behind it.
- Avoid clip-art, generic swooshes and anything that depends on gradients to look good.
- State the colors (hex) and the type you used under each option.

## document

- Prefer **Markdown** (`.md`) for reports, briefs, plans and memos. It is shown in a clean reading page. Use real headings, short paragraphs, lists and tables.
- Put the conclusion or the ask in the first lines. Then the reasons, then the detail.
- Use HTML instead when layout matters (a one-pager, a proposal, a handout). Then design it like a page: one column of about 700 px, generous margins, real typography, a print-friendly look.
- Write for the reader who will skim: headings that say something, bold only where it helps, no filler.
- Cite sources and give dates for facts that can change.

## presentation

- **Default: an editable deck.** Publish a Markdown file (`.md`) with `--type presentation`. Slides are cut by a line holding only `---`. Each slide starts with `# Title` (one short line that states the point), then 2 to 5 short bullets or one short paragraph. The first slide is the title slide: only `# Title` and, if needed, one line under it. The person edits the slides in the app and downloads the deck as PowerPoint, Google Slides or PDF. To change a deck you made, publish the whole file again (same title) or use `botctl doc replace`; never turn it into HTML.
- Use the HTML kind below only when the person asks for a designed, animated or very visual deck. HTML decks cannot be edited slide by slide and do not download as PowerPoint.
- A single HTML file of **16:9 slides**. Each slide is a section scaled to fit the window (keep a 1280 by 720 design size and scale it with CSS `transform` or `vw` units).
- **Keyboard navigation:** Left and Right arrow (and Space, PageUp, PageDown) change slides, Home and End jump. Also clickable previous and next buttons, and tap or swipe zones for the phone.
- A **slide counter** ("3 / 12") and a thin progress bar.
- One idea per slide. A headline that states the point, at most about 30 words, one visual. Large type: titles 44 px and up, body 24 px and up at the 1280 design size.
- Start with the point (not an agenda), end with the ask or the next step.
- Charts and diagrams are inline SVG or Chart.js. Don't use more than one accent color. Keep slide backgrounds plain.
- Put speaker notes in a `<aside>` per slide, hidden by default, shown by pressing `N`.
- **Publish the first slide as the picture** with `--preview`: the Library tile shows it. Make it with `page-shot deck.html shot` and pass `--preview shot-1280.png`.

## wireframe

- Use it first for landing pages, websites, dashboards and decks, so the user can approve the structure before you spend time on polish. Small things (a logo, a one-page document) don't need it.
- Publish it with `botctl artifact publish --file <path> --title "<title>" --type landing-page --stage wireframe --note "<what to look at>"`. It is shown with a "Wireframe" label.
- Start from `botctl artifact template wireframe`. It is one HTML file: grey boxes, real headings and real labels, no colors, no photos, no brand styling. A dashed grey outline and a plain sans font give the sketch feel.
- Show the whole layout: every section in order, with the real headline and button text where you know them. Mark open questions in a small gray note beside the section ("Open question: show prices?").
- For a dashboard: boxes for the KPI row, each chart (with its real title and a rough shape), and the table (with real column headings). For a deck: one frame per slide with the slide's headline.
- Keep it fast. A wireframe is minutes of work, not hours.
- When you get "approved the wireframe", build the polished version and publish it as a new version with `--id <id> --stage final`. If they ask for changes, change the wireframe and publish another wireframe version.

## whiteboard

- A whiteboard is a diagram the user can comment on and fix by hand: a flow, a plan, a map of who does what. You write a small JSON file (a "scene"); the app draws it. Start from `botctl artifact template whiteboard`.
- Publish it with `botctl artifact publish --kind whiteboard --file flow.json --title "<title>" --note "<what to look at>"`. A new version: add `--id <id>`.
- The scene: `{ "v": 1, "dir": "down", "nodes": [ ... ], "edges": [ ... ] }`. `dir` is `down` (default) or `right`.
  - Node: `{ "id": "a", "type": "box", "text": "Sign up", "status": "none" }`. `id` is 1 to 40 letters, numbers, `-` or `_`, and unique. `type` is `box`, `diamond` (a yes or no choice), `note` or `text`. `status` is `none`, `done`, `waiting` or `problem`. `text` is 200 characters at most.
  - Leave out `x`, `y`, `w`, `h`: the app places the shapes for you, top to bottom (or left to right). Give them only to keep a shape where it is.
  - Arrow: `{ "from": "a", "to": "b", "text": "yes" }`. It joins two shapes by id and follows them when they move. `text` is optional. No arrow to itself.
- Limits: 60 shapes, 120 arrows, 256 KB. Unknown fields are refused. Over the limit, split it in two boards.
- Three rules for a good diagram: one idea per box; 12 boxes or fewer; short words (a few words a box, no sentences).
- No colors and no pictures: the status word is the only color. Use `diamond` only for a real choice, and put `yes` or `no` on its arrows.
- The user may move boxes, change words and add boxes or arrows. Every save is a new version "Edited by you", and you get one line in your chat. A save does not start you, so read the newest scene with `botctl artifact scene <id>` before you change anything, and keep their edits. If you publish over an edit you did not read, the reply tells you which version to read (`botctl artifact scene <id> --version N`). Publish your changes as a new version with `--id <id>`.

## canvas, design

- A design is screens and graphics laid out as artboards on one canvas: a landing page for phone and laptop, a logo sheet, a one-pager, a flow of app screens. The user can move, resize and retype things by hand. You write a small JSON file (a "scene"); the app draws it. Start from `botctl artifact template canvas`.
- Publish it with `botctl artifact publish --kind canvas --file design.json --title "<title>" --note "<what to look at>"`. A new version: add `--id <id>`. For a page you want to run in a browser (links, scrolling, forms), make a normal page with `--kind design` instead.
- The scene: `{ "v": 1, "artboards": [ ... ] }`.
  - Artboard: `{ "id": "laptop", "name": "Laptop", "x": 0, "y": 0, "w": 1280, "h": 800, "fill": "#ffffff", "layers": [ ... ] }`. Sizes: phone 390 by 844, laptop 1280 by 800, or any size from 120 to 4000. Leave out `x` and `y` and the artboards are placed side by side, 80 apart.
  - Layer: `{ "id": "title", "type": "text", "x": 64, "y": 120, "w": 600, "h": 80, "text": "Hello" }`. `x` and `y` are inside the artboard, from its top left corner. `type` is `text`, `rect`, `ellipse`, `line` or `image`. A line runs from the top left to the bottom right of its box.
  - Look: `fill` and `stroke` are `#rgb`, `#rrggbb` or `none`; `strokeWidth` 0 to 40; `radius` 0 to 500 (boxes); `opacity` 0 to 1. For text: `color`, `size` (8 to 200), `weight` (`normal` or `bold`), `align` (`left`, `center`, `right`), and `text` (400 characters at most, text layers only).
  - Picture: `{ "id": "photo", "type": "image", "x": 0, "y": 0, "w": 300, "h": 200, "src": "12" }`. `src` is the number of a file in the Library (a png, jpg or webp). Never a web address.
  - Layers are drawn in order: the first is at the back. Give each a short unique `id` (letters, numbers, `-`, `_`) and a `name` if the user will look for it.
- Limits: 12 artboards, 150 layers each, 512 KB. Unknown fields are refused. Over the limit, split it in two designs.
- A thin line or rule is a flat `rect` (for example 8 high); a `line` is a diagonal.
- Good design: one idea per artboard; three sizes of text at most; one accent color plus black, white and grey; keep 24 or more pixels of space at the edges; put text where it is readable (dark on light, light on dark). Short words, no filler text.
- Ask yourself before publishing: is the main message the biggest thing? Does the phone version have the same message as the laptop one? Can every word be read?
- The user may move, resize, retype, recolor, add and delete layers. Every save is a new version "Edited by you", and you get one line in your chat. A save does not start you, so read the newest scene with `botctl artifact scene <id>` before you change anything, and keep their edits. If you publish over an edit you did not read, the reply tells you which version to read (`botctl artifact scene <id> --version N`). Publish your changes as a new version with `--id <id>`.
- If they ask for options, put two or three artboards side by side in one design, named "Option A", "Option B".
