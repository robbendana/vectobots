# VectoCode starter templates and host setup files

Plain words. Code: `server/src/features/code_templates.rs`, `web/features/code-templates.js`. Remove both (and their lines in `mod.rs`, `main.rs`, `index.html`) to leave the feature out.

## Starter templates
On New project the owner can pick Client CRM, Client tracker, Income and expenses or KPI dashboard. Picking one makes the project as usual and writes five plain files (`index.html`, `styles.css`, `core.js`, `app.js`, `README.md`) into the project's working copy. They run with no build step and no backend. Data stays in the browser of whoever uses them, with CSV export and import. Sample data is marked "Sample". The money template is a record keeper and says in the page and the README that it is not tax or accounting advice. The text of each template is inside the server program (`include_str!`); no database table is added.

A project that starts from a template has no GitHub repo, so it gets a local working copy in the data folder (`code/local-<project id>/repo`). `code::copy_for` finds it, so Changes, Preview and the Builder's write path work on it like on any copy. The files go on the `vectocode-work` branch (never the main line), are saved as one commit, and show up as a Change card in To decide. Nothing is pushed.

Routes (only the person; a Bot's token gets 403): `GET /api/vc/templates`, `POST /api/vc/templates/{id}/start`.

## Host setup files ("Set up with Bots")
The Deploy tab no longer shows these cards (Netlify is not offered and Railway is "Not yet"); the server keeps the endpoints, which a person cannot reach from a screen. They were a card for Netlify and for Railway: what gets added, the steps, what it can cost (no prices are given), and "Going live on this host is not built." Vercel has no card here: it has the real Deploy (`code_ship.rs`), so it has one way only. The only action is "Prepare for <host>": it writes `netlify.toml` or `railway.json` from a fixed template into the working copy, as a Change card in To decide. Nothing is sent to any host, no token is stored and nothing is spent. The deploy list marks Railway and Render `can_deploy: false`, `not_yet: true`; the Deploy button refuses them (409).

A project with no GitHub repo (every template project) is told, above the cards, "A project started from a template stays on this server for now. Putting it online is not built yet." Its Deploy sheet does not offer "Connect in Apps" (`can_connect: false`), because signing in to GitHub changes nothing for it. Each card names the folder that will be published ("Netlify will publish the top folder."): the top folder wins when it has an index.html, and when it has none and two of dist, docs, public do, nothing is guessed and Prepare is refused.

Routes (only the person; a Bot's token gets 403): `GET /api/vc/projects/{id}/host-plans`, `POST /api/vc/projects/{id}/host-plans/{host}/prepare`.

## Things to know
- The files are saved in the working copy (one commit on `vectocode-work`) before the Change card appears, so Changes and Preview show them. Approve keeps them. Reject takes them back out by reverting exactly that commit (a new commit, history is never rewritten), so later work on other files stays. If later work changed the same file, git refuses, nothing changes, and the card stays waiting with a sentence saying why. If the file is already gone, Reject just marks the card. Ask for changes keeps the files.
- Only the written files go into the commit (`git commit --only`); anything else staged by hand stays staged. If saving fails at `git add` or at the commit, the new files are removed again.
- Setup files are offered only for plain pages: an `index.html` in the top folder, `dist`, `docs` or `public`, and none of `package.json`, a framework or site-generator config (Next, Vite, Astro, Hugo, Jekyll, MkDocs and so on), `pyproject.toml`, `Procfile`, `Dockerfile` and similar. Otherwise nothing is written and the card says why. Railway is offered only when the page is in the top folder, because its file cannot name a folder. The files set no framework, build command or start command.
- Railway and Render are refused by Deploy. The cards say so, and that no file has been tried on its host.
- If starting from a template fails, the half-made project and its local folder are removed. The team chat that auto-fill makes stays (removing a project always keeps its chat). Deleting a template project leaves its local folder on disk, where nothing can reach it.
