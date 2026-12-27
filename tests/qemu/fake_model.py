#!/usr/bin/env python3
"""A fake OpenAI-compatible model for the T3 tests (the `custom` provider): it answers from a script
of turns, records every request, and checks the key it was sent is the test's fake one.

  python3 -I tests/qemu/fake_model.py PORT SCRIPT.json LOG.jsonl

SCRIPT: a list of turns; each is {"act": [WORDS...], "reason": "..."} (one tool call) or {"text": "..."}
(a final answer). Each request gets the next turn; after the last, {"text": "done"}.
Never use a real key here: the expected key is the constant FAKE_KEY.
"""
import http.server, json, sys, time

FAKE_KEY = "t3-fake-key"
PORT, SCRIPT, LOG = int(sys.argv[1]), json.load(open(sys.argv[2])), sys.argv[3]
turn = [0]


class H(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers.get("content-length", 0))) or b"{}")
        auth = self.headers.get("authorization", "") + self.headers.get("x-api-key", "")
        i = turn[0]; turn[0] += 1
        with open(LOG, "a") as f:
            f.write(json.dumps({"n": i, "path": self.path, "key_ok": FAKE_KEY in auth,
                                "tool_results": [m.get("content", "") for m in body.get("messages", []) if m.get("role") == "tool"]}) + "\n")
        t = SCRIPT[i] if i < len(SCRIPT) else {"text": "done"}
        time.sleep(t.get("delay", 0))
        if "act" in t:
            msg = {"role": "assistant", "content": "", "tool_calls": [{"id": f"c{i}", "type": "function",
                   "function": {"name": "act", "arguments": json.dumps({"words": t["act"], "reason": t.get("reason", "test")})}}]}
            fin = "tool_calls"
        else:
            msg, fin = {"role": "assistant", "content": t["text"]}, "stop"
        out = json.dumps({"model": "fake", "choices": [{"message": msg, "finish_reason": fin}],
                          "usage": {"prompt_tokens": 1, "completion_tokens": 1}}).encode()
        self.send_response(200); self.send_header("content-type", "application/json")
        self.send_header("content-length", str(len(out))); self.end_headers(); self.wfile.write(out)

    def log_message(self, *a):
        pass


http.server.ThreadingHTTPServer(("0.0.0.0", PORT), H).serve_forever()
