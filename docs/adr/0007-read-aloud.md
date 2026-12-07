# 0007: Read aloud with Kokoro

Status: accepted, Nov 2026.

## Decision
A speaker button sits under every Bot reply, next to Copy. It plays the reply as speech.
The voice is Kokoro 82M (int8 ONNX, Apache-2.0, CPU only), installed by `deploy/install-speech.sh`
into `/opt/kokoro`. English voice `af_heart`, Spanish voice `ef_dora` (`SPEECH_VOICE_EN`, `SPEECH_VOICE_ES`).
The server picks the language from the reply's words.

## Why Kokoro
The owner listened to the same reply from Piper, Kokoro and Kitten TTS 2 Mini.
- Piper: smallest and fastest (about 10x real time), but the most robotic.
- Kitten 2 Mini: sounded good, but its English pronunciation step needs PyTorch, so the install is
  about 1.6 GB and it holds about 1 GB of memory while loaded.
- Kokoro: sounds as good or better in most listening tests, about 300 MB on disk with its runtime,
  about 300 MB of memory while loaded, about 3.5x real time on 4 CPU cores. Has Spanish voices.

## How it works
botd starts `deploy/speech/worker.py` on the first tap and keeps it for `SPEECH_IDLE_MINUTES`
(default 10, 0 = always loaded), then stops it so the memory goes back to the Bots. The first tap
after a quiet spell waits about 2 seconds for the model to load.
`POST /api/speech {text, lang?}` returns a WAV. The page sends the reply a few sentences at a time
and plays each piece while the next one is made. Packages are pinned in `deploy/speech/requirements.txt`
and the model files are pinned by checksum.
