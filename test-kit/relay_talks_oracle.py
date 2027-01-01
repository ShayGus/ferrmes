"""Record conversations through Relay with the whole gateway of Hermes v1.0.8.

    relay_talks_oracle.py HERMES tests/gateway/hermes/relay_talks.json > NEW [NAME...]

The talks have the form of email_talks_oracle.py, with a stand-in for the connector instead of the mail servers. The
connector serves the chat apps in `apps`, or Telegram. An entry there changes what the app can do, see APPS. A step can also be
  {"event": {...}}      the connector brings a message. What `source` and the event leave out is in MESSAGE. With "buffer",
                        the connector keeps the message under this ID until the agent says that it has it
                        With "silent", no answer comes
  {"press": OPTION}     a person presses a button of the last question. What the event leaves out is in MESSAGE
  {"forward": {...}}    the connector brings a request that an app made to it. `body` is the body
  {"frame": {...}}      the connector sends this frame
  {"close": [CODE, REASON]}  the connector closes each connection
  {"relay": "goes"}     it closes each connection and takes no new one, until {"relay": "returns"}. With "refuses", it takes
                        no credentials from now on
  {"calls": true}       shows the requests to the connector outside of the connection so far, and the first frames
  {"link": {...}}       asks the gateway for the accounts that are linked with the bot of the connector, and shows the answer
  {"homes": true}       shows the home channels in `config.yaml` and `.env`
`fails` has the results of an operation with a text that begins with its key, such as [{"success": false, "error": "Down"}].
The result "lost" closes the connection after the operation, and "nothing" stands for no result. After the last one, each
operation succeeds. `http` has the answers to the requests for a path, such as [[503, {"error": "Down"}]], and `files` of the
connector are in `media` as hexadecimal digits. CONNECTOR is the address of the connector without the kind of connection.
A step with "at_once" ends two things at the same time: only the order of what belongs to one message counts. A step with "open"
has a difference that is still there: the text says which, and only the order of each kind of operation counts.
Each step gets in `expected` the operations and the other frames to the connector as `frames`. `typing` has each sign that
the agent types once, because the time decides how often it comes. It leaves out the texts in `by_chance`, such as the name
of a fast tool: the agent types every two seconds, so such a text comes only when the tool works at that moment.
"""
import asyncio
import base64
import copy
import itertools
import json
from pathlib import Path
import re
import socket
import threading
import time

from aiohttp import WSMsgType, web
from ruamel.yaml import YAML

from email_talks_oracle import SLOW, Talk, record

OPS = ["send", "edit", "typing", "send_media", "prompt", "get_chat_info"]
APPS = {
    "telegram": {"label": "Telegram", "max_message_length": 4096, "supports_draft_streaming": False, "supports_edit": True,
                 "supports_threads": True, "markdown_dialect": "markdown_v2", "len_unit": "utf16", "pii_safe": True,
                 "supported_ops": [*OPS, "react", "delete"]},
    "discord": {"label": "Discord", "max_message_length": 2000, "supports_draft_streaming": False, "supports_edit": True,
                "supports_threads": True, "markdown_dialect": "discord", "len_unit": "utf16",
                "supported_ops": [*OPS, "react", "delete", "thread_create", "thread_rename", "follow_up"]},
    "slack": {"label": "Slack", "max_message_length": 4000, "supports_draft_streaming": True, "supports_edit": True,
              "supports_threads": True, "markdown_dialect": "slack_mrkdwn", "len_unit": "chars", "supports_context": True,
              "supported_ops": [*OPS, "react", "draft", "task_card"]},
    "whatsapp": {"label": "WhatsApp", "max_message_length": 4096, "supports_draft_streaming": False, "supports_edit": False,
                 "supports_threads": False, "markdown_dialect": "whatsapp", "len_unit": "chars", "supported_ops": ["send", "typing"]},
}
MESSAGE = {"message_type": "text", "text": "", "source": {
    "platform": "telegram", "chat_id": "100", "chat_type": "dm", "user_id": "100", "user_name": "Ann"}}
ID, SECRET, DELIVERY = "gateway-1", "5" * 64, "d" * 64


def merged(under, over):
    """`over` on a copy of `under`, also for the values inside."""
    found = copy.deepcopy(under)
    for name, value in over.items():
        found[name] = merged(found[name], value) if isinstance(value, dict) and isinstance(found.get(name), dict) else value
    return found


class RelayTalk(Talk):
    app, sent_name = "relay", "frames"
    parts = ("gateway.relay", "gateway.relay.adapter", "gateway.relay.ws_transport", "gateway.relay.adapter_inbound_media")

    def __init__(self, case):
        super().__init__(case)
        self.ids, self.messages = itertools.count(1), itertools.count(1)
        self.fails = {start: list(results) for start, results in case.get("fails", {}).items()}
        self.http = {path: list(answers) for path, answers in case.get("http", {}).items()}
        self.calls, self.sockets, self.prompt, self.typing = [], set(), None, []
        self.refuses = case.get("refuses", False)
        self.start_of_log, self.is_first = 0, True
        self.apps = {app: {"contract_version": 1, "platform": app, **APPS.get(app, APPS["telegram"]), **more}
                     for app, more in case.get("apps", {"telegram": {}}).items()}

    def clean(self, text):
        for changing, same in [
                (r"relay_media_\w+(?=[.\"_]|$)", "relay_media_0"), (r"\\n✦ Tip:(?:[^\"\\]|\\.)*", ""),
                (r"\b\d{8}_\d{6}_[0-9a-f]{8}\b", "SESSION"), (r"\b\d{4}-\d\d-\d\d \d\d:\d\d\b", "TIME"),
                (r"(?<=retrying in )\d+\.\d(?=s)", "0.0")]:
            text = re.sub(changing, same, text)
        return super().clean(text).replace(str(self.port), "PORT")

    def cleaned(self, value):
        return json.loads(self.clean(json.dumps(value, ensure_ascii=False)))

    async def upgrade(self, request):
        socket = web.WebSocketResponse()
        await socket.prepare(request)
        refuses = self.refuses or (self.case.get("needs_login") and "Authorization" not in request.headers)
        if self.is_away or refuses:
            # After the first word of the agent. Before it, only the faster side decides what the agent sees.
            await socket.receive()
            await socket.close(**({"code": 4401, "message": b"unauthorized"} if refuses else {}))
            return socket
        self.sockets.add(socket)
        async for message in socket:
            if message.type == WSMsgType.TEXT:
                for line in message.data.splitlines():
                    await self.frame(socket, json.loads(line))
        self.sockets.discard(socket)
        return socket

    async def frame(self, socket, frame):
        kind = frame.get("type")
        if kind == "hello":
            manifest = frame.pop("command_manifest", None)
            self.calls.append({**frame, **({"commands": len(manifest)} if manifest else {})})
            if app := self.apps.get(frame["platform"]):
                await self.say(socket, {"type": "descriptor", "descriptor": app})
            return
        if kind == "going_idle":
            self.note(self.sent, frame)
            return await self.say(socket, {"type": "going_idle_ack"})
        if kind != "outbound":
            return self.note(self.sent, self.cleaned(frame))
        action = frame["action"]
        shown = self.cleaned({name: value for name, value in {**frame, **action}.items()
                              if name not in ("type", "requestId", "action")})
        if "prompt_id" in action:
            self.prompt = action["prompt_id"]
            shown["prompt_id"] = "PROMPT"
        if "draft_id" in action:
            shown["draft_id"] = "DRAFT"
        if action["op"] != "typing":
            self.note(self.sent, shown)
        else:
            # An agent that types still works, except while the model waits.
            with self.lock:
                self.typing += [shown] if shown not in self.typing else []
                self.last = self.last if self.is_waiting else time.time()
        text = str(action.get("content") or "")
        result = next((results.pop(0) for start, results in self.fails.items() if results and text.startswith(start)), None)
        if result == "nothing":
            return
        if result == "lost":
            return await socket.close()
        if result is None:
            result = {"success": True}
            if action["op"] in ("send", "prompt", "send_media", "follow_up", "thread_create") or (
                    action["op"] == "draft" and action.get("final")):
                result["message_id"] = f"m{next(self.ids)}"
            result |= self.case.get("results", {}).get(action["op"], {})
        await self.say(socket, {"type": "outbound_result", "requestId": frame["requestId"], "result": result})

    async def say(self, socket, frame):
        try:
            await socket.send_str(json.dumps(frame) + "\n")
        except ConnectionError:
            pass

    async def request(self, request):
        path, body = request.path, await request.read()
        kinds = {"Bearer user-token": "identity"}
        login = request.headers.get("Authorization")
        shown = {"path": path, "login": login and kinds.get(login, "upgrade")}
        if body and path != "/relay/media":
            is_form = request.content_type == "application/x-www-form-urlencoded"
            shown["body"] = self.clean(body.decode()) if is_form else self.cleaned(json.loads(body))
        self.calls.append(shown)
        if self.http.get(path):
            status, answer = self.http[path].pop(0)
            return web.json_response(text=json.dumps(answer, separators=(",", ":")), status=status, headers={"Server": "made-up"})
        if path == "/token":
            return web.json_response({"access_token": "user-token"})
        if path == "/relay/provision":
            asked = json.loads(body)
            return web.json_response({"secret": SECRET, "deliveryKey": DELIVERY, "tenant": "tenant-1",
                                      "gatewayId": asked["gatewayId"], "routeKeys": asked.get("routeKeys", [])})
        if request.method == "GET" and (kept := self.case.get("media", {}).get(path)):
            return web.Response(body=bytes.fromhex(kept[1]), content_type=kept[0])
        if path == "/relay/media":
            return web.json_response({"id": "media-1", "size": len(body)}, status=201)
        return web.json_response({"ok": True})

    def servers(self):
        ready, self.loop = threading.Event(), asyncio.new_event_loop()

        async def serve():
            app = web.Application(client_max_size=30_000_000)
            app.router.add_get("/relay", self.upgrade)
            app.router.add_route("*", "/{path:.*}", self.request)
            self.runner = web.AppRunner(app)
            await self.runner.setup()
            site = web.TCPSite(self.runner, "127.0.0.1", 0, shutdown_timeout=0.1)
            await site.start()
            self.port = site._server.sockets[0].getsockname()[1]
            ready.set()

        def run():
            asyncio.set_event_loop(self.loop)
            self.loop.create_task(serve())
            self.loop.run_forever()

        threading.Thread(target=run, daemon=True).start()
        ready.wait()
        self.case = json.loads(json.dumps(self.case).replace("CONNECTOR", f"127.0.0.1:{self.port}"))
        return [self], {
            "GATEWAY_RELAY_URL": f"ws://127.0.0.1:{self.port}/relay", "GATEWAY_RELAY_ID": ID, "GATEWAY_RELAY_SECRET": SECRET,
            "GATEWAY_RELAY_DELIVERY_KEY": DELIVERY, "GATEWAY_RELAY_PLATFORMS": ",".join(self.apps),
            "GATEWAY_RELAY_BOT_IDS": json.dumps({app: {"botId": f"bot-{app}"} for app in self.apps})}, {
            "NO_PROXY": "127.0.0.1,localhost"}

    def do_now(self, work):
        return asyncio.run_coroutine_threadsafe(work, self.loop).result(20)

    def shutdown(self):
        self.do_now(self.runner.cleanup())
        self.loop.call_soon_threadsafe(self.loop.stop)

    async def tell(self, frame):
        for socket in list(self.sockets):
            await self.say(socket, frame)

    async def close(self, code, reason):
        for socket in list(self.sockets):
            await socket.close(code=code, message=reason.encode())

    def do(self, step):
        """Until Hermes is warm, it keeps a command and runs it again, and its first question to the model takes long."""
        if "event" not in step:
            super().do(step)
            if "start" in step:
                self.is_first = True
            elif "stop" in step:
                self.start_of_log = len(Path(self.folder, "home/logs/gateway.log").read_text())
            return
        if self.is_first:
            log = Path(self.folder, "home/logs/gateway.log")
            self.wait(lambda: "Turn machinery warmed in" in log.read_text()[self.start_of_log:], 60)
            time.sleep(1)
        asked = len(self.asked)
        super().do(step)
        if self.is_first and "silent" not in step and not step["event"].get("text", "").startswith("/"):
            self.wait(lambda: len(self.asked) > asked or time.time() - self.last > SLOW, 90)
            self.is_first = False

    def give(self, step):
        if "event" in step or "press" in step:
            event = merged(MESSAGE, step.get("event", {}))
            if "press" in step:
                event["prompt_response"] = {"prompt_id": step.get("prompt", self.prompt), "option_id": step["press"]}
            event.setdefault("message_id", f"e{next(self.messages)}")
            frame = {"type": "inbound", "event": event, **({"bufferId": step["buffer"]} if "buffer" in step else {})}
            self.do_now(self.tell(frame))
        elif "forward" in step:
            forward = {"platform": "discord", "botId": "bot-discord", "method": "POST", "path": "/", "headers": [],
                       **step["forward"]}
            forward["bodyB64"] = base64.b64encode(json.dumps(forward.pop("body")).encode()).decode()
            self.do_now(self.tell({"type": "passthrough_forward", "forward": forward,
                                   **({"bufferId": step["buffer"]} if "buffer" in step else {})}))
        elif "frame" in step:
            self.do_now(self.tell(step["frame"]))
        elif "calls" in step:
            self.note(self.sent, {"calls": self.calls})
            self.calls = []
        elif "homes" in step:
            home = Path(self.folder, "home")
            settings = YAML(typ="safe").load(home / "config.yaml")
            blocks = {**settings, **settings.get("platforms", {}), **settings.get("gateway", {}).get("platforms", {})}
            self.note(self.sent, {
                "config": {name: block for name, block in blocks.items()
                           if isinstance(block, dict) and "home_channel" in block},
                "env": [line for line in (home / ".env").read_text().splitlines() if "_HOME_" in line]})
        elif "link" in step:
            home = Path(self.folder, "home")
            named = home / "gateway.sock.path"
            with socket.socket(socket.AF_UNIX) as line:
                line.connect(named.read_text() if named.exists() else str(home / "gateway.sock"))
                line.sendall(json.dumps({"protocol": 1, "verb": "relay-link", "params": step["link"]}).encode() + b"\n")
                self.note(self.sent, {"link": json.loads(line.makefile().readline())["result"]})
        elif "close" in step:
            self.do_now(self.close(*step["close"]))
        elif "relay" in step:
            self.is_away, self.refuses = step["relay"] == "goes", step["relay"] == "refuses"
            if self.is_away:
                self.do_now(self.close(1001, ""))
        return False

    def run(self):
        by_chance = self.case.get("by_chance", ())
        return {**super().run(), "typing": [own for own in self.typing if own.get("content") not in by_chance]}


if __name__ == "__main__":
    record(RelayTalk)
