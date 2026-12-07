# VectoCode: Deploy to Vercel and PostHog

Plain words first, then the rules the server keeps. Code: `server/src/features/code_ship.rs` (the two services), `code_env.rs` (Deploy), `code_hood.rs` (go back, card facts), `plugins.rs` (the PostHog connector).

## Deploy to Vercel

**What you see.** In Deploy, pick Vercel. The button says "Deploy to Vercel (preview)". Tap it, then tap "Deploy now". The tab then says "Sent to Vercel. Preview: <address>. Not live on your main address until you promote it." with a button to open the preview and a button "Make it live". Earlier deploys list each Vercel send with its state (Waiting to start, Building, Ready, Failed), whether it is a preview or the live one, and a "Make it live" button.

**What is needed.** Vercel connected in Apps (a Vercel account, or `vercel-<label>`), GitHub signed in (Vercel builds from your GitHub repo), a Vercel project named like the repo (`coaching-site` for `owner/coaching-site`) that is linked to that GitHub repo, and the usual Deploy needs (team confirmed, a change approved, nothing waiting).

**What happens, in order.**
1. The working copy is pushed to a new GitHub branch `vectocode/<project>-<date>` (never the default branch), as the GitHub target does.
2. The server asks Vercel `GET /v9/projects/<name>` and checks the project is linked to that GitHub repo. If not, it says so in plain words and sends nothing.
3. It asks Vercel `POST /v13/deployments` with `gitSource` (`type github`, the repo id Vercel gave, `ref` the new branch). A preview names no `target`. Production adds `target: "production"`.
4. The deployment id, address and state go in the deploy history (`vercel_deploys` table in `vectocode-env.sqlite`, next to `deploy_history`). The history row's `url` is the Vercel address.

**Only the person, only after the tap.** Same rules as GitHub: `POST .../deploy` is for the person (a Bot's token gets 403 "Only you can deploy."), `confirm` must repeat `vercel`, and the same-site lock (a request from another site gets 403) covers every route here.

**Preview by default; production has its own confirm.** `POST .../deploy {target:"vercel", confirm:"vercel"}` is a preview. Production needs `environment:"production"` and `confirm_production:"production"` in the same request (the screen shows a second card, "Put it live on your main address (production)?"). Without that second word the answer is 400 and nothing is sent. An approved Deploy card from a Bot is always a preview: a Bot's card cannot ask for production (`clean_action` refuses it).

**Go back / make it live (promote).** `POST .../deploy/rollback` or `.../deploy/promote` with `{history_id, confirm:"production"}`. This promotes that Vercel deployment to the project's main address with `POST /v10/projects/<project id>/promote/<deployment id>`. It is the person's tap and it names production. Before promoting, the server asks Vercel for the deployment again: it must be `READY` ("not ready on Vercel yet (building)" otherwise) and must not already be the live one. A new history row records the promotion (`live: true`, `from_history` the one promoted); older rows stop being live. Nothing is rebuilt or deleted, so the version that was live stays on Vercel and can be promoted again.

**Cards.** A Bot can propose `botctl code propose --type rollback --history <id>` for a Vercel row, or `--type deploy --target vercel` (preview only). The card's facts (`GET /vc/decisions/{did}/facts`) are read from Vercel when the card is drawn: the deployment's address, its state, and whether it is the live one; if Vercel cannot be read the card says "Could not read it. Check before you approve." and shows no number. Approving is the person's tap and does exactly that.

**Status.** `GET .../deploy/vercel/{history_id}` (the person only) asks Vercel how the deployment is doing and saves the answer.

**Errors, in plain words.** Sign-in refused: "Vercel did not accept the sign-in. Reconnect Vercel in Apps, then try again. Nothing was sent." No such project: "Vercel has no project called <name>. Create it in Vercel from your GitHub repo <repo>, then try again." Not linked, rate limited, Vercel down, unreachable and refused-with-a-reason each have a sentence. A failure after the GitHub push says the work is on the branch but Vercel did not take it.

**The token.** It is the one stored under Apps for the Vercel plugin (`Plugins::access_token`, refreshed like any plugin). It is used inside `code_ship::vercel_call` only: never returned by any route, never written to history or the activity log, and wiped from any error sentence (the exact token and anything shaped like one). Tests prove a service that echoes the token back never reaches the person.

**Where it points.** `VERCEL_API_URL` (default `https://api.vercel.com`). The end-to-end checks and tests use a pretend one.

## PostHog (read only)

**Connect.** Apps lists PostHog (no "Coming soon"). It takes a personal API key (read access is enough), the project id (numbers) and the host, US or Europe. All three are sealed with the plugins key. `POST /api/plugins/posthog/key {key, project_id, host:"us"|"eu"}`; a key without a project id and host is refused. The plugin has no MCP address, so a Bot never gets PostHog tools and the forwarder refuses it.

**Bots read through botctl.**
- `botctl code analytics events [--days N]`: events, page views and visitors for the last N days (1 to 90, default 7).
- `botctl code analytics pages [--days N]`: the ten most viewed pages.
- `botctl code analytics funnel --steps "a,b,c" [--days N]`: how many people got through each step (2 to 5 event names).

The server builds the question itself (fixed `SELECT` text or a `FunnelsQuery`) and sends it to PostHog's query API (`POST /api/projects/<id>/query/`). A Bot sends only a kind, a number of days and event names that pass a strict check, so it cannot write, and no write call to PostHog exists in the code. The Bot must be on the project's team and the person must have given it PostHog (any level above none; the helpers only read). The key is never in an answer.

**Where it points.** `POSTHOG_API_URL`, or `https://us.posthog.com` / `https://eu.posthog.com` by the saved host.

## "It needs this" cards

`GET .../needs-apps` lists Supabase, PostHog, Linear and Vercel. PostHog now says Not connected with a "Connect in Apps" button, and the card's text says Bots can only read it.

## Tests

- `server/src/features/code_ship_tests.rs`: a pretend Vercel and a pretend PostHog (a small server on this machine that records every call). Covers: nothing sent before the tap or for a Bot; preview body; production's own confirm; Bot cards cannot ask for production; plain errors and no token anywhere; status check; promote only on the confirm, only when READY, not when already live; the rollback card's facts read fresh; PostHog events, pages, funnel, refused questions, refused Bots, only SELECT/Funnel queries sent; PostHog sealed setup.
- `tests/e2e/code-ship.js` (needs `E2E_PLUGIN_KEY=1 E2E_ONLY=code-ship scripts/e2e.sh`): the same through the real server, the pretend GitHub (`scripts/fake-github.js`) and `scripts/fake-ship.js`.

## Not proved against the real services

- That the OAuth token Apps stores for `mcp.vercel.com` is accepted by `api.vercel.com` REST. The code uses that token as asked; if Vercel scopes it to MCP only, the person sees "Vercel did not accept the sign-in" and the fix is a pasted Vercel access token under a key-type Vercel account (`vercel-<label>`).
- The exact shape Vercel returns for `/v9/projects/<name>` (`link.repoId`), `/v13/deployments` (`readyState`, `inspectorUrl`, `projectId`) and the promote call; the code reads them defensively but they were only checked against the pretend one.
- Team-scoped Vercel accounts (`teamId`) are not passed: it works for the token's default scope.
- PostHog's HogQL property syntax (`properties.$pathname`) and `FunnelsQuery` result shape on the live service.
- Nothing was run against real Vercel, PostHog or GitHub.

## Real Vercel is off by default
The real api.vercel.com is only called when the server is started with `VECTOCODE_VERCEL_LIVE=1`. Without it every Vercel call stops with "Real Vercel deploys are switched off on this server. Nothing was sent." A pretend address (tests, `VERCEL_API_URL`) is always allowed. Even when on, nothing is sent without the person's own tap, and a Preview is the default.
