"""Read-aloud voice worker for botd (Kokoro 82M, int8 ONNX, Apache-2.0, CPU only).

botd starts this on the first speaker tap and stops it after a quiet spell.
Protocol, one request at a time:
  stdin:  one JSON line  {"text": "...", "lang": "en"|"es", "voice": "af_heart"}
  stdout: one JSON line  {"ok": true, "rate": 24000, "bytes": N}  then N bytes of 16-bit mono PCM
          or             {"ok": false, "error": "..."}
Logs go to stderr. The first line on stdout is {"ready": true} once the model is loaded.
"""
import json
import os
import sys

MODEL_DIR = os.environ.get("KOKORO_DIR", "/opt/kokoro/model")
LANGS = {"en": ("en-us", "af_heart"), "es": ("es", "ef_dora")}


def main() -> None:
    try:  # CPU priority over the Bots' runs; a negative value needs CAP_SYS_NICE and is skipped without it
        nice = int(os.environ.get("SPEECH_NICE", "0"))
        if nice:
            os.setpriority(os.PRIO_PROCESS, 0, nice)
    except (ValueError, OSError):
        pass
    out = sys.stdout.buffer
    # Libraries may print to stdout while loading; keep the protocol channel clean.
    sys.stdout = sys.stderr
    import numpy as np
    from kokoro_onnx import Kokoro

    tts = Kokoro(os.path.join(MODEL_DIR, "kokoro-v1.0.int8.onnx"), os.path.join(MODEL_DIR, "voices-v1.0.bin"))
    tts.create("Ready.", voice="af_heart", lang="en-us")  # warm up
    out.write(b'{"ready": true}\n')
    out.flush()

    for line in sys.stdin.buffer:
        if not line.strip():
            continue
        try:
            req = json.loads(line)
            text = str(req.get("text", "")).strip()
            lang, default_voice = LANGS["es" if req.get("lang") == "es" else "en"]
            voice = req.get("voice") or default_voice
            if not text:
                raise ValueError("Nothing to read")
            audio, rate = tts.create(text, voice=voice, speed=1.0, lang=lang)
            pcm = (np.clip(np.asarray(audio, dtype=np.float32), -1.0, 1.0) * 32767).astype("<i2").tobytes()
            out.write(json.dumps({"ok": True, "rate": int(rate), "bytes": len(pcm)}).encode() + b"\n")
            out.write(pcm)
        except Exception as e:  # one bad request must not kill the worker
            out.write(json.dumps({"ok": False, "error": str(e)[:300]}).encode() + b"\n")
        out.flush()


if __name__ == "__main__":
    main()
