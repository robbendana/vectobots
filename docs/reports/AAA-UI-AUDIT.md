# SuperBot (VectoBots & VectoCode) — AAA UI & Design System Audit

_Target deliverable: `docs/reports/AAA-UI-AUDIT.md` · Scope: Vanilla JS + HTML + CSS + Blocks architecture · Audited against `design-taste-frontend` (`tasteskill 2.5.1`), `scroll-craft`, `generative_ui`, WCAG/axe (`0 critical / 0 serious / 0 moderate`), EN + ES-MX parity, Desktop (`1280x800` & `1280x633` 150% zoom), Phone (`390x844`), Light/Dark themes, `tests/layout/no-pills-grep.js`, and MIT open-source forkability._

---

## 1. Executive Score & Diagnosis (Auditor 1 — Visual System & Design Taste)

SuperBot already has strong visual instincts hiding underneath layers of CSS patches: warm graphite surfaces (`#0b0b0a`–`#2c2b28` dark, `#efede8`–`#ffffff` light), zero-shadow flat hairline rhythm (`--line`), an expressive SVG **Blocks** cast (`web/faces.js`), and a sound two-edge layout model documented in `web/features/tidy.css` (`Edge 1 = 28px`, `Edge 2 = 76px` on mobile).

However, shipping six sequential styling eras without deleting earlier layers left the frontend in **stratified CSS debt**: **78 CSS files** (`75` sequential `<link>` tags and `78` `<script>` tags in `web/index.html`) fighting each other with **`107` `!important` overrides**, broken/undefined CSS variables, dark-mode contrast failures, unfinished Voice v2 markup, and leftover violet/SaaS fragments.

### Honest AAA Scorecard (`/10`)

| Dimension | Score | Verdict & Primary Culprits |
|---|---:|---|
| **1. Visual Hierarchy** | **5.5 / 10** | Good macro restraint in Chat and Costs, undermined by competing glow animations (`waiting.css:60`, `huddles.css:85-94`, `feed.css:60`), inconsistent `h1`/section-label sizing (`1.5rem` vs `1.875rem` in `usage.css:4`), and unstyled Voice v2 captions (`voice-v2.js:64`). |
| **2. Layout Rhythm & Edge Alignment** | **6.0 / 10** | `tidy.css` & `tidy-home.css` enforce crisp two-edge alignment on Today and Left Rail, but achieve it via fragile `:has()` rules, `-4.5px !important` negative face margins (`tidy-home.css:24,49`), asymmetric tap-zone hacks (`tidy.css:94`), and conflicting container paddings across 5 `tidy*.css` override files. |
| **3. Component & Surface Consistency** | **4.5 / 10** | Three competing button families (`.mb-btn`, `.k-btn`, `.rv-tb`), three switch implementations (`.switch`, `.cp-sw`, `.ch-sw`), three radius scales (`--r-sm..xl`, `--r-c..s`, hardcoded `9px`/`10px`/`11px`), undefined CSS variables (`var(--bg)` x17, `var(--accent)` x7, `var(--border)` x8), and `12px`–`10px` typography leaks. |
| **4. Motion & Micro-Interactions** | **5.0 / 10** | Intentional reduced-motion/Calm guards exist, yet non-composited animations violate `scroll-craft` & `motion.md`: `background-position` loops (`styles.css:979`, `feed.css:109-112`, `live.css:64`), `inset` transition (`voice.css:41,267`), continuous `40s` `poster` drift (`waiting.css:63`), and multi-layer `-webkit-mask-image` flicker (`voice.css:54`, `sober.css`). |
| **5. Mobile `390px` Ergonomics** | **6.0 / 10** | Bottom tab bar (`places.css:50-60`) and `44–48px` touch expansion via `::after` are solid, but VectoCode's hidden tab dropdowns (`code.css:346`), `12px` `<select>` controls on Voice v2 (`voice.css:287`, triggering iOS auto-zoom), `47px` vs `44px` tap inconsistencies, and `390px` vs `412px` test mismatch degrade ergonomics. |
| **6. Light/Dark & i18n Craft** | **4.5 / 10** | Severe Light/Dark contrast defects (`ai-cards.css:31` white text `#fff` on `#edebe6` `--you`; `artifacts.css` 40 hardcoded `#1d1d1d`/`#333` hexes; `styles.css:535` `#cfe2ff` link color; `accounts.css:35` `#fff`-tinted glyphs). Spanish coverage is strong via `web/i18n/es.js`, except `firstrun.js` has **zero** i18n calls, `login.html` wraps ES translation inside `/*claim*/.../*/claim*/`, and `larger` (`125%`) text hides footer icons (`tidy-home.css:99`). |
| **Overall Composite** | **5.25 / 10** | **Solid functional core, rough surface coherence.** Needs targeted token consolidation and bug-fixing—not a rewrite. |

---

### Root-Cause Diagnosis (Exact Code Evidence)

1. **Undefined CSS Variables Silently Failing to `transparent`:**
   - `var(--bg)` is referenced **16 times** (plus 1 fallback) across `web/features/tidy-settings.css:41,68,76,77,125,159`, `web/features/tidy-chat.css:43,44`, `web/features/feed.css:37`, `web/features/finish.css:31`, `web/features/updates.css:22`, and `web/seat.css:9,16,21,31,124`—yet `:root` in `web/styles.css` only defines `--frame`, `--well`, and `--bg-1`..`--bg-4`. Selects (`.ai-sels .s-select`), inputs (`.mb-input`), and steppers collapse to transparent backgrounds.
   - `var(--accent)` is referenced **7 times** (`web/features/voice.css:281,291`, `web/features/code.css:376`, `web/features/shell.css:117,170`, `web/features/inherit.css:7`, `web/features/brain.css:14`), falling back to un-tokenized `#d9692f` orange.
   - `var(--muted)` (`web/sober.css:561,735`), `var(--bg-hover)` (`web/features/artifacts.css:61,132,345`, `web/features/live.css:100`), `var(--border)` (`web/features/artifacts.css` x7, `web/features/accounts.css:152`), and `var(--warn)` (`web/features/passwords.css:25`) are undefined outside `styles.css` legacy aliases (`styles.css:55-58` omits `--muted` and `--warn` completely).
2. **Dark-Mode & Light-Mode Contrast Regressions:**
   - `web/features/ai-cards.css:31`: `.aic-tier.on { background: var(--you); color: #fff; }` — since `styles.css:29` remaps `--you` to `--bone` (`#edebe6` in Dark mode), active tier buttons render `#fff` on `#edebe6` (**~1.18:1 contrast — unreadable**).
   - `web/features/artifacts.css`: **40 hardcoded dark hexes** (`#1d1d1d`, `#3c3c3c`, `#2a2a2a`, `#222`, `#161616`, `#333`, `#444`) plus `web/features/files.css:74` (`#0b0c0e`) break Light mode.
   - `web/features/huddles.css:98`: `color: color-mix(in srgb, var(--you) 62%, #fff)` washes out Bot names on Light mode (`#fafafa` cream background).
   - `web/styles.css:535`: `.msg-row.user .bubble a { color: #cfe2ff; }` relies on `sober.css` override and fails Light mode when isolated.
3. **Never-Violet & Brand Drift (`design-taste-frontend` Violation):**
   - Violet `#8b5cf6` / `#6b5cf0` / `#7c4fd6` / `#9b7bff` leaks across first-party UI and brand SVG assets: `web/index.html:128,239,292`, `web/app.js:375,837,2442,3694`, `web/faces.js:146`, `web/features/firstrun.js:7,12`, `web/features/feed.css:104`, `web/features/feed.js:161`, and `web/features/code-parts.js:12`. Even the app's Quilt icon differs between `web/login.html:52` (`#f2a93b` amber) and `web/index.html:128` (`#8b5cf6` violet).
4. **Voice v2 Markup vs. CSS Disconnection:**
   - `web/features/voice-v2.js:36` renders only a static initial (`<div class="vc-face">B</div>`) instead of the Bot's **Blocks** SVG face (`MB.faceHtml`) and `.vc-dots` audio-reactive halo.
   - `web/features/voice-v2.js:64-65` appends bare `<p class="you|bot">` elements without the `.t`, `<b>`, and `<span>` markup targeted by `web/features/voice.css:57-68,270-273`, disabling all speaker borders, label typography, active cursor, and scroll polish.
5. **Typography & Weight Drift:**
   - `web/styles.css:45` aliases `--mono: var(--font)` (Inter), whereas `web/setup/setup.css:16` sets `--mono: "Geist Mono Variable"`, creating inconsistent type across setup vs. app.
   - Body/control copy drops below `13px`: `web/features/voice.css:287` (`12px`), `web/features/code.css:292,298,300` (`12px`), `web/features/shell.css:201` (`10px`), `web/controls.css:41` (`11px`), `web/setup/setup.css:62` (`11px`), `web/login.html:40` (`12.5px`), `web/features/ai-providers.css:5` (`13.5px`).
   - Font weights mix `400`, `500`, `550` (`login.html:37`), `600`, `650` (`setup.css:66`), `700`, and `800–900`.
6. **Residual Quarantined SaaS Clutter:**
   - `web/features/shell.css:198-260`, `web/features/shell.js:335-674`, and `web/features/accounts.js` retain `.pro-badge`, `.lic-strip`, `"Founding member"`, and `"Pro"` upgrade modal strings in the public MIT frontend bundle.
7. **Persona Copy Leak in Public MIT Templates:**
   - `web/features/firstrun.js:61` (`"I run a coaching practice"`) and `web/features/code.js:17` (`"My coaching site"` / `"Mi sitio de coaching"`) expose private persona wording in public MIT templates.

---

## 2. Unified AAA Design System Spec

**Core Principle:** Keep Vanilla JS + HTML + CSS + **Blocks** intact, and eliminate build-step friction. Extract all semantic tokens into **one documented `web/tokens.css`** loaded first in `web/index.html`, `web/login.html`, and `web/setup/index.html` (MIT-forkers only ever edit `web/tokens.css` to rebrand).

### 2.1 Token Architecture (`web/tokens.css`)

```css
/* ==========================================================================
   SuperBot (VectoBots & VectoCode) — Forkable Design Tokens (MIT)
   Rebrand in one place: edit --accent, --bg*, --surface*, --radius* below.
   Guardrail: --radius-sheet MUST stay <= 14px (tests/layout/no-pills-grep.js).
   ========================================================================== */

:root {
  color-scheme: dark;

  /* --- Surfaces (Warm Graphite; 90-95% neutral budget per design-taste-frontend) --- */
  --bg:           #0b0b0a;   /* Shell frame, sidebar, mobile tab bar */
  --well:         #0f0f0e;   /* Recessed tracks, inputs, stage canvas */
  --surface:      #141413;   /* Primary workspace / modal sheet */
  --surface-2:    #1a1a18;   /* Elevated cards & tiles */
  --surface-3:    #222220;   /* Active row, user message bubble, popovers */
  --surface-4:    #2c2b28;   /* Pressed segment, track fill background */

  /* --- Semantic Aliases (backwards-compatible with feature CSS) --- */
  --frame: var(--bg);
  --bg-1: var(--surface);
  --bg-2: var(--surface-2);
  --bg-3: var(--surface-3);
  --bg-4: var(--surface-4);
  --bg-hover: var(--hover);
  --border: var(--line);
  --muted: var(--text-3);
  --paper: #f6f4ef;

  /* --- Hairline Borders (8-14% ink alpha; zero blurred shadows at rest) --- */
  --line:         rgba(255, 250, 240, .08);
  --line-2:       rgba(255, 250, 240, .14);
  --line-3:       rgba(255, 250, 240, .24);
  --line-fld:     rgba(255, 250, 240, .34);
  --line-fld-h:   rgba(255, 250, 240, .52);
  --hover:        rgba(255, 250, 240, .05);
  --active:       rgba(255, 250, 240, .09);

  /* --- Ink --- */
  --text:         #edebe6;
  --text-2:       #b8b5ad;
  --text-3:       #99968e;   /* Verified >= 4.5:1 against --bg-1 / --bg-2 */
  --text-4:       #84817a;   /* Decorative dividers / disabled text only */

  /* --- Accent & Semantic Status (<= 3% of viewport; ZERO violet/purple) --- */
  --accent:       #edebe6;   /* Forkers: swap to warm copper #d97757 or cobalt #3b82f6 */
  --on-accent:    #161614;
  --bone:         var(--accent);
  --on-bone:      var(--on-accent);
  --you:          var(--accent);
  --you-soft:     var(--active);
  --you-bubble:   var(--surface-3);
  --you-bubble-line: var(--line-2);
  --signal:       #e2a33c;   /* Amber: ONLY "Needs you" / pending approval */
  --signal-ink:   #1a1204;
  --signal-soft:  rgba(226, 163, 60, .12);
  --signal-line:  rgba(226, 163, 60, .34);
  --warn:         var(--signal);
  --ok:           #5bc289;
  --ok-ink:       #062111;
  --danger:       #ec6d63;
  --danger-soft:  rgba(236, 109, 99, .11);

  /* --- Shape (Strictly <= 14px to pass tests/layout/no-pills-grep.js) --- */
  --radius-control: 6px;     /* Buttons, nav items, chips */
  --radius-field:   8px;     /* Inputs, selects, segmented trays, code blocks */
  --radius-card:    12px;    /* Cards, panels, tiles */
  --radius-sheet:   14px;    /* Modals & bottom sheets */
  --r-c: var(--radius-control); --r-sm: var(--radius-control);
  --r-f: var(--radius-field);   --r-md: var(--radius-field);
  --r-p: var(--radius-card);    --r-lg: var(--radius-card);
  --r-s: var(--radius-sheet);   --r-xl: var(--radius-sheet);
  --r-full: 999px;            /* STRICTLY reserved for no-pills-grep ROUND selectors */
  --radius: var(--radius-card);

  /* --- Spacing Scale (4px step harmonic rhythm) --- */
  --s-1: 4px;   --s-2: 8px;   --s-3: 12px;  --s-4: 16px;
  --s-5: 20px;  --s-6: 24px;  --s-7: 28px;  --s-8: 32px;
  --s-9: 48px;  --s-10: 64px;

  /* --- Controls & Layout Edges --- */
  --c-h: 36px;               /* Desktop unified visible control height */
  --c-h-mobile: 44px;        /* Mobile strict >= 44px interactive minimum */
  --edge-gap: 14px;          /* Phone horizontal outer card inset */
  --edge-inner: 14px;        /* Card internal horizontal padding (Edge 1 = 28px) */
  --edge-face: 36px;         /* Face column width + 12px gap => Edge 2 = 76px */
  --sidebar-w: 288px;
  --rail-w: 64px;
  --bar-h: 48px;

  /* --- Typography --- */
  --font: "Inter Variable", Inter, ui-sans-serif, system-ui, -apple-system, sans-serif;
  --code: "Geist Mono Variable", ui-monospace, "SF Mono", Menlo, Consolas, monospace;
  --mono: var(--font);       /* Tabular figures for currency & timestamps */
  --tnum: "tnum" 1, "cv05" 1;

  /* --- Restraint Motion (GPU transform + opacity ONLY) --- */
  --m-in:    150ms cubic-bezier(.2, .8, .2, 1);
  --m-out:   120ms cubic-bezier(.2, .8, .2, 1);
  --m-press: 90ms  cubic-bezier(.2, .8, .2, 1);
  --fast: var(--m-out);
  --move: var(--m-in);

  /* --- Popovers Only (cards remain flat 1px bordered at rest) --- */
  --float: 0 0 0 1px rgba(0, 0, 0, .55), 0 12px 32px -8px rgba(0, 0, 0, .65);
  --focus: 0 0 0 2px var(--surface), 0 0 0 4px color-mix(in srgb, var(--accent) 72%, transparent);
}

:root[data-theme="light"] {
  color-scheme: light;
  --bg:           #efede8;
  --well:         #e9e6e0;
  --surface:      #faf9f6;
  --surface-2:    #ffffff;
  --surface-3:    #f1efea;
  --surface-4:    #e6e3dc;
  --line:         rgba(28, 27, 25, .09);
  --line-2:       rgba(28, 27, 25, .15);
  --line-3:       rgba(28, 27, 25, .28);
  --line-fld:     rgba(28, 27, 25, .44);
  --line-fld-h:   rgba(28, 27, 25, .66);
  --hover:        rgba(28, 27, 25, .04);
  --active:       rgba(28, 27, 25, .08);
  --text:         #1c1b19;
  --text-2:       #524f49;
  --text-3:       #625f58;   /* >= 4.7:1 on #ffffff / #faf9f6 */
  --text-4:       #7c7870;
  --accent:       #1c1b19;
  --on-accent:    #faf9f6;
  --signal:       #86560a;
  --signal-ink:   #faf9f6;
  --signal-soft:  rgba(134, 86, 10, .10);
  --signal-line:  rgba(134, 86, 10, .30);
  --ok:           #1f6b43;
  --ok-ink:       #ffffff;
  --danger:       #ad322a;
  --danger-soft:  rgba(173, 50, 42, .08);
  --paper:        #ffffff;
  --float: 0 0 0 1px rgba(28, 27, 25, .10), 0 12px 28px -8px rgba(28, 27, 25, .18);
}
```

### 2.2 Typography Hierarchy & Weight Discipline
- Maintain **7 deliberate stops** (`13, 14, 16, 18, 20, 24, 28px` / `0.8125rem`–`1.75rem`) with **one rule:** prose, buttons, inputs, labels, and captions are **`>= 13px` (`0.8125rem`)**, except chart axes / SVG ticks / compact counters (`12px` min). Delete ad-hoc `.625rem` (`10px`), `.6875rem` (`11px`), `.71875rem` (`11.5px`), `12.5px`, and `.84375rem` (`13.5px`).
- **Inputs on iOS/Mobile (`390px`):** Force `font-size: max(1rem, 16px)` on all `<input>`, `<select>`, and `<textarea>` under `@media (max-width: 760px)` to stop Safari viewport zoom (fixes `voice.css:287`).
- **Weights:** Strictly **`400` (body/meta), `500` (sub-labels/pills), `600` (section titles/buttons/Bot names)**, plus optional **`650`/`700` ONLY on primary screen `h1`**. Remove `900` weights and stop mixing `650`/`550`.

### 2.3 Component & Elevation Rules (Resolving 3 Systems into 1)
1. **Unify `.mb-btn` + `.k-btn` + `.rv-tb`:** Keep flat hairline secondary buttons (`background: transparent; box-shadow: inset 0 0 0 1px var(--line-2); border-radius: var(--radius-control); min-height: 36px` desktop / `44px` phone) and flat high-contrast primary buttons (`background: var(--accent); color: var(--on-accent);` or `var(--signal); color: var(--signal-ink)` for Needs-You approvals). Remove 180deg `--p-top`/`--p-bot` gradient chrome from `.mb-btn.primary` and `login.html` button.
2. **Preserve `no-pills-grep.js` Compliance:** Buttons (`6px`), fields (`8px`), cards (`12px`), sheets (`14px`) stay strictly `<= 14px`. Only switches, Bot faces/avatars, status dots, pins, and horizontal meter fills (`ROUND` list) use circular radii.
3. **One Switch, One Select, One Surface Depth:** Consolidate `.cp-sw` (`code-parts.css:100`) and `.ch-sw` (`code-hood.css:10`) onto `.switch`, style selects consistently with `--well` / `--surface-2` + `--line-2`, and enforce max-two-nesting (`card > hairline row`).
4. **Eliminate Violet & Brand Mismatch:** Replace `#8b5cf6` / `#6b5cf0` / `#7c4fd6` / `#9b7bff` everywhere:
   - In **Quilt Logo** (`web/index.html:128,239`, `web/login.html:52`, `web/app.js:837`), unify all 4 tiles to Cobalt `#4f8cff`, Signal Amber `#e2a33c`, Leaf Green `#3fbf6f`, Coral Rose `#e65b7a`.
   - In **Bot Swatches (`web/faces.js:146`, `web/app.js:2442`, `web/features/firstrun.js:7`)** and **AI Hue (`web/app.js:375`)**: replace with Slate-Indigo (`#4361a8`), Warm Terracotta (`#d97757`), Deep Teal (`#1f8a88`), and Ochre (`#c98a2c`).

### 2.4 Preserving the **Blocks** Identity
- Keep `web/faces.js` and `web/faces.css` intact (10 geometric block shapes, 8 tempers, 10 live states, OKLCH `--cv` lightness clamping).
- Replace `svg.face { width: 45px !important; margin: -4.5px !important; }` in `web/features/tidy.css:37-38` and `web/features/tidy-home.css:24-25,49-54` with `transform: scale(1.12)` inside `overflow: visible` containers (zero `!important`, zero negative margins).

### 2.5 Motion & Performance Cleanup
- Remove `@keyframes run` (`styles.css:979`), `@keyframes fd-shim` (`feed.css:112`), and `@keyframes mk-sweep` (`live.css:64`) `background-position` sweeps; replace with opacity shimmer or GPU `transform: translateX(...) scaleX(...)`.
- In `voice.css:41,267`, remove `transition: inset .09s linear`; drive voice halo expansion exclusively with `transform: scale(calc(1 + var(--lvl, 0) * .18))`.
- Remove infinite `40s` `poster` drift (`waiting.css:63`), infinite `box-shadow` breath (`huddles.css:90-94`, `waiting.css:60`), and `filter: blur(.5px)` (`voice.css:235`). Keep calm 150ms hover/press micro-lifts (`transform: translateY(-2px)` card hover, `scale(.985)` button press).

---

## 3. Screen-by-Screen Redesign Recommendations

### Screen 1: Today (`web/features/waiting.css`, `waiting.js`, `feed.css`, `cards.css`, `tidy-home.css`)
- Strip `.wt-card.cd-hero::before` glow loop and `.fd-panel.fd-fresh::after` pulse; use `1px solid var(--signal-line)` + `3px` left accent bar on Needs-You cards.
- Unify `.wt-card` action buttons onto shared `36px` (desktop) / `44px` (phone) `--radius-control` (`6px`) (`waiting.css:91` switches from `11px` to `var(--radius-control)`).
- Replace `.fd-cook` violet (`#7c4fd6`) in `feed.css:104` with Copper (`#d97757`) and replace `var(--bg)` (`feed.css:37`) with `var(--well)`.
- Convert "Ready to review" & "Earlier today" lists into flush hairline-divided rows inside one clean section container, and allow `.wt-head` (`waiting.css:46`) to wrap gracefully on `390px` Spanish headers.

### Screen 2: Left Rail & Bot Wall (`web/features/shell.css`, `frame.css`, `places.css`, `rooms.css`, `groups.css`, `huddles.css`, `app.js`)
- Quarantine `.pro-badge`, `.lic-strip`, `.lc-sheet` behind the SaaS build flag.
- Remove dead `--pc` inline styles from `app.js:3694` and `web/index.html:292`; keep monochrome `18px` Lucide nav icons (`--text-3`, `--text` when active) with clean `var(--surface-3)` active state.
- Keep `Apps / Vault / Settings` labels visible across all text sizes (`100%`, `112.5%`, `125%`) instead of hiding icons (`tidy-home.css:99`).
- Fix `huddles.css:85-98` Light-mode bug (`color-mix(in srgb, var(--you) 62%, #fff)` -> `var(--text-2)`), remove skewed `::before` corner triangle (`huddles.css:86`), and remove infinite `hd-breath` animation (`huddles.css:90`).

### Screen 3: 1-on-1 Chat (`web/styles.css`, `web/features/tidy-chat.css`, `chatkit.css`, `app.js`)
- Standardize `.messages > .msg-row` around explicit structural modifiers (`.has-face` / `.no-face`), removing brittle `:has(> .mface)` cascades and negative `-6px` offsets.
- Fix `.bubble .md-table` scroll cues (`tidy-chat.css:43-44`) to use `var(--surface)` and `var(--line-2)`.
- Replace hardcoded `#cfe2ff` link color (`styles.css:535`) with `color: inherit; text-decoration: underline; text-underline-offset: 3px; text-decoration-color: var(--line-3);`.
- Keep compact inline `Cards` (`MB.card`) `<= 450px` without internal scrollbars; use `<details>` disclosure for long logs instead of `max-height: 160px; overflow: auto` nested scroll traps (`waiting.css:87`).

### Screen 4: Live Voice Call Overlay (`web/features/voice.css`, `web/features/voice-v2.js`)
- **Restore Blocks Presence (`voice-v2.js:36`):** Render `MB.faceHtml(bot, 76, voiceMood, { big: true })` inside `.vc-ring` alongside `.vc-dots`, updating `data-state` (`listening | thinking | speaking`) and GPU `--lvl`.
- **Fix Captions (`voice-v2.js:61-67`):** Render `<p class="t ${role === "user" ? "you" : "bot"}"><b>${esc(speaker)}</b><span>${esc(text)}</span></p>`, restoring the Bot-colored `border-left: 2px solid var(--cv, var(--line-3))` and `1.125rem–1.25rem` readability.
- **Fix `390px` Header & Controls (`voice.css:285-292`):** Set `.vc-tr select` to `font-size: max(0.875rem, 16px)` on `@media (max-width: 760px)`, bind `.vc-hold.down` to `var(--signal)` / `var(--signal-ink)`, and drop `!important` on `.vt-needb .mb-btn`.

### Screen 5: Apps & Connected Accounts (`web/features/accounts.css`, `web/features/accounts.js`, `finish.css`)
- Adopt **`.ic-tile` neutral card-badge standard**: `36x36px` crisp `#faf9f6` (`var(--paper)`) rounded `8px` square container (`inset 0 0 0 1px var(--line-2)`) holding authentic full-color brand SVGs — fixing Light-mode contrast (`accounts.css:35`).
- Remove `ap-tile` vertical color gradients (`accounts.css:11`); use flat `--surface-2` + `1px solid var(--line)` with a quiet `--ok` / `--signal` status dot (`8px`).
- Hide `stripe` and commercial SaaS tiles when `saas` is off.

### Screen 6: VectoCode (`web/features/code.css`, `code-parts.css`, `code-hood.css`, `code.js`, `code-parts.js`)
- Bump step captions (`.vx-sttxt small`) to `0.8125rem` (`13px`), keep desktop copy/strip interactive boxes `>= 40px` (`44px` mobile), and unify `.cp-sw` / `.ch-sw` onto standard `.switch`.
- Swap `var(--accent, #d9692f)` on `.vx-wait` (`code.css:376`) to `var(--signal)`.
- At **`1280x633` (150% laptop scaling)**, auto-collapse `.vx-team` (`304px`) to its `44px` icon strip below `1180px` effective width so Build Chat + Preview stay readable.
- Replace `"My coaching site"` (`code.js:17`) with `"Workspace site"` (`"Sitio del proyecto"`), and `"Violet"` (`code-parts.js:12`) with `"Slate"` (`"Pizarra"`).

### Screen 7: Library & Boards (`web/features/files.css`, `boardview.css`, `artifacts.css`, `design.css`, `live.css`)
- Purge 40 hardcoded dark hexes in `artifacts.css` and `files.css:74`; replace every `var(--border)` and `var(--bg-hover)` with `var(--line)` and `var(--hover)`.
- Replace `.bv .rv-stage` blurred dark shadow (`boardview.css:27`) with `1px solid var(--line-2)` inset framing.
- Ensure live Board KPI tiles (`live.css`) keep SVG axis/value labels `>= 12px` and react cleanly to `themechange`.

### Screen 8: Costs & Limits (`web/features/activity.css`, `activity.js`, `usage.css`, `tidy-settings.css`)
- Lock `.wd-amt` and `.usg-big b` to `1.5rem` (`24px`, `tabular-nums`) for unified headline hierarchy.
- Elevate `.lim-sec` (`usage.css:23`) to `0.8125rem` (`13px`) and allow `.wd-cap` (`activity.css:44`) to wrap cleanly on `390px` Spanish strings.

### Screen 9: Settings, First-Run & Login (`settings.css`, `bot-settings.css`, `ai-providers.css`, `ai-cards.css`, `passwords.css`, `rules.css`, `firstrun.js`/`.css`, `login.html`, `setup/setup.css`)
- Fix `.aic-tier.on` (`ai-cards.css:31`) immediately to `background: var(--accent); color: var(--on-accent);` (>13:1 contrast).
- Unify `web/login.html` and `web/setup/index.html` to import `web/tokens.css`, read `mb-theme` before paint, lift `ES` translation out of `/*claim*/.../*/claim*/` on `login.html`, remove gradient `<button>`, and standardize eyebrows to `0.8125rem` (`13px`).
- Replace `var(--bg)` in `tidy-settings.css` with `var(--well)` / `var(--surface-2)` so inputs/selects have visible recessed tracks.

---

## 4. AAA Design Spec for New `R5`–`R9` Surfaces

Every new `R5`–`R9` surface MUST ship built directly onto `web/tokens.css`, `MB.card` / `k-*` primitives, and `no-pills-grep.js` radii (`<= 14px`):
- **`R5` Guided BYO Setup Wizard, Three-Door Connector Catalog & Starter Workflows Shelf:** Full `MB.t()` EN/ES-MX parity, 2-group AI provider selector with inline `"Test connection"`, 3-tab Apps catalog (`Official & Local MCP | Inherited agy | Bridges`), Local Stdio MCP drawer with masked Vault env keys + 6-line handshake log, and 3 equal Starter Workflow cards on Today.
- **`R6` `n8n` / `Make` / `Zapier` Bridge Panel, `bridge_pause` Approval Card & Zero-Secret Blueprints:** Copyable HMAC webhook + pause checklist, compact `bridge_pause` Today card (`<details>` payload + `Approve & Resume` / `Cancel`), and zero-secret Blueprint Export/Import with privacy guarantee callout.
- **`R7` Boardroom Multi-Bot Voice & 90s Morning Executive Briefing Card:** 4-face Blocks strip (`scale(1.12)` active speaker via GPU transform, zero layout jump), speaker-attributed `.t.bot` captions, pinned verbal-approval Pause Bar, and top-of-Today 4-bullet 90s Briefing card with `scaleX` scrubber and `"Ask / Interrupt"` trigger.
- **`R8` Living Memory / Notion Sync Controls & One-Tap Playbook Rule Cards:** Index-First status strip (`<= 56px`), 2-column side-by-side Diff Approval Drawer (`1fr` on `<= 760px`), and calm Today Playbook rule cards (`Save Playbook` / `Not now` / `Edit wording`).
- **`R9` VectoCode Studio Single Visual Approval Card:** Compact header (`Pass`/`Fail` tests, axe, security badges), Before/After + Desktop/Phone segmented stage (`<= 420px` height), collapsed `<details>` diff/audit summary, and `Deploy to main & Verify SHA` + `Rollback` dock.

---

## 5. Phased Implementation Plan & Automated Verification Gates

### Phase 1: R5 AAA UI Pass (Foundation, Bug Fixes & R5 Surfaces)
1. Create documented `web/tokens.css` (single forkable MIT theme file) and load first in `index.html`, `login.html`, `setup/index.html`.
2. Fix undefined CSS variables (`--bg`, `--accent`, `--muted`, `--border`, `--bg-hover`, `--warn`), Dark/Light contrast failures (`ai-cards.css:31`, `artifacts.css`, `huddles.css:98`, `styles.css:535`, `accounts.css:35`), and non-composited animations.
3. Purge violet leaks & SaaS UI residue (`shell.css`/`.js`, `accounts.js`, `firstrun.js`, `code.js`).
4. Repair Voice v2 markup/CSS (`voice-v2.js`, `voice.css`), `login.html` ES/theme parity, `firstrun.js` i18n, and `1280x633` VectoCode collapse.
5. Ship R5 Setup Wizard, Three-Door Connector Catalog + Local Stdio MCP, and Starter Workflows Shelf cleanly on `web/tokens.css`.

### Phase 2: `R6`–`R9` AAA Feature Builds
Build every `R6`–`R9` panel directly on `web/tokens.css` without adding patch CSS files.

### Automated Verification Gates
1. `node scripts/js-check.js` (`0` errors; TypeScript installed in CI/env)
2. `node tests/layout/no-pills-grep.js` (`0` violations outside `ROUND`)
3. `node scripts/i18n-extract.js --check` (`0` untranslated strings across EN/ES)
4. `node scripts/privacy-check.js` (`0` findings)
5. `node scripts/e2e-a11y-smoke.js` (expanded to all 9 screens, Dark + Light, EN + ES, `1280x800` + `1280x633` + `390x844`, enforcing `critical=0, serious=0, moderate=0`, `paintMs <= 2000`)
6. `node scripts/tidy-lint.js` (`0` off-scale font sizes `>= 13px` / `>= 12px` chart tags, `0` off-weights)
7. `node tests/tap-targets.js` updated to `390x844` (`MIN = 44`) + Playwright visual E2E screenshots.

---

## 6. Open-Source Themeability, Ergonomics & Top-12 High-ROI Audit (Auditor 2)

_Independent read-only audit of `web/`, `tests/layout/`, and `scripts/` focused on open-source themeability/forkability, non-breaking AAA visual craft, and `390px` / `1280×633` (150%-scaled laptop) + bilingual EN/ES ergonomics._

### 6.1 Open-Source Themeability & Forkability Findings
1. **Multi-pass CSS cascade & specificity wars (`web/index.html:48-122`):**
   - `web/index.html` loads **75** `<link rel="stylesheet">` files sequentially; **78 CSS files** contain **183 `!important` rules**, **362 hex literals**, and **258 `rgb()`/`rgba()` literals**.
   - Selector chaining hacks (`html :is(input, select).mb-input.mb-input.mb-input` in `controls.css:12`, 5× `.mb-input` in `tidy.css:109`, 4× `.mb-input` in `mail.css:43-44`, 6-file `.mb-btn` height tug-of-war) make simple community overrides brittle.
2. **Five disconnected `:root` theme blocks:** `web/styles.css:9-96` duplicates the light palette twice; `web/setup/setup.css`, `web/seat.css`, `web/login.html`, and `web/claim.html` maintain divergent palettes.
3. **Undefined tokens & light-mode leaks:**
   - `--bg` is missing from `web/index.html` (`tidy-settings.css:41,68,76,77` selects/inputs collapse to transparent; `tidy-chat.css:43-44` table fades fail; `updates.css:22` done checkmarks lose contrast).
   - `artifacts.css` (`#1d1d1d`, `#161616`, `#333`, `#222`), `live.css:58` (`rgba(255,255,255,.13)`), `github.css:28`, `passwords.css:25` (`#9a6a12` = 3.69:1), and `web/app.js:3694` inline `PLACE_COLORS` break light mode and CSS-only rebranding.
   - Dual Inter font load (`web/styles.css:4-7` vs `web/kit/inter.css:1-8`).
4. **Canonical `--vb-*` + legacy alias layer (`web/tokens.css`, zero JS refactoring):** Map `--vb-bg-*`, `--vb-text-*`, `--vb-accent`, `--vb-r-*` (`<= 14px`), and `--vb-place-*` alongside legacy aliases (`--bg`, `--bg-1..4`, `--bone`, `--r-c..s`) so any fork restyles colors, surfaces, fonts, density, and place accents by editing one file.

### 6.2 Specific AAA Contrast, Focus & Micro-Interaction Fixes
- **Lift `--text-4` misused on readable text (`3.41:1` light) to `--text-3`:** `frame.css:40,62`, `tidy.css:65`, `controls.css:63,110,113`. Nudge light `--vb-text-2` (`#55524c` -> `#45423d`, ~9.6:1 on `--bg-1`) and `--vb-text-3` (`#63605a` -> `#54514b`, ~7.0:1 AAA on `--bg-1`/`--bg-2`).
- **Restore suppressed/low-contrast `:focus-visible` rings:** Fix `editors.css:22` (`outline: 0`), `code.css:10`, `code-hood.css:16`, `shell.css:324`, `sheets.css:9`, `sober.css:5` using a crisp two-layer opaque `var(--focus)` ring.
- **Restrained pointer-only micro-physics:** Gate `1px` hover lift + subtle light-mode top-edge sheen (`inset 0 1px 0 var(--vb-edge-top)`) + `60ms` `:active` detent strictly under `@media (hover: hover) and (pointer: fine)` + `:not([data-motion="calm"])` + `prefers-reduced-motion: no-preference`.

### 6.3 390px Phone, 1280×633 Laptop (150% Scaling) & Bilingual EN/ES Pinpoints
- **Spanish expansion (+40% to +111%):** `"What Bots may do"` -> `"Lo que pueden hacer los Bots"` (28ch); `"Try again"` -> `"Intentar de nuevo"` (17ch); `"Skills need your OK"` -> `"Las habilidades necesitan tu visto bueno"` (40ch); `"Boards"` / `"OK"` confirm default remain unlocalized.
- **390px Today card `.wt-btns` wrap (`tidy-home.css:102-106`, `cards.js`):** Long Spanish labels flip 3-button footers into tall 3-row stacks; switch to a `2 + 1` responsive grid (`Approve` + `Deny` side-by-side, `More` clean below).
- **390px Files & Tabbar (`files.css:173`, `styles.css:791-795`):** Wrap `.mbf-toolbar` search field above actions at `<= 520px`; tighten 5-tab `.tabbar button` padding for `"Biblioteca"` at `Larger` text.
- **1280×633 Laptop (`max-height: 680px`):** Keep sidebar footer labels visible (`shell.css:271` hides `.ft-lab`), compact `.bv-top`/`.rv-top`/`.rb-dock` vertical padding (`artifacts.css:191`, `boardview.css:140`), make `.orow .name` fluid (`clamp(168px, 30%, 236px)`), and replace `.ai-sels` width battles (`tidy-settings.css:108-110,174,249`) with `flex: 1 1 140px`.

### 6.4 Prioritized Top-12 High-ROI Changes (Non-Refactoring)

| Rank | Change & Target Files | Est. Diff | Impact |
|---:|---|---|---|
| **1** | Fix undefined `--bg`, light-mode `.mk-lines i`, & Vault `--warn` (`tidy-settings.css`, `tidy-chat.css`, `updates.css`, `live.css`, `passwords.css`) | **Tiny** (~12L) | Fixes transparent selects/inputs, broken fades, unreadable checkmarks & light thumbnails |
| **2** | Replace hardcoded dark hexes in `artifacts.css`, `github.css:28`, `styles.css:535`, & fix `.aic-tier.on` `#fff`-on-bone (`ai-cards.css:31`) | **Small** (~32L) | Eliminates unreadable dark-on-dark/white-on-bone contrast failures |
| **3** | Introduce single-source `web/tokens.css` (`--vb-*` + legacy aliases) across all entry HTML files (0 JS changes) | **Medium** | Consolidates 6 `:root` blocks for 1-file MIT fork theming |
| **4** | Restore & unify `:focus-visible` rings (`editors.css:22`, `code.css:10`, `code-hood.css:16`, `shell.css:324`, `sheets.css:9`) | **Tiny** (~12L) | Keyboard navigation clarity across every input, card, and tab |
| **5** | Restore Voice v2 Blocks SVG face, `.t > b + span` captions, GPU halo, & `16px` mobile selects (`voice-v2.js`, `voice.css`) | **Small** (~30L) | Brings live duplex Voice v2 UI up to full Blocks visual standard |
| **6** | Fix 390px EN/ES approval `.wt-btns` 2+1 layout (`tidy-home.css`, `waiting.css`) | **Small** (~14L) | Stops Spanish labels from stacking Today cards into 3 tall rows |
| **7** | Lift `--text-4` readable labels to `--text-3` & tune `--text-2` / `--text-3` light ink for AAA 7:1+ (`frame.css`, `tidy.css`, `controls.css`, `styles.css`) | **Tiny** (~15L) | Fixes `< 4.5:1` captions/placeholders & reaches AAA readability |
| **8** | Purge violet `#8b5cf6`/`#7c4fd6` (`PLACE_COLORS`, quilt icons, `feed.css`, `faces.js`, `firstrun.js`) + lift `login.html` ES out of `/*claim*/` + `firstrun.js` i18n | **Small** (~30L) | Consistent brand identity & full Spanish login/first-run parity |
| **9** | Compact `1280×633` (150% scaled) sidebar labels, `.orow .name`, & stage chrome (`shell.css`, `artifacts.css`, `boardview.css`, `styles.css`) | **Small** (~25L) | Protects workspace canvas & restores visible Apps/Vault/Settings labels |
| **10** | Fix 390px `.mbf-toolbar` wrap, `"Biblioteca"` tabbar spacing, & `.ai-sels` grid (`files.css`, `styles.css`, `tidy-settings.css`) | **Small** (~18L) | Prevents Spanish phone toolbar crowding & select wrapping |
| **11** | Add pointer-only `tasteskill` micro-physics & light-mode edge sheen (`sober.css`, `live.css`, `styles.css`) | **Small** (~25L) | Subtle 1px hover lift & press detent without breaking `no-pills-grep.js` |
| **12** | De-duplicate `.mb-btn`/`.mb-input` selector chains, `183` `!important`s, & polish Spanish dialog strings (`controls.js`, `es.js`, `team.css`) | **Medium** | Predictable community forks & complete Spanish localization |
