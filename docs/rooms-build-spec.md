# Rooms: build spec

A room is a named group of Bots with one goal and one lead Bot. It lets several Bots finish a
project together without the owner, cheaply. The design and the reasons are in
`docs/ui-redesign-spec.md` Part 8 and `docs/adr/0006-rooms.md`. The look is the room page in the
prototype (`docs/ui-redesign/v3/proto.js`, function `room()`, preset `?s=room-notes`) and
`docs/ui-redesign/mockups-v3/desktop-room-full.png`. This file says exactly what to build.

The rule above all others: **the server enforces the guardrails, not the prompts.** A Bot that
ignores its instructions must still be unable to write a long note, wake the whole room, or spend
past the budget.

## 1. Words

- **Room**: name, goal, members, one lead, a budget in US dollars, a status.
- **Piece**: one line of the plan. It has one owner and a state.
- **Note**: a short typed line from one Bot to one Bot. The only way Bots talk in a room.
- **Decision**: one line the lead recorded, with how it was reached. The owner can reopen it.
- **Owner**: the person. Never called "user" on screen.

## 2. Server module

New module `server/src/features/rooms.rs` (`pub struct F`, `impl Feature`), added to
`features::ALL` after `waiting`. New `server/src/cli/rooms.rs`, added to `cli::ALL`. Follow the
style of `features/lanes.rs` and `cli/lanes.rs`. Tables are additive (`CREATE TABLE IF NOT
EXISTS`).

### 2.1 Tables

```
rooms(id TEXT PRIMARY KEY, name TEXT, goal TEXT, lead_bot TEXT, budget_usd REAL,
      spent_usd REAL DEFAULT 0, note_cap INTEGER DEFAULT 150, status TEXT, stop_reason TEXT,
      created_at INTEGER, updated_at INTEGER)
      -- status: proposed | active | paused | done
      -- stop_reason: '' | budget | notes | owner
room_members(room_id TEXT, bot_id TEXT, PRIMARY KEY(room_id, bot_id))
room_pieces(id INTEGER PRIMARY KEY AUTOINCREMENT, room_id TEXT, title TEXT, owner_bot TEXT,
      state TEXT, waits_on INTEGER, result TEXT, position INTEGER, updated_at INTEGER)
      -- state: todo | working | waiting | needs_you | done
room_notes(id INTEGER PRIMARY KEY AUTOINCREMENT, room_id TEXT, from_bot TEXT, to_bot TEXT,
      kind TEXT, text TEXT, words INTEGER, piece_id INTEGER, reply_to INTEGER, root INTEGER,
      file TEXT, message_id INTEGER, delivered INTEGER DEFAULT 0, created_at INTEGER)
      -- from_bot NULL = the owner. to_bot NULL = the owner (Needs you) or nobody (Decision).
      -- kind: ask | answer | proposal | objection | decision | done | needs_you
room_decisions(id INTEGER PRIMARY KEY AUTOINCREMENT, room_id TEXT, by_bot TEXT, text TEXT,
      how TEXT, piece_id INTEGER, note_id INTEGER, created_at INTEGER, reopened_at INTEGER)
room_cards(message_id INTEGER PRIMARY KEY, room_id TEXT, note_id INTEGER)
      -- every card (approval, question, handoff) posted during a room run, and Needs you cards
```

Room ids are short random strings like Bot ids. Limits: name 60 characters, goal 200, piece title
80, piece result 200, at most 8 members, at most 20 pieces, budget from 0.5 to 500.

### 2.2 The guardrails (each one needs a unit test)

1. **40 words.** A note's text has at most 40 words (split on whitespace) and 400 characters. A
   longer note is refused with: `Too long: N words. A note is 40 words at most. Put long work in
   a file and send the path with --file.` Nothing is stored and nobody is woken.
2. **Seven types, nothing else.** An unknown type is refused. There is no free chat.
3. **One reader.** A note names one member as `to`. Only that Bot gets a message and a run. The
   sender must be a member, the reader must be a member, and they must differ. `done` always goes
   to the lead. `needs_you` goes to the owner. `decision` wakes nobody unless `--to` is given.
4. **Type rules.**
   - `answer` needs `--re` pointing at an `ask` that was sent to this Bot. It goes to that ask's
     sender (the owner's asks are answered to the owner: stored, shown on the room page, nobody
     woken).
   - `objection` needs `--re` pointing at a `proposal` or `decision`.
   - `decision`: only the lead may send it. With `--re` it closes that proposal thread.
   - `done` needs `--piece`, and only that piece's owner or the lead may send it. It sets the
     piece to `done` and stores `--result`.
5. **Two rounds.** A thread is a proposal and everything that replies to it (`root`). A thread
   takes at most two objections. A third is refused with: `Two rounds are used. The lead decides
   now.` At the second objection the server itself sends the lead one note of kind `ask` from the
   owner side: `Two rounds are done on note #N. Decide and record it with a decision note.`
6. **Short memory.** A Bot's run gets the plan and the one note, never the room's history (see
   2.4). `botctl room plan` shows only notes sent to the caller.
7. **Budget.** Cost is counted per room (2.5). When `spent_usd >= budget_usd`, or the room has
   `note_cap` notes, the room becomes `paused` with the reason, no new note is accepted or
   delivered, and the owner gets one item on Today (2.6). A refused note says: `This room is
   paused: it reached its budget. The owner was asked.`
   - **Pause means pause.** When a room is paused or closed (by the owner, the budget or the note
     cap), its queued `room` messages are taken out of every member's queue and their notes go back
     to undelivered; they go out once when the room resumes. Nothing else in a queue is touched
     (the owner's messages, other rooms' notes). A queued room message whose room is not active
     does not run: the check happens right before each run starts, and the note goes back to
     undelivered.
   - **How far the budget holds.** Claude Code reports its cost only at the end of a run, so cost
     cannot stop a run in the middle. The budget is checked before each room run starts: a room
     that has spent its budget pauses (one Today item) instead of running. A room can therefore
     overshoot by at most the runs already running when the budget is reached (one per Bot, so at
     most the number of members). For a harness that reports cost during a run, a run is also
     stopped when this room's running cost plus its spend reaches 120% of the budget. That stop
     ends only that run, quietly: no "Stopped." line in the Bot's chat, no unread mark, and it never
     touches the owner's messages or other rooms' notes.
8. **Only what cannot be undone goes to the owner.** Nothing new is needed for money, sending,
   posting, deleting or going live: the approval system already stops those tool calls, in rooms
   too. The room adds: over budget, the note cap, and a change of goal (only the owner can edit
   the goal).
9. **Status gate.** Notes are accepted only while the room is `active`. In a `paused` room a
   note from the owner is stored and delivered when the room resumes.

### 2.3 Routes

All under `/api`. Owner routes use `user_only`. Bot routes read the Bot from `from` in the body
(`from_bot`), like the lanes routes, and return plain text for `botctl` to print.

Owner:
- `GET /rooms`: list. Each: id, name, goal, status, stopReason, lead, members (ids), needs
  (count of open room cards), working (count of member Bots running a room message), spent,
  budget.
- `POST /rooms` `{ name, goal, members: [botId], lead, budgetUsd }`: creates an `active` room and
  sends the lead the kickoff note (2.4).
- `GET /rooms/{id}`: everything for the page: the room, members with name and the AI each runs
  on, pieces in order with owner and state line, decisions newest first, the last 50 notes, open
  cards (message id, title, bot), and stats `{ notes, words, runs, spentUsd, piecesDone }`.
- `PATCH /rooms/{id}` `{ name?, goal?, budgetUsd?, lead?, members?, status? }`. `status` may be
  `active` (resume; delivers held notes; with a higher budget when the stop was the budget),
  `paused` (reason `owner`) or `done`. Changing the goal sends the lead a note from the owner.
- `POST /rooms/{id}/tell` `{ text }`: a note from the owner to the lead, kind `ask`, up to 500
  characters (the owner is not capped at 40 words).
- `POST /rooms/{id}/decisions/{did}/reopen` `{ reason? }`: marks the decision reopened and sends
  the lead a note from the owner: `Reopened by the owner: <decision>. <reason>`.
- `GET /rooms/cards`: `{ "<message id>": { roomId, name, frees } }` for open room cards. `frees`
  is the number of pieces that are `needs_you` or `waiting` on the card's piece.

Bot (`botctl`):
- `POST /rooms/note`, `POST /rooms/plan`, `POST /rooms/piece`, `POST /rooms/propose`,
  `POST /rooms/done`.

Every change sends the live event `{ "type": "room", "roomId": id }`.

### 2.4 Delivery

A delivered note becomes one message for the reader with the new role `room`
(`add_message_from(to, "room", text, None, false, Some("queued"), from)`), then `enqueue`. Store
its id in `room_notes.message_id`. The only changes in `runner.rs` are small: one for the prompt, one
for held replies, and the helpers the guardrails need (a hook that can keep a queued room message
from running, taking one message out of a queue, stopping one named run, and answering a Needs you
card). The two main ones:

- the prompt for role `room` is the message text as is (the module builds it);
- replies are held for role `room` the same way they are for a held routine, so a Bot's own text
  during a room run does not mark its chat unread or go to Slack. The module returns true from
  `hold_replies` for room messages. Errors of a room run (timeout, stop, the line after a restart)
  are held the same way: not shown as chat bubbles, no unread mark.

The message text the module builds (keep it this short):

```
(Room "<name>". Goal: <goal>. Lead: <lead name>. Text you write here is read by nobody.
Answer only with botctl room commands.)
Note #<id> from <sender or "the owner"> to you [<Type>]<, piece #n "<title>">: <text>
<File: path, when given>
Plan: #1 <title> (<owner>, <state>) · #2 ... 
Budget left: $<x>.
```

Kickoff note to the lead when a room opens: `Room opened. Write the plan: add one piece per job
with one owner each (botctl room piece), then send each owner one ask.`

`prompt()` adds a short section (under 120 words) only for Bots that are members of an active
room: what a room is, the seven types, the 40-word cap, "silence is agreement", and the
commands.

### 2.5 Cost

In `on_run_finished`, when `summary.message_id` belongs to a room note, add `summary.cost_usd`
to the room's `spent_usd`, count one run, then check the budget (guardrail 7). In `on_usage`,
when the Bot's current task (`app.current_task`) is a room message, check the 120% stop.
A harness that reports no cost adds nothing; the note cap still stops a runaway room.

### 2.5b Who is speaking

`from` is only what the request says, and every Bot shares one token. So the lead-only and
piece-owner actions (a decision, a done note, a needs-you note with a piece, `piece add|set`,
`room done`) are accepted only from a Bot that is working right now on a message of this room or on
a message from the owner; otherwise they are refused with: `Only a Bot that is working on this room,
or on a message from the owner, can do this.` **The remaining limit:** a Bot that is working on such a
message can still name another Bot in `from`. Closing that needs a token per Bot (or per run). Until
then, "lead-only" holds for Bots that follow their instructions, plus this check.

### 2.6 Cards and Today

- In `on_card_posted`: when the Bot's current task is a room message, insert a `room_cards` row.
  The waiting module already turns cards into Today items; the web adds the room chip from
  `GET /rooms/cards`.
- A `needs_you` note posts a card in the sender's chat with `app.post_card`: title = the note's
  text, options from `--options "A|B|C"` (default `["OK", "No"]`), plus `"room": { id, name }`.
  The piece, when given, becomes `needs_you`.
- In `on_card_answered`: for a `needs_you` card, deliver the answer to the asking Bot as a note
  from the owner, kind `answer`, and set the piece back to `working`.
- Pause for budget or note cap: `waiting::add_alert` with a plain title, for example `The room
  "Workshop launch" reached its $3.00 budget`, and detail `Raise the budget on the room page to
  let it continue, or close the room.`
- Activity: `activity::log` one line for room opened, paused, resumed, done, and each decision.

### 2.7 `botctl`

```
botctl room plan "<room>"
botctl room note "<room>" --to "<Bot>" --type ask|answer|proposal|objection|decision|done|needs-you
      --text "<40 words at most>" [--re <note id>] [--piece <n>] [--file <path>]
      [--result "<where it is>"] [--options "A|B|C"]
botctl room piece "<room>" add "<title>" --owner "<Bot>" [--after <n>]      (lead only)
botctl room piece "<room>" set <n> --state todo|working|waiting|done [--waits-on <n>] [--result "<where>"]
                                                                          (the piece's owner or the lead)
botctl room propose --name "<name>" --goal "<goal>" --members "A,B,C" --budget <usd> --plan-file <path>
                                                                          (primary Bot only)
botctl room done "<room>" --result <file> --summary "<40 words at most>"  (lead only; the file goes to the Library)
```

- A room is named by its name or id. Piece numbers are the piece's position in the plan.
- `plan` prints: goal, lead, members, budget left, the pieces, open proposals, and the last five
  notes sent to the caller.
- `propose` posts an approval card in the primary Bot's chat (`Open a room: <name>`, detail =
  goal, members, budget, the plan lines). The plan file has one piece per line: `<title> |
  <owner>`. On Approve the room is created `active` with those pieces, and the kickoff note goes
  to the lead (the proposing Bot). On Deny nothing is created.
- `done` sets the room to `done` and posts the summary as a normal chat message from the lead to
  the owner.

### 2.8 Tests

Unit tests in `rooms.rs` for every guardrail in 2.2, plus: a non-member cannot send or read, a
note wakes only its reader (check the queued messages), the budget pause and resume, the two
rounds, lead-only decision, `needs_you` round trip (card answered, note delivered), propose
approve and deny. One end-to-end test in `tests/e2e` (new file, existing tests untouched): the
owner creates a room through the API, the fake harness Bot sends a note with `botctl`, a 41-word
note is refused, and the room page data shows the note.

## 3. Web

New `web/features/rooms.js` and `rooms.css`, registered in `web/index.html` and `WEB_FILES`.
Vanilla JS in the `MB` style, tokens only, plain words. Expose `MB.rooms = { list(), open(id),
forMessage(messageId) }`.

- **Left column.** A "Rooms" label with a small plus, under the Bots, then one row per room that
  is not `done`: up to three small avatars, the name, and a status line only when the room needs
  the owner (amber, `Needs you`), is paused (`Paused: budget`), or is working. With no rooms,
  show only the label and the plus. Add the smallest hook needed in `web/app.js` for a module to
  add a sidebar section. On the phone, rooms list under the Bots on the Bots tab.
- **Room page** (`MB.view({ id: "room", nav: false, header: false, layout: "full" })`), in the
  order of the prototype: the name with `<Lead> leads` and the budget meter (`$0.42 of $3.00`);
  the goal as a headline; members with the AI each runs on and who leads; **Needs you** (the
  room's open cards, answerable in place with the same quick rows as Today, reuse
  `MB.waiting`); **The plan** (pieces with a state mark, a state line and the owner; `n of m
  done`); **Decided without you** (text, how, Reopen); **Room notes** (the last four, `Show
  all`; each: from, to, type, text, file chip; and `23 notes · 410 words`); the rules line; and a
  field `Tell the room something. <Lead> reads it first.`
- **Room controls**, from a quiet menu on the page: edit name, goal, members, lead and budget;
  Pause, Resume, Close room. A paused room shows a plain banner with the reason and the one
  button that fixes it (`Raise the budget`, `Resume`).
- **New room**: a small dialog from the plus and from the box (`New room`): name, goal, members
  (tick Bots), lead (default the main Bot), budget (default $5).
- **Today.** A Today item whose message id is in `GET /rooms/cards` shows the room's name as a
  chip that opens the room, and `Unblocks N jobs` when `frees` is above zero. Do this in
  `web/features/waiting.js` through `MB.rooms.forMessage`, guarded so Today works without rooms.
- **The box.** A "Rooms" group lists rooms by name, and "New room" sits under Do.
- **Phone (390).** One column, a back arrow to Bots, no sideways scroll, targets at least 40 px.
- `tests/ui-shots.js` seeds one room with pieces, notes, a decision and a Needs you card, and
  shoots the room page at 1280 and 390, the sidebar, and Today with a room chip.

## 4. Not in this build

- Bots on different AIs in one room work only as far as each Bot's own AI setup does. Nothing
  here adds an AI.
- No timers for "silence is agreement": a proposal stays open until the lead records a decision.
- No measured saving yet. The room page shows notes, words and cost so it can be measured.
- No deleting a room. A closed room leaves the left column and stays in the data.

## 5. Work packages

- **R1. Server and botctl**: section 2. Ends with `cargo test` green and the new e2e test.
- **R2. Screens**: section 3, after R1, against the real routes.
- Review after both: guardrails first (try to break each one), then the screens on desktop and
  phone.
