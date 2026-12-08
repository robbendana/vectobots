#!/usr/bin/env python3
"""Mock of the address service, in the SAME shape the real one answers (checkpoint/src/app.js).

  POST /v1/name           {install_id, ip_hint}  ->  201 {name: "<short label>", host: "<label>.<customer-domain>", secret}
                                                     409 {error: already_registered} on a repeat (the secret is never repeated)
  PUT  /v1/name/<label>   Authorization: Bearer <secret>  ->  200 {ok: true}   (401 otherwise; body.ip is ignored:
                                                     the name points at the address the request comes from)
  GET  /v1/lookup/<id>    -> 200 {name, host} or 404

This mock exists only so tests can see what the installer sends. The contract itself is proven against the REAL
handler by tests/plug-and-play/real-checkpoint-server.mjs, which the main test uses by default.
Every request is appended to the log (argv[2]) as one JSON line: method, path, body, status, whether the bearer was right.
Usage: mock-address.py <port> <logfile>
"""
import json, sys
from http.server import BaseHTTPRequestHandler, HTTPServer

PORT, LOG = int(sys.argv[1]), sys.argv[2]
LABEL = "x7k2q"
HOST = LABEL + ".customers.example.test"
SECRET = "mock-secret-0123456789abcdefMOCK"
by_install = {}


class H(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def _send(self, code, obj, **rec):
        body = json.dumps(obj).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)
        with open(LOG, "a") as f:
            f.write(json.dumps({"method": self.command, "path": self.path, "status": code, **rec, **self._seen}) + "\n")

    _seen = {}

    def _body(self):
        n = int(self.headers.get("Content-Length") or 0)
        try:
            b = json.loads(self.rfile.read(n) or b"{}")
        except Exception:
            b = None
        self._seen = {"body": b}
        return b

    def do_POST(self):
        b = self._body()
        if self.path == "/v1/name" and isinstance(b, dict) and isinstance(b.get("install_id"), str) and len(b["install_id"]) >= 22:
            if b["install_id"] in by_install:
                return self._send(409, {"error": "already_registered"})
            by_install[b["install_id"]] = LABEL
            return self._send(201, {"name": LABEL, "host": HOST, "secret": SECRET})
        self._send(400, {"error": "bad_request"})

    def do_PUT(self):
        b = self._body()
        auth_ok = self.headers.get("Authorization", "") == "Bearer " + SECRET
        self._seen["auth_ok"] = auth_ok
        if self.path == "/v1/name/" + LABEL and auth_ok:
            return self._send(200, {"ok": True})
        self._send(401, {"error": "unauthorized"})

    def do_GET(self):
        self._seen = {}
        i = self.path.rsplit("/", 1)[-1]
        if self.path.startswith("/v1/lookup/") and i in by_install:
            return self._send(200, {"name": LABEL, "host": HOST})
        self._send(404, {})


HTTPServer(("127.0.0.1", PORT), H).serve_forever()
