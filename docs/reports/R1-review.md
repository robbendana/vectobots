# Release 1 Code Review (`R1.1` – `R1.fix2`)

_Date: 2026-12-02 · Range reviewed: `release-0..53f092e0` · Reviewer: Automated Code & Architecture Review_

## Verdict: **PASS** (after `R1.fix1+R1.fix2` commit `53f092e0`)

Pass 1 audited the full `release-0..HEAD` diff across all new and modified server Rust modules, thin web voice client, and test harness scripts. All **Medium** and **Reliability/UX/Size Low** findings were resolved in `53f092e0`; 3 minor Low items remain non-blocking and are scheduled for R2/follow-up cleanup.

---

## 1. File-Size & Function-Size Audit

- **Newly added R1 source files (`12` total):** ALL `<= 400` lines (`100%` compliant).
- **New/refactored functions:** All functions in new R1 modules are `<= 55` lines (longest: `process_transcript` at `55` lines in `server/src/features/voice_v2/turns.rs`, `next_boundary` at `54` lines in `server/src/features/voice_v2/chunker.rs`). `CODE-R1-1` (`build_run_input` in `server/src/runner.rs` at `63` lines) was split in `53f092e0` by extracting `build_run_env` (`44` lines), reducing `build_run_input` to `21` lines.

| Status | Lines | File | Result |
| --- | ---: | --- | --- |
| New | 398 | `server/src/adapters/agy.rs` | Pass (`<= 400`) |
| New | 384 | `server/src/adapters/warm.rs` | Pass (`<= 400`) |
| New | 215 | `server/src/cli/agy.rs` | Pass (`<= 400`) |
| New | 382 | `server/src/features/voice_v2/chunker.rs` | Pass (`<= 400`) |
| New | 288 | `server/src/features/voice_v2/cues.rs` | Pass (`<= 400`) |
| New | 343 | `server/src/features/voice_v2/gcp.rs` | Pass (`<= 400`) |
| New | 286 | `server/src/features/voice_v2/mod.rs` | Pass (`<= 400`) |
| New | 280 | `server/src/features/voice_v2/session.rs` | Pass (`<= 400`) |
| New | 338 | `server/src/features/voice_v2/state.rs` | Pass (`<= 400`) |
| New | 209 | `server/src/features/voice_v2/tests.rs` | Pass (`<= 400`) |
| New | 400 | `server/src/features/voice_v2/turns.rs` | Pass (`<= 400`) |
| New | 394 | `web/features/voice-v2.js` | Pass (`<= 400`) |

Pre-existing monolithic files touched in R1 (`rooms.rs` 4,680, `es.js` 4,429, `review.rs` 2,733, `main.rs` 2,649, `rules.rs` 2,382, `runner.rs` 1,911, `lanes.rs` 1,761, `voice.js` 1,291, `providers.rs` 1,160, `inherit.rs` 510, `index.html` 445) are tracked for refactoring in R2 (`review.rs`) and R4 (`es.js`, prompt trimming, UI polish).

---

## 2. Review Findings & Resolutions

| ID | Severity | Finding | Status in `53f092e0` |
| --- | --- | --- | --- |
| `REL-R1-1` | Medium | `open_call_row` and `track_call` ran before `ws.on_upgrade(...)` in `voice_v2/mod.rs`, leaking `ACTIVE_CALLS` if WebSocket upgrade failed. | **Closed.** Moved call row open & `TrackGuard` RAII cleanup inside `session::run_ws`. |
| `REL-R1-2` | Medium | `SttOrderer` used bounded `try_send`, risking sequence drops & permanent wedging under burst speech; unbounded concurrent STT requests. | **Closed.** Switched `stt_tx`/`stt_rx` to unbounded channel, added `MAX_IN_FLIGHT_STT = 4`, added `stt_orderer_delivers_burst_completions_without_wedging`. |
| `BUG-R1-1` | Low | `finish_dead_proc` in `warm.rs` awaited `child.wait()` with no timeout/`SIGKILL`; `WarmKey` did not key provider/env/system changes. | **Partial (Timeout Closed).** Added 2s timeout + `SIGKILL` fallback in `finish_dead_proc`; `WarmKey` provider/system keying tracked as non-blocking R2 polish. |
| `UX-R1-1` | Low | Verbal approval refusal skipped when spoken phrase split across multiple STT chunks. | **Closed.** Extracted `reject_verbal_approval` and called in both `process_transcript` and `flush_pending_speech`. |
| `CODE-R1-1` | Low | `runner.rs::build_run_input` was `63` lines (`> 60`). | **Closed.** Extracted `build_run_env` (`44` lines); `build_run_input` now `21` lines. |
| `CODE-R1-2` | Low | `voice_calls.tts_chars` and `voice_calls.stt_seconds` additive columns remain `0` on closed calls. | **Open (Low, non-blocking).** Populate usage telemetry in follow-up polish. |
| `TEST-R1-1` | Low | `scripts/fake-agy` reuses `step_index: 0` across `!tool` lines. | **Open (Low, non-blocking).** Increment step counter in mock script when multi-tool tests are added. |

---

## 3. Architecture & Contract Checks

- **Harness-agnostic adapter contract:** Antigravity logic is isolated inside `server/src/adapters/agy.rs` and `server/src/cli/agy.rs`; all shared spawning, streaming, and stopping remain in `adapters/mod.rs` and `adapters/warm.rs`.
- **Database migrations:** Additive-only (`ALTER TABLE voice_calls ADD COLUMN` in `voice_v2/mod.rs`). Zero table or column drops/renames.
- **Voice v2 client (`web/features/voice-v2.js`):** Zero unescaped `innerHTML` sinks; dynamic strings pass through `esc()` or `.textContent`; EN/ES i18n coverage passes cleanly.
