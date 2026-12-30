"""A scripted LLM. It answers request 1 with reply 1, request 2 with reply 2, and so on, and keeps every request."""
import json
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer


def text(s):
    return {"text": s}


def tools(*calls, say=None):
    """calls: (tool name, arguments as dict or as raw text)"""
    return {"text": say, "calls": [(n, a if isinstance(a, str) else json.dumps(a)) for n, a in calls]}


def parts(*deltas, end="tool_calls"):
    """The parts of an answer in the stream form, as the server sends them, and the reason for its end."""
    return {"deltas": list(deltas), "end": end}


def error(status, message, **headers):
    return {"status": status, "message": message, "headers": headers}


class FakeLLM:
    def __init__(self, replies):
        self.replies, self.requests, self.extra, self.lock = list(replies), [], [], threading.Lock()
        self.calls = 0
        outer = self

        class H(BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"

            def log_message(self, *a):
                pass

            def _json(self, status, body, headers=()):
                b = json.dumps(body).encode()
                self.send_response(status)
                for k, v in (("Content-Type", "application/json"), ("Content-Length", str(len(b))), *headers):
                    self.send_header(k, v)
                self.end_headers()
                self.wfile.write(b)

            def do_GET(self):
                self._json(200, {"object": "list", "data": [{"id": "fake", "object": "model", "context_length": 200000}]})

            def do_POST(self):
                body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
                if not self.path.endswith("/chat/completions"):
                    return self._json(404, {"error": {"message": "not here"}})
                r = outer.reply(body)
                if "status" in r:
                    return self._json(r["status"], {"error": {"message": r["message"], "type": "fake"}}, tuple(r["headers"].items()))
                msg = {"role": "assistant", "content": r.get("text")}
                if r.get("calls"):
                    msg["tool_calls"] = [{"id": f"call_{r['n']}_{i}", "type": "function", "function": {"name": n, "arguments": a}} for i, (n, a) in enumerate(r["calls"])]
                end = "tool_calls" if r.get("calls") else "stop"
                usage = {"prompt_tokens": 100 + r["n"], "completion_tokens": 10, "total_tokens": 110 + r["n"]}
                base = {"id": f"chatcmpl-{r['n']}", "created": 1700000000, "model": body.get("model", "fake")}
                if not body.get("stream"):
                    return self._json(200, {**base, "object": "chat.completion", "usage": usage, "choices": [{"index": 0, "message": msg, "finish_reason": end}]})
                self.send_response(200)
                self.send_header("Content-Type", "text/event-stream")
                self.send_header("Connection", "close")
                self.end_headers()

                def chunk(delta, finish=None, **more):
                    d = {**base, "object": "chat.completion.chunk", "choices": [{"index": 0, "delta": delta, "finish_reason": finish}], **more}
                    self.wfile.write(b"data: " + json.dumps(d).encode() + b"\n\n")
                    self.wfile.flush()

                if "deltas" in r:
                    for delta in r["deltas"]:
                        chunk(delta)
                    chunk({}, r["end"])
                    self.wfile.write(b"data: [DONE]\n\n")
                    self.close_connection = True
                    return
                chunk({"role": "assistant", "content": ""})
                for word in (r["text"] or "").split(" ") if r["text"] else []:
                    chunk({"content": word if word == r["text"].split(" ")[0] else " " + word})
                for i, c in enumerate(msg.get("tool_calls", [])):
                    chunk({"tool_calls": [{"index": i, "id": c["id"], "type": "function", "function": {"name": c["function"]["name"], "arguments": ""}}]})
                    a = c["function"]["arguments"]
                    for k in range(0, len(a), 40):
                        chunk({"tool_calls": [{"index": i, "function": {"arguments": a[k:k + 40]}}]})
                chunk({}, end)
                self.wfile.write(b"data: " + json.dumps({**base, "object": "chat.completion.chunk", "choices": [], "usage": usage}).encode() + b"\n\ndata: [DONE]\n\n")
                self.close_connection = True

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), H)
        self.url = f"http://127.0.0.1:{self.server.server_port}/v1"
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def reply(self, body):
        with self.lock:
            # A request without tools is a side job of Hermes (a session title, for example). It must not use up the script.
            # A reply with `side` is for such a request, so the script gives it.
            n = len(self.requests)
            if not body.get("tools") and not (n < len(self.replies) and self.replies[n].get("side")):
                self.extra.append(body)
                return {"text": "Side answer", "n": 0}
            self.requests.append(body)
            n += 1
            r = self.replies[n - 1] if n <= len(self.replies) else {"text": "NO MORE REPLIES IN THE SCRIPT"}
            return {**r, "n": n}

    def close(self):
        self.server.shutdown()
        self.server.server_close()
