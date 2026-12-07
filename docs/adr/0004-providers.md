# 0004: AI providers per Bot

**Decision.** Each Bot has an AI provider (Anthropic API key, Claude plan, ChatGPT plan, DeepSeek,
OpenRouter, or one from `providers.json`). The provider picks the harness. API-key providers all run
on Claude Code against an Anthropic-compatible endpoint, through a forwarding route in botd that adds
the key. The ChatGPT plan runs on Codex, which now gets the same approvals hook.

**Why.** One harness (Claude Code) keeps approvals, memory, and tools the same for every API provider,
and DeepSeek and OpenRouter both document it. Forwarding keeps keys out of Bot processes. Codex is the
official way to use a ChatGPT plan.

**Trade-offs.** Non-Claude models on Claude Code may use tools less well. botd doesn't track spend;
provider consoles do. Switching provider resets the conversation (memory stays).
