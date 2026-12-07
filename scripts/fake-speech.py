"""Fake read-aloud worker for the dev server and tests: the same protocol as
deploy/speech/worker.py, but it answers every request with three seconds of a quiet tone.
No model, no packages, standard Python only."""
import json
import math
import struct
import sys

RATE = 24000


def main() -> None:
    out = sys.stdout.buffer
    out.write(b'{"ready": true}\n')
    out.flush()
    for line in sys.stdin.buffer:
        if not line.strip():
            continue
        try:
            req = json.loads(line)
            if not str(req.get("text", "")).strip():
                raise ValueError("Nothing to read")
            n = RATE * 3
            pcm = b"".join(struct.pack("<h", int(800 * math.sin(2 * math.pi * 440 * i / RATE))) for i in range(n))
            out.write(json.dumps({"ok": True, "rate": RATE, "bytes": len(pcm)}).encode() + b"\n")
            out.write(pcm)
        except Exception as e:
            out.write(json.dumps({"ok": False, "error": str(e)[:300]}).encode() + b"\n")
        out.flush()


if __name__ == "__main__":
    main()
