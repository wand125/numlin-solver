#!/usr/bin/env python3
"""Serve www/ on 127.0.0.1 (default port 8961).

Unlike the standard http.server, this adds Cache-Control: no-store, so the browser
cannot keep running an old copy of the scripts after a rebuild."""
import http.server, os, sys
ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "www")
class H(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *a, **k): super().__init__(*a, directory=ROOT, **k)
    def end_headers(self):
        self.send_header("Cache-Control", "no-store, max-age=0")
        super().end_headers()
    def log_message(self, *a): pass
http.server.ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1]) if len(sys.argv) > 1 else 8961), H).serve_forever()
