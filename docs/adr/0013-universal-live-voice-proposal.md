# ADR 0013: Universal Live Voice Architecture (Next Milestone)

- **Status:** Proposed (`v0.1.3` / Post-`v0.1.2` Next Level)
- **Context:** Voice v2 (`server/src/features/voice_v2/`) proved single-brain Bot calling and barge-in, but its turn-by-turn `Google Cloud STT -> CLI text turn -> Chirp 3 HD TTS` pipeline still behaves like a walkie-talkie and requires a Google Cloud Service Account JSON before a self-hosted user can speak to a Bot. Meanwhile, native speech-to-speech realtime APIs (Gemini Live, OpenAI Realtime, and xAI Realtime) allow full-duplex, low-latency conversation where users can interrupt mid-sentence and hear responses immediately—and self-hosters who don't want paid cloud voice keys need a zero-cost local fallback.

## Proposal

Replace the single hard-coded STT -> TTS loop with a **3-Tier Pluggable Live Voice Driver** behind the existing `/api/voice/v2/ws/{bot_id}` WebSocket:

### 1. Tier A — BYO Native Realtime Live APIs (True Low-Latency Full Duplex)
Users can paste their own Realtime Voice API key in **Settings -> Voice** (stored encrypted in the existing credential vault, never plaintext `.env`):
- **Gemini Live (Bidi WebSocket):** Streams 16 kHz PCM microphone frames directly to Gemini Live WebSocket (`BidiGenerateContent`) and relays 24 kHz PCM voice output back to the browser while translating Gemini Live function/tool calls (`toolCall`) into existing VectoBots Bot tool executions and approval gates (`Guarded` / `Balanced` / `Full Auto`).
- **OpenAI Realtime (`wss://api.openai.com/v1/realtime`):** Same adapter interface translating Realtime audio deltas and `function_call` events into Bot actions and Vault/rule checks.
- **xAI Realtime (`wss://api.x.ai/v1/realtime`):** Same adapter interface with xAI voices and Realtime tool calling.

**Honest Risk — Avoiding the "Split-Brain" Trap We Left Behind:**
When a Realtime voice model (`Gemini Live`, `OpenAI Realtime`, `xAI Realtime`) listens directly, that external model already has its own small thinking loop built in. That is the exact trap we left behind earlier: if decoupled loosely, the fast voice model improvises answers or pretends to run tasks while the Bot's real brain knows nothing about it.

To prevent two brains from drifting apart in Tier A (`BYO Realtime Key`), VectoBots enforces three hard guardrails:
1. **Audio Shell Only Contract:** The Realtime session is instructed never to guess workspace facts, fake command outputs, or pretend an app action ran—it is strictly an ear and voice.
2. **Mandatory Single-Brain Bridge:** Every real lookup, connector action, memory read/write, and tool call routes synchronously into the Bot's actual brain (gated by `Guarded` / `Balanced` / `Full Auto` rules and the Vault), and the spoken reply reports only what that brain returned.
3. **One Shared Chat Memory:** Both spoken turns and real workspace actions write into the exact same Bot conversation history in SQLite, so voice and text chat stay 100% unified.

### 2. Tier B — Zero-Key Self-Host Fallback (How Local Improves Without Rebuilding Today's Slow Loop)
Structurally, free local voice (`hearing -> Bot's brain -> talking`) **does** keep that single-brain relay layout—which is actually why local mode has zero split-brain risk (only the Bot's real brain ever thinks or acts). Where it improves over today's `Chirp` setup is **zero external billing** and **streaming speed**:
1. **Always-On Browser Voice Detection + Instant Barge-In:** Local VAD detects speech start/stop immediately (`~200ms` pause) instead of waiting for long walkie-talkie silence gaps, and speaking mid-reply cuts off local playback right away (`<50ms` barge-in).
2. **Rolling / Streaming Transcription:** Speech recognition transcribes audio chunks while you are still talking (`whisper.cpp` streaming or browser Web Speech interim results), so your words reach the Bot's brain the moment you finish speaking.
3. **Sentence-by-Sentence Neural Speech Pipelining (`piper` / `kokoro` / `coqui`):** Instead of waiting for the entire reply before making sound, audio starts as soon as the first short phrase (`4-8 words`) finishes, generating sentence 2 in the background while sentence 1 plays.
4. **Honest Tradeoff:** Because free local mode still converts `sound -> words -> thinking -> words -> sound`, it is a *fast hands-free relay*, not native audio-to-audio like Gemini Live or OpenAI Realtime—there will still be a noticeable pause when the Bot thinks or runs tools, which short voice cues ("Checking that now") cover naturally. Users pick **Free Local Voice** for $0 single-brain reliability or **BYO Realtime Key** for instant conversational back-and-forth backed by the strict tool bridge.

### 3. Tier C — Existing Google Cloud Chirp 3 HD Mode (Optional Legacy/Cloud Option)
Keep the existing Google Cloud STT + Chirp 3 HD driver as a selectable option for users with GCP voice credits, upgraded to stream partial STT transcripts cleanly without waiting for explicit end-of-turn gaps.

## Key Requirements Before Implementation
1. **Unified Mode Compliance:** Every Realtime `toolCall` must pass through `rules::decide` / `PermissionMode` (`Guarded` / `Balanced` / `Full Auto`), preserving `"Never allow"` rules and secret guards—including verbal-approval refusal in `Guarded`/`Balanced` modes.
2. **Instant Interruption & Turn Sync:** Hardware/browser echo cancellation + server audio-generation counters flush stale output buffers on `<50ms` barge-in and persist clean conversation turns to SQLite so text chat stays in sync after hanging up.
3. **One Simple UI Choice:** Settings -> Voice offers a clean provider selector (*Auto (Best Available)*, *Gemini Live Key*, *OpenAI Realtime Key*, *xAI Realtime Key*, *Free Local Voice*, *Google Chirp*), without forcing technical setup.
