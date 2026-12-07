# AI providers

Each Bot picks its own **AI provider**: where its thinking comes from. Change it in the Bot's
details (Settings tab) or when you make a new Bot. Models and effort come from that provider.

| Provider | Runs on | Pays from | Set up on the server |
|---|---|---|---|
| Anthropic API key | Claude Code | Anthropic API credits | credential `anthropic_api_key` |
| Claude subscription | Claude Code | your Claude plan | `claude` then `/login` |
| ChatGPT subscription | Codex | your ChatGPT plan | `codex login` (pick "Sign in with ChatGPT") |
| DeepSeek API | Claude Code | DeepSeek balance | credential `deepseek_api_key` |
| OpenRouter API | Claude Code | OpenRouter balance | credential `openrouter_api_key` |
| Pi (its own settings) | Pi | whatever Pi uses | off while approvals are on |

One Bot can be on the Anthropic API, another on DeepSeek, another on a ChatGPT plan.
`DEFAULT_PROVIDER` (in `deploy/botd.service`) is what new and starter Bots get.

## Connect a provider (paste a key)

Settings, AI accounts, Connect a provider: paste a key and press Connect. The server recognises the
service from the key (Anthropic, OpenRouter, DeepSeek, OpenAI, Google Gemini, Groq, xAI, NVIDIA NIM, Vercel AI Gateway, Perplexity, Moonshot,
Qwen, Zhipu GLM, MiniMax, Cerebras, Fireworks, Mistral, Together), checks the key, lists the models, sends one short test message, and switches it on.
Then pick it for a Bot in "Which AI each Bot uses". If the key doesn't say which service it is from
(Mistral, Together, or any other), the app asks once, and accepts any OpenAI-style address.

- **OpenAI-style services** (OpenAI, Gemini, Groq, xAI and the like) don't speak Claude's API, so botd
  translates each request and answer, including streaming and tool calls (`server/src/openai_bridge.rs`).
- **Keys pasted in the app** go in the same encrypted app key store as other keys (`$DATA_DIR/keys/`, needs the
  server's encryption key), and are never sent to a Bot or back to the app. Free holds one key; another provider's key is Pro.
  Providers added this way are listed in `$DATA_DIR/providers-app.json` (no secrets).
- A key that starts the same way as several services (a plain `sk-`) is tried against those services' own
  official addresses, one at a time, stopping at the first that accepts it.
- Cost shows as unknown for models without a price list here; token counts are still kept.

## How API keys stay private

Keys are systemd credentials (or pasted in the app, see above), encrypted on disk. Only `botd` reads them.
A Bot never gets the key: its Claude Code talks to `botd` (`/api/llm/<bot>/...`, with the
Bot's usual run token), and `botd` passes the request on to the provider with the key added.
So a Bot can use the provider but can't read, print, or send the key anywhere.

Add a key (the owner types it; it is never shown or saved in plain text):

```sh
read -rs K && printf '%s' "$K" | sudo systemd-creds encrypt --name=deepseek_api_key - /etc/credstore.encrypted/superbot-deepseek.cred; unset K
sudo systemctl edit --full botd   # uncomment the matching LoadCredentialEncrypted= line
sudo systemctl restart botd
journalctl -u botd -n 20          # "AI providers ready: ..." lists it
```

Same for `anthropic_api_key` (`superbot-anthropic.cred`) and `openrouter_api_key` (`superbot-openrouter.cred`).
Set a monthly spend limit in each provider's console too: botd doesn't count spending.

## Adding a key in the app

The owner can paste a key in the app instead (it checks the key with the provider first).
It is saved encrypted in `$DATA_DIR/keys/` (folder 0700, file 0600) with the server's encryption
key, the same `plugins_key` credential the plugins use (create it once: see `docs/plugins.md`
and `deploy/botd.service`). A Bot can't read that credential, so it can't read the saved keys.
The app never shows a key again. A server credential wins if both exist. Only keys added in the
app can be removed in the app.

Without the encryption key, adding keys in the app is off: `PUT` returns 400 "Adding keys in the
app is off until the server has its encryption key (see docs/providers.md)." and the app shows
how to set the key on the server instead. Keys saved as plain files by an older version are
encrypted the first time they are read, once the encryption key exists.

API: `PUT /api/providers/<id>/key` with `{"key":"..."}` and `DELETE /api/providers/<id>/key`,
owner only; each returns `{ok, providers}`. Each provider in the list has `keySource` (`"app"`,
`"server"` or `null`) and `keysInApp` (true when the encryption key exists).

## Approvals

Every provider except Pi stops and asks before risky actions:

- Claude Code (Anthropic, Claude plan, DeepSeek, OpenRouter): PreToolUse hook, as before.
- Codex (ChatGPT plan): the same `botctl review` hook, through Codex's PreToolUse hooks. It covers
  shell commands, file edits (`apply_patch`), and MCP tools. Tested with Codex 0.169: a "deny"
  stops the command. Codex's built-in web search runs on OpenAI's side without the hook; it only reads.

## Limits, honestly

- **Other models on Claude Code.** Claude Code is built for Claude. DeepSeek and OpenRouter speak
  Claude's API, and their own guides show Claude Code working, but tool use (commands, files,
  the browser) can be less reliable than with Claude. Try a provider on a low-stakes Bot first.
- **OpenRouter model names.** The picker suggests two; pick "Other model..." to type any OpenRouter
  model id (for example a GPT or DeepSeek one). Non-Claude models there are less tested with Claude Code.
- **Switching provider starts a fresh conversation.** Memory files stay; the chat history the model
  sees starts over, because each provider keeps its own conversation format.
- **ChatGPT plan.** Codex is OpenAI's own tool and supports signing in with a ChatGPT plan, including
  for non-interactive `codex exec`. Your plan's usage limits apply (they reset in windows), and an
  always-on Bot can use them up. Use it for your own Bots only; don't share the login.
- **Claude plan.** Use it only through Claude Code (as here), never through other tools. Plan limits apply.
- **Models on the ChatGPT plan** come live from `codex debug models`, so the list shows exactly what
  the plan allows.

## Adding another provider

Any endpoint that speaks Anthropic's Messages API can be added without code. Put a file at
`$DATA_DIR/providers.json` (no secrets in it, only the credential's name):

```json
[
  { "id": "my-provider", "label": "My provider", "harness": "claude",
    "note": "One plain sentence for the picker.",
    "base_url": "https://api.example.com/anthropic", "auth": "bearer", "credential": "my_provider_key",
    "models": [{ "id": "model-a", "label": "Model A" }], "small_model": "model-a" }
]
```

`auth` is `"x-api-key"` or `"bearer"`. Then add its `LoadCredentialEncrypted=my_provider_key:...` line and restart.
Bad entries are skipped with a message in the log. Providers on other harnesses need a small adapter in `server/src/adapters/`.
