# 0006: Today as the one page, and rooms for Bots working together

Date: 2026-11-16. Status: accepted (Today is being built; rooms are the next phase).

## Decision

- The web app has three places: Today, Bots, Library. Waiting on you, Review and the Activity
  summary fold into Today. Activity, Routines and Memory stay as pages but leave the menu and are
  reached from the box, from Today and from each Bot's About sheet.
- Today shows one large card for the item that frees the most work, and every other open item
  under it with buttons that answer in place. Calm on a light day, fast on a heavy one.
- Search, the command bar and "give a Bot a job" are one box.
- After an approval the app offers to stop asking for that exact thing. That creates an ordinary
  narrow rule. Sending, posting, paying and going live always ask.
- Rooms are the next phase after the redesign and before plugins: a named group of Bots with one
  goal and one lead Bot. The server enforces the guardrails: typed notes of at most 40 words, one
  reader per note, a short shared plan instead of chat history, two rounds of debate then the
  lead decides, a budget per room, and the owner is asked only for what cannot be undone.
- The All screens wall and the day timeline from round 2 are dropped.
- Details: `docs/ui-redesign-spec.md` Part 0 and Part 8, prototype in `docs/ui-redesign/v3/`.

## Why

- The owner wants power through simplicity: fewer places to look, fewer places to type, and no
  repeated approvals.
- Group chats between agents waste tokens because every agent rereads every message and writes
  long prose. Routing a short typed note to one reader removes most of that by construction.
- A strict one-item-at-a-time page would slow a busy project, so every item stays answerable in
  place.

## Limits

- Token savings from rooms are expected, not measured. Measure cost per finished piece before
  claiming a number.
- Rooms need new server work (rooms, notes, routing, plans, budgets). None of it is in the
  redesign branch.
- Mixed AIs in one room depend on the per-Bot provider setup. Gemini through OpenRouter is
  untested.
