"""Record the real hermes webhook command in disposable homes.

Run test-kit/venv/bin/python -B test-kit/webhook_cli_oracle.py test-kit/hermes.
The only allowed sockets belong to this recorder's synthetic HTTP and FTP peers.
"""
from contextlib import ExitStack
from http.server import BaseHTTPRequestHandler, HTTPServer
import hashlib
import hmac
import json
from pathlib import Path
import re
import signal
import socket
import socketserver
import sys
import threading
import time

from channel_process import Recording, terminated

STORE = "webhook_subscriptions.json"
KEY = "example-fixture-only"
OFFLINE = """
import runpy, sys
ports = {int(value) for value in sys.argv.pop(1).split(",") if int(value)}
def local(event, args):
    if event in ("socket.getaddrinfo", "socket.gethostbyname") and args[0] != "127.0.0.1":
        raise PermissionError("external lookup")
    if event == "socket.connect" and args[1] not in {("127.0.0.1", p) for p in ports}:
        raise PermissionError("external connection")
    if event == "subprocess.Popen":
        raise PermissionError("external program")
sys.addaudithook(local)
runpy.run_module("hermes_cli.main", run_name="__main__")
"""


class Peer(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        body = self.rfile.read(int(self.headers.get("Content-Length", 0)))
        headers = {k.lower(): v for k, v in self.headers.items()}
        index = len(self.server.requests)
        self.server.requests.append((self.command, self.path, body, headers))
        redirects = self.server.case.get("redirects", [])
        if index < len(redirects):
            status, location = redirects[index]
            self.send_response(status)
            self.send_header("Location", substitute(location, self.server))
            text = "redirect response"
        else:
            status, text = self.server.case["reply"]
            self.send_response(status)
        self.send_header("Content-Length", str(len(text.encode())))
        self.end_headers()
        self.wfile.write(text.encode())

    do_GET = do_POST
    do_CONNECT = do_POST


class Transfer(socketserver.StreamRequestHandler):
    """A disposable passive FTP peer. No file system or local accounts."""

    def handle(self):
        session = []
        self.server.transcripts.append(session)
        self.connection.settimeout(3)
        settings = self.server.settings
        failed = settings.get("fail", {})
        data = None

        def reply(text):
            session.append(["server", text])
            high, low = divmod(self.server.data.getsockname()[1], 256)
            text = text.replace("<DATA>", f"{high},{low}")
            self.wfile.write(text.encode() + b"\r\n")

        try:
            reply(settings.get("welcome", "220 Local transfer ready"))
            while wire := self.rfile.readline():
                assert wire.endswith(b"\r\n")
                command = wire[:-2].decode()
                verb = command.partition(" ")[0]
                if verb == "PASS":
                    if command == "PASS anonymous@":
                        command = "PASS <ANONYMOUS>"
                    else:
                        assert command == "PASS synthetic fixture"
                        command = "PASS <CHECKED>"
                command = command.replace(f"127.0.0.1:{self.server.server_address[1]}", "127.0.0.1:<FTP>")
                session.append(["client", command])
                if verb == "TYPE" and settings.get("stall_type") and len(self.server.transcripts) == 1:
                    # Hold the first connection open until the client's real
                    # timeout expires. A fresh second connection can proceed.
                    self.connection.settimeout(17)
                    assert not self.rfile.readline()
                    return
                if verb == "TYPE" and settings.get("retry_type") and len(self.server.transcripts) == 1:
                    reply("451 Transfer type unavailable")
                elif command in failed:
                    reply(failed[command])
                    if data:
                        data.close()
                        data = None
                elif verb == "PASV":
                    # CPython uses the control socket's actual peer IP. The
                    # advertised 127.0.0.2 is deliberately not our listener.
                    reply("227 Entering Passive Mode (127,0,0,2,<DATA>)")
                    data, addr = self.server.data.accept()
                    assert addr[0] == "127.0.0.1"
                elif verb in ("RETR", "LIST"):
                    raw = bytes.fromhex(settings["hex"]) if "hex" in settings else settings.get("body", "hello from FTP").encode()
                    assert data is not None
                    if settings.get("early_ok"):
                        reply("200 Preparing transfer")
                    reply(f"150 Opening transfer ({len(raw)} bytes)")
                    session.append(["data", raw.hex()])
                    data.sendall(raw)
                    data.close()
                    data = None
                    reply(settings.get("final", "226 Transfer complete"))
                else:
                    answer = {
                        "USER": "331 Password required", "PASS": "230 Logged in",
                        "ACCT": "230 Logged in", "CWD": "250 Directory changed",
                        "CDUP": "200 Directory changed", "TYPE": "200 Transfer type set",
                        "PWD": '257 "/start" is the current directory',
                    }
                    reply(answer.get(verb, "500 Unknown command"))
        except Exception as error:
            self.server.failures.append(type(error).__name__)
        finally:
            if data:
                data.close()


def local_ftp(resources, settings):
    server = socketserver.ThreadingTCPServer(("127.0.0.1", 0), Transfer)
    server.settings = settings
    server.transcripts = []
    server.failures = []
    server.data = resources.enter_context(socket.socket())
    server.data.bind(("127.0.0.1", 0))
    server.data.listen()
    server.data.settimeout(3)
    run_server(resources, server)
    return server


def run_server(resources, server):
    thread = threading.Thread(target=server.serve_forever, kwargs={"poll_interval": 0.01})
    thread.start()
    resources.callback(server.server_close)
    resources.callback(thread.join)
    resources.callback(server.shutdown)


def substitute(value, server):
    if server is None:
        return value
    return (value.replace("<PORT>", str(server.server_port)).replace("<FTP>", str(server.ftp_port))
            .replace("<TLS>", str(server.tls_port))
            .replace("<LOGIN>", "sample:synthetic%20fixture"))


def peer(resources, case, ftp, tls=None):
    server = HTTPServer(("127.0.0.1", 0), Peer)
    server.requests = []
    server.case = case
    server.ftp_port = ftp.server_address[1] if ftp else 0
    server.tls_port = tls.port if tls else 0
    run_server(resources, server)
    return server


def recorded_request(server, case):
    method, path, body, headers = server.requests[0]
    assert method == "POST"
    original = headers.copy()
    url = f"127.0.0.1:{server.server_port}"
    assert headers.pop("host") == url
    assert int(headers.pop("content-length")) == len(body)
    scheme = case["initial"]["r"].get("signature")
    if scheme != "gitlab":
        if scheme in ("linear", "github"):
            value = body
            header = "linear-signature" if scheme == "linear" else "x-hub-signature-256"
            prefix = "" if scheme == "linear" else "sha256="
        else:
            header, prefix = "x-webhook-signature-v2", ""
            timestamp = headers["x-webhook-timestamp"]
            assert abs(int(timestamp) - time.time()) < 60
            value = timestamp.encode() + b"." + body
            headers["x-webhook-timestamp"] = "<TIME>"
        assert hmac.compare_digest(headers[header], prefix + hmac.new(KEY.encode(), value, hashlib.sha256).hexdigest())
        headers[header] = prefix + "<VERIFIED>"
    else:
        assert headers["x-gitlab-token"] == KEY
        headers["x-gitlab-token"] = "<VERIFIED>"
    text = body.decode()
    if case["args"][0] == "test" and not any(arg.split("=", 1)[0] == "--payload" for arg in case["args"]):
        token = json.loads(text)["id"]
        assert re.fullmatch("[0-9a-f]{16}", token)
        text = text.replace(token, "<ID>")
    path = path.replace(f":{server.server_port}/", ":<PORT>/")
    request = dict(path=path, body=text, headers=headers)
    if "redirects" in case:
        request["redirects"] = []
        for method, target, data, fields in server.requests[1:]:
            assert method in ("GET", "CONNECT") and not data
            if method == "CONNECT":
                assert target == url
                target = "127.0.0.1:<PORT>"
            expected = f"127.0.0.1:{server.ftp_port}" if target.startswith("ftp://") else url
            assert fields.pop("host") == expected
            assert "content-type" not in fields and "content-length" not in fields
            for name, value in fields.items():
                if name in headers and headers[name] != original[name]:
                    assert value == original[name]
                    fields[name] = headers[name]
            target = target.replace(f":{server.server_port}/", ":<PORT>/")
            target = target.replace(f":{server.ftp_port}/", ":<FTP>/")
            request["redirects"].append(dict(method=method, path=target, headers=fields, body=""))
    else:
        assert len(server.requests) == 1
    return request


def install(profile, case, server):
    profile.mkdir()
    config = case.get("config", {"enabled": True})
    if server:
        config = {"enabled": True, "extra": {"host": "127.0.0.1", "port": server.server_port}}
    if config is not None:
        (profile / "config.yaml").write_text(json.dumps({"platforms": {"webhook": config}}))
    if "dotenv" in case:
        (profile / ".env").write_text(substitute(case["dotenv"], server))
    for name in case.get("profiles", []):
        folder = profile / "profiles" / name
        folder.mkdir(parents=True)
        (folder / "config.yaml").write_text("{}")
    for name, jobs in case.get("jobs", {}).items():
        cron = (profile if name == "default" else profile / "profiles" / name) / "cron"
        cron.mkdir(parents=True, exist_ok=True)
        (cron / "jobs.json").write_text(json.dumps({"jobs": jobs}))
    if "initial" in case:
        data = case["initial"]
        path = profile / STORE
        path.write_text(data if isinstance(data, str) else json.dumps(data))
        path.chmod(0o644)


def capture(root, case, timeout=25):
    with Recording("webhook-cli-") as session, ExitStack() as resources:
        profile = session.home / "profile"
        ftp = local_ftp(resources, case["ftp"]) if "ftp" in case else None
        tls = None
        trust = session.home / "local-ca.pem"
        if "certificate" in case:
            from channel_tls import rejecting_server
            tls = resources.enter_context(rejecting_server(trust))
        server = peer(resources, case, ftp, tls) if "reply" in case else None
        port = server.server_port if server else 0
        install(profile, case, server)
        script = OFFLINE
        if case.get("alias"):
            alias = session.home / ".hermes" / "custom"
            alias.parent.mkdir()
            alias.symlink_to(profile)
            # The profile stays inside the disposable home. Set this alias
            # before the CLI imports its profile constants.
            script = (
                'import os, pathlib; os.environ["HERMES_HOME"] = '
                'str(pathlib.Path.home() / ".hermes" / "custom")\n' + script
            )
        ports = [port] + ([server.ftp_port, ftp.data.getsockname()[1]] if ftp else [])
        variables = {key: substitute(value, server) for key, value in case.get("env", {}).items()}
        if tls:
            ports.append(tls.port)
            if case["certificate"] == "wrong_ip":
                variables["SSL_CERT_FILE"] = str(trust)
        status, stdout, stderr = session.run(
            root, ["-c", script, ",".join(map(str, ports)), "webhook", *case["args"]], timeout=timeout,
            extra={"NO_PROXY": "*", **variables},
        )
        assert "Traceback" not in stderr, (case["name"], stderr)
        answer = dict(exit=status, stdout=stdout, stderr=stderr)
        if server:
            answer["request"] = recorded_request(server, case)
            answer["stdout"] = stdout.replace(f":{port}/", ":<PORT>/")
        if ftp:
            resources.close()
            assert not ftp.failures, ftp.failures
            answer["ftp"] = ftp.transcripts
        if tls:
            resources.close()
            answer["handshakes"] = tls.attempts
        file = profile / STORE
        if file.is_file():
            contents = file.read_text()
            if case.get("generate"):
                route = json.loads(contents)[case["generate"]]
                secret = route["secret"]
                assert re.fullmatch("[A-Za-z0-9_-]{43}", secret) and secret not in stdout
                preview = secret[:4] + "..." + secret[-4:]
                assert preview in stdout
                answer["stdout"] = answer["stdout"].replace(preview, "<MASK>")
                contents = contents.replace(secret, "<GENERATED>")
            contents = re.sub(r'("created_at": ")\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ"', r'\1<TIME>"', contents)
            answer["file"] = dict(contents=contents, mode=file.stat().st_mode & 0o777)
        assert str(session.home) not in json.dumps(answer), (case["name"], stderr)
        return answer


def cases():
    def case(name, *args, **kwargs):
        return dict(name=name, args=list(args), **kwargs)

    yield case("usage")
    yield case("help", "--help")
    for action in ("subscribe", "add", "list", "ls", "remove", "rm", "test", "pending", "flush"):
        yield case("help_" + action, action, "-h")
    yield case("invalid_action", "unknown")
    yield case("near_action", "subscrib")
    yield case("near_list", "listt")
    yield case("unknown", "--unknown")
    yield case("unknown_option", "subscribe", "r", "--bogus")
    yield case("ambiguous_flag", "subscribe", "r", "--del", "log")
    yield case("boolean_value", "subscribe", "r", "--deliver-only=yes")
    yield case("missing_value", "subscribe", "r", "--secret", "--deliver-only")
    yield case("missing_name", "subscribe")
    yield case("missing_test", "test")
    yield case("missing_pending", "pending")
    yield case("missing_option", "add", "r", "--signature")
    yield case("invalid_signature", "subscribe", "r", "--signature", "other")
    yield case("invalid_int", "add", "r", "--batch-max", "x")
    yield case("invalid_float", "add", "r", "--batch-window", "x")
    yield case("extra", "ls", "r", "s")
    yield case("disabled", "list", config=None)
    yield case("disabled_env", "list", config=None, env={"WEBHOOK_ENABLED": "true"})
    yield case("empty", "list")
    yield case("malformed", "ls", initial="{?")
    yield case("array_store", "ls", initial="[]")
    yield case("missing_remove", "remove", "Missing")
    yield case("missing_route", "test", "Missing")
    yield case("missing_flush", "flush", "Missing")
    yield case("no_batch", "pending", "R", initial={"r": {}})
    yield case("bad_name", "add", "Bad. Name")
    yield case("bad_target", "subscribe", "r", "--deliver", "telegram/123")
    yield case("bad_direct", "subscribe", "r", "--deliver-only")
    yield case("incompatible", "subscribe", "r", "--deliver-only", "--cron-job", "x")
    yield case("batch_without_job", "subscribe", "r", "--batch-window=3")
    yield case("batch_nonfinite", "subscribe", "r", "--batch-window", "NaN", "--cron-job", "x")
    yield case("batch_cap", "subscribe", "r", "--batch-max", "201", "--cron-job", "x")
    for index, profile in enumerate(("test", "Team Space", "ghost", "")):
        yield case("bad_profile_" + str(index), "add", "r", "--route-profile", profile)
    yield case("random_secret", "subscribe", "  My Route  ", generate="my-route")
    yield case("custom_secret", "add", "r", "--secret", KEY, "--description", "Fête", "--events", " a,b, ", "--skills", "foo, bar",
               "--deliver", "telegram", "--deliver-chat-id", "-1001", "--deliver-only", "--script", " tag.py ",
               "--mirror-to-session", "--signature", "github", "--prompt", "Review {event_type} 📬 " + "ü" * 73,
               config={"enabled": True, "extra": {"host": "::", "port": 8787}})
    yield case("short_secret", "subscribe", "r", "--secret=short", "--deliver", "github_comment", "--prompt", "{user}",
               config={"enabled": True, "extra": {"host": "::1"}})
    yield case("new_profile", "subscribe", "r", "--route-profile", "TEAM", "--secret", KEY, profiles=["team"])
    yield case("route_lowercase", "subscribe", "r", "--route-profile", "straße", "--secret", KEY, profiles=["strasse"])
    route = {"secret": KEY, "enabled": False, "profile": "team", "signature": "linear", "skills": ["earlier"]}
    yield case("keep_profile", "subscribe", "r", "--prompt", "New", initial={"r": route}, profiles=["team"])
    yield case("rebind_same", "subscribe", "r", "--secret", KEY, "--route-profile", "team",
               profiles=["team"], initial={"r": {"secret": KEY}})
    yield case("rebind_rotate", "subscribe", "r", "--route-profile", "team", profiles=["team"],
               initial={"r": {"secret": KEY}}, generate="r")
    yield case("rebind_explicit", "subscribe", "r", "--route-profile", "default", "--secret", "replacement",
               profiles=["team"], initial={"r": route})
    yield case("retain_unpinned", "add", "r", initial={"r": {"secret": KEY}})
    yield case("retain_invalid", "add", "r", initial={"r": {"secret": KEY, "signature": False}})
    yield case("replace_pin", "add", "r", "--signature", "gitlab", initial={"r": {"secret": KEY, "signature": "github"}})
    yield case("repair", "list", initial={
        "broken": {"deliver": "telegram/123", "prompt": "don't {forget}", "events": ["a", "b"],
                   "skills": ["1", "2"], "description": "Fix this", "script": "work.py", "deliver_only": True,
                   "mirror_to_session": True, "secret": KEY},
        "odd": {"deliver": {"chat": 1}},
        "fine": {"deliver": "telegram", "secret": KEY, "profile": "team"},
        "batched": {"cron_job": "my-job", "batch": {"window_seconds": 2.5, "max_events": 8}},
    })
    yield case("remove", "rm", " R ", initial={"a": {"secret": KEY}, "r": {}})
    yield case("unicode_display", "subscribe", "r", "--secret", "é€αβ\u200b-é€αβ-1234")
    jobs = {"default": [{"id": "system", "name": "daily"}], "team": [{"id": "named", "name": "daily"}]}
    yield case("default_cron", "add", "r", "--secret", KEY, "--cron-job", "DAILY", jobs=jobs)
    yield case("profile_cron", "add", "r", "--secret", KEY, "--route-profile", "team", "--cron-job", "daily",
               "--batch-window", "4", "--batch-max", "19", jobs=jobs, profiles=["team"])
    yield case("update_cron", "add", "r", "--cron-job", "named", jobs=jobs, profiles=["team"], initial={"r": route})
    yield case("unknown_job", "add", "r", "--cron-job", "absent", jobs=jobs, profiles=["team"], initial={"r": route})
    yield case("ambiguous", "add", "r", "--cron-job", "daily", jobs={"default": jobs["default"] + jobs["team"]})
    for scheme in ("generic", "gitlab", "github", "linear", None):
        route = {"secret": KEY, "profile": "team"}
        if scheme:
            route["signature"] = scheme
        yield case("post_" + (scheme or "unpinned"), "test", "R", "--payload", '{"word":"é"}',
                   initial={"r": route}, reply=[202, '{"status": "accepted"}'])
    yield case("default_body", "test", "r", initial={"r": {"secret": KEY}}, reply=[200, "ok"])
    yield case("test_refused", "test", "r", initial={"r": {"secret": KEY}}, reply=[403, "denied"])
    batched = {"r": {"secret": KEY, "cron_job": "daily", "batch": {}}}
    for name, action, response in (
        ("waiting", "pending", {"pending": 2, "delivery_ids": ["one", "two"], "running": True}),
        ("start", "flush", {"started": True, "flushed": 2}),
        ("pending_run", "flush", {"started": False, "flushed": 1}),
        ("no_work", "flush", {"flushed": 0, "running": True}),
    ):
        yield case(name, action, "r", initial=batched, reply=[200, json.dumps(dict(cron_job="daily", **response))])
    yield case("http_error", "pending", "r", initial=batched, reply=[503, "unavailable"])
    yield case("invalid_reply", "pending", "r", initial=batched, reply=[200, "not-json"])

    refs = {"enabled": True, "extra": {"host": "${env:EXAMPLE_HOST}", "port": "${EXAMPLE_PORT}"}}
    yield case("environment", "list", config=refs, initial={"hello": {}},
               env={"EXAMPLE_HOST": "::1", "EXAMPLE_PORT": "9191"})
    yield case("dotenv", "list", config=refs, initial={"hello": {}},
               dotenv="EXAMPLE_HOST=0.0.0.0\nEXAMPLE_PORT=9090\n", env={"EXAMPLE_PORT": "9191"})
    yield case("legacy_empty_pin", "add", "r", initial={"r": {"secret": KEY, "signature": ""}})
    yield case("max_only", "add", "r", "--secret", KEY, "--cron-job", "daily", "--batch-max", "2_0", jobs=jobs)
    yield case("id_before_name", "add", "r", "--secret", KEY, "--cron-job", "daily",
               jobs={"default": [{"id": "other", "name": "daily"}, {"id": "daily", "name": "report", "enabled": False},
                                 {"id": "third", "name": "daily"}]})
    yield case("window_display", "ls", initial={
        "first": {"batch": {}}, "tiny": {"batch": {"window_seconds": 0.000007}},
        "large": {"batch": {"window_seconds": 1000000}}, "round": {"batch": {"window_seconds": 0.12345678}},
    })
    yield case("abbreviation", "add", "--desc", "message", "--prompt", "earlier", "--pro=latest", "r", "--secret", KEY)
    yield case("invalid_profile_keeps_original", "subscribe", "r", "--route-profile", "ghost",
               initial={"r": {"secret": KEY, "enabled": False}})
    yield case("provider_pending", "pending", "r",
               initial={"r": {"secret": KEY, "profile": "team", "signature": "github", "batch": {}}},
               reply=[200, '{"pending": 0, "cron_job": "daily"}'])

    yield case("attached_words", "add", "r", "--prompt=hello {user}", "--desc=route with spaces", "--secret", KEY)
    yield case("negative_exponent", "add", "r", "--batch-window", "-1e-3", "--cron-job", "daily")
    yield case("ambiguous_attached", "add", "r", "--del=telegram")
    yield case("root_help_value", "--help=no")
    yield case("subhelp_value", "add", "r", "--help=no")
    yield case("payload_attached", "test", "r", '--payload={"event":"two words"}',
               initial={"r": {"secret": KEY}}, reply=[200, "ok"])

    # One socket is both the synthetic origin and the proxy. The proxy sees
    # absolute request targets, the origin sees just the path. A separate
    # audit hook allows connections solely to this exact socket.
    proxy = "http://127.0.0.1:<PORT>"
    method = ("test", "r", "--payload", '{"event": "proxy"}')
    options = {"initial": {"r": {"secret": KEY}}, "reply": [200, "ok"]}
    yield case("proxy_environment", *method, **options, env={"HTTP_PROXY": proxy, "NO_PROXY": ""})
    yield case("proxy_profile", *method, **options, dotenv="http_proxy=127.0.0.1:<PORT>\nno_proxy=\n")
    yield case("proxy_host_port_bypass", *method, **options, env={"HTTP_PROXY": proxy, "NO_PROXY": "127.0.0.1:<PORT>"})
    yield case("proxy_disabled_by_lowercase", *method, **options, env={"HTTP_PROXY": proxy, "http_proxy": "", "NO_PROXY": ""})
    yield case("proxy_cgi", *method, **options, env={"HTTP_PROXY": proxy, "NO_PROXY": "", "REQUEST_METHOD": "GET"})
    yield case("redirect_relative", *method, **options, redirects=[[302, "../next step?q=test"]])
    yield case("redirect_chain", *method, **options, redirects=[
        [303, proxy + "/reply"], [301, "./another"], [308, "/done?key=value"]])
    yield case("redirect_post_307", *method, **options, redirects=[[307, "/reply"]])
    yield case("redirect_post_308", *method, **options, redirects=[[308, "/reply"]])
    yield case("redirect_repeat", *method, **options, redirects=[[302, "/loop"]] * 5)
    yield case("redirect_protocol", *method, **options, redirects=[[302, "invalid://127.0.0.1:<PORT>/unsupported"]])
    yield case("redirect_pending", "pending", "r", initial=batched, redirects=[[301, "/status"]],
               reply=[200, '{"cron_job": "daily", "pending": 1}'])
    yield case("proxy_redirect", *method, **options, env={"http_proxy": proxy, "NO_PROXY": ""},
               redirects=[[302, "/next"]])
    for status in (407, 502, 204):
        route = proxy if status != 407 else "http://fixture:example@127.0.0.1:<PORT>"
        yield case(f"proxy_connect_{status}", *method, initial=batched, reply=[status, ""],
                   env={"https_proxy": route, "NO_PROXY": ""},
                   redirects=[[302, "https://127.0.0.1:<PORT>/reply"]])

    yield case("aliased_home", "subscribe", "r", "--secret", KEY, "--route-profile", "team",
               profiles=["team"], alias=True)

    for certificate in ("self_signed", "wrong_ip"):
        yield case("redirect_" + certificate, *method, initial=batched, reply=[200, "unexpected"],
                   redirects=[[302, "https://127.0.0.1:<TLS>/reply"]], certificate=certificate)

    site = "ftp://127.0.0.1:<FTP>"

    def transfer(name, path="/reply.txt", *, code=302, command="test", **settings):
        target = site + path
        if settings.pop("login", False):
            target = target.replace("ftp://", "ftp://<LOGIN>@")
        args = method if command == "test" else (command, "r")
        return case("ftp_" + name, *args, initial=batched, reply=[200, "proxy answer"],
                    redirects=[[code, target]], ftp=settings)

    yield transfer("file", "/folder/nested/hello%20world.txt", body="Hello ✓\n",
                   welcome="220-Loopback ready\r\n220 Ready", early_ok=True)
    yield transfer("named", "/answer.csv;type=a", code=303, login=True, body="ok\r\nnext")
    yield transfer("directory", "/folder/", body="a\r\nb\r\n")
    yield transfer("directory_named", "/catalog;type=d", body="example.txt")
    yield transfer("listing", "/folder", fail={"RETR folder": "550 Not a file"})
    yield transfer("missing", "/ghost", fail={"RETR ghost": "550 Not a file", "CWD ghost": "550 No such folder"})
    yield transfer("failed_retr", fail={"RETR reply.txt": "530 Transfer denied"})
    yield transfer("failed_cwd", "/unknown/reply", fail={"CWD unknown": "550 No directory"})
    yield transfer("failed_login", fail={"PASS <ANONYMOUS>": "530 Please log in"})
    yield transfer("unavailable", welcome="421 Service unavailable")
    yield transfer("batch_error", command="pending", welcome="421 Service unavailable")
    yield transfer("batch", command="pending", body='{"pending": 2, "cron_job": "daily"}')
    yield transfer("flush", command="flush", code=301, body='{"flushed": 0}')
    yield transfer("invalid_reply", command="pending", body="bad")
    yield transfer("invalid_encoding", hex="61ff62")
    yield transfer("retry", retry_type=True)
    yield transfer("final_error", final="426 Late failure")
    yield transfer("bad_pasv", fail={"PASV": "227 No port"})
    yield transfer("newline", "/bad%0d%0aname.txt")
    yield transfer("post_307", code=307)
    late = transfer("get_307", code=307)
    late["redirects"].insert(0, [302, "/next"])
    yield late
    via = transfer("http_proxy")
    via["env"] = {"FTP_PROXY": proxy, "NO_PROXY": ""}
    yield via
    via_profile = transfer("profile_proxy")
    via_profile["dotenv"] = f"ftp_proxy={proxy}\nno_proxy=\n"
    yield via_profile
    bypass = transfer("proxy_bypass")
    bypass["env"] = {"FTP_PROXY": proxy, "NO_PROXY": "127.0.0.1:<FTP>"}
    yield bypass
    for name, address in (("ftp_proxy", site), ("bare_proxy", "127.0.0.1:<FTP>")):
        via = transfer(name)
        via["env"] = {"FTP_PROXY": address, "NO_PROXY": ""}
        yield via
    disabled = transfer("disabled_proxy")
    disabled["env"] = {"FTP_PROXY": proxy, "ftp_proxy": "", "NO_PROXY": ""}
    yield disabled
    yield transfer("account", fail={"PASS <ANONYMOUS>": "332 Account required"})
    yield transfer("no_password", "/%2E%2E/file", fail={"USER anonymous": "230 Logged in"})
    yield transfer("cdup", "/../file", fail={"CDUP": "500 Not implemented"})
    yield transfer("cwd_newline", "/bad%0Apath/file")
    yield transfer("query", "/folder/reply?x=1&y=2#ignore")
    yield transfer("retry_timeout", stall_type=True)
    # ftplib reads control replies in text mode with universal newlines.
    # Count one translated newline in the 8192-character limit.
    yield transfer("bare_cr", welcome="421 Transfer unavailable\r421 See you later")
    yield transfer("continued_cr", welcome="220-Ready\r220 Welcome")
    yield transfer("line_limit", welcome="220 " + "x" * 8187)
    yield transfer("line_over_limit", welcome="220 " + "x" * 8188)


if __name__ == "__main__":
    signal.signal(signal.SIGTERM, terminated)
    root = Path(sys.argv[1]).resolve()
    selected = set(sys.argv[2:])
    result = {}
    for item in cases():
        name = item.pop("name")
        if not selected or name in selected:
            answer = capture(root, dict(item, name=name))
            if "initial" in item and not isinstance(item["initial"], str):
                item["initial"] = json.dumps(item["initial"])
            result[name] = dict(case=item, answer=answer)
    print(json.dumps(result, indent=1, ensure_ascii=True))
