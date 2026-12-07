"""Memory search worker for botd: turns short texts into numbers so a Bot can find memories by meaning.

Model: paraphrase-multilingual-MiniLM-L12-v2 (384 numbers, 50+ languages incl. English and Spanish together), CPU only, run through fastembed.
botd starts this on first use and stops it after a quiet spell (same pattern as read aloud).
Protocol, one request at a time:
  stdin:  one JSON line  {"texts": ["..."], "kind": "query" | "passage"}
  stdout: one JSON line  {"ok": true, "vectors": [[...384 numbers...], ...]}   or   {"ok": false, "error": "..."}
The first line on stdout is {"ready": true, "model": "paraphrase-multilingual-MiniLM-L12-v2"} once the model is loaded.
Logs go to stderr. Nothing leaves the server: the model files are read from MEMORY_MODEL.
"""
import json
import os
import sys

MODEL_NAME = "sentence-transformers/paraphrase-multilingual-MiniLM-L12-v2"
MODEL_DIR = os.environ.get("MEMORY_MODEL", "/opt/memory/model")


def main() -> None:
    out = sys.stdout
    # Libraries may print to stdout while loading; keep the protocol channel clean.
    sys.stdout = sys.stderr
    from fastembed import TextEmbedding

    model = TextEmbedding(model_name=MODEL_NAME, cache_dir=MODEL_DIR, local_files_only=True)
    list(model.embed(["warm up"]))
    out.write(json.dumps({"ready": True, "model": "paraphrase-multilingual-MiniLM-L12-v2"}) + "\n")
    out.flush()

    for line in sys.stdin:
        if not line.strip():
            continue
        try:
            req = json.loads(line)
            texts = [str(t)[:1500] for t in req.get("texts", [])][:64]
            if not texts:
                raise ValueError("No texts")
            # This model needs no "query:" / "passage:" prefixes, so `kind` is accepted and ignored.
            vecs = [[round(float(x), 6) for x in v] for v in model.embed(texts)]
            out.write(json.dumps({"ok": True, "vectors": vecs}) + "\n")
        except Exception as e:  # one bad request must not kill the worker
            out.write(json.dumps({"ok": False, "error": str(e)[:300]}) + "\n")
        out.flush()


if __name__ == "__main__":
    main()
