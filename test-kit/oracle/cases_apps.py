"""The parts of the gateway that work without the `hermes` command: chat apps, webhooks, timed jobs and the HTTP API."""
import contextlib
import hashlib
import hmac
import http.client
import json
import re
import socket
import sqlite3
import time

from fake_llm import tools
from telegram import Telegram
from world import CASES, World, text

ANN = 7
REPLIES = {
    "Hello": text("Hi there."),
    "Delete it": [tools(("terminal", {"command": "rm -rf /tmp/hko-nothing && echo it-works-$((40+2))"})), text("It is gone.")],
    "Look there": [tools(("terminal", {"command": "echo found-$((40+2))"}), say="I look."), text("There is something.")],
    "Again": text("I remember."),
}


def free_port():
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        return probe.getsockname()[1]


class Apps:
    """A gateway with a Telegram bot, and what the case adds to its settings."""

    def __init__(self, command, replies, env):
        self.telegram = Telegram()
        self.bot = self.telegram.bot("1:AAAA")
        self.ann = self.bot.person(ANN, "Ann")
        self.world = World(command, replies, env=env)
        self.platforms = {"telegram": self.telegram.config(self.bot)}

    def start(self, **more):
        self.config(self.platforms, **more)
        self.world.start()

    def config(self, platforms, home=None, **more):
        settings = {"approvals": {"mode": "manual"}, "platforms": platforms, **more}
        # JSON is also YAML.
        self.world.config("".join(f"{name}: {json.dumps(value)}\n" for name, value in settings.items()), home)

    def restart(self):
        self.world.marker(".gateway-planned-stop.json")
        self.world.signal("SIGTERM")
        code = self.world.process.wait(60)
        self.world.start()
        return code

    def rows(self, query):
        with contextlib.closing(sqlite3.connect(self.world.home / "state.db")) as base:
            return sorted(map(list, base.execute(query)))

    def close(self):
        self.world.close()
        self.telegram.close()


def case(replies=REPLIES, env={"TELEGRAM_ALLOWED_USERS": str(ANN)}):
    def add(steps):
        def run(command):
            with contextlib.closing(Apps(command, replies, env)) as apps:
                return clean(apps.world.clean(steps(apps)))
        CASES[steps.__name__] = run
        return steps
    return add


def clean(value):
    """The value without times, and without names that are new in each run."""
    if type(value) is dict:
        return {key: "<time>" if key == "created" else clean(item) for key, item in value.items()}
    if type(value) is list:
        return list(map(clean, value))
    if type(value) is str:
        for new, name in ((r"\d{8}_\d{6}_[0-9a-f]+", "<chat>"), (r"\b20\d\d(\\?-\d\d){2}[ T]\d\d:\d\d(:\d\d(\.\d+)?)?", "<time>"),
                          (r"\b(ea|sc):(\w+):\d+", r"\1:\2:<id>"), (r"\bcl:[0-9a-f]+:", "cl:<id>:"), (r"(?<=✦ Tip: ).*", "<tip>"),
                          (r"(?<=127\\.0\\.0\\.1:)\d+", "<port>"), (r"\b[0-9a-f]{12}\b", "<job>"), (r"\b[A-Z2-9]{8}\b", "<code>"), (r'(?<="created": )\d+', "<time>")):
            value = re.sub(new, name, value)
    return value


def request(port, method, path, body=None, **headers):
    connection = http.client.HTTPConnection("127.0.0.1", port, timeout=60)
    connection.request(method, path, body, headers)
    answer = connection.getresponse()
    data = answer.read().decode()
    connection.close()
    try:
        return [answer.status, json.loads(data)]
    except ValueError:
        return [answer.status, data]


@case()
def a_person_writes_in_telegram(apps):
    bot, ann = apps.bot, apps.ann
    apps.start()
    ann.says("Hello bot")
    bot.wait("Hi there")
    ann.says("Delete it")
    ann.presses(bot.wait("callback_data"), "Once")
    bot.wait("It is gone")
    ann.says("Look there")
    bot.wait("There is something")
    ann.says("/status")
    bot.wait("Gateway Status")
    code = apps.restart()
    ann.says("Again")
    bot.wait("I remember")
    ann.says("/new")
    ann.presses(bot.wait("Confirm /new"), "Once")
    bot.wait("Session reset")
    ann.says("Hello bot")
    bot.wait("Hi there", 2)
    chats = apps.rows("select source, user_id, message_count from sessions")
    questions = [[m["content"] for m in body["messages"] if m["role"] == "user"] for body in apps.world.model.bodies]
    return {"sent": bot.sent, "exit code": code, "chats": chats, "questions": questions}


@case(env={})
def a_new_person_gets_a_code(apps):
    bot, hermes = apps.bot, apps.world.hermes
    apps.start()
    apps.ann.says("Hello bot")
    code = re.search(r"\b[A-Z2-9]{8}\b", bot.wait("hermes pairing approve")["text"])[0]
    answers = {"waiting": hermes("pairing", "list"), "approved": hermes("pairing", "approve", "telegram", code)}
    bot.person(8, "Bob").says("Hello bot")
    bot.wait("hermes pairing approve", 2)
    apps.ann.says("Hello bot")
    bot.wait("Hi there")
    return {**answers, "sent": bot.sent, "chats": apps.rows("select source, user_id from sessions")}


@case({"Alert": text("The disk is full.")})
def webhooks(apps):
    port, secret = free_port(), "secret-1"
    to_ann = {"secret": secret, "deliver": "telegram", "deliver_extra": {"chat_id": str(ANN)}}
    apps.platforms["webhook"] = {"enabled": True, "extra": {"host": "127.0.0.1", "port": port, "routes": {
        "alerts": {**to_ann, "prompt": "Alert: {host.name} says {text}", "events": ["disk"]},
        "news": {**to_ann, "prompt": "News: {text}", "deliver_only": True}}}}
    apps.start()

    def event(route, kind="disk", key=secret, **content):
        body, now = json.dumps(content), str(int(time.time()))
        signature = hmac.new(key.encode(), f"{now}.{body}".encode(), hashlib.sha256).hexdigest()
        return lambda: request(port, "POST", f"/webhooks/{route}", body, **{
            "Content-Type": "application/json", "X-GitHub-Event": kind, "X-Webhook-Timestamp": now,
            "X-Webhook-Signature-V2": signature})

    first = event("alerts", host={"name": "db1"}, text="full")
    answers = {"health": request(port, "GET", "/health"), "an alert": first()}
    apps.bot.wait("The disk is full")
    answers |= {
        "the same alert again": first(),
        "another kind of event": event("alerts", "cpu", text="hot")(),
        "a wrong signature": event("alerts", key="other", text="x")(),
        "no such route": event("nothing", text="x")(),
        "a message without the agent": event("news", text="It rains")(),
    }
    apps.bot.wait("It rains")
    questions = [m["content"] for m in apps.world.model.bodies[0]["messages"] if m["role"] == "user"]
    return {"answers": answers, "sent": apps.bot.sent, "questions": questions,
            "chats": apps.rows("select source, user_id, message_count from sessions")}


@case({"Tell the weather": text("It is sunny."), "Late": text("Better late.")})
def timed_jobs(apps):
    hermes = apps.world.hermes
    made_early = hermes("cron", "create", "every 2h", "Late", "--name", "late", "--deliver", f"telegram:{ANN}")
    apps.world.make_due("late")
    apps.start()
    apps.bot.wait("Better late")
    made = hermes("cron", "create", "every 2h", "Tell the weather", "--name", "weather", "--deliver", f"telegram:{ANN}")
    job = next(job["id"] for job in apps.world.jobs() if job["name"] == "weather")
    ran = hermes("cron", "run", job)
    apps.bot.wait("It is sunny")
    apps.world.until(lambda: all(job["last_status"] == "ok" for job in apps.world.jobs()))
    keys = ("name", "enabled", "last_status", "last_error", "last_delivery_error", "repeat")
    return {"made": made, "ran": ran, "made early": made_early, "sent": apps.bot.sent,
            "jobs": [{key: job.get(key) for key in keys} for job in apps.world.jobs()],
            "listed": hermes("cron", "list")}


@case({"Hello": text("Hi there.")})
def two_profiles(apps):
    other = apps.telegram.bot("2:BBBB")
    made = apps.world.hermes("profile", "create", "work", "--no-alias", "--no-skills")
    work = apps.world.home / "profiles/work"
    apps.config({"telegram": apps.telegram.config(other)}, home=work)
    (work / ".env").write_text(f"TELEGRAM_ALLOWED_USERS={ANN}\n")
    apps.start(gateway={"multiplex_profiles": True})
    apps.ann.says("Hello default")
    apps.bot.wait("Hi there")
    other.person(ANN, "Ann").says("Hello work")
    other.wait("Hi there")
    who = apps.world.ask("identify")
    with contextlib.closing(sqlite3.connect(work / "state.db")) as base:
        chats = [list(row) for row in base.execute("select source, user_id, message_count from sessions")]
    return {"made": made, "sent": apps.bot.sent, "sent to work": other.sent, "who": who, "chats of work": chats,
            "chats": apps.rows("select source, user_id, message_count from sessions"),
            "profiles": apps.world.hermes("profile", "list")}


@case()
def the_http_api(apps):
    port, key = free_port(), {"Authorization": "Bearer key-of-the-api-1234567890"}
    apps.platforms["api_server"] = {
        "enabled": True, "extra": {"host": "127.0.0.1", "port": port, "key": "key-of-the-api-1234567890"}}
    apps.start()

    def ask(path, content, **headers):
        return request(port, "POST", path, json.dumps(content), **{"Content-Type": "application/json", **key, **headers})

    question = {"model": "hermes-agent", "messages": [{"role": "user", "content": "Hello api"}]}
    return {
        "health": request(port, "GET", "/health"),
        "without a key": request(port, "GET", "/v1/models"),
        "models": request(port, "GET", "/v1/models", **key),
        "a chat": ask("/v1/chat/completions", question),
        "a stream": ask("/v1/chat/completions", {**question, "stream": True}),
        "a response": ask("/v1/responses", {"model": "hermes-agent", "input": "Hello api"}),
        "no messages": ask("/v1/chat/completions", {"model": "hermes-agent"}),
        "no such page": request(port, "GET", "/v1/nothing", **key),
        "chats": apps.rows("select source, user_id, message_count from sessions"),
    }
