"""A false Slack, for a chat between one person and the bot."""
import json
import time
import uuid

from chat_server import ChatServer

SILENT = ("auth.test", "apps.connections.open", "conversations.", "users.", "team.", "bots.", "api.test")


class Slack(ChatServer):
    TIMES, MESSAGES = r"\d{10}\.\d{6}", "chat."

    def __init__(self):
        super().__init__()
        self.last, self.messages = 0, {}
        here = f"http://127.0.0.1:{self.port}"
        self.env = {"FALSE_SLACK": f"{here}/api/", "FERRMES_FALSE_HOSTS": json.dumps({"slack.com": here}),
                    "SLACK_APP_TOKEN": "xapp-1"}
        self.settings = {"enabled": True, "token": "xoxb-1"}

    def time(self):
        self.last += 1
        return self.name(f"{int(time.time())}.{self.last:06}")

    def talk(self, line):
        line.send({"type": "hello", "num_connections": 1, "connection_info": {"app_id": "A1"}})
        with self.change:
            self.line = line
            self.change.notify_all()
        for _ in line:  # the gateway says that it has the event
            pass

    def answer(self, _, path, given):
        method = path.rpartition("/")[2]
        given = {name: json.loads(value) if name in ("blocks", "attachments") and type(value) is str else value
                 for name, value in given.items() if name != "token"}
        result = {"ok": True}
        if method == "auth.test":
            result |= {"url": "https://t.slack.com/", "team": "Team", "user": "bot", "team_id": "T1", "user_id": "UBOT",
                       "bot_id": "B1"}
        elif method == "apps.connections.open":
            result["url"] = f"ws://127.0.0.1:{self.port}/socket"
        elif method in ("chat.postMessage", "chat.postEphemeral", "chat.startStream"):
            result |= {"channel": given["channel"], "ts": self.time(), "message": {"text": given.get("text", "")}}
            self.messages[result["ts"]] = given
        elif method.startswith("chat."):
            result |= {"channel": given.get("channel"), "ts": given.get("ts")}
        elif method == "conversations.info":
            result["channel"] = {"id": given["channel"], "is_im": True, "user": "U7"}
        elif method == "conversations.open":
            result["channel"] = {"id": "D1"}
        elif method in ("conversations.replies", "conversations.history"):
            result["messages"] = []
        elif method == "users.info":
            result["user"] = {"id": given["user"], "name": "ann", "real_name": "Ann", "tz": "UTC", "is_bot": False,
                              "profile": {"display_name": "Ann", "real_name": "Ann"}}
        if not method.startswith(SILENT):
            self.note(method, **given)
        return 200, result

    def envelope(self, kind, payload):
        self.event({"type": kind, "envelope_id": str(uuid.uuid4()), "accepts_response_payload": kind != "events_api",
                    "payload": {"token": "x", "team_id": "T1", "api_app_id": "A1", **payload}})

    def says(self, text):
        with self.change:
            now = self.time()
        self.envelope("events_api", {
            "type": "event_callback", "event_id": f"Ev{now}", "event_time": int(time.time()),
            "authorizations": [{"team_id": "T1", "user_id": "UBOT", "is_bot": True}],
            "event": {"type": "message", "channel": "D1", "channel_type": "im", "user": "U7", "team": "T1", "text": text,
                      "ts": now, "event_ts": now, "client_msg_id": str(uuid.uuid4())}})

    def uses(self, command, text=""):
        self.envelope("slash_commands", {
            "command": command, "text": text, "user_id": "U7", "user_name": "ann", "channel_id": "D1",
            "channel_name": "directmessage", "team_domain": "t", "trigger_id": "1.1",
            "response_url": f"http://127.0.0.1:{self.port}/api/response_url"})

    def presses(self, label):
        """Presses the button with this text in the last message that has one."""
        time.sleep(1)  # as a person does
        now, message = [*self.messages.items()][-1]
        buttons = [button for block in message.get("blocks", ()) for button in block.get("elements", ()) if "action_id" in button]
        button = next(button for button in buttons if label in button["text"]["text"])
        self.envelope("interactive", {
            "type": "block_actions", "user": {"id": "U7", "username": "ann", "name": "ann", "team_id": "T1"},
            "container": {"type": "message", "message_ts": now, "channel_id": "D1"}, "trigger_id": "1.1",
            "team": {"id": "T1", "domain": "t"}, "channel": {"id": "D1", "name": "directmessage"},
            "message": {"type": "message", "user": "UBOT", "ts": now, **message},
            "response_url": f"http://127.0.0.1:{self.port}/api/response_url",
            "actions": [{"block_id": "b", "action_ts": now, **button}]})
