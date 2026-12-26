"""Serve the pinned adapter on loopback, replacing only services beyond the channel.

All credentials and provider requests are synthetic. The clock is fixed for the
signed requests and receipt contents. Scripts are restricted to built-in test
files. No external channel, job, process or session is contacted.
"""
import asyncio
import json
import subprocess
from contextlib import ExitStack, contextmanager
from contextvars import ContextVar
from types import SimpleNamespace
from unittest.mock import patch

import aiohttp
from agent import skill_commands
from gateway import mirror
from gateway.config import PlatformConfig
from gateway.platforms import _shared, webhook, webhook_ingress
from gateway.platforms.base import SendResult
from gateway.platforms.webhook_delivery import route_digest, validate_destination
from hermes_cli import profiles
from persistence import AuthorityRefusal

RECEIPTS = "webhook_replay_receipts.json"
SUBSCRIPTIONS = "webhook_subscriptions.json"


def record_event(adapter, event):
    source = event.source
    info = adapter._delivery_info[source.chat_id]
    try:
        delivery = validate_destination(info)
    except AuthorityRefusal as error:
        delivery = {"error": error.reason}
    return {"text": event.text, "raw": event.raw_message, "type": event.message_type.value,
            "chat_id": source.chat_id, "chat_name": source.chat_name, "chat_type": source.chat_type,
            "user_id": source.user_id, "user_name": source.user_name, "profile": source.profile,
            "id": event.message_id, "allow_control": event.allow_gateway_control,
            "time": event.timestamp.timestamp(), "targets": event.webhook_delivery_platforms(),
            "toolsets": adapter.toolsets_for_source(source), "delivery": delivery,
            "route_digest": route_digest(adapter, source.chat_id),
            "previous": getattr(event, "_webhook_pre_upgrade_key", None)}


def replace(path, contents):
    if contents is None:
        path.unlink(missing_ok=True)
        return
    tmp = path.with_suffix(".temp")
    tmp.write_text(contents if isinstance(contents, str) else json.dumps(contents))
    # A refused malformed ledger must remain byte-for-byte unchanged,
    # including its original mode regardless of the caller's umask.
    tmp.chmod(0o664 if path.name == RECEIPTS else 0o600)
    tmp.replace(path)


class Fixture:
    def __init__(self, case, home, now, log):
        self.case = case
        self.home = home
        self.log = log
        self.now = now
        self.profile = ContextVar("profile", default=None)
        self.events = []
        self.effects = []
        self.sent = []
        self.replies = []
        self.admission = "accepted"
        self.claimed = True
        self.delivered = True
        self.profiles = {name: home / "profiles" / name for name in case.get("profiles", [])}
        for path in self.profiles.values():
            path.mkdir(parents=True, exist_ok=True)
        for name, mode in case.get("plugins", {}).items():
            profile = self.profiles[name]
            (profile / "plugins" / "dingtalk").mkdir(parents=True, exist_ok=True)
            (profile / "config.yaml").write_text(f"plugins:\n  {mode}: [dingtalk]\n")
        for directory in [home, *self.profiles.values()]:
            (directory / RECEIPTS).unlink(missing_ok=True)
        replace(home / SUBSCRIPTIONS, case.get("subscriptions"))
        replace(home / RECEIPTS, case.get("ledger"))
        self.log.take()

    @contextmanager
    def scope(self, profile):
        token = self.profile.set(profile)
        try:
            yield
        finally:
            self.profile.reset(token)

    def current_home(self):
        return self.profiles.get(self.profile.get(), self.home)

    def skill(self, command, user_instruction):
        return f"{self.profile.get()} {command} {user_instruction}"

    async def admit(self, adapter, event):
        self.events.append(record_event(adapter, event))
        if self.admission == "retry":
            raise AuthorityRefusal("storage_unavailable")
        if self.admission == "duplicate":
            event._webhook_duplicate = True
        return None

    async def send(self, chat_id, content, metadata):
        self.effects.append(["send", self.profile.get(), chat_id, content, metadata])
        return SendResult(success=self.delivered, error=None if self.delivered else "not delivered")

    def mirror(self, platform, chat_id, content, **kwargs):
        self.effects.append(["mirror", self.profile.get(), platform, chat_id, content, kwargs])
        return True

    def comment(self, command, **kwargs):
        assert command[0:3] == ["gh", "pr", "comment"] and kwargs["timeout"] == 30
        self.effects.append(["gh", self.profile.get(), command])
        return subprocess.CompletedProcess(command, 0 if self.delivered else 1, "", "" if self.delivered else "failed")

    async def fire(self, job_ref, context, route, profile):
        self.effects.append(["cron", profile, route, job_ref, context])
        return {"claimed": self.claimed}

    def runner(self):
        def adapter_for(platform, profile):
            return self if platform.value in self.case.get("connected", []) else None

        return SimpleNamespace(
            config=SimpleNamespace(multiplex_profiles=bool(self.profiles)),
            _authorization_adapter=adapter_for,
            _shared_bot_target_allowed=lambda p, profile, chat_id, thread_id: chat_id != "blocked",
        )

    async def start(self):
        extra = {"host": "127.0.0.1", "port": 0, "secret": "INSECURE_NO_AUTH", **self.case["extra"]}
        assert extra["host"] == "127.0.0.1" and extra["port"] == 0
        adapter = webhook.WebhookAdapter(PlatformConfig(enabled=True, extra=extra))
        adapter._fire_cron_job = self.fire
        adapter._profile_scope = self.scope
        adapter._delivery_config = lambda profile: SimpleNamespace(get_home_channel=lambda p:
            SimpleNamespace(chat_id="home-" + (profile or "default")) if self.case.get("home_chat") else None)
        if self.case.get("runner", True):
            adapter.gateway_runner = self.runner()
        assert await adapter.connect()
        self.adapter = adapter
        port = adapter._runner.addresses[0][1]
        self.base = f"http://127.0.0.1:{port}"

    async def stop(self):
        await self.adapter.disconnect()
        if self.adapter._background_tasks:
            await asyncio.gather(*self.adapter._background_tasks)

    async def run(self, session):
        await self.start()
        for step in self.case["steps"]:
            if "restart" in step:
                await self.stop()
                await self.start()
                continue
            if "subscriptions" in step:
                replace(self.home / SUBSCRIPTIONS, step["subscriptions"])
                continue
            if "send" in step:
                chat = step.get("chat") or self.events[-1]["chat_id"]
                result = await self.adapter.send(chat, step["send"])
                self.sent.append([result.success, result.error])
                continue
            self.admission = step.get("admission", "accepted")
            self.delivered = step.get("deliver", True)
            self.claimed = step.get("claimed", True)
            self.now += step.get("advance", 0)
            raw = bytes.fromhex(step["hex"]) if "hex" in step else step.get("body", "{}").encode()
            headers = {"X-Request-ID": step.get("id", "sample"), **step.get("headers", {})}
            async with session.request(step.get("method", "POST"), self.base + step.get("path", "/webhooks/r"),
                                       headers=headers, data=raw, chunked=step.get("chunked")) as response:
                self.replies.append([response.status, response.headers.get("Content-Type"),
                                     response.headers.get("Allow"), await response.text()])
            if step.get("settle"):
                # A scheduled cron callback or release must finish before the next request.
                await asyncio.wait_for(self.settle(), 5)
        await self.stop()
        ledger = {}
        for profile, home in {"default": self.home, **self.profiles}.items():
            path = home / RECEIPTS
            if path.exists():
                ledger[profile] = [path.read_text(), path.stat().st_mode & 0o777]
        return dict(http=self.replies, sent=self.sent, events=self.events, effects=self.effects,
                    ledger=ledger, log=self.log.take())

    async def settle(self):
        while self.adapter._background_tasks or self.adapter._batcher._running:
            await asyncio.sleep(0.001)


async def capture(cases, log, home):
    answers = {}
    scripts = home / "scripts"
    scripts.mkdir(exist_ok=True)
    (scripts / "transform.py").write_text("import json,sys\nprint(json.dumps({'name': json.load(sys.stdin)['x']}))")
    (scripts / "plain.sh").write_text("printf 'hello world'")
    (scripts / "drop.sh").write_text("printf '[SILENT]'")
    (scripts / "failure.sh").write_text("exit 2")
    async with aiohttp.ClientSession(trust_env=False) as session:
        for name, case in cases["wire"].items():
            fixture = Fixture(case, home, cases["time"], log)
            clock = SimpleNamespace(time=lambda: fixture.now)
            with ExitStack() as stack:
                for obj, key, value in [
                    (webhook, "time", clock), (_shared, "time", clock),
                    (webhook_ingress, "admit_producer", fixture.admit),
                    (webhook, "get_hermes_home", fixture.current_home),
                    (mirror, "mirror_to_session", fixture.mirror),
                    (profiles, "profile_matches_home", lambda name: name == "default"),
                    (profiles, "profiles_to_serve", lambda **kw: fixture.profiles.items()),
                    (profiles, "get_profile_dir", lambda name: fixture.profiles[name]),
                    (skill_commands, "get_skill_commands", lambda: {"/triage": {}}),
                    (skill_commands, "build_skill_invocation_message", fixture.skill),
                    (webhook, "subprocess", SimpleNamespace(run=fixture.comment)),
                ]:
                    stack.enter_context(patch.object(obj, key, value))
                answers[name] = await fixture.run(session)
    return answers
