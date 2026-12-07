# Handoff: Spaces (memory per Space)

Branch `claude/project-memory`, built on `claude/final-monday` (merged again after the Opus review). Head: see `git log -1`.
The idea is called "Space" on screen and in code, never "project" (a project is a Sprint here).

## What it is
A Space groups chats (Bot chats, Group chats), Library files and memory cards. A Bot answering in a chat that is in a Space
gets the Space's cards first (up to 3 of the 6 slots), under a label that says they belong to the Space.

## What stays in the Space, and what does not
- The Space's cards are handed only to chats in that Space, under the label "Notes from the Space ... use them in this chat only. Do not save them with remember, journal or note, and do not pass them to other Bots."
- A Group chat run in a Space gets the Space's cards only, never the Bots' own cards.
- The server refuses a Bot's `remember` or `journal` line that is word for word an active Space card.
- This is a label plus an exact-copy guard, not a wall. A Bot can still paraphrase, and what it learns while working in the Space can end up in its own memory or in later replies elsewhere. The Memory tab says so.

## Who may call (all routes owner-only; a Bot's token gets 403, tested)
`GET/POST /api/spaces`, `GET/PUT/DELETE /api/spaces/{id}` (DELETE = Trash; `?purge=1` only from the Trash, drops the Space's memory),
`POST /api/spaces/{id}/restore`, `POST/DELETE /api/spaces/{id}/items`, `GET /api/spaces/of`.
Memory uses the existing `/api/memories` routes with scope `space:<id>`; `GET /api/memories/export?scope=space:<id>` downloads that Space only.

## Where it opens from
No row in the side menu and none in More. Spaces open from the Library: a strip at the top of the Library screen, "Files" and "Spaces" (laptop and phone alike), and from "Add to a Space" in a chat's menu. The address `#view=spaces` still opens it. Inside a Space there is no repeated description line and no second "Spaces" back link (the Spaces tab goes back to the list).

## Owner's own "remember"
The refuse-copy guard applies only to a save a Bot starts on its own. When the owner typed "remember X" (the message the Bot is answering starts with remember / recuerda and holds X) the save is always made, even if X is a Space card. Tested in spaces_tests.rs.

## Database (adds only)
Tables `spaces` (id, name, created_at, archived, `deleted_at` for the Trash) and `space_items` (space_id, kind chat|group|file, ref_id, added_at).
Memory cards stay in `mem_cards`, scope `space:<id>`.

## Rules chosen
- Archive hides the Space and keeps everything, but an archived Space gives no memory to its chats until brought back.
- A chat or Group chat is in one Space at a time (adding moves it; the Add to a Space sheet says which Space it leaves). A file can be in several.
- Archive, Move to Trash, Delete for good and Forget each ask first.

## Shared files touched
`server/src/features/mod.rs`, `recall.rs`, `memory.rs` (copy guard), `server/src/main.rs` (2 embedded-asset lines), `web/index.html`, `web/app.js`
(Bot menu item, the Library's Files / Spaces tab strip, the back-to-Library step), `web/features/groups.js` (one menu item), `tests/e2e/run.js`, `tests/e2e/words.js` (Spaces screens added).
## Leave it out (by itself)
There is no setting; it is a clean removal that touches nothing else: delete `&spaces::F` in `server/src/features/mod.rs`, the two embedded-asset lines in `server/src/main.rs`, the two tags (spaces.js, spaces.css) in `web/index.html`. The hooks in app.js, groups.js and files.js all check `MB.spaces` first, so without the script the Library shows no tab strip, chats show no "Add to a Space", and recall finds no Space cards. The two tables stay in the database, unused (nothing is dropped). The exact-copy change in memory.rs is inert without Space cards.
Spaces alone, nothing else: `git revert <this commit>` is too wide (it holds all three); use the steps above.

## NOT proven
- Spanish is never shown (the page language is always English today); strings exist in `es`.
- No dark-theme pictures. No live Group chat run (the Group path is unit-tested with inserted rows).
- No real harness run showing a Bot obeys the "do not save" label.
- Files in a Space download instead of opening the Library viewer.
- Not pushed, not installed.
- Before the install: try the database change on a copy of Rob's latest backup first (the two new tables are added only, but prove it on a copy, not on the live file).
