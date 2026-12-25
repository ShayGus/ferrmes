"""Record Telegram managed-bot onboarding without a live account.

    telegram_setup_oracle.py HERMES

All responses and identifiers are synthetic. Only transport and the clock are
substituted. Hermes decides which requests to send and what to show.
"""
from contextlib import redirect_stdout
from dataclasses import asdict
import io
import json
import os
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
from unittest.mock import patch

sys.path.insert(0, str(Path(sys.argv[1]).resolve()))
sys.dont_write_bytecode = True


def offline(event, args):
    if event in ("socket.connect", "socket.getaddrinfo"):
        raise PermissionError("managed bot test is offline")


def flow(bot, case):
    log = []
    elapsed = 0

    def sleep(seconds):
        nonlocal elapsed
        elapsed += seconds

    def request(method, url, **kwargs):
        timeout = kwargs.pop("timeout")
        req = bot.httpx.Request(method, url, **kwargs)
        response = case["responses"][len(log)]
        log.append({"method": method, "path": req.url.raw_path.decode(), "body": req.content.decode(),
                    "authorization": req.headers.get("authorization"), "timeout": timeout,
                    "elapsed": elapsed})
        if response is None:
            raise bot.httpx.ReadTimeout("offline", request=req)
        status, data = response
        return bot.httpx.Response(status, content=data, request=req)

    out = io.StringIO()
    clock = SimpleNamespace(monotonic=lambda: elapsed, sleep=sleep)
    with (redirect_stdout(out), patch.object(bot, "time", clock),
          patch.object(bot.httpx, "get", side_effect=lambda *a, **kw: request("GET", *a, **kw)),
          patch.object(bot.httpx, "post", side_effect=lambda *a, **kw: request("POST", *a, **kw))):
        result = bot.auto_setup_telegram_bot_result(api_url="http://127.0.0.1:9999/setup///",
                                                  poll_timeout=case["limit"])
    return dict(case, requests=log, stdout=out.getvalue(), result=asdict(result) if result else None)


def record():
    from hermes_cli import telegram_managed_bot as bot

    base = {"pairing_id": "trial", "poll_token": "local-only", "suggested_username": "trial_bot",
            "deep_link": "https://t.me/newbot/Example/trial_bot?name=Hermes+Agent"}
    ready = {"status": "ready", "token": "12345:" + "aB_-" * 8,
             "bot_username": "trial_bot", "owner_user_id": 42}

    def reply(payload, status=200):
        return [status, json.dumps(payload, ensure_ascii=True)]

    def case(*responses, limit=5):
        return flow(bot, dict(limit=limit, responses=responses))

    created = reply(base, 201)
    complete = reply(ready)
    pending = reply({"status": "waiting"})
    flows = [
        case(created, complete),
        case(reply(dict(base, qr_payload="https://t.me/newbot/Example/child", expires_at="later")),
             pending, pending, complete),
        case(created, None, [200, "invalid"], complete),
        case(created, reply(ready, 403), pending, pending),
        case(created, reply(dict(ready, token="not-a-token")), complete),
        case(created, limit=0),
        case(None),
        case([201, ""]),
        case(reply(base, 500)),
        case(reply(dict(base, qr_payload=9))),
    ]
    for key in base:
        flows.append(case(reply({**base, key: ""})))
    values = [True, False, -1, 0, 44, 2.5, "", "+1", "8 ", "0012", "३३", None, []]
    ids = [[v, bot._parse_owner_user_id(v)] for v in values]
    tokens = [ready["token"], "3:" + "x" * 30, "3:" + "x" * 29, "3:" + "x" * 30 + "\n",
              "٧:" + "X" * 30, "x:" + "y" * 35, "0:" + "7" * 32, "", True, None]
    with patch.dict(os.environ, {"TELEGRAM_ONBOARDING_URL": "https://staging.test///"}):
        urls = [bot._api_url(v) for v in (None, "", "https://custom.test/api///")]
    urls.append(bot._api_url())
    qr = ["hello", "1234567890", "HTTPS://EXAMPLE.TEST", "https://t.me/newbot/Bot/test_bot",
          "https://example.test/key/012345678901234567890/end",
          "https://t.me/newbot/Bot/Example?name=試験", "prefix/" + "a" * 151]
    return {"flows": flows, "owner_ids": ids, "tokens": [[t, bot.is_valid_telegram_bot_token(t)] for t in tokens],
            "urls": urls, "qr": [[v, bot.render_qr_terminal(v)] for v in qr]}


if __name__ == "__main__":
    sys.addaudithook(offline)
    scratch = Path(__file__).resolve().parents[1] / "target" / "channel-kit" / "tmp"
    scratch.mkdir(mode=0o700, parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=scratch) as home:
        os.environ.clear()
        os.environ.update(HOME=home, HERMES_HOME=home, TMPDIR=home, HERMES_DISABLE_LAZY_INSTALLS="1")
        print(json.dumps(record(), ensure_ascii=True, indent=2))
