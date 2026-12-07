#!/bin/sh
# Installs the read-aloud voice for the speaker button under Bot replies:
# Kokoro 82M (int8 ONNX, Apache-2.0, CPU only) in its own small Python environment at /opt/kokoro.
# About 300 MB on disk. botd starts the voice on the first tap and stops it after
# 10 quiet minutes (SPEECH_IDLE_MINUTES; deploy/speech/botd-speech.conf.example has the optional settings). Safe to rerun.
# Run as root: sudo deploy/install-speech.sh
set -eu
DIR=${SPEECH_DIR:-/opt/kokoro}
HERE=$(cd "$(dirname "$0")" && pwd)
MODELS=https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.0
export DEBIAN_FRONTEND=noninteractive

fetch() { # url sha256 dest
  if [ -f "$3" ] && echo "$2  $3" | sha256sum -c --status; then return; fi
  curl -fsSL -o "$3.part" "$1"
  echo "$2  $3.part" | sha256sum -c --status || { echo "Checksum mismatch for $1" >&2; rm -f "$3.part"; exit 1; }
  mv -f "$3.part" "$3"
}

echo "== Python"
if [ -z "${PYTHON:-}" ]; then
  command -v apt-get >/dev/null && apt-get install -y -qq python3-venv >/dev/null
  PYTHON=python3
  command -v python3.12 >/dev/null && PYTHON=python3.12
fi
"$PYTHON" -c 'import sys; assert sys.version_info[:2] >= (3, 10), "needs Python 3.10 or newer"'

echo "== Kokoro"
mkdir -p "$DIR/model"
[ -x "$DIR/venv/bin/python" ] || "$PYTHON" -m venv "$DIR/venv"
"$DIR/venv/bin/pip" install -q --upgrade pip
"$DIR/venv/bin/pip" install -q --no-deps -r "$HERE/speech/requirements.txt"
install -m 644 "$HERE/speech/worker.py" "$DIR/worker.py"

echo "== Voice model (English and Spanish voices)"
fetch "$MODELS/kokoro-v1.0.int8.onnx" 6e742170d309016e5891a994e1ce1559c702a2ccd0075e67ef7157974f6406cb "$DIR/model/kokoro-v1.0.int8.onnx"
fetch "$MODELS/voices-v1.0.bin" bca610b8308e8d99f32e6fe4197e7ec01679264efed0cac9140fe9c29f1fbf7d "$DIR/model/voices-v1.0.bin"

echo "== Test"
OUT=$(printf '{"text":"Read aloud is ready.","lang":"en"}\n{"text":"Listo para leer en voz alta.","lang":"es"}\n' \
  | KOKORO_DIR="$DIR/model" "$DIR/venv/bin/python" -I "$DIR/worker.py" 2>/dev/null | grep -a '"ok"' || true)
[ "$(echo "$OUT" | grep -c '"ok": true')" = 2 ] || { echo "The voice test failed: $OUT" >&2; exit 1; }
chmod -R a+rX "$DIR"

echo "Done. Reload the app in the browser and the speaker button appears under Bot replies."
