"""Test-only file server for QEMU guests (10.0.2.2:PORT): GET serves files from DIR, PUT /up/NAME
saves the body as DIR/up/NAME (screenshots, logs). Never exposed beyond the host's loopback."""
import http.server, os, sys

port, root = int(sys.argv[1]), os.path.abspath(sys.argv[2])


class H(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *a, **k):
        super().__init__(*a, directory=root, **k)

    def do_PUT(self):
        name = os.path.basename(self.path)
        if not self.path.startswith("/up/") or not name or name.startswith("."):
            self.send_error(403)
            return
        n = int(self.headers.get("Content-Length", "0"))
        os.makedirs(os.path.join(root, "up"), exist_ok=True)
        with open(os.path.join(root, "up", name), "wb") as f:
            f.write(self.rfile.read(n))
        self.send_response(201)
        self.end_headers()

    def log_message(self, *a):
        pass


http.server.ThreadingHTTPServer(("127.0.0.1", port), H).serve_forever()
