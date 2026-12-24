"""What the false chat apps have in common: HTTP requests, one WebSocket for the events, and a list of what the bot did.
`false_hosts/` sends the gateway here when Hermes has no setting for the address."""
import base64
import contextlib
import hashlib
import json
import re
import socket
import threading
import urllib.parse
from email.parser import BytesParser
from email.policy import HTTP
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PATIENCE = 60


class Line:
    """One WebSocket connection, on the side of the server."""

    def __init__(self, handler):
        key = handler.headers["sec-websocket-key"] + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
        handler.send_response(101)
        handler.send_header("upgrade", "websocket")
        handler.send_header("connection", "Upgrade")
        handler.send_header("sec-websocket-accept", base64.b64encode(hashlib.sha1(key.encode()).digest()).decode())
        handler.end_headers()
        self.path = handler.path
        self.input, self.output, self.lock = handler.rfile, handler.wfile, threading.Lock()

    def send(self, message, kind=1):
        data = message if type(message) is bytes else json.dumps(message).encode()
        size = bytes([len(data)]) if len(data) < 126 else (
            b"\x7e" + len(data).to_bytes(2) if len(data) < 65536 else b"\x7f" + len(data).to_bytes(8))
        with self.lock:
            self.output.write(bytes([kind | 128]) + size + data)

    def __iter__(self):
        """The messages of the client, until it closes the connection."""
        while len(head := self.input.read(2)) == 2:
            size = head[1] & 127
            if size > 125:
                size = int.from_bytes(self.input.read(2 if size == 126 else 8))
            mask = self.input.read(4)
            data = bytes(letter ^ mask[place % 4] for place, letter in enumerate(self.input.read(size)))
            kind = head[0] & 15
            if kind == 8:
                return
            if kind == 9:
                self.send(data, 10)
            elif kind == 1:
                yield json.loads(data)


class ChatServer:
    """The base class. `answer` gets each request, and `talk` gets the connection for the events."""

    TIMES = None  # the pattern of the names that this server makes from the time
    MESSAGES = ()  # how the names of the requests begin that send or change a message
    BEFORE = ""  # the first part of each path, which `answer` does not get
    REPLIES = {}  # what the model says to a text that only this app has
    programs = None  # a folder with the programs of this app
    more_settings = {}  # settings of Hermes that are not for the app

    def __init__(self):
        self.change, self.sent, self.names, self.line = threading.Condition(), [], {}, None
        server = self

        class Handler(BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"

            def log_message(self, *_):
                pass

            def do_any(self):
                if self.headers.get("upgrade"):
                    self.close_connection = True
                    with contextlib.suppress(OSError):
                        return server.talk(Line(self))
                    return None
                path = urllib.parse.urlsplit(self.path)
                given = {**dict(urllib.parse.parse_qsl(path.query)), **self.given()}
                with server.change:
                    server.headers = self.headers
                    status, body = server.answer(self.command, path.path.strip("/").removeprefix(server.BEFORE), given)
                    server.change.notify_all()
                if callable(body):  # an answer without an end
                    self.close_connection = True
                    self.send_response(status)
                    self.end_headers()
                    with contextlib.suppress(OSError):
                        return body(self.wfile)
                    return None
                kind, body = body if type(body) is tuple else (  # a file has its own type
                    "application/json", b"" if body is None else json.dumps(body).encode())
                self.send_response(status)
                self.send_header("content-type", kind)
                self.send_header("content-length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)

            def given(self):
                kind = self.headers.get("content-type", "")
                body = self.rfile.read(int(self.headers.get("content-length") or 0))
                if not body or "json" in kind:
                    found = json.loads(body or b"{}")
                    return found if type(found) is dict else {"list": found}
                if "multipart" in kind:
                    parts = BytesParser(policy=HTTP).parsebytes(f"content-type: {kind}\r\n\r\n".encode() + body)
                    return {part.get_param("name", header="content-disposition"):
                            part.get_filename() or part.get_payload(decode=True).decode() for part in parts.iter_parts()}
                return {"text": body.decode()} if kind.startswith("text/") else dict(urllib.parse.parse_qsl(body.decode()))

            do_GET = do_POST = do_PUT = do_PATCH = do_DELETE = do_any

        self.http = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.http.daemon_threads = True
        self.port = self.http.server_port
        threading.Thread(target=self.http.serve_forever, daemon=True).start()

    def more_hosts(self, *names):
        """The gateway gets the files of these hosts here too."""
        hosts = json.loads(self.env["FERRMES_FALSE_HOSTS"])
        self.env["FERRMES_FALSE_HOSTS"] = json.dumps(hosts | dict.fromkeys(names, f"http://127.0.0.1:{self.port}"))

    def note(self, do, **what):
        """Remembers what the bot did. A name that this server made is its place in the list of these names."""
        self.sent.append(self.plain({"do": do, **what}))

    def plain(self, value):
        if type(value) is dict:
            return {name: self.plain(item) for name, item in value.items()}
        if type(value) is list:
            return [*map(self.plain, value)]
        if type(value) is bool or value is None:
            return value
        text = re.sub(self.TIMES, lambda name: f"<{self.names.get(name[0], '?')}>", str(value))
        return value if text == str(value) else text

    def name(self, name):
        self.names[name] = len(self.names) + 1
        return name

    def wait(self, text, count=1):
        """The message with this text. `count` says which one."""
        def found():
            return [message for message in self.sent if text in json.dumps(message, ensure_ascii=False)][count - 1:]
        with self.change:
            assert self.change.wait_for(found, PATIENCE), f"the bot did not send {text!r}: {self.sent}"
            return found()[0]

    def rest(self):
        """Waits until the bot sent nothing for some time. An answer can have many messages, and its last signs come after
        its text, so a person who writes at once sees them in another order each time."""
        with self.change:
            while self.change.wait_for(lambda count=len(self.sent): len(self.sent) > count, 2):
                pass

    def event(self, message):
        with self.change:
            assert self.change.wait_for(lambda: self.line, PATIENCE), "the gateway did not connect"
        self.line.send(message)

    def is_connected(self):
        return self.line is not None

    def close(self):
        self.http.shutdown()
        self.http.server_close()
        if self.line:
            with contextlib.suppress(OSError, ValueError):
                self.line.output.close()
