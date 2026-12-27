#!/usr/bin/env python3
"""A caching HTTP front for archive.archlinux.org, for QEMU tests only (pacman checks every package's
signature, so the cache adds no trust). Files are kept in CACHE, so a second test run downloads nothing.

  python3 -I tests/qemu/archive_proxy.py PORT CACHE

The guest reaches it at http://10.0.2.2:PORT (QEMU user networking).
"""
import http.server
import os
import shutil
import sys
import urllib.request

PORT, CACHE = int(sys.argv[1]), sys.argv[2]
UPSTREAM = "https://archive.archlinux.org"


class H(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        path = self.path.split("?")[0]
        if not path.startswith("/repos/") or ".." in path:
            self.send_error(404)
            return
        local = os.path.join(CACHE, path.lstrip("/"))
        # Databases are small and the date is pinned: cache them too.
        if not os.path.exists(local):
            os.makedirs(os.path.dirname(local), exist_ok=True)
            try:
                with urllib.request.urlopen(UPSTREAM + path, timeout=60) as r, open(local + ".part", "wb") as f:
                    shutil.copyfileobj(r, f, 1 << 20)
                os.rename(local + ".part", local)
            except Exception as e:  # 404 for a .sig pacman does not need, or a network error
                self.send_error(404, str(e)[:100])
                return
        self.send_response(200)
        self.send_header("Content-Length", str(os.path.getsize(local)))
        self.end_headers()
        with open(local, "rb") as f:
            shutil.copyfileobj(f, self.wfile, 1 << 20)

    def log_message(self, *a):
        pass


http.server.ThreadingHTTPServer(("127.0.0.1", PORT), H).serve_forever()
