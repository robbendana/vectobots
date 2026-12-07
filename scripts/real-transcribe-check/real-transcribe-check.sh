#!/usr/bin/env bash
# One real Gemini 3.5 Transcribe call on a 10-second clip, the same request PR 125 sends. Cost: about $0.001.
# Usage: real-transcribe-check.sh <video-with-speech> <file holding the Google AI key (gemini_voice_key)> [out-dir]
# Never prints the key. Writes the raw answer (no key in it) to <out-dir>/gemini-answer.json for the builder to read.
set -euo pipefail
VIDEO="${1:?video with talking in it}"; KEYFILE="${2:?file holding the Google AI key}"; OUT="${3:-/tmp/gemini-check}"
mkdir -p "$OUT"; chmod 700 "$OUT"
# 10 seconds of sound, exactly as botd makes it: mono, 16 kHz, opus 24k, ogg.
if [[ "$VIDEO" == *.ogg ]]; then cp "$VIDEO" "$OUT/clip.ogg"; else ffmpeg -y -loglevel error -t 10 -i "$VIDEO" -vn -ac 1 -ar 16000 -c:a libopus -b:a 24k "$OUT/clip.ogg"; fi
python3 - "$OUT" "$KEYFILE" <<'PY'
import base64, json, sys, urllib.request
out, keyfile = sys.argv[1], sys.argv[2]
key = open(keyfile).read().strip()
body = {
  "model": "gemini-3.5-transcribe",
  "input": [{"type": "audio", "data": base64.b64encode(open(out + "/clip.ogg", "rb").read()).decode(), "mime_type": "audio/ogg"}],
  "generation_config": {"transcription_config": {"mode": {"type": "verbatim", "timestamp_granularities": ["word"]}}},
  "store": False,
}
req = urllib.request.Request("https://generativelanguage.googleapis.com/v1beta/interactions", json.dumps(body).encode(),
                             {"x-goog-api-key": key, "content-type": "application/json"})
try:
    raw = urllib.request.urlopen(req, timeout=120).read()
    status = 200
except urllib.error.HTTPError as e:
    raw, status = e.read(), e.code
open(out + "/gemini-answer.json", "wb").write(raw)
print("HTTP", status)
try:
    v = json.loads(raw)
except Exception:
    print("answer is not JSON"); sys.exit(1)
words = []
def walk(x):
    if isinstance(x, dict):
        if x.get("type") == "word_info": words.append(x)
        else: [walk(y) for y in x.values()]
    elif isinstance(x, list): [walk(y) for y in x]
walk(v)
print("top-level keys:", sorted(v) if isinstance(v, dict) else type(v).__name__)
print("word_info count:", len(words))
for w in words[:6]: print("  ", {k: w[k] for k in w if k in ("text", "start_offset", "end_offset")})
if status != 200: print(json.dumps(v)[:600])
PY
rm -f "$OUT/clip.ogg"
echo "Raw answer saved: $OUT/gemini-answer.json"
