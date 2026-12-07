# VectoBots design strategy: the 19 decisions

## The guiding principle, in Rob's words

> "That mockup is the design concept for the full app. Every page has to follow that same
> principle, and that's what I fell in love with. I fell in love with that concept of VectoBots
> being like that: it looks playful, it looks colorful, it looks active. It's not a boring app.
> It's an app that you're engaged in. You can see it. It's an app that feels like it has motion,
> forward movement, aliveness, big colors, big cards. It's easy to use. It must be a delightful
> experience for the user to engage with the app, instead of a frustrating or stressful squinty
> experience where they have to read a bunch of little letters and try to figure things out.
> This is what I'm going for. This is unique in the market. No app like this is like this."
>
> Rob, 2026-11-17, 5:07 PM Mexico City

This comes before everything below. It applies to every page, including the ones the mockup
does not show. A page that is correct but grey, still, small or wordy is not done. The test for
any screen, before any other check: **is it playful, colourful and alive, with big cards, easy
to use, and nothing to squint at?**

### The balance, also in Rob's words (5:10 PM)

> "VectoBots should get things done, get them done effectively, with operational speed and
> operational velocity, while having fun and being engaged with your Bots. [...] The app must
> not feel overwhelming. If the app is too kinetic in its expression, it will overwhelm the
> user, so you have to find the right balance of having it feel alive, having it feel that it
> has forward movement, playful, colorful, but being extremely effective at helping the human."
>
> "The goal is clear: helping a human work with a team of Bots."
>
> "Surface only the layers that are relevant when they're relevant. All the other layers are
> dormant until they're relevant. An app screen that has a lot of things presented that are not
> relevant is just clutter."

What this means for a builder, as three tests on every screen:

1. **Work first.** Within two seconds the screen answers: what needs me, what is moving, what
   is done. Fun and motion serve that. If a flourish slows an action or hides an answer, it goes.
2. **Alive, not overwhelming.** Colour and motion go to what matters now: a Bot that is working,
   a thing that needs you, a job that just finished. Only those keep moving. Everything else
   moves once when it arrives, then rests (a resting face may blink or breathe, gently). Big
   moments (the burst, the card flying off) are short and happen once, on a finish or on your
   own tap. Never two loud things at the same time on one screen. The mockup already has this
   balance, which is one more reason to copy it and not to add motion on top of it freely.
3. **Only the relevant layer.** For each thing on a screen, ask: does the person need this right
   now? If not, it is not on the screen. An empty band disappears. Settings and details live one
   tap away on the thing they belong to (a Bot's About, an app's tile), not on the main screens.
   A layer wakes up when it becomes relevant: a cap appears when spend nears it, a plan tile
   turns amber near its limit, a lesson shows when it is learned.

---

Written 2026-11-17 for Rob, by the design strategist. Rob approved the list of 19 decisions and
asked for one recommendation per decision, covering how it works and how it looks, so that no
screen has to be rethought later.

**Status: approved by Rob on 2026-11-17, 4:39 PM Mexico City (all 19). Nothing here is built
yet.** This file wins over older spec sections where they differ. The differences are listed in "Changes to earlier decisions" at the
end. Screens in the remake are built from this file plus `docs/ui-redesign-spec.md` (tokens,
Blocks look, jobs contract). Bot faces stay with the faces thread and are not changed here.

Proposal pictures for the four most disputed screens are in `docs/design-strategy/` (copies in
`/mnt/project-files/strategy/pictures/`, with the page that draws them): `1-costs-two-meters.png`,
`2-new-bot-one-door.png`, `3-huddle-live.png`, `4-chat-readable.png`. They show the decisions, at
390 x 844. They are not finished designs for every state.

**The approved mockup is the spirit of VectoBots (Rob, 2026-11-17, 4:47 PM).** The mockup
"VectoBots Boards" (https://claude.ai/code/artifact/2e481e94-35a2-4a97-ba61-e657ed08e09b, frozen
copy at `docs/design-strategy/mockup.html`) is not changed by this file. Where this file and
the mockup differ on look, colour, layout of a screen the mockup shows, or motion, **the mockup
wins**. This file adds what the mockup does not show and may only improve on it in the same
spirit: colourful, playful, lively, animated, alive and moving forward. Part H lists what that
means in practice and the drift that was found and corrected. **The current build is never a
reference for look.** Where the build and the mockup differ, the build is wrong and gets remade
to the mockup, screen by screen (Rob, 5:01 PM: "That's the source of truth for Fable, not what
we have now").

Words: on screen the product is VectoBots; a work run is a "Sprint" (called "Project", then "Huddle" for one day, 2026-11-17); the group chat is a "Huddle" (Part J); code, routes and the
server keep their current names.

---

## Part A. The eight rules behind every decision

Each decision below is one of these rules applied to one part of the app. When a new question
comes up later, answer it with these rules first.

1. **One question per screen.** Today: what needs me and what is moving? Bots: who is on my
   team and what is each one doing? Library: what did they make? Boards: what is live?
   Costs: am I fine on money and on my plans? A screen that answers two questions gets split.
2. **Glance first, read second.** Status is a face, a meter, a colour or a picture. A sentence
   is the second layer. If a screen only works when you read it, it is not done.
3. **The main action is big, on top or under the thumb.** Never behind a small link, a "More"
   fold or the end of the page.
4. **Work always ends in a thing you can open.** A Library file or a Board, with a preview.
   Never a file path, never only a chat message.
5. **Two kinds of spend, never added together.** Money you paid (API keys) and plan allowance
   you used (subscriptions) are shown side by side and never summed into one number.
6. **Anywhere you would write a sentence, you can speak it.**
7. **Style is learned automatically and shown. Power is only ever granted by you.** Bots pick
   up how you like things and tell you. Permission to act without asking needs your tap.
8. **Bots use secrets. They never see them.**

Colour keeps its meaning from the approved look: amber = needs you, a Bot's colour = that Bot,
blue = you, green = done, red = a real failure only.

---

## Part B. The decisions

Each decision has four parts: the decision, how it works (back end), how it looks (front end),
and what it changes in what exists today.

### 1. Costs: plan usage next to API dollars

**Decision.** One unit of size, two states, two meters.
- Every run has a **size**: what it would cost at API prices. This already exists (`cost_usd`).
- Every run has a **state**: **Paid** (it ran on an API key, real money left your account) or
  **Covered** (it ran on a plan you already pay for).
- The Costs page opens with **two meters that are never added**: **Money** (dollars paid, against
  your monthly limit) and **Plans** (percent of each plan's allowance used, with its reset time).

A dollar figure that was paid is written plain and bright: `$2.97`. A figure that was covered
is written with a wave and dimmer: `≈$1.17`, always with a small "plan" mark. This one rule
holds everywhere a cost appears: Costs, Today cards, the "Done" line in chat, Sprints, caps.

Percent is used only where the provider really reports it, which is per plan account. Per Bot
and per task we show size (`≈$`), because a per-Bot percent would be invented.

**How it works.**
- `usage.billing` (subscription or api) is already stored per run. `/api/costs` returns two sums
  for every period and every grouping (Bot, Sprint, job, day): `paidUsd` and `coveredUsd`.
- Plan meters come from the readings the AI itself reports (Claude: 5-hour and weekly windows
  with reset times, already parsed in `limits.rs`). A plan with no reading shows "No meter
  reported" plus its runs and covered size. No guessed percentages. ChatGPT through Codex stays
  in this state until a real reading has been seen on Rob's server.
- **The monthly limit counts paid dollars only.** Today it counts everything at API prices, which
  is why $10.63 shows against a $190 limit although most of it cost nothing.
- **Bot caps and Sprint caps count size (paid plus covered).** A cap is a leash on how much work
  a Bot may do, and it protects plan allowance as well as money. On screen a cap on a plan Bot
  reads "≈$5 of plan use a month".
- **Plan reserve, new:** one setting per plan, "Bots may use up to 80% of this plan", so the
  rest stays free for your own use. It is enforced with the real account reading. This replaces
  the idea of per-Bot percent caps, which cannot be measured honestly.
- **Spike breaker, new:** if one Bot's size passes $2 in 5 minutes, or a quarter of its cap,
  the server pauses that Bot and raises one card. This is the guard against "$3 in seconds".

**How it looks.** The mockup's Costs page stays exactly as it is: three figure tiles (TODAY,
THIS WEEK, THIS MONTH with the blue block meter against the limit) and the "BY BOT, TODAY" card
with each Bot's face and a bar in its own colour that grows in. The strategy adds to that page
and removes nothing:
1. **The three tiles show paid dollars.** When plans covered work in that period, a second
   note in the tile says so, dimmer: "+ ≈$7.54 on plans".
2. **One more tile per plan, in the same tile style, right under THIS MONTH.** Label
   "CLAUDE PLAN · THIS WEEK". Big number "86%". The same block meter, with a small mark at the
   reserve line, turning amber above 85%. One line under it: "resets Wed 1:00 AM · 5-hour 12%".
   A plan that reports no meter shows "No meter reported" and its covered size.
3. **By Bot card, as in the mockup.** A paid bar is solid in the Bot's colour. A covered bar is
   the same colour, hollow with stripes. A Bot that used both shows both. The number at the
   right is `$2.97` or `≈$1.17`.
4. Below the mockup's content, added: "By Sprint and job" (top five, same bars), and the
   30-day chart with a solid layer for paid and a hollow layer for covered.

Laptop: the mockup's row of three tiles, with the plan tiles as a second row, By Bot beside
the chart.

Empty state: both meters at zero with one line each. "Money: what your API keys were charged."
"Plans: how much of your Claude or ChatGPT plan your Bots used."

**Changes.** Drop the caption "At API prices. On a subscription you are not charged this."
The mockup's three tiles and By Bot card stay. The "How it was paid" strip from the A2 thread
becomes the plan tiles and the hollow bars. Monthly limit: paid only.

### 2. Sprints: the live view and where the result lands

**Decision.** A Sprint is one goal, one team, one cap, one result, and it ends. It is a work
sprint, not a chat. On screen "Sprint" replaces "Project" everywhere. Long-lived grouping
(a client, a product) becomes a label you can filter by later, not a place.

The Sprints plan in `/mnt/project-files/huddles/huddles-plan.md` stands, including PR #18
(a Sprint cannot end without a result file). This section settles the look and adds three rules.

**How it works.**
- **Start:** goal (mic), team (the lead proposes, you can change), cap, and "What do you want
  back?" with three choices: Document, Board, or Let the lead pick (preselected).
- **Four stages, tracked by the server:** Planning, Working, Checking, Result. "Checking" is
  one capped pass where the lead checks the result against the goal before you see it.
- **Wrap-up reserve, new:** at 85% of the cap the server tells the lead once to wrap up and
  hand in the result with what exists. The last 15% may only be spent on the result.
- **Never empty-handed, new:** if the cap is hit with no result, the card offers "Add $X and
  finish" or "Take what exists". The second builds a "Partial result" document from the plan,
  the finished steps and the files, by template, with no AI run.
- **One result, one home.** A document goes to the Library, a board goes to Boards. Working
  files hang off the result as attachments. The result enters the review queue (decision 7).
- The cap counts size and the meter shows the split: "paid $0.40, covered ≈$0.72".

**How it looks (phone).**
1. **Header.** The goal as the title (19 px), then the stage rail: four big segments, the
   current one filled in the lead's colour and softly pulsing.
2. **Spend meter.** "$1.12 of $5.00" in big mono numbers, with blocks that fill.
3. **The team.** One card per Bot. The Bot working now gets a full card: 56 px face in its
   working mood and one sentence at 17 px ("Scout is comparing 6 CRMs"). Waiting Bots are
   compact: face, name, three words. This is the main cue for who is doing what.
4. **The plan.** Steps as big rows with the owner's face. They tick green as they finish.
5. **Just now.** The last three moments as big lines. The full notes are one tap away.
6. **Sticky bottom bar.** "Tell Anchor" box with mic, and Pause.

The team cards are the mockup's Bot tiles: each in its Bot's colour, the working one with the
glow and the running light along its edge, faces moving in their moods. One motion is new:
when a Bot hands work to another, a small block in the sender's colour jumps from its card to
the receiver's card. The spend blocks fill one by one, steps tick with a small pop, and the
finished Sprint gets the burst of blocks.

**When it ends.** A result card lands at the top of Today: a real preview of the document or
live board, the title, the team's faces, time taken, cost against the cap, and the four review
buttons. The Sprint stays listed as "Done, result ready" until you approve.

**Where Sprints live.** While running, a live tile on Today. Always, a "Sprints" section under
the Bot wall (phone: in the Bots tab). Started from the + button or from Today's box.

**Changes.** "Project" becomes "Sprint" on screen. The transcript is no longer the main view.
Adds the stage rail, the wrap-up reserve and the partial result.

### 3. Lead Bot first run

**Decision.** First run is meeting your lead Bot, not filling in a form, and it ends with a
proposed team and a first job, not with a "Ready" screen. Five screens, each with the lead's
face large (96 px or more) and reacting, large text, a mic where you describe things, progress
blocks on top, and Skip always visible.

1. **Connect an AI.** Big cards: "Use my Claude plan", "Use my ChatGPT plan", "Use an API key".
   Each says what it means for money in four words ("No extra charge" or "Pay per use").
   If the installer already connected one, this screen is a single confirmation.
2. **Meet your lead.** Name, colour and face on one screen, already filled in (Anchor), so
   "Next" works at once. The face changes live as you pick.
3. **Tell it about you.** One big mic box: "What do you do, and what should your Bots take off
   your plate?" Quick picks below (Email and calendar, Research, Writing, Social posts).
   The answer becomes the lead's focus and the first shared memory.
4. **Safety, on one screen.** Your monthly money limit (preset $20). Below it, as fixed
   promises and not as settings: "Always asks before sending, posting, paying or deleting."
5. **Your lead proposes a team.** The lead drafts two or three Bots from screen 3 on one team
   card. You approve, edit, or tap "Just the lead for now".

Then you land on Today with a "Get started" card (decision 18) and one suggested first job.

**How it works.** A fresh install already creates the lead Bot, so the flow edits that Bot.
It runs once (`first_run_done` in settings) and can be run again from Settings. Connecting
email and calendar is not part of first run because it takes about 20 minutes and would block
the first win. It is the first step on the "Get started" card. Time zone and language come
from the browser, not from a built-in default.

**Changes to the A2 thread's six screens.** AI comes first. Name and look merge. The cap
screen becomes the safety screen. The last screen is the team proposal itself, not a button.

### 4. New Bot creation

**Decision.** One door, and purpose comes first. New Bot opens on a single question with a big
mic box: **"What should this Bot do?"** Above it a two-way switch: One Bot or A team (up to 4).
Below it two buttons of equal size: **Let Anchor draft it** and **Set it up myself**. No link,
no fold, nothing at the bottom of a long form.

- **Let Anchor draft it** returns a draft card per Bot: face, name, title, what it owns,
  personality, AI, cap. Every part is tap-to-edit. One button: Create.
- **Set it up myself** is three short steps with a sticky Back and Next bar and the Bot's face
  pinned at the top so it comes alive as you go:
  1. **Job.** Title, what it owns, personality and focus. A "Let Anchor write this" button sits
     at the top of the step and fills all three from your one sentence.
  2. **Look.** Face, colour, name, how it moves. The face is 120 px.
  3. **AI and limits.** AI cards (decision 10), monthly cap, which apps it may use
     (decision 14), starting memory as an optional box.

**How it works.** The engine exists (`lanes.rs`, Build my team, spec 0.22). The draft call is
the same one for one Bot or a team. Nothing is created until Create. The limits of 4 Bots per
request and 12 visible Bots stay.

**How it looks.** Mic in the question box, in "what it owns", in personality and in starting
memory. Title is short and has no mic (decision 8). Option tiles for moods and AI are at least
64 px tall with 15 px labels. The on-screen word for "Soul" is "Personality and focus".

**Changes.** Replaces the two doors ("Let Anchor build it" for a team, "Make one by hand" as a
link) and the long form with the "More" fold and "Let Anchor draft it" at the bottom.

### 5. Today, the home screen

**Decision.** Today has five bands in a fixed order of urgency. A band with nothing in it
disappears. Nothing else ever lives on Today.

1. **The box.** "Ask, or give a job", with mic and Bot picker. 56 px tall.
2. **Needs you.** The mockup's amber cards, answerable in place: Bot face, the faint poster
   of the Bot in its colour behind, one-line question at 19 px, up to three buttons at 48 px
   with the first in amber, cost at top right. The top three are full cards, the rest are
   compact rows under "2 more".
3. **Ready to review.** Result cards with a real preview picture. Tapping opens review mode,
   one item at a time (decision 7).
4. **Working now.** One live tile per working Bot or Sprint: face in motion, one sentence,
   spend so far. On the phone the tiles scroll sideways.
5. **Live.** The mockup's live board tiles, two across, with numbers that tick and a small
   moving chart, and "All boards" at the right.

This is the mockup's Today (greeting and date, the box, Needs you, Live, Earlier today) with
two bands added between Needs you and Live. The greeting line stays.

Below these, "Earlier today": plain rows with cost. When bands 2 and 3 are empty a compact
"All clear" shows with the Bots at rest and three suggestion chips.

**How it works.** Fed by the existing sources: `/api/waiting`, jobs in review, working jobs,
pinned results. Add a cost field to waiting items. Ordering inside "Needs you" stays "what
unblocks the most work first".

**How it looks.** Laptop at 1280 x 633: two columns. Left, wider: Needs you and Ready to
review. Right: Working now and Pinned. Motion: a card pops in when it arrives, your answer is
stamped and the card leaves, a working tile has the running light, a finished job bursts once.

### 6. A Bot's chat on the phone

**Decision.** The chat is for reading and talking, and it is the screen where size matters most.
- **Header, as in the mockup:** a band in the Bot's colour with its faint poster drifting behind,
  back, the Bot's face at 48 px in its live mood, name at 19 px, and a status line at 15 px in
  the Bot's colour with today's spend ("Working: drafting the email · $0.31 today"). Right
  side: the Screen button (watch or take control of the Bot's computer). Tapping the face
  opens About this Bot.
- **Messages:** 17 px, line height 1.5, bubbles up to 88% of the width.
- **While it works:** the Bot's small face with the thinking blocks and one sentence, in a
  bubble where its answer will appear.
- **When it finishes:** the mockup's two lines under the answer: the steps chip ("4 steps ·
  $0.30", closed by default) and "Done in 2 min · $0.42" in green, or "≈$0.40 plan" when a plan
  covered it.
- **Results** appear as cards with a preview picture and Open. Approval cards sit inline with
  full-width 48 px buttons.
- **Message box:** 56 px, grows to 5 lines. Attach on the left, mic and send on the right.
  Every Bot answer has a Listen button.
- Answers are never folded away. A long answer shows in full, with Listen on top.

**How it works.** No new server work beyond the billing state on the "Done" line.

**Changes.** The phone header gets its face and status back (today it hides them). Text goes
from the current small size to 17 px.

### 7. Library and Boards

**Decision.** The rule already agreed stands: a file you keep is in the Library, a live page
you look at is a Board. What gets settled now is how things are organised: **one review queue
with three entrances, no folders, and previews everywhere.**

- **One review queue.** Everything waiting for your verdict (files, boards, Sprint results) is
  one queue. You enter it from Today ("Ready to review"), from the Library's top row or from
  Boards' top row. Review mode shows one item at a time ("2 of 5"), swipe for next, and the same
  four buttons in the same order in a sticky bottom bar: Comment, Approve, Ask for changes,
  Reject.
- **Library, as in the mockup:** the amber "To review" box on top with its Start button, then
  the mockup's chips (To review, Approved, All, then Kind and Bot, plus Sprint as a third
  picker), then "Everything": the grid of colourful previews, two columns on the phone, each
  with its state mark and kind label.
- **Boards, as in the mockup:** "New board" first, the three big colour tiles with their moving
  pictures (Design, Dashboard, Whiteboard), then "Your boards" two across with live previews.
  When a board waits for your verdict, the same amber "To review" box sits above "Your
  boards". Each board has a Pin to Today switch.
- **Opening one thing, as in the mockup.** A file opens under a band in its maker's colour:
  face, name, version chip ("v2 of 2"), the Sprint and job it came from, the "Checked" strip
  and the Bot's own words, with the four buttons in a bar at the bottom. A board opens with the
  same band, its LIVE mark and update time, the four buttons under it, and the box "Ask Ledger
  to change this" at the bottom. "New board" opens the mockup's sheet: What should it show (with
  the mic), Who builds it (Bot chips with faces), Keeps itself fresh (Live, Every hour, Once).
- **No folders.** Bots file things, you find them with search, the filter chips and the Sprint
  label. Folders would be a second system to keep tidy.
- **States on a tile:** To review (amber dot), Approved (green check), Changes asked (grey).
  Rejected items sit behind a filter with Restore.

**How it works.** This is the gallery's review door and the shared comments table, which
exist. A Sprint result enters as a file with source "huddle" (PR #18). No new system.

### 8. Voice everywhere

**Decision.** Three layers. Two are built now, one is parked.

1. **Dictate (now).** A mic sits inside every box where you are expected to write more than
   about four words. That includes: the box on Today, chat, "Tell Anchor", every goal,
   personality, "what it owns", memory, comments and pins, ask-for-changes, search.
   Not included: names, titles, numbers, addresses and passwords.
2. **Listen (now).** A Listen button on every Bot answer, every Library document and every
   result card. This already exists (Kokoro, on the server).
3. **Talk (parked until after the MVP).** A hands-free back-and-forth with one Bot: full-screen
   face, you speak, it answers aloud. It is built from layers 1 and 2 and needs no new engine.

**How it works.** One shared mic part (`MB.mic`) used by every box, so behaviour is identical
everywhere and the engine can be swapped in one file.
- Step 1: the browser's built-in speech (already built), wired into every qualifying box.
- Step 2: record in the browser and transcribe on the server with Whisper, which the Bot
  computer toolkit already installs. This works in every browser, keeps audio on your own
  server, and handles English and Spanish in one sentence, which the browser engine does badly.
- Setting: voice language English, Spanish or Auto.

**How it looks.** A 44 px mic at the right edge inside the box. Idle: outline. Listening: the
mic turns blue (blue means you), three blocks pulse, words appear in the box as you speak.
Tap to start, tap to stop, and it stops by itself after 3 seconds of silence. The text is never
sent on its own. You always press send.

### 9. Phone-first type and layout rules

**Decision.** These rules apply to every screen and are checked before a screen counts as done.

| Role | Phone | Laptop |
| --- | --- | --- |
| Screen title | 26 px, weight 680 | 24 px |
| Card title, question | 19 px, weight 620 | 17 px |
| Body: messages, sentences, inputs | 17 px, line 1.5 | 15 px (chat 16) |
| Secondary line | 15 px | 13.5 px |
| Small label (mono caps) | 13 px | 12 px |
| Big number (meters) | 32 px mono | 28 px mono |
| Smallest text allowed | 13 px | 12 px |

- **Text size setting, new:** Settings, You: three steps. **Mockup size** is the mockup's own
  sizes, untouched. **Large** is the table above and is what phones open on, because Rob had to
  squint. **Larger** is one step more. All sizes are written in rem so one setting scales the
  whole app. Bigger text is the one place this file goes past the mockup on purpose. Nothing
  else about the mockup's look changes with it: same colours, same tiles, same motion.
- **Touch:** every tappable thing is at least 48 px tall on the phone and 40 px on the laptop.
  The main button is 52 px and full width on the phone.
- **Cards, not lists.** A card holds one thing and at most: a face, a title, one sentence, one
  meter or preview, three buttons. More actions go in a menu on the card.
- **Main action placement:** in the first screenful or in a sticky bottom bar.
- **Word budget:** a card sentence is 12 words at most. Helper text is one line at most.
  Paragraphs appear only in Bot messages and documents.
- **Spacing:** 8 px grid. 16 px side gutters. 12 px between cards. 24 px between sections.
  Card radius 16 to 18 px, card padding 16 px.
- **Contrast:** hint grey is only for things you do not need to read. Anything you must read is
  at least the secondary text colour, which passes 4.5 to 1.
- **Tabs:** at most five on the phone: Today, Bots, Library, Boards, Costs. Apps and Settings
  open from the top bar.
- **Motion: everything the mockup does, kept, plus more in the same spirit.** The app should
  feel alive, jumping and moving forward. Every Bot face moves in every mood, gently when it is
  quiet (Rob's rule). The full list is in Part H. Motion still means something, as in the
  mockup, and it all stops under the system's reduced-motion setting.
- **Checked at:** 390 x 844 phone, 1280 x 633 laptop, and 390 x 844 with text size Larger.

**Changes.** Raises the look thread's proposed 16 px body to 17 px and its 46 px buttons to 48.
Adds the text size setting and the third check size.

### 10. AI provider per Bot

**Decision.** People choose between two kinds of AI, in plain words, on cards:
- **Plan:** "No extra charge. Shares your plan's limits." (Claude plan, ChatGPT plan.)
- **Key:** "Pay per use, in real dollars." (Anthropic key, DeepSeek key.)

Under the chosen card, one three-way choice in human terms: **Smartest, Balanced, Fastest**,
with the exact model name shown small. An "Exact model" option sits in the card's menu.
Non-technical users choose quality and speed, not model names.

**How it works.**
- Picked in New Bot step 3 and in About this Bot. The change applies from the next message.
  The card says: "Its current conversation starts fresh. Its memory stays."
- A provider that is not set up shows "Set up" and opens the setup in the app.
- **When a plan runs out:** the Bots on it pause calmly (this exists). One card per plan appears
  on Today: "Claude plan is used up until 6:10 PM. 2 Bots are waiting." Three buttons:
  **Wait** (the default, they restart on their own), **Use my key until then** (shows the
  ceiling in dollars and switches back automatically at reset), **Move these Bots**.
- **No silent spill from free to paid.** A Bot only falls back to a key if you set a standing
  rule on that Bot: "When my plan runs out: wait" or "use my key, up to $X a month".
  The default is wait.
- Plan reserve as in decision 1.

**How it looks.** AI cards at least 72 px tall: name, the one-line money meaning, and a state
(Ready, or Set up). A Bot's kind shows as a small "plan" or "key" mark on its Costs row and its
About sheet, not on its face.

**Changes.** Replaces the dropdown ("Claude subscription", "Uses your subscription"). The words
"plan" and "key" replace "subscription" and "API" on screen.

### 11. Plugins and secrets

**Decision.** For the user there is one idea: **"Apps: everything your Bots can get into, and
which Bots hold a key."** A connected account (Google, Slack), a saved website login, an API key
for a service and a 1Password item all appear as tiles in one Apps grid, with the same controls.
Behind the scenes there are different mechanisms. On screen there is one.

**How it works. Two tiers of protection.**
- **Sealed (the default, covers almost everything).** The secret never enters the Bot's
  process.
  - Website logins: the browser fills them, only on that login's own site (exists).
  - Connected accounts: the server adds the token when the Bot calls the app (exists).
  - API keys for a service: the Bot calls through the server, which adds the key and only
    forwards to that key's own address (new, same pattern as the AI and connector forwarders).
  - One-time codes: read from 1Password at the moment of sign-in (new, and removes most
    "take control" interruptions for two-step sign-ins).
- **Handed over (rare, explicit).** Some command-line tools must hold the key themselves. This
  needs your approval each time or a standing grant for one Bot, the output is scrubbed of the
  secret, and the tile is marked "A Bot can read this one". The app recommends a limited key.

**Sources.** A secret is either "Stored here" (the built-in Vault) or "From 1Password". 1Password
connects once with a read-only access token for one dedicated vault, as today. New: items are
read at the moment of use and cached encrypted for at most one hour, so removing an item in
1Password really removes access. Other password managers plug into the same small interface
later (list names, get one item, get a one-time code). Bitwarden is the likely second.

**Access.** Every tile has a list of Bots that may use it. The default is nobody but the lead.
The first time another Bot needs it you get a card: "Scout wants to use the Stripe login.
Allow once, Always for Scout, No." Every use is recorded: "Scout used Stripe login on
stripe.com, 2:14 PM". One tap removes a Bot. One switch on the Apps page, **Lock everything**,
blocks all secrets for all Bots at once.

**Adding one.** Never through chat. Either the private form (exists) or pick from 1Password.
New: if you paste something that looks like a password or a key into a chat box, the box stops
and offers "Save this to the Vault instead?"

**Before public launch (a hard requirement, not optional).** Bots run as a different system
user than the server, so the Vault files and server credentials are unreadable to them even if
a Bot is tricked. Today this is a guardrail, as `docs/logins.md` says plainly. For paying
strangers it has to be a wall.

**How it looks.** The mockup's Apps window, exactly: it opens from the Apps icon in the top
bar (full screen on the phone, a centred window on the laptop), with the title, the legend of
level dots (Read, Draft, Change) and tiles two across on the phone, four across on the laptop.
- **A connected tile, as in the mockup:** tinted in the app's own colour, its mark in a rounded
  square, green "On", the name, the account under it, the small marks of its services (Gmail,
  Drive, Docs), and a row of the faces of the Bots that may use it, each with its three level
  dots in that Bot's colour.
- **A tile that is not connected, as in the mockup:** dashed outline, mark, name and a real
  button, "Connect" or "Set up". Amber "Needs setup" when something is missing. A sign-in that
  expired uses the same amber: "Sign in again".
- **Added in the same tile style:** a saved login, a key and a 1Password item are tiles too.
  The line under the name says which it is ("Login · stripe.com", "Key", "From 1Password").
  The last tile is a dashed "Add app" tile. "Lock everything" is a switch in the window's
  header, beside the legend.
- Tapping a tile opens its sheet in the same look: per-Bot access as rows of face plus level
  dots you tap to change, recent uses, Remove. "Add app" opens a gallery of the same tiles plus
  "Custom app (paste an address)" and "Save a password or key".

The live build's Apps page (a plain list where every row says "Needs setup") is not a
reference. It is remade to the mockup's window.

**Changes.** *(Reversed by Rob, Nov 20 2026: the Vault is its own window, completely separate from Apps, and is a password manager. See `docs/vault-passwords.md`.)* The Vault moves from its own corner into Apps. The connectors-at-launch decision
(bring your own Google, Microsoft or Apple setup, no official app) stands.

### 12. Learning from approvals

**Decision.** VectoBots learns three kinds of things from three kinds of signals. All of it is
stored as plain sentences you can read, switch off or delete. It follows rule 7: style is
learned automatically and shown, power is only granted by you.

| What it learns | From | Stored as | Who decides |
| --- | --- | --- | --- |
| **How you like things** | Ask for changes, Reject reasons, pinned comments, your edits to a draft | A lesson: "Rob wants LinkedIn drafts under 150 words, no emojis" | Kept automatically, announced, one-tap Undo |
| **What a Bot may do without asking** | Your Approve and Deny answers | A rule: "Scout may add events to your work calendar" | Only you, with an explicit Yes |
| **How far to trust each Bot** | The running count of both | A track record (decision 17) | Only you |

**How it works.**
- **Lessons.** When you ask for changes or reject, the note that goes to the Bot also says: if
  this is a lasting preference, record it in one sentence (`botctl learn`). No extra AI run.
  The server enforces: one lesson per review at most, 25 words at most, no duplicates, and a
  newer lesson that contradicts an older one replaces it and keeps the date. A lesson about you
  or your style is shared by all Bots. A lesson about one Bot's job stays with that Bot.
  New table `lessons`: text, scope, source (the exact result or message), state, times used,
  last used. Kept lessons are written into the profile the Bots already read on every run.
- **Rules.** The existing rules engine. New: after three identical approvals in a row with no
  denial (same Bot, same action, same target), the card offers "Stop asking for this?"
  The server only offers when the target is narrow enough to picture. To make that possible
  for more actions, targets get narrower: a named recipient or your own address for sending,
  one calendar, one channel, one folder.
- **What can never be taught:** paying, posting in public, going live, deleting for good, and
  sending to someone new. These always ask.
- **Showing that it worked.** When a Bot applies a lesson, its result carries a small chip:
  "Used: short LinkedIn style". Tapping shows the lesson with Undo. Two chips at most per
  result. This is what makes the learning visible and correctable.
- **Fading.** A lesson unused for 90 days is listed in the weekly digest for a keep or drop.

**How it looks.**
- Right after you ask for changes and the Bot delivers, one line under the result:
  "Learned: keep LinkedIn drafts under 150 words. Undo".
- **"What I've learned"**: one page per Bot (in About this Bot) and one for the whole team
  (Settings). Three sections: May do without asking, How you like things, Facts about you.
  Every line is a plain sentence with where it came from (tap to see the moment), the date,
  an on-off switch, Edit and Delete.
- A weekly card on Today: "This week your Bots learned 4 things. Review".

**Changes.** Extends "Teach by answering" (spec 0.4) beyond single connected tools by narrowing
targets first. Adds lessons as a new kind of memory.

### 13. Notifications and interruptions

**Decision.** Three levels. Each thing is announced once.

| Level | What | How |
| --- | --- | --- |
| **Now** | Something needs you and work is blocked: an approval, a Sprint paused at its cap, a plan that ran out with Bots waiting, a sign-in or captcha, a spend spike, a failed scheduled job | Phone notification with sound |
| **Soon** | A result is ready to review, a Sprint finished, a job you asked for is done | Silent notification and a badge on Today, grouped ("3 results ready") |
| **Digest** | What got done, what was learned, what it cost | No notification. A morning card on Today. An optional daily notification at a time you pick |

- **Quiet hours** (default 10 PM to 7 AM, your time): nothing sounds. "Now" items wait.
- **An unanswered approval no longer turns into a No.** Today, no answer in 30 minutes counts
  as Deny, which punishes you for being away. New: the Bot parks that job as "Needs you" and
  carries on with other work. The card waits up to 24 hours. When you approve, the server tells
  the Bot to do exactly that step, with a one-time pass.
- On Android an approval notification carries Approve and Deny buttons for actions that can be
  undone. Anything that cannot be undone opens the card first.
- Per-Bot mute. One switch for "show details in notifications" (off = "Anchor needs you" only).

**How it works.** Web push from your own server through the installed phone app. No
third-party notification service holds your data. The message body is encrypted in transit.
Needs: push keys on the server, the service worker, a `notify(level, thing)` call in one place
and a per-thing "already announced" mark.

**How it looks.** Settings, Notifications: three rows (Now, Soon, Digest) each with a switch
and one example, then quiet hours and digest time. No per-event matrix.

### 14. Connectors and permissions

**Decision.** One ladder with four steps, shown as dots on every app tile and every Bot:
**Off, Read, Draft, Change**, the mockup's words and dots. In an app's sheet each step is spelled out in that app's own terms
(Gmail: read mail, write drafts, send and organise).

- **A level is what a Bot may attempt. An approval is what still needs your yes.** Even at Change,
  sending, posting, paying and deleting ask each time unless you taught a narrow rule
  (decision 12).
- **Least access by default.** The lead gets Read and Draft on everything connected. Every
  other new Bot starts at Off and gets access when it is created (New Bot step 3, or on the
  team card the lead proposes, so it is one approval) or on first need: "Scout needs to read
  your calendar for this job. Allow for this job, Always, No."
- **Connecting.** "Add app" gallery. The Google, Microsoft or Apple setup is a guided,
  Bot-led flow with a visible checklist that you can leave and resume (about 20 minutes).
  Several accounts of the same kind are separate tiles with labels (Work, Personal).
- **Health.** A tile is Connected (green), Sign in again (amber) or Off. An expired sign-in
  raises one card on Today, once.
- **Seen from the Bot:** About this Bot has a row "Can get into" with app marks and level dots.

**Changes.** New Bots default to Off instead of Draft. The top step keeps the mockup's name, "Change". (An earlier draft renamed it "Act". Reverted: the mockup's legend wins.)

### 15. Bot-to-Bot handoffs and the lead's role

**Decision.** The lead is the front door and the one who answers for the result. Every job has
exactly one owner at any moment.

- You can talk to any Bot directly. Work that needs more than one Bot goes through the lead.
- For each request the lead chooses one of three paths and the app shows which:
  **does it itself**, **hands it to one Bot** (the job shows "Anchor to Scout" and Scout's face
  becomes the owner), or **proposes a Sprint** ("3 Bots, cap $5. Start, or Just you do it").
  A Sprint always needs your tap because it spends more.
- **The owner's face is on the card, always.** A handoff changes the face and is logged with
  an arrow in "what happened". A job card shows its path as at most three small faces.
- **Disagreements:** two rounds, then the lead decides (as in the rooms design). What it decided
  is listed under "Decided without you" with Reopen. It comes to you only if the step cannot be
  undone, would pass the cap, or contradicts something you taught.
- **The lead checks before you see it:** the "Checking" stage of a Sprint, one capped pass.
- Other Bots cannot create Bots or start Sprints. They ask the lead.
- If the lead is paused (plan ran out), direct jobs with other Bots continue and Sprints wait.

**How it looks.** The handoff motion from decision 2: a block travels from one face to the
other. No other sign of Bot-to-Bot talk appears unless you open the notes.

### 16. Failure and recovery

**Decision.** Every problem uses one card shape, in calm words: **what happened, what was
tried, what you can do**, with one or two buttons. Red and the "failed" face are only for a
real failed run. Stops by cap, limit or your own hand are calm.

| Situation | What you see | Buttons |
| --- | --- | --- |
| Bot stuck (no progress 3 min: "stuck" face. 10 min: card) | "Scout has been stuck on signing in to Stripe for 10 minutes" | Look at its screen, Give a hint (mic), Stop |
| Key refused or out of credit | One card per key. Its Bots pause | Fix key, Move these Bots |
| Plan used up | As in decision 10 | Wait, Use my key until then, Move these Bots |
| Spend spike | "Scout spent $2.10 in 4 minutes. Paused." | Carry on, Stop |
| Server unreachable | The phone app shows the last Today it saw, greyed, with "Can't reach your server, last seen 2:14 PM" and retries. What you type is held and sent when it is back | Try again |
| Server restarted mid-work | Jobs show "Interrupted" | Resume |

**Undo, three classes, and the class is printed on every approval card and every record.**
1. **Undo here.** Files (versions kept, Trash), board changes, rules, lessons, Bot settings.
   An Undo toast for 10 seconds, and history afterwards.
2. **Can be reversed.** Things a Bot did in an app that have an opposite: an event created,
   a draft saved, a file moved, a label added. The server stores the reverse step when the
   action happens, and "Take it back" runs it.
3. **Can't be undone.** A sent email, a public post, a payment. These always ask first, and the
   card says "Can't be undone" in plain sight. That tag helps you decide faster.

**How it works.** A new action journal: who, what, where, the reverse step if one exists, and
its state. Each Bot's workspace is snapshotted at the start of a job, so "Put files back to
before this job" works. The stuck check uses the job's last-progress time, which exists.

### 17. Trust and autonomy levels

**Decision.** One dial per Bot with three named positions. Not a slider.

- **Ask first.** For new Bots. Asks before anything that leaves the computer or changes an app.
- **Ask when it matters.** Acts on its own for anything that can be undone or that you taught.
  Asks for anything that cannot be undone, for money, and for new recipients.
- **Trusted.** Acts on everything except the never list, and reports afterwards under
  "Did without asking", with Take it back where one exists.

**The never list does not unlock at any level:** paying, posting in public, going live,
deleting for good, sending to someone new.

**Earning it.** The server keeps a track record per Bot: asked, approved, denied, taken back.
When a Bot on Ask first reaches 20 approvals with at most one denial inside 14 days, a card
appears: "Scout has earned more freedom: 23 of 24 approved. Move to Ask when it matters?"
Up is always your tap. If you take back or reject two things a Bot did on its own within a
week, a card suggests tightening it. A **Pause all Bots** switch sits in the top bar menu.

**Order of checks, one function on the server:** the never list, then the app's level for that
Bot (decision 14), then the Bot's freedom level, then taught rules. A rule can only allow
something inside the app level and outside the never list.

**How it looks.** About this Bot, section "Freedom": a three-part control with one line under
each choice, and the track record as blocks: "24 asked, 23 approved". No badge on the face.

### 18. Empty, first-day and growth states

**Decision.** Every screen is designed in four states and is not done until all four have
pictures: **empty, first day (1 Bot), typical (3 to 6 Bots), busy (10 or more).**

- **Bots wall.** 1 Bot: the lead as one wide hero cell with a 96 px face, and a dashed
  "Build my team" tile. 3 to 6: two columns of full cells. 7 to 12: Bots that are working or
  need you stay full and come first, resting Bots shrink to face and name. Over 12: the rest
  are in "All Bots" with search.
- **Today, first day.** A "Get started" card with four steps and progress blocks: Meet your
  lead (done), Connect email and calendar, Give your first job, Add a teammate. It leaves when
  finished or dismissed.
- **Today, busy.** Top three "Needs you" cards in full, the rest compact, review mode for
  results. This keeps calm and speed together.
- **Library, Boards, empty.** Never a blank page. Three ghost tiles show what will appear, with
  the moving mini pictures from the mockup, and one button: "Ask a Bot to make something".
- **Costs, empty.** Both meters at zero with their one-line meaning. This is where people
  learn the two kinds of spend.
- **Costs, busy.** Top five Bots, then "All".

**How it works.** One set of sample data per state in the test tools, reused for screenshots
and for the public demo (see Part D).

### 19. Selling VectoBots later

**Decision.** Do not build for strangers now. Do make six cheap choices now so nothing has to
be torn out later.

1. **Who did it is always recorded.** Every approval, lesson, comment and rule stores its
   author. All permission checks go through one function. Today it answers "owner only".
   Team seats later become roles (Owner, Member, Viewer) inside that one function.
2. **Nothing of Rob's is built in.** Time zone, language, the lead's name and the money limit
   come from first run, not from defaults in code (the memory module defaults to Mexico City).
3. **Everything can be set up from the browser.** Connecting a plan or a key today needs
   commands on the server. A stranger needs to do it from the app: paste a key in the private
   form, or sign in to a plan with a code shown on screen. This is the largest gap for selling.
4. **All on-screen words live in one table.** English now, Spanish next, at no rebuild cost.
5. **Bots are walled off from secrets** (decision 11) before the first paying user.
6. **No tracking by default.** Nothing leaves the server except calls to the AI and the apps
   the user connected. This is a selling point. Keep it true.

Stays as decided: bring your own plan or key, no managed hosting, one person per AI plan.

---

## Part C. Ranking

Ranked by how many other screens depend on the decision and how much it hurts today.

**Foundations (everything else inherits these).**
1. Phone-first type and layout rules (9)
2. Costs: two meters (1)
3. AI provider per Bot (10)
4. Sprints and the result rule (2)
5. Library, Boards and the one review queue (7)
6. Today (5)

**The daily loop.**
7. Bot chat on the phone (6)
8. New Bot (4)
9. Lead Bot first run (3)
10. Voice everywhere (8)
11. Notifications (13)
12. Failure and recovery (16)

**The trust system (designed as one system, built after the screens above).**
13. Connectors and permissions (14)
14. Plugins and secrets (11)
15. Learning from approvals (12)
16. Trust and autonomy levels (17)
17. Handoffs and the lead's role (15)

**Applied as rules while building, not built as features.**
18. Empty, first-day and growth states (18)
19. Selling later (19)

### Build order for the remake

| Step | What | Why here |
| --- | --- | --- |
| 0 | Shared parts: type scale in rem, text size setting, card, meter, big button, sticky action bar, the mic box | Every screen uses them. Half a day, and no screen is built twice |
| 1 | Today, Bots, a Bot's chat, Costs with AI cards, and the Apps window in the mockup's look | The screens Rob opens most, copied from the mockup one by one. Costs carries the paid and covered rule everywhere. Apps is here because the built page looks nothing like the mockup's |
| 2 | New Bot, first run, mic in every qualifying box | The first impression |
| 3 | Sprint live view, result card, review queue in Library and Boards | Makes Sprints pay off |
| 4 | The Vault inside Apps, the access ladder, Freedom, "What I've learned" | The trust system as one piece |
| 5 | Notifications, failure cards, offline screen | Polish that makes it dependable |

Each screen ships with pictures in the four states of decision 18, at the three check sizes of
decision 9.

---

## Part D. What is missing from the list

Five things the 19 do not cover and that will come up within days.

1. **Work that repeats.** "Every morning, summarise my inbox." For an always-on team this is
   core, and the server already has routines and triggers. Undecided: how you create one
   (say it to a Bot, confirm one card), where you see them (a "Scheduled" row on Today and in
   About this Bot), and how a missed or failed run is reported.
2. **The Bot's computer on the phone.** Watching and taking control is Rob's number one use.
   Decision 6 gives it a button. The full-screen view, the handover moment and typing on a
   phone need their own rules.
3. **Updates and backups for people who host it themselves.** "A new version is ready", what
   changes, one-tap update, automatic backup before it, and how to go back. Needed before
   selling, and useful to Rob now, since every install today needs a typed OK and a laptop.
4. **Spanish.** Rob is bilingual and so are his likely first buyers. Decision 19 prepares the
   word table. Deciding when Spanish ships is still open.
5. **A demo mode with pretend data.** The public landing page is meant to be the app's own
   screens. The sample data from decision 18 can power it, if that is planned now.

---

## Part E. Changes to earlier decisions

Where this file differs from what is built or written, so builders do not have to hunt.

| Area | Before | Now |
| --- | --- | --- |
| Costs headline | One dollar total at API prices plus a caption | Two meters, Paid and Plans, never added |
| Monthly limit | Counts all runs at API prices | Counts paid dollars only |
| Per-Bot percent-of-plan caps | Planned as caps v2 | Dropped. Replaced by a reserve per plan |
| Plan runs out | Bots wait | Bots wait by default. Optional standing fallback to a key with a dollar ceiling |
| Word "Project" | On screen | "Sprint" on screen |
| Sprint at its cap | Stops | Wrap-up reserve at 85%. Never ends without a result |
| First run | Six screens ending in "Ready" | Five screens, AI first, ending in the team proposal |
| New Bot | Two doors and a long form | One question, two equal buttons, three short steps |
| Phone body text | 16 px in the mockup | 17 px by default on phones. The setting's first step is the mockup's exact sizes |
| Buttons on phone | 46 px proposed | 48 px, main button 52 px |
| Mic rule | "A sentence or more" | Any box where more than about four words are expected |
| Voice engine | Browser speech | Browser first, then Whisper on the server behind the same part |
| Unanswered approval | Deny after 30 minutes | Job parks as "Needs you". Card waits 24 hours |
| New Bot app access | Draft on everything | Off, except the lead. Granted at creation or on first need |
| Vault | Its own place | ~~Inside Apps~~ Its own window again (Rob, Nov 20 2026), a password manager; Apps stays apart |
| 1Password items | Copied into the Vault | Read at the moment of use, cached at most one hour |
| Teach by answering | Single connected tools only | Wider, after targets are narrowed. Offered after three identical approvals |
| Learning preferences | Not built | Lessons: kept automatically, announced, with Undo |
| Bot isolation | A later step | Required before public launch |

## Part F. What needs checking before it is promised

- Whether ChatGPT through Codex reports plan usage in a form that can be shown. Until it is seen
  on Rob's server, the ChatGPT plan card says "No meter reported".
- Whether phone notifications are already wired in the installed phone app. No push code was
  found on the newest build branch, so decision 13 is likely new work.
- Speed of Whisper on the server (2 processors). A short test decides which model size to use.
- Reading one-time codes from 1Password needs the item to hold the code setup.

---

## Part G. Roadmap merge: nothing earlier is dropped

Added 2026-11-17, 4:30 PM Mexico City, after Rob asked whether the new direction leaves planned
work behind.

**Short answer.** No. The strategy is not a new engine. It is a new look and a handful of rule
changes on top of the same engine. Everything already built on the server stays. What gets
redone is how the screens look, and each screen is redone once.

**The one rule that makes this safe: join first, then repaint.** The finished stages that are
not installed yet (A3, B, Sprints, the money fixes) are joined onto the installed build first,
with the joined-build script and its full test run. The remake is painted on that joined base.
If the remake were painted on today's build instead, A3 and B would each bring their own old
screens later and the same screens would be done twice.

### Every earlier item, and where it goes

Build steps are the six steps in Part C (0 shared parts, 1 Today + chat + Costs, 2 New Bot +
first run + mic, 3 Sprints + review queue, 4 Apps + trust, 5 notifications + failure).

| Earlier item | State today | What happens to it | Step |
| --- | --- | --- | --- |
| **A1** (look, projects and jobs, phone app, read aloud, Apps, Library tiles, Bot computer) | Installed (build 8816e81) | **Kept.** The engine stays. Its screens get the remake | base |
| **A2** (lead Bot chat, job statuses, checklist and cost per job, usage meter, AI providers, Build my team, per-Bot caps) | Installed (build 8816e81) | **Kept.** Usage meter becomes the Plans meter. Caps keep working and now count paid plus covered | base |
| Face outline fix (build 2e4eb70) | Checked, waiting for Rob's OK | **Kept.** Goes in first | before 0 |
| Bot personalities (97ec69d) | Held by the faces thread | **Kept, unchanged.** Faces stay with the faces thread. Goes in with the shared parts once that thread releases it. Not reviewed by the strategist | 0 |
| Money fixes (DeepSeek prices, resumed session billed twice, paid or plan noted per run) | Built, not installed | **Kept.** They are the data the two meters need | base for 1 |
| Costs "How it was paid" strip | Built, not installed | **Changed.** The server part stays. The strip is replaced by the two meters (decision 1) | 1 |
| **A3** Boards tab with the four review tools | Built, not installed | **Kept.** Joined into the base, then gets the Boards layout of decision 7 | base, then 3 |
| **A3** Library "To review" row, Trash | Built, not installed | **Kept, merged** into the one review queue (decision 7) | base, then 3 |
| **A3** live tiles on Today | Built, not installed | **Kept, merged** as Today's "Pinned" band (decision 5) | base, then 1 |
| Office files as pages | Built, not installed | **Kept, unchanged.** Its own install after A3 | after 3 |
| **B** requests become jobs, one decision card | Built and green, not installed | **Kept.** Joined into the base if the dry merge is clean, because its card is the card Today and chat use | base, then 1 |
| **B** Whiteboard | Planned with Boards | **Kept, unchanged** | after 3 |
| Sprints PR #18 (a Sprint must end with a result in the Library) | Built, not installed | **Kept.** Decision 2 builds on it and adds the stage rail, wrap-up reserve and partial result | 3 |
| Lead Bot first run (six screens drawn) | Waiting for Rob's OK | **Changed** to five screens (decision 3). The drawn screens are reused | 2 |
| Mic in text boxes (helper built, some boxes done) | Partly installed | **Kept, merged** into the one shared mic part, then rolled out to every qualifying box (decision 8) | 0, then 2 |
| Screen-by-screen remake plan (look thread, steps 1 to 4) | On hold | **Merged.** Same screens, now in the order of Part C | 0 to 5 |
| Connectors, Wed to Fri (Google, Microsoft, Apple setup guides, Apps grid) | Apps live, guides written | **Kept, same days.** Changed details: new Bots start at Off, the Vault moves into Apps (decisions 11 and 14) | 4 |
| Plugins phase (search, deep research, knowledge base, playbooks, reviewer Bot) | After MVP | **Kept, unchanged.** The reviewer idea shows up early as the lead's "Checking" stage | after MVP |
| Parking list (Remote Control plugin, team seats, Code Mode, connector gateway, slim installer) | Parked | **Kept, unchanged** | after MVP |
| Build in public from Monday Nov 23, landing page | Planned | **Kept, unchanged.** The demo mode in Part D serves it | after MVP |
| Nightly dreaming v1 | Planned | **New.** Details in docs/roadmap-nightly-dreaming.md (PR #22) | after MVP, week of Nov 23, next to the plugins phase |
| **MVP by the weekend** | Target | **Kept.** MVP = steps 0 to 3 complete, plus step 4's visible basics | weekend |

### What is new work that was on no roadmap

These parts of the 19 need new server work that no thread has built. They are the reason "all
19 built by Wednesday morning" is not realistic:

- Learning: lessons, the "What I've learned" page, narrower rule targets (decision 12)
- The Freedom dial and track record (decision 17)
- The action journal and "Take it back" (decision 16)
- Phone notifications, quiet hours, and approvals that park instead of denying (decision 13)
- Secrets through the server for API keys, one-time codes, Bots as a separate system user (decision 11)
- Transcription on the server (decision 8, second step)
- Plan reserve, spike breaker, plan-to-key fallback (decisions 1 and 10)
- Sprint wrap-up reserve and partial result (decision 2)

Their visible basics can land with their screens. The full systems are next week's work.

### What one night can honestly finish (1 AM to about 7 AM Wednesday)

Six hours, several threads in parallel, each piece tested at phone and laptop size with pictures.

**Expected by morning, built and tested, waiting for Rob's install OK:**
- The joined base: installed build + face fix + money fixes + A3 + Sprints PR #18, with B if its
  merge is clean, with the full test run
- Step 0: text sizes, text size setting, cards, meters, big buttons, sticky bar, the shared mic part
- Step 1: Today, a Bot's chat, and Costs with the plan tiles and the plan and key cards, each
  copied from the mockup's own screen

**Likely, not promised:**
- The Apps window in the mockup's look (a restyle of the page that exists; first thing
  Wednesday if the night's usage ceiling is reached before it)
- Step 2: New Bot with one door, and the five-screen first run
- The Sprint live view from step 3

**Not this night:** the rest of step 3, steps 4 and 5, and the new server systems listed above.

In terms of the 19: decisions 9, 1, 10, 5 and 6 done, 4 and 3 likely, 2, 7 and 8 started.
That is the screens Rob opens most, in the approved look, with readable text.

**Three honest limits.**
1. Nothing installs by itself. Every install needs Rob's typed OK in the install thread, so
   Wednesday morning means "ready to install, with pictures", then one install.
2. "Built" means it passed the six-point ready-to-install bar. A screen that fails its checks
   at 6 AM is reported as not ready. It is not shipped to keep a promise.
3. A night with many threads spends the new weekly allowance fast. Set a ceiling for the night
   before it starts, so Wednesday to Friday still has room for connectors and the MVP.

---

## Part H. The mockup is the spirit

Added 2026-11-17, 4:50 PM Mexico City. Rob: "The spirit of VectoBots is that specific mockup."
It stays as is. The strategy "makes it better with the same spirit: colourful, playful, nice
experience, animations, lively. VectoBots has to feel alive, that it's jumping, that it's
active, that it's moving forward."

### The mockup's screens, copied one by one

Each of these exists in the mockup. The builder opens the mockup's screen (frozen copy
`docs/design-strategy/mockup.html`, pictures in `/mnt/project-files/strategy/mockup/screens/`)
and copies it: layout, colours, sizes, motion. Then the strategy's additions go on top. The
live build's version of the screen is not looked at for look, only for what already works
underneath.

| Mockup screen | What it has | Strategy adds |
| --- | --- | --- |
| Today | Greeting and date, the box, Needs you cards with poster, cost and three buttons, Live tiles, Earlier today | Ready to review and Working now bands, the mic |
| Bots | The wall of colour tiles: lead wide with glow, needs-you in amber, resting compact, Rooms under it | "Rooms" reads "Sprints" |
| A Bot's chat | Colour band header with poster, face, status and spend, Screen button, steps chip, green Done line | The mic, Listen, result cards |
| Library | Amber To review box with Start, chips, Everything grid two across | A Sprint picker |
| Review a file | Maker's colour band, version chip, Checked strip, the Bot's own words, four buttons at the bottom | "2 of 5" swipe through one queue |
| Boards | New board colour tiles with moving pictures, Your boards two across with live previews | To review box when a board waits, Pin to Today |
| An open board | Band with LIVE mark, four buttons, "Ask the Bot to change this" box | Nothing |
| New board sheet | What should it show, Who builds it, Keeps itself fresh | The mic |
| Costs | Three stacked tiles, By Bot card with bars in Bot colours | Plan tiles, hollow bars, By Sprint, 30 days |
| Apps | Window from the top bar, legend of level dots, tinted On tiles with Bot faces and dots, dashed Connect tiles | Login, key and 1Password tiles, Add app tile, Lock everything |

### What every remade screen must carry over from the mockup

A builder checks a screen against this list, next to the mockup, before it counts as done.

**Colour**
- Every Bot thing is in that Bot's colour: its tile has the colour gradient, its bars, its
  status line, its glow. Grey cards are for neutral things only.
- The faint, slowly drifting poster of the Bot's face behind "Needs you" cards and the chat header.
- The four-colour quilt logo. Amber for needs you, blue for you, green for done.
- "New board" tiles and Library previews stay colourful, with their small pictures.
- Dark frame, raised rounded sheets, Inter with Geist Mono for numbers and small caps labels.

**Motion (all of it stays)**
- Opening: the logo's four squares chase in, tiles pop in one after another.
- Changing screens: the tab icon hops, the new view rises in.
- A working Bot: its tile glows softly in its colour and a line of light runs along the bottom,
  at that Bot's own pace.
- Needs you: the amber glow.
- Saying hello: tap or hover a Bot and it answers in its own way (nod, hop, tilt, spin, snap,
  squash, sway, tick). The whole wall can wave.
- Answering a card: your choice is stamped green, the card flies off.
- Finishing: a burst of blocks in the Bot's colour, the new row slides in, the money counts up.
- Costs: bars grow, meter blocks pop in one by one.
- Talking: your message takes off from the send button, the Bot thinks in three tumbling blocks.
- Live things: the live dot beats, board pictures keep moving, numbers tick.
- Faces: every mood moves. The faces thread owns how.

**Added by the strategy, in the same spirit**
- The handoff: a block in the sender's colour jumps to the receiver.
- The Sprint stage rail: the current stage pulses in the lead's colour.
- The lead's face reacts live during first run and New Bot (listening when you speak, happy
  when you approve).
- The mic: three blocks pulse while you talk.
- A learned lesson pops in under the result. A Bot that earns more freedom gets its burst.

### Drift found and corrected (checked against the mockup on 2026-11-17)

| Where | What had drifted | Corrected to |
| --- | --- | --- |
| Motion rule (decision 9) | "Five meanings and no others", and "nothing else loops" in Sprints. Stricter than the mockup | All of the mockup's motion stays, every mood moves, more is added in the same spirit |
| Costs (decision 1) | Replaced the mockup's three tiles with a period switch and big cards | The mockup's page stays. Plan tiles and hollow bars are added to it |
| Today (decision 5) | Band named "Pinned", cards limited to two buttons, no poster mentioned | "Live" as in the mockup, three buttons, the poster, the greeting line |
| Chat (decision 6) | Plain header, cost removed from it, steps chip replaced by a pill | The mockup's coloured header with poster and today's spend, the steps chip and the green Done line |
| Library (decision 7) | Different filter chips | The mockup's chips, plus a Sprint picker |
| Boards (decision 7) | One column in three sections | The mockup's "New board" colour tiles and "Your boards" two across |
| Apps (decision 11) | Described loosely and listed as "not in the mockup". Wrong: the mockup has an Apps window | The mockup's Apps window, tile for tile. The live list is not a reference |
| Access words (decision 14) | Top level renamed "Act" | "Change", as in the mockup's legend |
| Review, open board, New board (decision 7) | Not described | Described as the mockup shows them |
| The four proposal pictures | Too grey and too flat: neutral cards, no posters, little colour | Redrawn in the mockup's look |

**Kept on purpose, and the only place the strategy goes past the mockup:** bigger text on the
phone by default, with the mockup's exact sizes one tap away, and taller buttons (48 px against
46). Screens the mockup never showed (New Bot, first run, Sprint, About this Bot, Settings, the
trust pages) are built from the mockup's parts, not from new ones, and never from the current
build's look.

---

## Part I. Three moments, and skills

**The three moments: approved by Rob on 2026-11-17, 5:22 PM, for the night build, after the
planned screens and inside the usage ceiling. What does not fit moves to Wednesday. Skills:
Fable's recommendation, after the MVP, not yet decided by Rob.**

Rob asked for the one thing that takes the app to the next level and three small things for the
night build, with no bloat. **The one thing: the app visibly gets to know you.** Orchestration
will be copied. A team that remembers how you like things is what a person cannot leave.

### Three moments (no new screens, no new settings)

| Moment | What the person sees | What exists already | New work |
| --- | --- | --- | --- |
| Coming back | One line at the top of Today, from the lead, above the box: "While you were away: 3 done, 1 needs you, $0.42." Shown only when something happened since the last visit. Tapping "3 done" opens Ready to review | Jobs, the waiting list and costs with times | One small summary since the last visit, one line on Today |
| Finishing | No job ends quietly: the result card, the burst in the Bot's colour, "Done in 2 min · $0.42" | The mockup's burst and Done line, the result card of decision 6 | A rule and a test: a finished job without those three is a fault |
| Remembering | Under the answer, when the Bot saved something about you during that job: "I'll remember: shorter posts" with Undo. Nothing shows when nothing was learned | Bots already save dated profile lines tied to the message they came from (`features/memory.rs`) | Show those lines under their message, and Undo removes the line |

Order for the night, only inside the usage ceiling and only after the planned screens:
Finishing (part of chat, look thread), Coming back (part of Today, look thread), Remembering
(first slice of decision 12: the server gives the profile lines saved during a message, the
chat shows them with Undo; A2 thread).

### Skills

- Skills that teach a model how to do a thing well fade as models improve. Skills that hold how
  this person does it do not, because that is knowledge about the person.
- In VectoBots a skill is the third thing a Bot learns, next to lessons (style) and rules
  (permissions) of decision 12: **a saved way of doing a job.** It lives on the same
  "What I've learned" page, as tiles in the mockup's look, per Bot or shared with the team.
- Three sources: a few starter skills per Bot type; skills a Bot proposes after doing the same
  job the same way a few times ("Save this as a skill?", one tap, with Undo); and importing a
  standard skill folder. Bots on Claude run the real `claude` program, which has the Skill tool,
  so its format should need little work. Not tested yet. Other providers get the skill's text
  added to the prompt.
- No skill store. A store is bloat, and public stores are where harmful skills come from. An
  imported skill is read by the lead first and shown to the person in plain words before it is on.
- When: after the MVP, in the plugins phase, where "playbooks and skills" already sit on the roadmap.

---

## Part J. Huddles and Sprints

**Approved by Rob on 2026-11-18, 1:12 AM Mexico City: the names and the new Huddle.**

**Words, by Rob:** the work run that was called a "Huddle" for one day becomes a **Sprint**.
The new group chat is called a **Huddle**. The word "Room" leaves the screen. Because "Huddle"
changes meaning, the app changes both words in one sweep, never one at a time. This file was
swept on approval: everywhere above, "Sprint" is the work run. Notes, branches and files from
2026-11-17 that say "Huddle" (PR #18, `huddles-plan.md`, the file source `huddle`) mean the
work run.

Rob's problem with group chats elsewhere: every Bot writes a wall of text, Bots drift, babble and
loop, tokens burn, and he ends up asking his main Bot to summarise. His ask: a new kind of group
chat, built on simplicity, relevance, efficiency and effectiveness, with no mental fatigue, and
clearly different from the work run. Picture: `docs/design-strategy/5-room-one-answer.png`.

### Three ways to work, each one different

| | Who is in it | Who talks | Does it end? | What you get |
| --- | --- | --- | --- | --- |
| Bot chat | You and one Bot | You and that Bot | No | Answers and jobs |
| **Huddle** (new) | You and several Bots, thinking with you | Bots answer you, never each other | No. It stays, like a standing table for one part of your life or business | One answer per question with each Bot's position, and a list of what was decided |
| **Sprint** (the old "Huddle") | A team of Bots working without you | Bots to each other, in short notes | Yes | One result, under one cap |

### The Huddle: one question, one answer

1. **You ask once, by voice or text.** The lead picks the Bots the question concerns and asks
   them at the same moment. A Bot it does not concern stays asleep and costs nothing. You can
   also tap faces to choose who is asked.
2. **Each Bot answers once and privately:** a position (Agrees, Agrees if, Disagrees) and one
   line of at most 25 words. Bots do not see or answer each other. The app enforces the cap,
   not the prompt.
3. **You see one card, never a transcript.** The lead's answer in at most two sentences, then
   one row per Bot: face, position, its one line. A Bot's full reasoning is written only when
   you tap its row. Time and cost are on the card. Listen reads it aloud.
4. **Three buttons.** "Go with it" stamps the decision. "Let them settle it" gives the Bots
   that disagree exactly one round with each other, then the lead decides. Never more than
   one round, so no loops. "Make it a Sprint" turns the decision into a goal with the team and
   a cap filled in.
5. **The Huddle remembers decisions, not chatter.** A short list of what was decided sits at
   the top. That list is what the Bots read next time, so a Huddle stays cheap however long it
   lives.
6. **A Huddle never speaks first,** except when a Sprint started from it delivers its result.

Why this is cheap by construction: a question costs a few short answers plus one short
summary. No Bot reads another Bot's text unless you ask for the one settling round.

### What exists and what is new

The rooms engine built on Nov 16 already has short typed notes (Ask, Answer, Proposal,
Objection, Decision) with a word cap enforced by the app, notes delivered to one Bot only, a
lead, a limit on debate rounds and a budget. The new Huddle is a new face on that engine with
the person as the one who asks. New work: asking several Bots at once from the person, the
position on an answer, the one-answer card, the decisions list, and "Make it a Sprint".
Code and routes keep their names ("rooms", "projects").

On the Bots screen, in Rob's order: the Bot wall, then Sprints, then Huddles. The mockup's
"Rooms" section under the wall is where these two lists go.

### When

Not in the night build of Nov 18, which is full and already running. Proposed order: the two
words in one sweep on Wednesday after the night's screens pass their checks, then the new
Huddle on the existing engine on Thursday if the builders confirm it fits, without moving the
Friday MVP. If it does not fit, it is the first thing after the MVP.

---

## Part K. The motion budget: alive, never overpowering (Fable's calls, 2026-11-18, for Rob)

Rob (2026-11-18, 1:58 AM): do not let the playful side overpower the effective, efficient side.
The mockup's motion stays. This part says where it lives, where it rests and how much is enough.
It follows the three tests at the top of this file.

**The call in one line: motion shows state, never decorates. The loudest thing on any screen is
the thing that needs the person.**

**Rob, 2026-11-18, 1:59 AM: the animated Bots must never be the protagonist. If they are, the app
becomes a game and a toy, not an agentic productivity app. The work is the protagonist. The Bots
are the cast that serves it.** Fun, intuitive and easy stay. Fun is a quality of the experience,
never the point of a screen.

**The protagonist test, on every screen:** what is the biggest and brightest thing? It must be
the work: the answer, the result, the thing that needs you, the number. It must not be a Bot's
face. In practice:
- A face in a header is at most 48 px. A face next to a message is 32 px. A Bot never sits larger
  than the content it is about.
- The Bots screen is the one place Bots are the content, so they are big there. The lead on the
  first-run screens is the one other exception.
- No decorative Bot art in a work area: no mascots in empty corners, no faces on buttons that
  have a label, no Bot reacting to things that are not its work.
- A Bot's personality shows in its face and in one short line, never in extra chatter or extra
  screens.

### 1. Three kinds of motion, three budgets

| Kind | What it is | Budget |
| --- | --- | --- |
| Alive (ambient) | Loops: a working Bot's face, glow and running light; the amber glow of a needs-you card; the live dot; a resting Bot's slow blink or breath; the faint drifting poster | Only on the things in the list in rule 2. Nowhere else |
| Responsive | The reply to your own tap: a press, a card flying off, a sheet rising, a meter filling | At most 300 ms. Never blocks the next tap |
| Celebration | The burst of blocks when a job finishes | Once, at most 1 second, only if the finished thing is on screen |

### 2. What may loop, and nothing else

1. A **working** Bot: face, soft glow, line of light.
2. A **needs-you** card or tile: a slow amber glow (a breath every 3 seconds, not a blink).
3. A **live** dot on a board.
4. A **resting** Bot: a slow blink or breath only. It never travels or hops by itself.
5. The Bot's faint **poster** behind a card or header: drifts very slowly (a full cycle of 40
   seconds or more), stays faint (at most 20% opacity), and never sits under text without the
   text keeping its contrast.

Everything else enters once and rests: tiles, bars, numbers, rows, sheets.

### 3. Hierarchy: never two loud things at once

Needs you beats working beats finished beats resting. When something needs the person, that card
is the one thing that glows. Working Bots on the same screen drop from glow plus running light to
their face alone while a needs-you card is in view. A burst never plays while a needs-you card is
glowing in the same view. It waits until the card is answered, then plays.

### 4. A cap per screen

At most **three** glow or running-light loops are on screen at once. If more Bots are working,
the lead and the ones in view get them and the rest show a still coloured ring. Faces still blink.
On a phone the cap is two.

### 5. Where motion stops completely

Motion pauses on a screen while the person is **reading or writing**: while the cursor is in a
box or the mic is listening, while a document or board is open in review, in Settings, About and
every form. The one exception is the working Bot's face in a header. Numbers never count up or
move while someone is reading them: they change in place with a short fade.

### 6. Timing

- Entrances 180 to 280 ms, ease-out. Screen changes at most 250 ms.
- A stagger is at most 40 ms per item and stops at eight items. A longer list arrives together.
- The opening sequence (logo squares, tiles popping in) plays once per session, at most 800 ms,
  and any tap skips it.
- Nothing is ever disabled while it animates. A tap works the moment the target is visible.
- The burst is one burst, however many jobs finish at the same moment.

### 7. One switch for the person: Lively or Calm (approved by Rob, 2026-11-18, 2:01 AM)

In Settings, next to text size: **Lively** (the default, everything above) and **Calm** (all loops
off except the working Bot's face, entrances become a short fade, the burst becomes a still check
mark). It is one class on the page, so it costs almost nothing, and it covers people who tire of
motion, which is why it ships. The system's reduced-motion setting turns Calm on by itself.

### 8. How it is built, so it stays smooth

Only transform and opacity animate. Nothing animates layout. Loops pause when the tab is hidden.
No sound unless a person turns it on.

### 9. Two checks before any screen counts as done

1. **The calm test.** Record 5 seconds of the screen with one Bot working. Count what moves. More
   than three (not counting faces blinking) means something is cut.
2. **The 2-second test.** Open the screen cold. Within 2 seconds, can you say what needs you? If
   the motion makes that harder than it would be on a still screen, the motion loses.

If a screen fails, remove motion until it passes. Never remove information to make room for
motion.

---

## Part L. The flow rules (Fable's calls, approved by Rob 2026-11-18, 12:19 PM Mexico City)

Rob reviewed the installed night build (b3d2c00) and found that the screens look right but the
flows do not: too many taps, dead-end back buttons, long lists, text that breaks at bigger
sizes. He calls these UI flows: what a person has to tap, scroll and read to get one thing
done. These rules are permanent. They apply to every screen that exists and to every feature
built from now on. They sit next to Part K: a screen is done only when it passes both.

1. **One screen, one job.** One main button per screen. Everything else is quieter.
2. **Back goes back.** Back returns to the place the person came from. A board opened from
   Boards returns to Boards.
3. **A short path and a full path.** Every setup can be done by telling the lead Bot. The full
   path, for people who want control, sits behind one clear button, never a small link.
4. **Looking and reviewing are two modes.** Opening a thing to use it shows only the thing.
   Review tools appear only when there is something to review, one tap away otherwise.
5. **Lists must scale.** Any list that can pass about twelve things gets groups and a search
   box. No endless scrolling. Covers connectors, Bots, boards and activity.
6. **Nothing breaks at any text size.** Every screen is checked at 390 x 844 and 1280 x 633 at
   all three text sizes. Nothing overlaps, bleeds or is cut off. Boxes that hold text have no
   fixed pixel size. An automatic browser test enforces this.
7. **Show only what can be used now.** An option that is not set up is not on the screen.
   Explanations are one line at most.
8. **One way to each place, the same places on phone and laptop.** No button repeats another
   button. Nothing important hides behind the person's initial.

### The calls that came with the rules (all approved the same day)

- **Phone menu:** Today, Bots, Library, Boards, More. More is one page with four tiles: Costs,
  Apps, Vault, Settings. No menu under the initial.
- **Menu look:** colour tiles. Each place keeps its coloured icon tile and the current place
  fills solid. Laptop: full-width rows for Today, Library, Boards, Costs, with Apps, Vault and
  Settings as small labelled tiles beside the person's initial. Resting tiles are dim and never
  move.
- **Boards:** a clean full-screen view and a separate review, one tap apart. In review the
  board fills the screen, comments are numbered pins, a slim panel lists only open comments,
  answered ones fold under one line, versions are a small row of buttons. On the phone the
  panel is a bottom sheet, closed by default. Delete with thirty days to restore. The kinds are
  Design board, Dashboard ("Live data that updates itself") and Whiteboard. Whiteboard is built
  first thing after the MVP and is not shown before it works.
- **Chat bubble on a board:** a small floating bubble in the view. First version talks to the
  Bot that built the board. Any change comes back as a new draft to review.
- **Costs:** the top is only the meters and Today, This week, This month. The activity list
  sits behind "See all activity", grouped by day, with search and the Bot and Sprint filters.
- **Today when empty:** start tiles (Ask a Bot, Start a Sprint, Make a board, Start a Huddle
  once it exists) with the "While you were away" line above them.
- **Search:** opens with what needs the person and recent places only. Bots, Places and Do are
  three buttons. Typing searches everything.
- **Vault:** ~~its own tab on the Apps page~~ its own window since Nov 20 2026 (docs/vault-passwords.md), named in search and Settings. This changes
  decision 11, where the Vault was one grid with the apps.
- **Apps at forty:** connected apps on top as a tight list, the rest below as smaller tiles
  with search. Categories later.
- **Plans and keys:** adding an API key inside the app is in the MVP. Signing in to a plan
  inside the app comes after it; until then the app shows a guided card.
- **Sprint Bots:** the lead uses existing Bots first and may propose a new one only when none
  fits, with one line saying why. A Bot made for a Sprint is a Sprint Bot. The Finishing card
  asks Keep or Let go for each one. Let go is the default and can be undone for thirty days.
- **New Bot:** all ten faces. Only ready plans and keys are shown, plus "Add a plan or key".
  "Soul" is shown as "Personality". The details appear as a filled-in summary to edit.
- **Removed:** "Try a command", and the OpenRouter and Pi cards until Rob adds them.

### How a new feature passes

Before a feature is built, its flow is written as numbered steps with the tap count, and drawn
at both sizes. Before it counts as done, it passes the eight rules, the Part K calm test and
two-second test, and the text size test.
