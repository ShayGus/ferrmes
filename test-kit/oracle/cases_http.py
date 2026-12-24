"""The HTTP side of the gateway without a chat app: each address of the API, and web hooks with their limits."""
import contextlib
import hashlib
import hmac
import json
import re
import time

from cases_apps import Apps, clean, free_port, request
from fake_llm import tools
from world import CASES, text

KEY = "key-of-the-api-1234567890"
REPLIES = {
    "Hello": text("Hi there."),
    "Again": text("I remember."),
    "Look there": [tools(("terminal", {"command": "echo found-$((40+2))"}), say="I look."), text("There is something.")],
    "Delete it": [tools(("terminal", {"command": "rm -rf /tmp/hko-nothing && echo it-works-$((40+2))"})), text("It is gone.")],
    "Slowly": {**text("One two."), "hold": True},
}


class Http(Apps):
    def __init__(self, command, name):
        super().__init__(command, REPLIES, {})
        self.port, self.begin = free_port(), int(time.time())
        extra = {"host": "127.0.0.1", "port": self.port}
        if name == "api_server":
            extra["key"] = KEY
        self.platforms = {name: {"enabled": True, "extra": extra}}
        self.extra = extra

    def ask(self, method, path, content=None, key=KEY, **headers):
        if content is not None and type(content) is not str:
            content = json.dumps(content)
        if key:
            headers["Authorization"] = f"Bearer {key}"
        return request(self.port, method, path, content, **{"Content-Type": "application/json", **headers})

    def hook(self, route, body, kind="disk", secret="secret-1", at=0, **headers):
        now = str(self.begin + at)
        signature = hmac.new(secret.encode(), f"{now}.{body}".encode(), hashlib.sha256).hexdigest()
        return request(self.port, "POST", f"/webhooks/{route}", body, **{
            "Content-Type": "application/json", "X-GitHub-Event": kind, "X-Webhook-Timestamp": now,
            "X-Webhook-Signature-V2": signature, **headers})


def case(name):
    def add(steps):
        def run(command):
            with contextlib.closing(Http(command, name)) as own:
                # Times stand as numbers in the answers and in their texts.
                result = json.dumps(clean(own.world.clean(steps(own))), ensure_ascii=False)
                result = result.replace(str(own.port), "1")
                result = re.sub(r'"(writer_pid|free_bytes|used_percent|writer_start_time|remaining_s)": [0-9.]+', r'"\1": 0', result)
                return json.loads(re.sub(r"\b1[78]\d{8}(\.\d+)?\b", "0", result))
        CASES[steps.__name__] = run
        return steps
    return add


def id_of(answer, *names):
    for name in names:
        answer = answer[name] if type(answer) is dict else {}
    return answer


@case("api_server")
def the_pages_of_the_api(own):
    own.start()
    get = lambda path, **more: own.ask("GET", path, **more)
    return {
        "health": get("/health", key=None),
        "health again": get("/v1/health", key=None),
        "all of the health": get("/health/detailed"),
        "without a key": get("/v1/models", key=None),
        "with a wrong key": get("/v1/models", key="other"),
        "models": get("/v1/models"),
        "options": get("/api/model/options"),
        "capabilities": get("/v1/capabilities"),
        "skills": get("/v1/skills"),
        "toolsets": get("/v1/toolsets"),
        "no such page": get("/v1/nothing"),
        "another method": own.ask("DELETE", "/v1/models"),
        "another website": get("/v1/models", Origin="https://example.com"),
        "a question of a browser": own.ask("OPTIONS", "/v1/models", Origin="https://example.com"),
        "no profile": get("/p/nobody/v1/models"),
        "the default profile": get("/p/default/v1/models"),
        "no JSON": own.ask("POST", "/v1/chat/completions", "{"),
        "a list": own.ask("POST", "/v1/chat/completions", "[]"),
        "too large": own.ask("POST", "/v1/chat/completions", "x" * 11_000_000)[0],
    }


@case("api_server")
def chats_over_the_api(own):
    own.start()
    ask = own.ask
    question = {"model": "hermes-agent", "messages": [{"role": "user", "content": "Hello api"}]}
    answers = {
        "a chat": ask("POST", "/v1/chat/completions", question, **{"X-Hermes-Session-Id": "one"}),
        "the same chat": ask("POST", "/v1/chat/completions", {
            **question, "messages": [{"role": "user", "content": "Again"}]}, **{"X-Hermes-Session-Id": "one"}),
        "a stream": ask("POST", "/v1/chat/completions", {**question, "stream": True}),
        "tools in a stream": ask("POST", "/v1/chat/completions", {
            "stream": True, "messages": [{"role": "user", "content": "Look there"}]}),
        "no messages": ask("POST", "/v1/chat/completions", {"model": "hermes-agent"}),
        "wrong messages": ask("POST", "/v1/chat/completions", {"messages": "Hello"}),
    }
    first = ask("POST", "/v1/responses", {"model": "hermes-agent", "input": "Hello api"})
    name = id_of(first[1], "id")
    answers |= {
        "a response": first,
        "the response again": ask("GET", f"/v1/responses/{name}"),
        "the next response": ask("POST", "/v1/responses", {"input": "Again", "previous_response_id": name}),
        "a response in a stream": ask("POST", "/v1/responses", {"input": "Hello api", "stream": True}),
        "no such response": ask("POST", "/v1/responses", {"input": "Again", "previous_response_id": "resp_x"}),
        "delete a response": ask("DELETE", f"/v1/responses/{name}"),
        "delete it again": ask("DELETE", f"/v1/responses/{name}"),
        "no input": ask("POST", "/v1/responses", {}),
    }
    return {**answers, "chats": own.rows("select source, user_id, message_count from sessions")}


@case("api_server")
def saved_chats_over_the_api(own):
    own.start()
    ask = own.ask
    answers = {
        "none": ask("GET", "/api/sessions"),
        "a new one": ask("POST", "/api/sessions", {"id": "chat-1", "title": "First"}),
        "the same name": ask("POST", "/api/sessions", {"id": "chat-1"}),
        "a wrong name": ask("POST", "/api/sessions", {"id": "a\nb"}),
        "say hello": ask("POST", "/api/sessions/chat-1/chat", {"message": "Hello api"}),
        "a stream": ask("POST", "/api/sessions/chat-1/chat/stream", {"message": "Look there"}),
        "no message": ask("POST", "/api/sessions/chat-1/chat", {}),
        "one": ask("GET", "/api/sessions/chat-1"),
        "nobody": ask("GET", "/api/sessions/chat-2"),
        "messages": ask("GET", "/api/sessions/chat-1/messages"),
        "two messages": ask("GET", "/api/sessions/chat-1/messages?limit=2&offset=1"),
        "a new title": ask("PATCH", "/api/sessions/chat-1", {"title": "Second"}),
        "an unknown field": ask("PATCH", "/api/sessions/chat-1", {"colour": "red"}),
        "a copy": ask("POST", "/api/sessions/chat-1/fork", {"id": "chat-3"}),
        "a model": ask("POST", "/api/sessions/chat-1/model", {"model": "fake"}),
        "all": ask("GET", "/api/sessions?limit=10"),
        "delete": ask("DELETE", "/api/sessions/chat-1"),
        "delete again": ask("DELETE", "/api/sessions/chat-1"),
    }
    return {**answers, "chats": own.rows("select id, source, title, message_count from sessions")}


@case("api_server")
def runs_over_the_api(own):
    own.start()
    ask = own.ask

    def start(question):
        made = ask("POST", "/v1/runs", {"input": question, "session_id": f"run-{question.split()[0]}"})
        return made, id_of(made[1], "run_id")

    def end(name):
        def is_over():
            answer = ask("GET", f"/v1/runs/{name}")
            return answer if id_of(answer[1], "status") in ("completed", "failed", "cancelled", "stopped") else None
        return own.world.until(is_over, 30)

    made, name = start("Hello api")
    answers = {"a run": made, "its events": ask("GET", f"/v1/runs/{name}/events"), "its end": end(name)}
    made, name = start("Delete it")

    def waits():
        answer = ask("GET", f"/v1/runs/{name}")
        return answer if id_of(answer[1], "status") == "waiting_for_approval" else None
    waiting = own.world.until(waits, 30)
    prompt = waiting[1]["pending_controls"][0]
    reply = {"request_id": prompt["prompt_id"], "execution_generation": prompt["execution_generation"]}
    answers |= {"a question": waiting,
                "an unknown question": ask("POST", f"/v1/runs/{name}/approval", {"choice": "once"}),
                "a wrong choice": ask("POST", f"/v1/runs/{name}/approval", {**reply, "choice": "maybe"}),
                "yes": ask("POST", f"/v1/runs/{name}/approval", {**reply, "choice": "once"}), "after yes": end(name)}
    made, name = start("Slowly")
    own.world.until(lambda: "Slowly" in own.world.model.asked, 30)
    answers["stop"] = ask("POST", f"/v1/runs/{name}/stop")
    own.world.model.release()
    answers |= {"after stop": end(name), "nobody": ask("GET", "/v1/runs/run_x"),
                "no input": ask("POST", "/v1/runs", {}), "events of nobody": ask("GET", "/v1/runs/run_x/events")}
    return answers


@case("api_server")
def jobs_over_the_api(own):
    own.start()
    ask = own.ask
    made = ask("POST", "/api/jobs", {"name": "weather", "schedule": "every 2h", "prompt": "Hello api"})
    name = id_of(made[1], "job", "id")
    return {
        "none": ask("GET", "/api/jobs"), "a new one": made,
        "without a name": ask("POST", "/api/jobs", {"schedule": "every 2h"}),
        "a wrong time": ask("POST", "/api/jobs", {"name": "x", "schedule": "sometimes", "prompt": "x"}),
        "one": ask("GET", f"/api/jobs/{name}"), "nobody": ask("GET", "/api/jobs/0123456789ab"),
        "a new name": ask("PATCH", f"/api/jobs/{name}", {"name": "rain"}),
        "pause": ask("POST", f"/api/jobs/{name}/pause"), "all": ask("GET", "/api/jobs"),
        "with the ones that rest": ask("GET", "/api/jobs?include_disabled=true"),
        "go on": ask("POST", f"/api/jobs/{name}/resume"), "now": ask("POST", f"/api/jobs/{name}/run"),
        "delete": ask("DELETE", f"/api/jobs/{name}"), "delete again": ask("DELETE", f"/api/jobs/{name}"),
    }


@case("webhook")
def web_hooks_without_a_chat_app(own):
    log = {"secret": "secret-1", "deliver": "log"}
    own.extra |= {"max_body_bytes": 2000, "routes": {
        "alerts": {**log, "prompt": "Hello {host.name} says {text}", "events": ["disk"]},
        "all": {**log, "prompt": "Hello all {__raw__}"}}}
    own.start()
    body = json.dumps({"host": {"name": "db1"}, "text": "full"})
    answers = {
        "health": own.ask("GET", "/health", key=None),
        "an alert": own.hook("alerts", body, **{"X-GitHub-Delivery": "one"}),
        "the same alert": own.hook("alerts", body, **{"X-GitHub-Delivery": "one"}),
        "another kind": own.hook("alerts", body, "cpu"),
        "a wrong signature": own.hook("alerts", body, secret="other"),
        "an old one": own.hook("alerts", body, at=-4000),
        "no signature": request(own.port, "POST", "/webhooks/alerts", body, **{"Content-Type": "application/json"}),
        "no such route": own.hook("nothing", body),
        "no JSON": own.hook("alerts", "{"),
        "a form": own.hook("all", "a=1&b=2", **{"Content-Type": "application/x-www-form-urlencoded"}),
        "too large": own.hook("alerts", json.dumps({"text": "x" * 3000})),
        "another method": own.ask("GET", "/webhooks/alerts", key=None),
    }
    def asked():
        found = {m["content"] for body in own.world.model.bodies for m in body["messages"] if m["role"] == "user"}
        return sorted(found) if len(found) == 3 else None
    questions = own.world.until(asked, 30)
    return {"answers": answers, "questions": questions,
            "chats": own.rows("select distinct source, user_id from sessions")}
