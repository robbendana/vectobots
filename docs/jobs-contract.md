# Projects and Jobs: the shared contract

Status: accepted 2026-11-17. Version 10. Owner: the UI redesign branch (`docs/ui-redesign-spec.md`
0.15). Decision record: `docs/adr/0008-projects-and-jobs.md`.
Every branch that shows work, moods, costs or results reads this page. If it changes, the
change is made here first and the other branches are told.

## Words

| On screen | In code, routes, CLI and prompts | Meaning |
|---|---|---|
| Project | room (`rooms`, `/api/rooms`, `botctl room`) | A goal, a lead Bot, members, a budget |
| Job | piece (`room_pieces`) | One piece of work with one owner Bot |
| Note | note | A short typed message between Bots, or between the owner and the lead |
| Result | result (new in A2) | Something a job made: a file, page, design, dashboard, whiteboard |
| Costs, Apps | activity, logins | As in spec 0.11 and 0.12 |
| Library | library, files | The shelf of every file the Bots made or were given, to open and review. Nothing is made there (spec 0.19) |
| Boards | the dashboards work's `make` page | Three kinds: designs and pages, live dashboards, whiteboards (A2 on; spec 0.19) |

"Make" is not the name of any place. The words "room" and "piece" never appear on screen. They stay in code, routes, the CLI and the
text sent to Bots, so no stored data moves and no Bot prompt changes.

## One truth

The job status is the only record of what a Bot is doing. Faces, Today, the sidebar, Costs and
result pages all read it. No branch adds another signal for "working", "stuck" or "done".

## Job

One shape everywhere a job is sent. Fields marked A2 are present from A1 with `null` or `[]`,
so a reader is written once.

```json
{
  "id": 41,
  "n": 2,
  "projectId": "r_8fk2",
  "project": "Launch plan",
  "title": "Draft the invite",
  "ownerId": "b_scribe",
  "owner": "Scribe",
  "status": "working",
  "line": "Working",
  "parked": false,
  "waitsOn": null,
  "result": "",
  "updatedAt": 1794890000000,
  "source": "project",

  "stopReason": null,
  "planning": false,
  "startedAt": null,
  "progressAt": null,
  "finishedAt": null,
  "costUsd": null,
  "runs": null,
  "checklist": [],
  "results": []
}
```

- `id` is stable for the life of the job. `n` is its number in the project (shown as #2).
- `projectId` and `project` are `null` from B on for a job made from a direct request.
- Times are milliseconds since 1970, like every other time in the API.
- `line` is the one line to show under the title. It is written by the server, in on-screen words.
- `result` is the owner Bot's one-line outcome (at most 200 characters).
- `source` says where the job came from: `"project"` (planned in a project; the only value
  before B), `"you"` (a direct request, B), `"routine"` (a scheduled run, B).

### Status

| `status` | On screen | Means | From |
|---|---|---|---|
| `queued` | Not started, or Waiting on #n | Not begun, or waits for job `waitsOn` | A1 |
| `working` | Working | The owner Bot has begun and is not blocked | A1 |
| `needs_you` | Needs you (Parked when `parked`) | An open question or approval for the owner | A1 |
| `review` | Ready to review | A result waits for the owner's approval | A2 |
| `done` | Done | Finished | A1 |
| `stopped` | Stopped | Did not finish. `stopReason` says why | A1 for paused projects, A2 in full |

`stopReason`: `"owner"` (you paused or stopped it), `"budget"`, `"notes"` (the project's note
limit), `"error"` (a run failed; A2), `"limit"` (the AI account reached its usage limit; A2).
`null` unless `status` is `stopped`.

A run's own stop mark (`RunSummary.stopped`, server side) uses the same words: `"owner"`, `"budget"`,
and from A2 `"limit"` for a run the AI account refused at its usage limit. A run with a stop mark is a
calm stop everywhere (Costs, Today, Routines: `task_stopped`, outcome `stopped`), never a failure.

A1 derives the status from what is stored today and stores nothing new:

| Stored piece state | Project active | Project paused or closed |
|---|---|---|
| `todo`, `waiting` | `queued` | `queued` |
| `working` | `working` | `stopped`, reason from the project |
| `needs_you` with an open card | `needs_you` | `needs_you` |
| `needs_you`, card closed on Today | `working` | `stopped` |
| `done` | `done` | `done` |

A closed project counts as paused here, with reason `owner`. `parked` is always present; a
parked job keeps the status `needs_you`. `line` for a working job in a paused project is
"Stopped" (`state` still says `working`).

A2 stores `review` and `stopped` on the job itself, and adds `"error"`.

### A2 fields

- `planning`: true from the start of a job until its owner Bot's first tool step or first tick.
- `startedAt`: when the job first became `working`. `finishedAt`: when it became `done` or `stopped`.
- `progressAt`: the last sign of life. It moves on a tool step in a run tied to the job, a note
  about the job, a checklist tick, or a new result. "Stuck" is derived, never stored: `working`
  and `now - progressAt` over 10 minutes.
- `costUsd`, `runs`: the sum over runs tied to the job, plus the refresh cost of its results.
  A run is tied to a job when the note that started it names the job. Runs with no job count
  for the project only.
- `checklist`: up to 12 lines, `{ "text": "...", "done": true }`, text at most 80 characters,
  written by the owner Bot.
- `results`: see below.
- `resumesAt` (new in A2, absent before; a missing field reads as `null`): a time in
  milliseconds, set only with `stopReason` `"limit"`, when the account's limit resets. `line`
  says "Paused until 3:40 PM". The server starts the job again by itself at that time, under
  these guards:
  - Only a job whose `stopReason` is `"limit"` restarts. One the owner stopped, or one in a
    project over its budget or note limit, never does. Budgets apply after the restart as before.
  - Jobs restart one at a time, not all in the same second.
  - A job that hits the limit twice in a row does not restart again: it stays `stopped` with
    `"limit"` and `resumesAt` `null`, and waits for the owner's Resume.
  - The owner gets one alert on Today per account that hit its limit, never one per job. It says
    what will restart and when, and has a Hold button; held jobs wait for his Resume. The alert
    clears itself when the work has restarted.
- `billing` (new in A2, on each run and each Bot, not on the job): `"subscription"` or `"api"`.
  `costUsd` is the API-price figure for both, so sums stay comparable; the screen says when it
  was not charged. The meter of subscription limits belongs to the account and shows on Costs
  and on the Bot. It is never a job status and never a second "working" or "stopped" signal.

### Result (A2)

```json
{
  "id": "a_3f9", "kind": "dashboard", "title": "Pipeline this week",
  "ref": "/api/artifacts/a_3f9", "thumb": "/api/artifacts/a_3f9/thumb",
  "state": "review", "updatedAt": 1794890000000,
  "refresh": { "mode": "script", "everyMin": 60 },
  "costUsd": 0.42, "refreshCostUsd": 0.03
}
```

- `kind`: `file`, `page`, `design`, `dashboard`, `whiteboard`. For a `file`, `ref` is its path in the
  files store. On screen, a `file` is found in the Library; `page`, `design`, `dashboard` and `whiteboard` in Boards.
- `state`: `none` (nothing to approve), `review` (waits for the owner), `approved`, `changes`
  (the owner asked for changes), `live` (approved and refreshing), `rejected` (the owner said no;
  refreshing has stopped).
- `openComments` (A2): how many of the owner's comments on this result are not closed.
- `version`, `versions` (A2): which version this is and how many exist.
- `checked` (A2, `file` results): `[{ "ok": true, "text": "4 pages" }]`, facts the server measured
  about the file, never text taken from the file or from the Bot.
- `refresh.mode`: `none`, `push`, `script`, `bot`. `everyMin` is `null` when not timed.
- A job with a result in `review`, and no open card, has status `review`. Approving the last one
  moves it to `done`. "Ask for changes" moves it back to `working` and sends the owner Bot a note.
  Rejecting the last one stops the job with reason `owner`.
- The owner's tools are the same for every kind of result, a `file` in the Library included
  (spec 0.20): comment, approve, ask for changes, reject (spec 0.19). A comment is
  `{ id, resultId, version, view, x, y, text, from: "owner" or "bot", replyTo, closed, createdAt }`;
  `view` is `"desktop"` or `"phone"` (for a `file`, the page number as text, `"p3"`); `x` and `y` are shares (0 to 1) of the frame the app draws,
  `null` for a comment about the whole board. The app sizes that frame itself, from a height
  given when the Bot publishes; nothing about a pin comes from the board's own code. Draft comments reach the Bot as
  one note tied to the job, only when the owner sends them; that run counts in the job's cost
  and budget. A reject starts no run.
- One review system: the review gallery's module holds approve, changes, reject and comments
  for every kind. `POST /api/jobs/{id}/review` is a thin door to it, not a second copy.
- Every result belongs to exactly one job. The review gallery row carries `jobId` and
  `projectId` (both `null` only for rows made before jobs existed). There is one gallery and one
  "Ready to review"; result pages grow from it.
- Refresh cost is written to the usage table tagged with the job id, so Costs groups it under the job.
- In A1 the server lists only `file` results: the files that notes about the job link to.

## Routes

Owner only, like the other `/api/rooms` routes.

| Route | Returns | From |
|---|---|---|
| `GET /api/jobs` | `{ "jobs": [Job], "counts": Counts }`: every job in a project that is not closed, plus, from closed projects, jobs done in the last 24 hours. Filters: `project=<id>`, `bot=<id>`, `status=a,b`. Projects in the order of `GET /api/rooms`, jobs by number. `counts` covers the `project` and `bot` filters but not `status`. An unknown status matches nothing | A1 |
| `GET /api/jobs/{id}` | `{ "job": Job, "notes": [Note], "decisions": [Decision], "cards": [Card], "projectStatus": "active", "lead": "<bot id>" }`. Notes (the last 200, oldest first), decisions and cards are the project page's shapes, filtered to this job. An id that is not a job gives 404 | A1 |
| `GET /api/rooms`, `GET /api/rooms/{id}` | As today, plus `"jobs": Counts` on each project, and every entry of `pieces` carries all Job fields beside the fields it has now (`state` stays) | A1 |
| `GET /api/bots` | Each Bot gains `"job"`: its most urgent open job as `{ id, n, title, projectId, project, status, stopReason, planning, progressAt, finishedAt }` (plus `resumesAt` from A2), or `null`. From A2 each Bot also has `billing` | A1 |
| `POST /api/jobs/{id}/review` | `{ "resultId", "action": "approve", "changes" or "reject", "text"?, "comments"?: [{ x, y, text }] }`. `comments` sends the owner's drafts in the same note; with no `action` change use `"action": "comment"` | A2 |
| `POST /api/jobs/{id}/stop`, `/resume` | Stops or resumes one job | A2 |

`Counts` is `{ "queued", "working", "needsYou", "parked", "review", "stopped", "done", "total" }`.
A parked job counts in `parked`, not in `needsYou`. The buckets add up to `total`.

A Bot's most urgent job: `needs_you` (not parked) first, then `stopped` with `error`, then stuck,
`working`, `review`, `queued`, and last `stopped` with `budget`, `notes` or `limit` (so a Bot with
nothing else says why it is paused). Done jobs, parked jobs, jobs stopped by the owner and jobs in a
closed project never count. Ties go to the one that changed last.

### Live events

- A1: the existing `{ "type": "room", "roomId": ... }` event fires on every job change. Readers
  reload on it. The `bot` event carries the Bot's new `job`.
- A2 adds `{ "type": "job", "jobId", "projectId", "status", "progressAt" }` on a status change and
  at most once every 10 seconds per job for progress.

## Faces

A face is drawn from the Bot's most urgent job plus two web-only facts (the owner is typing, a
run just ended). `MB.moodOf(bot)` in the web app is the only place that decides a mood; from A2
it passes `bot.job` to `Faces.moodOf`.

| Job | Mood | From |
|---|---|---|
| none | idle, then asleep after 12 hours quiet | A1 |
| none, owner typing to the Bot | listening | A1 |
| `working` | working | A1 |
| `needs_you` | needs | A1 |
| `done` within 8 seconds | success, then idle | A1 |
| `stopped` with `error` | fail | A1 (run errors from the chat), A2 (from the job) |
| `stopped` with `owner`, `budget`, `notes` or `limit` | idle | A1 (`limit` from A2) |
| `working` and `planning` | thinking | A2 |
| `working`, no progress for 10 minutes | stuck | A2 |
| `review` | eureka | A2 |

Only a failed run is a failure. A stop by the owner is his own choice, and a project that
reached its budget or note limit, or an account that reached its usage limit, asks him through
its own alert on Today; the Bots stay calm.
`Faces.moodOf` holds this rule, reading `status` and `stopReason`.

## Installs

- A1: on-screen words, the job page, counts, "Working now", the routes marked A1. No table changes.
- A2: lead Bot chat, stored `review` and `stopped`, checklist, cost per job, results, the `job` event.
- B: a direct request to a Bot becomes a job (`projectId` null), and every question to the owner
  is one card that carries `jobId`.

A2 and B are built on branches stacked on the A1 branch and never merged into it.

Install stages were re-set on 2026-11-17 (spec 0.21): the board tools, comments and Library
review (versions 8 and 10) install with A3, which stacks on A2. Where this file says A2 for
those fields, read A3. No field or route changes.

## Versions

- 1 (2026-11-17): first version.
- 2 (2026-11-17): a job has `source`.
- A2 branch note (2026-11-17, additive; the owner numbers it on merge): the run stop mark `"limit"` (a usage-limit refusal is a calm stop in
  Costs, Today and Routines, never a failure).
- 10 (2026-11-17, additive, A2): a file in the Library is reviewed with the same tools as a board; result
  gains `version`, `versions`, `checked`.
- 9 (2026-11-17, words only): the owner took "Make" back. The files place is "Library" again, as in every
  version before 7, with nothing new on it; "Boards" stays.
- 8 (2026-11-17, additive, A2): every kind of board has the same owner tools; result state `rejected`,
  review actions `reject` and `comment`, comment shape, `openComments`.
- 7 (2026-11-17, words only): on screen "Library" is now "Make", and designs, dashboards and whiteboards
  live in "Boards" (the owner's choice). No field, route or id changes.
- 6 (2026-11-17, A2): guards on the automatic restart after a usage limit (only `limit` stops, one at a
  time, no loop, a Hold on the alert).
- 5 (2026-11-17, additive, A2): `stopReason` `"limit"` with `resumesAt` on the job; `billing` on runs and
  Bots. Nothing changes for A1.
- 4 (2026-11-17): only `stopped` with `error` shows the fail face and ranks high for a Bot; `budget` and
  `notes` stops are calm and rank last.
- 3 (2026-11-17): `Counts` has `parked`; closed projects, parked jobs, list order and paging spelled out
  as the A1 server build made them.

A branch that builds to this page says which version it built to. A change that is not purely
additive gets a new version and a note to every branch that reads it.
