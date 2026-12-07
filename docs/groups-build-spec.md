# Group chats: build contract (package 1, server)

Words on screen: "Group chat". Code name: `groups`. All routes are under `/api`, owner only (a Bot token gets 403).
Errors are `{ "error": "<sentence>" }` with the status noted. Times are Unix milliseconds. Bot ids are strings.
The web app gets the event `{ "type": "group", "groupId": "<id>" }` on the socket whenever a chat changes (reload that chat).

Packages 3 and 4 (bursts, flow buttons, head-made chats) are at the end of this file, under "Packages 3 and 4".

## Rules the server enforces (the screen only reflects them)

- 2 to 6 Bots per chat. One lead, who is a member.
- The owner can name any Bot in the chat (`to`, or "@Name" in the text), up to the 6 members. They answer one after another.
- Nobody named: the lead answers.
- A Bot message wakes nobody, except one tag per turn. A tagged Bot answers once and cannot tag.
- A turn ends after 3 Bot messages; when more than 3 Bots are named, after one answer from each plus one voice for a tag. A named Bot doing a job may add a second line (its result); that line is not counted.
- A Bot message is 40 words and 300 characters at most, cut at a sentence end. `text` is the cut text, `fullText` the whole text, `clipped` true. Show "Read more" when `clipped` is true.
- Pass: the lead and named Bots show a quiet line, kind `pass`, text "<Bot>: nothing to add". A tagged Bot's pass shows nothing.
- A run gets the pinned messages, the last 12 messages and the new one. At most 5 pins.
- Daily cap (default 2.0 dollars, per chat, per UTC day). At the cap the chat is `paused` with `stopReason: "cap"`, one item goes to Today, and no run starts. The owner raises the cap and resumes.
- Paused or archived: the owner cannot write (409) and Bots cannot post.

## Objects

Chat summary (list, and the top of every chat response):

```json
{
  "id": "k3x9...", "name": "Launch crew", "leadId": "<bot id>", "leadName": "Anchor",
  "members": ["<bot id>", "<bot id>"],
  "status": "active",          // active | paused | archived
  "stopReason": "",            // "" | "cap" | "owner"
  "spentTodayUsd": 0.42, "capUsd": 2.0,
  "unread": 3,                 // Bot lines (say, pass) since the owner last opened the chat
  "updatedAt": 1763500000000
}
```

Message:

```json
{
  "id": 17, "authorId": null,        // null = the owner (or the system, see kind)
  "authorName": null,                // Bot name, or null
  "text": "Friday works.",           // what the chat shows
  "fullText": "Friday works. ...",   // the whole text; equals text unless clipped
  "clipped": false,
  "kind": "say",                     // say | pass | system | react
  "tagId": null, "tagName": null,    // the Bot this message tagged
  "turnId": 4, "pinned": false, "createdAt": 1763500000000
}
```

Kinds: `say` is a bubble (owner when `authorId` is null, else a Bot). `pass` is a quiet small line. `system` is a small centred line ("Paused: the daily cap was reached.", "Resumed.", "<Bot> could not answer."; `authorId` is null or a Bot). `react` is a Bot reaction: `text` is the emoji, shown as a mark on the chat, not a bubble.

## Routes

### GET /api/groups

Chats that are not archived, newest activity first. Response: array of chat summaries.

### POST /api/groups

Request: `{ "name": "Launch crew", "lead": "<bot id or name>", "members": ["<bot id or name>", ...], "cap": 2.0 }` (`cap` optional, default 2.0).
Response 200: the chat detail (see GET /api/groups/:id).
Errors 400: name empty or over 60 characters; members fewer than 2 or more than 6 ("A group chat has 2 to 6 Bots."); unknown Bot; lead missing or not a member; cap not a number, 0 or less, or over 1000. 409: another chat already has that name (case ignored). Names are unique because Bots address a chat by name.

### GET /api/groups/:id

Response 200: a chat summary plus
`"memberList": [{ "id", "name" }]`, `"messages": [message, ...]` (the last 60, oldest first, all kinds) and `"pins": [message, ...]` (oldest first, at most 5).
Opening a chat marks it read (`unread` becomes 0 on the next read). 404 when unknown.

### POST /api/groups/:id/messages

The owner writes. Request: `{ "text": "@Scout, find three venues", "to": ["<bot id or name>", ...] }`. `to` is optional (the tapped faces); "@Name" in the text names a member too. Together they name 3 Bots at most. Text 1 to 2000 characters.
Response 200: `{ "messageId": 12, "turnId": 5, "woken": ["<bot id>", ...] }`. `woken` is the order the Bots will answer in (the lead alone when nobody is named). The Bots' lines arrive over time: reload on the `group` event.
Errors: 400 empty text, text too long, a 4th named Bot ("Any Bot in the chat can be named."), a named Bot that is not a member. 409 the chat is paused ("This group chat is paused: it reached its daily cap. The owner was asked." or "...: the owner paused it.") or archived. A new owner message ends the unfinished turn before it.

### POST /api/groups/:id/pin

Request: `{ "message_id": 12, "pinned": true }` (`messageId` is accepted too). Response 200: `{ "messageId": 12, "pinned": true, "pins": 3 }` (`pins` is the count now).
Errors: 404 unknown message (or not in this chat); 400 a `react` message; 409 "5 pins at most. Unpin one first." Pinning a pinned message again is fine.

### POST /api/groups/:id/stop

The owner pauses the chat. No body. Response 200: the chat detail. 409 when it is not active. Runs already going finish; nothing new starts. `stopReason` is "owner" and nothing is added to Today.

### POST /api/groups/:id/resume

No body. Response 200: the chat detail (`status: "active"`). 409 when it is not paused, or when `spentTodayUsd` is still at or over `capUsd` ("The daily cap is used up. Raise the cap to continue."): the screen raises the cap first (PATCH), then resumes. Resuming takes the item off Today.

### PATCH /api/groups/:id

Request, any of: `{ "name": "...", "lead": "<member id or name>", "cap": 3.0, "status": "archived" }`.
Response 200: the chat detail. Errors 400: bad name (empty, over 60), lead not a member, bad cap. 409: name already used. `status` accepts only `"archived"` (an archived chat leaves the list and is read-only). Raising the cap does not resume a paused chat.

## Bot side (`botctl`, for reference; the screen does not call these)

```
botctl group say "<group>" --text "<40 words at most>" [--tag "<Bot>"]
botctl group pass "<group>"
botctl group react "<group>" --emoji "<emoji>"
```

These answer plain text ("Posted. Done. Write nothing else."), not JSON. Run messages are quiet: whatever a Bot writes outside these commands is read by nobody.

## What the screen should do

- Message box: send `text` with `to` set to the tapped faces. A 4th face tap must be blocked in the face strip (the server also refuses).
- While a turn runs, the Bots in `woken` answer one at a time; show a typing mark on a Bot that has a queued or running run (the existing Bot status events apply).
- Show `pass` lines small and quiet, `system` lines centred, `react` as a small mark under the last bubble. "Read more" opens `fullText`.
- Pin on any bubble (not on `react`). Show the pins above the chat; 5 is the limit.
- Paused: show the reason from `stopReason`; "Resume" calls resume (after raising the cap when it says so).


---

# Packages 3 and 4: bursts, flow, head-made chats

Same conventions as above (owner only, errors `{ "error": "<sentence>" }`, Unix milliseconds, the `group` socket event on every change).

## Bursts ("Let the Bots discuss")

A burst is a bounded Bot-to-Bot talk. The lead leads; Bots address each other one to one (every burst message has exactly one addressee, `tagId`/`tagName`). Talk only: no jobs, no files, no tags. The server stops it at the first of: 6 Bot messages; 2 messages from one Bot to the same other Bot (directed: A to B and B to A are counted separately; the burst ends when A has written 2 to B and B has written 2 to A, so a 2-Bot back-and-forth gets 4 messages; a 3rd message from A to the same Bot is refused); 90 seconds of runs; $0.40 burst cost; or the owner's Stop. A run still going at 120% of the cost cap is stopped mid-run. After it stops the lead gets one more run to write the one-line summary "Agreed: ... Open: ..." (not counted in the 6). No summary after an owner Stop, after the chat is paused or archived, or when nothing was said. Then silence until the owner speaks. One burst at a time per chat; a new burst needs a new request. A burst's cost also counts toward the chat's daily cap.

### POST /api/groups/:id/burst

Request: `{ "topic": "Which launch date?" }` (`topic` optional, up to 2000 characters). The topic shows as the owner's message ("Let the Bots discuss." when empty).
Response 200: `{ "burstId": 3, "messageId": 41, "woken": ["<lead id>"], "burst": <burst object> }`.
Errors: 404 unknown chat; 409 the chat is paused or archived (same sentences as messages), or "A burst is already going in this group chat. Stop it first.". The owner can also open one by writing "@all hash this out" (or "hash it out", "hammer it out") with nobody named: POST /messages then answers `{ "messageId", "burstId", "woken", "burst" }` (no `turnId`).

### POST /api/groups/:id/burst/stop

The owner's Stop. No body. Ends the burst at once (no summary), stops runs that are going. Response 200: `{ "burst": <burst object> }`. 409 "No burst is going in this group chat." when none.
Writing a message while a burst is going also ends it (reason `owner`, no summary): the owner directs now.

### Burst object

Returned by GET /api/groups/:id as `"burst"` (the one going now, else the last one, else `null`), and by the two routes above.

```json
{
  "id": 3, "state": "open",        // open (talking) | summary (the lead is writing the summary) | ended
  "topic": "Which launch date?",
  "endReason": "",                 // "" while open | count | pair | time | cost | owner | quiet | paused | archived
  "headMade": false,               // opened by the head Bot (section "Head-made chats")
  "messages": 2, "maxMessages": 6, "maxPerPair": 2,
  "runSeconds": 31, "maxSeconds": 90,
  "costUsd": 0.12, "maxCostUsd": 0.4,
  "summaryMessageId": null,        // set when the summary is posted
  "startedAt": 1763500000000, "endedAt": null
}
```

Show the burst bar while `state` is `open` or `summary`, with `messages/maxMessages` and Stop. `endReason` words for the closing line: count "6 Bot messages", pair "one Bot wrote twice to the same Bot", time "90 seconds", cost "cost cap", owner "you stopped it", quiet "nobody had more to add", paused/archived "chat paused". The server also posts a `system` line "Burst ended: ..." / "Burst stopped.".

### Chat summary and message additions

- Chat summary gets `"burstActive": true|false` (a burst is `open` or `summary`). Disable "Let the Bots discuss" while true.
- Message gets `"burstId"` (null outside a burst), `"summary"` (true on the one-line "Agreed: ... Open: ..." message) and `"pinProposed"` (true on a summary that is not pinned: the chat already had 5 pins and none of them was an older summary; show a Pin button on it).
- The summary is pinned automatically and replaces the previous summary pin (the old summary message stays in the chat, unpinned). Pins stay at 5 at most.
- Burst messages have `turnId: null`, `tagId` = the addressee, `kind: "say"`.

## Flow: Huddle and Sprint

### POST /api/groups/:id/to-huddle

"Ask as a Huddle". No body. The question is the owner's last message in the chat (up to 500 characters); the Huddle has the same Bots and the same lead, and is named "<chat name> huddle". Response 200: `{ "huddleId": "<id>", "askId": 7, "name": "Crew huddle", "question": "..." }`: open the Huddle with `huddleId`. Errors: 400 "Write a message first: ..." (the owner has not written yet); 409 archived chat; 403 Bot token.

### POST /api/groups/:id/to-sprint

"Make it a Sprint". Body optional: `{ "budgetUsd": 5 }` (default 5). The goal is the pinned messages (joined, 200 characters), else the owner's last message. Same Bots, same lead. The Sprint is PROPOSED: the usual approval card ("Start a project: <name>") appears in the lead Bot's chat (and Today) with the Bots, lead, goal and cap; the Sprint opens only when the owner taps Approve, so no Sprint id exists yet. Response 200:
`{ "proposed": true, "name": "Crew", "goal": "...", "budgetUsd": 5, "botId": "<lead id>", "members": ["..."], "sprintId": null }`.
The name is the chat's name, or "<name> 2", "<name> 3" ... when a Sprint with that name is open. Show "Waiting for your OK in <lead>'s chat" and open the Sprint when the rooms list gets it (the `rooms` socket event; find it by `name`). Errors: 400 "Pin a decision or write a message first: ..." (no goal); 400/ 409 as for rooms (budget outside $0.50 to $500, archived chat).

## Head-made chats (Bot side, for reference; the screen does not call these)

```
botctl group new "<name>" --members "A,B" --lead "A" [--first "<line>"] [--owner-said]
botctl group burst "<group>" [--topic "<what to settle>"]
```

Head Bot only. Card-free only when the head Bot's run was started by a message the owner typed that itself asks for it (the same server check as Sprints and Huddles; the flag alone is never trusted). Otherwise the owner gets the approval card "Start a group chat: <name> (...)" and the chat opens on Approve. Limits: 1 Group chat per owner message; 3 head-made Groups or Sprints running at once (the 4th shows the card); card-free spin-ups total $15 a day (a card-free Group chat counts its $2 default daily cap; the cap is always $2); never from inside a room, Sprint, Huddle or group run. The chat gets the head Bot's `--first` line as its first message (it wakes nobody) and the owner gets one line in the head Bot's chat: "Group chat 'X' started, 2 Bots, cap $2". `group burst` is the one exception to "a burst needs the owner's tap": ONE burst per spin-up, only in a chat the same owner message made card-free, only from that run. It shows as a `system` line "<Head> let the Bots hammer it out." and `burst.headMade = true`. Inside a burst run every Bot command except `group say` (with `--tag`), `group pass` and `group react` is refused with 403 "A burst is talk only: ...".
