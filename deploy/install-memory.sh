#!/bin/sh
# Installs meaning search for memory: a small multilingual model (paraphrase-multilingual-MiniLM-L12-v2, English and Spanish
# together, CPU only) in its own Python environment at /opt/memory. botd starts it on the first message and
# stops it after 10 quiet minutes (MEMORY_IDLE_MINUTES). Without it, memory recall still works on keywords.
# Measured on a test machine (Nov 22 2026): model 241 MB on disk, about 700 MB of RAM at its peak while loading, 4.5 s to load,
# 0.03 s for five short texts. Not yet measured on a real server. Safe to rerun.
# TODO before release: pin the model file's checksum here, like install-speech.sh does for its files.
# Run as root: sudo deploy/install-memory.sh
set -eu
DIR=${MEMORY_DIR:-/opt/memory}
HERE=$(cd "$(dirname "$0")" && pwd)
export DEBIAN_FRONTEND=noninteractive

echo "== Python"
if [ -z "${PYTHON:-}" ]; then
  command -v apt-get >/dev/null && apt-get install -y -qq python3-venv >/dev/null
  PYTHON=python3
  command -v python3.12 >/dev/null && PYTHON=python3.12
fi
"$PYTHON" -c 'import sys; assert sys.version_info[:2] >= (3, 10), "needs Python 3.10 or newer"'

echo "== Memory search"
mkdir -p "$DIR/model"
[ -x "$DIR/venv/bin/python" ] || "$PYTHON" -m venv "$DIR/venv"
"$DIR/venv/bin/pip" install -q --upgrade pip
"$DIR/venv/bin/pip" install -q -r "$HERE/memory/requirements.txt"
install -m 644 "$HERE/memory/worker.py" "$DIR/worker.py"

echo "== Model download (once)"
MEMORY_DIR_FOR_PY="$DIR/model" "$DIR/venv/bin/python" -I -c '
import os
from fastembed import TextEmbedding
m = TextEmbedding(model_name="sentence-transformers/paraphrase-multilingual-MiniLM-L12-v2", cache_dir=os.environ["MEMORY_DIR_FOR_PY"])
list(m.embed(["ready"]))
'

echo "== Test"
OUT=$(printf '{"texts":["Rob prefers short answers"],"kind":"passage"}\n{"texts":["A Rob le gustan las respuestas cortas"],"kind":"query"}\n' \
  | MEMORY_MODEL="$DIR/model" "$DIR/venv/bin/python" -I "$DIR/worker.py" 2>/dev/null | grep -a '"ok"' || true)
[ "$(echo "$OUT" | grep -c '"ok": true')" = 2 ] || { echo "The memory search test failed: $OUT" >&2; exit 1; }
chmod -R a+rX "$DIR"

echo "Done. Restart botd; memory recall now also finds things by meaning."
