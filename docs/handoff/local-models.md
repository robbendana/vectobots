# Local models (branch claude/local-models, built on claude/final-monday)

Head: see `git log -1` on the branch.

## What it does
Owner adds Ollama (or any Anthropic-compatible server) in AI accounts > Add a plan or key > "Local model": address (default http://localhost:11434), optional key, Test (model list; a memory word per model only when the address is this computer, i.e. loopback), plain warning before Save. Warning shows once when a Bot is switched to it. The card reads "Local model. Runs on your own computer. No AI bill." (never "Free", which is a plan name). Cost is $0 only for this computer, home or office network, tailnet (100.64/10) or .local addresses; any other address records no cost figure. Endpoints that only speak OpenAI chat-completions get a note: they need an Anthropic-compatible adapter (no translator built).

## Routes (all owner only; a Bot token gets 403)
- GET /api/providers/local: saved address, hasKey, model names
- PUT /api/providers/local {url, key?, removeKey?}: validates (http/https only, no user:pass, no ?/#, never 169.254.0.0/16, 100.100.100.200 or IPv6 link-local, incl. hex/decimal/IPv6-mapped, IPv4-compatible, NAT64, 6to4 and Teredo forms and names that resolve there; a name that cannot be looked up is refused), saves to settings table key `local_model_url`
- DELETE /api/providers/local
- POST /api/providers/local/test {url?, key?}: GET /api/tags, else /v1/models, 5 s timeout, no redirects
- Forwarder (/api/llm) for local: no redirects, only v1/messages, v1/messages/count_tokens and v1/models. Changing the host drops the stored key (unless a new one is typed) and the model list; a provider with no tested model is not ready; model names are capped (200 names, 200 chars, no control characters).
- A Bot cannot set the address or key, but it can still switch itself onto the local provider with PATCH /api/bots/<id> (already open to Bots before this feature).
- PUT /api/settings refuses keys starting `local_model` (so the check can't be bypassed)
Tests: Rust `a_bot_token_cannot_reach_any_local_model_route` (+ real HTTP with the Bot token in tests/e2e/local-models.js).

## Shared files touched
server/src/main.rs (mod, 4 routes, init call, provider_list fields `local`, apiKey false for local, key routes skip local), server/src/providers.rs (built-in "local" provider, `local` field), server/src/features/settings.rs (1 guard), web/app.js (pick choice, mode "local", card label, 2 warn hooks, key/plan lists skip local), web/features/ai-bots.js (1 warn hook), web/index.html (2 tags), tests/e2e/run.js (1 name).
New: server/src/local_models.rs, web/features/local-models.js/.css, tests/e2e/local-models.js.

## Database
No schema change. Uses the existing settings table: `local_model_url`, `local_model_names` (added rows only). Optional key: app key store name `local_api_key`. Try it on a copy of Rob's latest backup before the install.

## Where the card shows
The "Local model" card shows in the pickers (New Bot, Bot details) only after one has been set up (address saved; the server says `localSet`), or when a Bot is already on it. Before that it is reachable only from Add a plan or key.

## Leave it out (by itself)
No setting. The clean removal that still builds: delete the `"local"` entry in the built-in list in `server/src/providers.rs` and the two tags (local-models.js, local-models.css) in `web/index.html`. With no local provider, the routes, `local_models.rs` and the `localSet` field stay in the code unused (providers.rs calls into local_models.rs in several places, so do NOT delete that file). App code checks `MB.localModels` first. The saved rows in the settings table are inert and can stay.

## Words
New text goes through t() in local-models.js (EN + ES). The three short hooks in app.js reuse it. Older neighbouring strings in app.js are still plain English (unchanged).

## Pictures
/mnt/project-files/local-models/shots/ : pick-, sheet-, switch-warning- (file names say normal or larger) at 412x915 and 1280x633, light, Normal and Larger text.

## NOT proven
- Never run against a real Ollama or real Claude Code through botd's forwarder (only a fake /api/tags server). Ollama's Anthropic route at the plain address is from the brief, untested here.
- RAM check reads this server's /proc/meminfo; it is shown only for a loopback address. For any other address there is no verdict and no sentence about memory.
- Dark theme and Spanish layout not pictured. Switch-warning is a toast, checked on phone Normal only.
- DNS check for names pointing at 169.254.x is done at save/test/forward time; DNS rebinding between check and connect is not closed.
- Saving a key needs the server's encryption key (off on the dev server), so the key path was not run end to end.
- Not run: the full e2e suite (only local-models and ai-cards).
