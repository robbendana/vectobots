# VectoCode

A team of Bots builds a website or app for you. You decide; they prepare. Build contract: `docs/vectocode-build-contract.md`.

## The core (server/src/features/code.rs)

Its own file, `vectocode.sqlite`, in the data folder. Every route is under `/api`. Only you can change things; a Bot can read the project list and add something for you to decide.

### Projects
- `GET /vc/projects`: your projects, with how many things wait for you.
- `POST /vc/projects` `{name, repo?}`: starts a project. `repo` is `owner/name` from the GitHub list. It fills the empty roles from your Bots and makes a team chat when you have two Bots or more. With fewer, `group_id` is empty and the screen says "Add a second Bot".
- `GET /vc/projects/{id}`: the project plus its roles. `PATCH` changes the name or colour. `DELETE` removes only VectoCode's own notes. Your repo copy, GitHub and the team chat stay.

### The six roles
Lead, Designer, Builder, Reviewer, Tester, Red Team. A Bot may hold several roles.
- `GET /vc/projects/{id}/roles`: who holds what, your Bots, whether "Looks good" was tapped, and what is still wrong, in plain sentences.
- `PUT /vc/projects/{id}/roles/{role}` `{bot_id, on}`: add or remove a Bot. Choosing a new Lead replaces the old one (there is exactly one).
- `POST /vc/projects/{id}/roles/autofill`: fills empty roles, matching the Bot's title and name first, then spreading the work. It never changes a role you set by hand, even one you left empty on purpose.
- `POST /vc/projects/{id}/roles/confirm`: the "Looks good" tap. It is refused while something is wrong (for example, no Lead). Any later role change clears it.

The rule: **the Builder never checks its own work.** A Bot that is Builder cannot be Reviewer or Red Team in the same project, and the other way round. The server says "The Builder cannot check its own work. Pick another Bot for this role." With only one Bot, auto-fill leaves Reviewer empty and says "Add one more Bot so that the Builder does not check its own work."

### To decide
- `GET /vc/projects/{id}/decisions?status=`: newest first.
- `POST /vc/projects/{id}/decisions`: adds one. A Bot (`botctl code decision ...`) can only add something that waits, must be on the project's team, and is named as the builder. You may add one too.
- `POST /vc/decisions/{id}/approve`, `/changes` (a note is required), `/reject`: only you. A decision is decided once, and only by your own tap: the old `as_bot` field is gone (a name in it is ignored, and the card says `decided_by: user`). The Builder rule lives on cards that do something for real (see vectocode-hood.md, "For Bots").

### Changes and preview
- `GET /vc/projects/{id}/changes`: the work done in the repo copy compared with the main branch, file by file, with plus and minus lines. At most 200 files, 200 KB of patch per file. Empty when the project has no repository.
- `GET /vc/projects/{id}/preview`: tells you if there is something to show. If the repo copy has an `index.html` in `dist`, `docs`, `public` or the top folder (first one wins), the pages are served read-only at `/vc/projects/{id}/preview/files/...`. Nothing runs on the server, hidden files and links that lead out of the folder are refused, and the page sits in a browser sandbox so its scripts cannot reach this app. Pages must use relative links.

Nothing here pushes to GitHub, deploys or merges.

## For Bots
- `botctl code projects`: lists the projects and their ids.
- `botctl code analytics [events|pages|funnel] [--days N] [--steps "a,b,c"] [--project "<id or name>"]`: read-only PostHog numbers (needs PostHog connected in Apps). A Bot can only read. See `docs/vectocode-ship.md`.
- `botctl code decision --project "<id or name>" --title "..." [--kind change|design|plan|deploy] [--summary "..."] [--file "index.html:+3-1"] [--preview-url https://...]`: adds one item to the "To decide" list.
