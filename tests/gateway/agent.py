#!/usr/bin/env python3
"""An agent for the tests. It takes the place of `src/gateway/agent/host.py`, and needs no Hermes and no model.

The text of a message says what it does:

    say One|Two   answers with these parts
    wait          answers "Wait", and goes on until something stops it
    flood         answers with more than a slow client can take
    break         ends without an answer
"""
import hashlib
import json
import os
import sqlite3
import sys

PRINCIPAL = f"uid:{os.getuid()}"


def send(**line):
    print(json.dumps(line), flush=True)


class Agent:
    def __init__(self):
        self.new, self.turns, self.subscriptions = {}, {}, {}

    def text(self, message):
        with sqlite3.connect(os.path.join(os.environ["HERMES_HOME"], "state.db")) as base:
            row = base.execute("SELECT payload_json FROM session_admissions WHERE admission_id = ?", [message])
            return json.loads(row.fetchone()[0])["text"]

    def event(self, chat, kind, **payload):
        message = self.turns[chat][1]
        send(news={"event": [chat, {"type": kind, "payload": payload, "admission_id": message}]})

    def do_prepare(self, number, chat):
        send(answer=[number, {"ok": True}])

    def do_turn(self, number, chat, message, clients):
        self.turns[chat] = (number, message)
        self.event(chat, "message.start")
        work, _, parts = self.text(message).partition(" ")
        if work == "break":
            os._exit(3)
        parts = {"wait": ["Wait"], "flood": ["x" * 4096] * 8000}.get(work, parts.split("|"))
        for part in parts:
            self.event(chat, "message.delta", text=part)
        if work != "wait":
            self.end(chat, "".join(parts), "completed", "complete")

    def end(self, chat, text, outcome, status):
        number, message = self.turns.pop(chat)
        end = {"text": text, "admission_id": message, "outcome": outcome, "status": status}
        send(answer=[number, {"ok": {"outcome": outcome, "result": {"result": {"final_response": text}, "usage": {}},
                                     "complete": end}}])

    def do_settled(self, number, chat, message):
        send(answer=[number, {"ok": None}])

    def do_stop(self, number, restarts):
        for chat in list(self.turns):
            self.end(chat, "Wait", "cancelled", "interrupted")

    def do_end(self, number, client):
        self.subscriptions = {key: name for key, name in self.subscriptions.items() if key[0] != client}

    def do_call(self, number, client, frame):
        params, name = frame.get("params") or {}, frame["method"].replace(".", "_")
        answer = getattr(self, f"client_{name}", self.unknown)(number, client, **params)
        if answer is not None:
            self.answer(number, frame["id"], answer)
        elif number in self.new:
            self.new[number] += (frame["id"],)

    def answer(self, number, request, answer):
        send(answer=[number, {"ok": {"jsonrpc": "2.0", "id": request, **answer}}])

    def unknown(self, number, client, **params):
        return {"error": {"code": -32601, "message": "unknown", "data": {"reason": "unknown_method"}}}

    def client_session_create(self, number, client, request_id, source, **others):
        chat = "local-" + hashlib.sha256(request_id.encode()).hexdigest()
        origin = {"chat_id": chat}
        policy = {"source": source, "cwd": "/", "model": others.get("model"), "request_json": json.dumps(others)}
        send(news={"new": [number, {
            "session_id": chat, "principal_id": PRINCIPAL, "profile_id": "p", "request_id": request_id,
            "route": f"agent:main:local:dm:{chat}", "policy": policy,
            "entry": {"session_id": chat, "created_at": "2026-01-01T00:00:00", "origin": origin}}, source]})
        self.new[number] = (client, chat)

    def do_saved(self, _, number, answer):
        client, chat, request = self.new.pop(number)
        if "refused" in answer:
            error = {"code": 4001, "message": answer["refused"], "data": answer["data"]}
            self.answer(number, request, {"error": error})
        else:
            self.answer(number, request, self.client_session_resume(number, client, chat))

    def client_session_resume(self, number, client, session_id, **others):
        name = self.subscriptions.setdefault((client, session_id), os.urandom(8).hex())
        return {"result": {"session_id": session_id, "subscription_id": name}}

    def client_session_detach(self, number, client, session_id, subscription_id):
        if self.subscriptions.get((client, session_id)) == subscription_id:
            del self.subscriptions[client, session_id]
        return {"result": {"session_id": session_id, "subscription_id": subscription_id}}

    def client_session_interrupt(self, number, client, session_id, **others):
        self.end(session_id, "Wait", "cancelled", "interrupted")
        return {"result": {"interrupted": True}}


agent = Agent()
sys.stdin.readline()  # the names of the home and of the gateway
send(ready=0)
for line in sys.stdin:
    number, work, parameters = json.loads(line)
    if work == "saved":
        agent.do_saved(0, **parameters)
    else:
        getattr(agent, f"do_{work}")(number, **parameters)
