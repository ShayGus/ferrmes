#!/usr/bin/env python3
"""Records what the web client of `slack_sdk` does, for the tests of `crates/slack`.

Each case is a list of calls and the answers of a server. The result has the requests that the server saw, and what
each call gave. Run it with the Python of `test-kit/make_env.sh`:

    test-kit/venv/bin/python test-kit/slack/client.py

`{HOST}` stands for the address of the server, `{LENGTH}` for the length of the body, and `{DIR}` for a folder with the
files of `FILES`.
"""

import asyncio
import json
import os
import tempfile
import urllib.parse
from pathlib import Path

from slack_sdk.web.async_client import AsyncWebClient
from slack_sdk.web.async_slack_response import AsyncSlackResponse

HERE = Path(__file__).parent
FILES = {"note.txt": "a note", "empty.bin": ""}
JSON = "application/json; charset=utf-8"


def answer(body, status="200 OK", kind=JSON, **headers):
    body = body if isinstance(body, str) else json.dumps(body, ensure_ascii=False)
    length = "{LENGTH}" if "{HOST}" in body else len(body.encode())
    named = {"Content-Type": kind, "Content-Length": length, **headers}
    lines = [f"HTTP/1.1 {status}", *(f"{name}: {value}" for name, value in named.items() if value is not None)]
    return "\r\n".join(lines) + "\r\n\r\n" + body


OK = answer({"ok": True, "ts": "1.2", "channel": "C1"})
DROP = "drop"
WAIT = "wait"


def no(error, **more):
    return answer({"ok": False, "error": error, **more})


def one(method, /, *answers, client_token="xoxb-1", **named):
    return {"token": client_token, "calls": [{"name": method, "args": named}], "answers": list(answers) or [OK]}


BLOCKS = [{"type": "section", "text": {"type": "mrkdwn", "text": "é*x*"}}]
UPLOAD_URL = answer({"ok": True, "upload_url": "http://{HOST}/upload/1?a=b", "file_id": "F1"})
UPLOAD_URL_2 = answer({"ok": True, "upload_url": "http://{HOST}/upload/2", "file_id": "F2"})
TAKEN = answer("OK - 6", kind="text/plain")
SHOWN = answer({"ok": True, "files": [{"id": "F1", "title": "note.txt"}]})
SHOWN_2 = answer({"ok": True, "files": [{"id": "F1"}, {"id": "F2"}]})

CASES = {
    # Every method, with arguments as Hermes gives them.
    "message": one("chat_postMessage", channel="C1", text="hello é 😀 & <x>", thread_ts="1.1", mrkdwn=True, blocks=BLOCKS, reply_broadcast=None),
    "message_no_unfurl": one("chat_postMessage", channel="C1", text="", unfurl_links=False, unfurl_media=False),
    "ephemeral": one("chat_postEphemeral", channel="C1", user="U1", text="only you", thread_ts=None),
    "update": one("chat_update", channel="C1", ts="1.2", text="new", blocks=[]),
    "update_files": one("chat_update", channel="C1", ts="1.2", text="new", file_ids=["F1", "F2"]),
    "delete": one("chat_delete", channel="C1", ts="1.2"),
    "stream_start": one("chat_startStream", channel="C1", thread_ts="1.1", markdown_text="a", recipient_user_id="U1", recipient_team_id=None),
    "stream_append": one("chat_appendStream", channel="C1", ts="1.2", markdown_text="b"),
    "stream_stop": one("chat_stopStream", channel="C1", ts="1.2", blocks=BLOCKS),
    "status": one("assistant_threads_setStatus", channel_id="C1", thread_ts="1.1", status="is thinking..."),
    "status_messages": one("assistant_threads_setStatus", channel_id="C1", thread_ts="1.1", status="x", loading_messages=["a", "b"]),
    "title": one("assistant_threads_setTitle", channel_id="C1", thread_ts="1.1", title="A title & more"),
    "prompts": one("assistant_threads_setSuggestedPrompts", channel_id="C1", thread_ts="1.1", prompts=[{"title": "a", "message": "b"}]),
    "prompts_title": one("assistant_threads_setSuggestedPrompts", channel_id="C1", prompts=[], title="t"),
    "view": one("views_open", trigger_id="1.2.3", view={"type": "modal", "blocks": BLOCKS}),
    "auth": one("auth_test"),
    "auth_team": one("auth_test", team_id="T1"),
    "open_user": one("conversations_open", users=["U1", "U2"]),
    "open_text": one("conversations_open", users="U1"),
    "react": one("reactions_add", channel="C1", timestamp="1.2", name="eyes"),
    "unreact": one("reactions_remove", channel="C1", timestamp="1.2", name="eyes"),
    "info": one("conversations_info", channel="C1"),
    "info_more": one("conversations_info", channel="C1", include_num_members=True, include_locale=False),
    "replies": one("conversations_replies", channel="C1", ts="1.1", limit=30, inclusive=True, latest=None),
    "history": one("conversations_history", channel="C1", limit=1, oldest="1.0", inclusive=False),
    "list": one("conversations_list", types=["public_channel", "private_channel"], limit=200, exclude_archived=True, cursor="dXNlcg=="),
    "own_list": one("users_conversations", types="public_channel,private_channel", limit=200, exclude_archived=True, cursor=None),
    "user": one("users_info", user="U1"),
    "users": one("users_list", limit=200, cursor="a=b&c d+e"),
    "file": one("files_info", file="F1"),
    "connect": one("apps_connections_open", answer({"ok": True, "url": "wss://x/?ticket=1"}), app_token="xapp-1"),
    # `api_call`
    "direct_json": one("api_call", api_method="chat.startStream", json={"channel": "C1", "chunks": [{"type": "x"}], "none": None}),
    "direct_params": one("api_call", api_method="users.info", http_verb="GET", params={"user": "U1", "n": 1.5, "yes": True, "no": False, "none": None, "list": ["a", "b"]}),
    "direct_data": one("api_call", api_method="chat.postMessage", data={"channel": "C1", "text": "a b"}),
    "direct_empty": one("api_call", api_method="auth.test"),
    "direct_token": one("api_call", api_method="auth.test", params={"token": "xoxb-other"}),
    "direct_token_json": one("api_call", api_method="auth.test", json={"token": "xoxb-other", "a": 1}),
    "direct_json_get": one("api_call", api_method="auth.test", http_verb="GET", json={"a": 1}),
    "token_spaces": one("auth_test", client_token=" xoxb-1\n"),
    "own_token": one("chat_postMessage", channel="C1", text="x", token="xoxb-1"),
    # Answers
    "wrong_channel": one("chat_postMessage", no("channel_not_found"), channel="C1", text="x"),
    "wrong_with_more": one("chat_postMessage", no("invalid_blocks", errors=["a 'quoted' \"one\""], response_metadata={"messages": ["[ERROR] é\n"]}, n=None, yes=True, f=1.5), channel="C1", text="x"),
    "too_many": one("chat_postMessage", answer({"ok": False, "error": "ratelimited"}, status="429 Too Many Requests", **{"Retry-After": "7"}), channel="C1", text="x"),
    "too_many_get": one("users_info", answer({"ok": False, "error": "ratelimited"}, status="429 Too Many Requests", **{"Retry-After": "7"}), user="U1"),
    "server_error_json": one("auth_test", answer({"ok": False, "error": "fatal_error"}, status="500 Internal Server Error")),
    "server_error_page": one("auth_test", answer("<html>down</html>", status="503 Service Unavailable", kind="text/html")),
    "server_error_text": one("auth_test", answer("upstream error", status="502 Bad Gateway", kind="text/plain")),
    "ok_but_500": one("auth_test", answer({"ok": True}, status="500 Internal Server Error")),
    "not_modified": one("auth_test", answer({"ok": True}, status="201 Created")),
    "no_ok": one("auth_test", answer({"error": "x"})),
    "empty_object": one("auth_test", answer({})),
    "empty_body": one("auth_test", answer("")),
    "spaces": one("auth_test", answer("  \n ")),
    "null": one("auth_test", answer("null")),
    "zero": one("auth_test", answer("0")),
    "number": one("auth_test", answer("5")),
    "text_json": one("auth_test", answer('"ok"')),
    "list_json": one("auth_test", answer("[1]")),
    "empty_list": one("auth_test", answer("[]")),
    "true_json": one("auth_test", answer("true")),
    "plain_text": one("auth_test", answer("fine", kind="text/plain")),
    "plain_text_empty": one("auth_test", answer("", kind="text/plain")),
    "page": one("auth_test", answer("<html>login</html>", kind="text/html")),
    "no_kind": one("auth_test", answer({"ok": True}, kind=None)),
    "other_json_kind": one("auth_test", answer({"ok": True}, kind="application/vnd.slack+json")),
    "big_letters_kind": one("auth_test", answer({"ok": True}, kind="Application/JSON")),
    "broken_json": one("auth_test", answer('{"ok": tru', kind="application/json")),
    "broken_json_long": one("auth_test", answer("  <html>\r\n  <body>\n" + "é" * 120 + "\n</html>", kind="application/json")),
    "half_letters": one("auth_test", answer('{"ok": true, "text": "a\\ud83d b \\ud83d\\ude00"}')),
    "deep_answer": one("auth_test", answer({"ok": True, "a": {"b": [1, 2.0, None, "x"]}}, **{"X-OAuth-Scopes": "chat:write"})),
    # The connection
    "drop_then_ok": one("chat_postMessage", DROP, OK, channel="C1", text="x"),
    "drop_two_times": one("chat_postMessage", DROP, DROP, channel="C1", text="x"),
    "drop_get": one("users_info", DROP, OK, user="U1"),
    "cut": one("auth_test", answer("{", **{"Content-Length": "100"})),
    "no_http": one("auth_test", "hello, this is no HTTP\r\n\r\n"),
    "wait": one("auth_test", WAIT),
    "two_calls": {"token": "xoxb-1", "calls": [{"name": "auth_test", "args": {}}, {"name": "users_info", "args": {"user": "U1"}}], "answers": [OK, no("user_not_found")]},
    # Files
    "upload_path": one("files_upload_v2", UPLOAD_URL, TAKEN, SHOWN, channel="C1", file="{DIR}/note.txt", thread_ts="1.1", initial_comment="look"),
    "upload_name": one("files_upload_v2", UPLOAD_URL, TAKEN, SHOWN, channel="C1", file="{DIR}/note.txt", filename="other name.txt", title="T", initial_comment="", thread_ts=None),
    "upload_content": one("files_upload_v2", UPLOAD_URL, TAKEN, SHOWN, channel="C1", content="é text", filename="a.md"),
    "upload_content_no_name": one("files_upload_v2", UPLOAD_URL, TAKEN, SHOWN, channel="C1", content="text"),
    "upload_empty": one("files_upload_v2", UPLOAD_URL, TAKEN, SHOWN, channel="C1", file="{DIR}/empty.bin"),
    "upload_two": one("files_upload_v2", UPLOAD_URL, UPLOAD_URL_2, TAKEN, TAKEN, SHOWN_2, channel="C1", initial_comment="both", thread_ts="1.1", file_uploads=[{"file": "{DIR}/note.txt", "filename": "a.txt"}, {"content": "b", "title": "B", "alt_txt": "a picture", "snippet_type": "python", "highlight_type": "python"}]),
    "upload_no_file": one("files_upload_v2", channel="C1", file="{DIR}/missing.txt"),
    "upload_folder": one("files_upload_v2", channel="C1", file="{DIR}"),
    "upload_nothing": one("files_upload_v2", channel="C1"),
    "upload_refused": one("files_upload_v2", no("not_allowed_token_type"), channel="C1", content="x", filename="a"),
    "upload_not_taken": one("files_upload_v2", UPLOAD_URL, answer("no space", status="507 Insufficient Storage", kind="text/plain"), channel="C1", content="x", filename="a"),
    "upload_not_taken_page": one("files_upload_v2", UPLOAD_URL, answer("<html>", status="500 Internal Server Error", kind="text/html"), channel="C1", content="x", filename="a", title="t"),
    "upload_not_shown": one("files_upload_v2", UPLOAD_URL, TAKEN, no("channel_not_found"), channel="C1", content="x", filename="a"),
    "upload_no_files": one("files_upload_v2", UPLOAD_URL, TAKEN, answer({"ok": True}), channel="C1", content="x", filename="a"),
    "upload_drop": one("files_upload_v2", UPLOAD_URL, DROP, TAKEN, SHOWN, channel="C1", content="x", filename="a"),
}


class Server:
    """Sends the answers of one case, one for each request."""

    def __init__(self, answers):
        self.answers = list(answers)
        self.requests = []

    async def talk(self, reader, writer):
        try:
            while head := await reader.readuntil(b"\r\n\r\n"):
                first, *lines = head.decode().strip().split("\r\n")
                headers = {name.lower(): value.strip() for name, _, value in (line.partition(":") for line in lines)}
                body = await reader.readexactly(int(headers.get("content-length", 0)))
                self.requests.append(self.seen(first, headers, body))
                reply = self.answers.pop(0)
                if reply == DROP:
                    return
                if reply == WAIT:
                    await asyncio.sleep(3600)
                reply = reply.replace("{HOST}", self.host)
                head, _, body = reply.partition("\r\n\r\n")
                writer.write(f"{head.replace('{LENGTH}', str(len(body)))}\r\n\r\n{body}".encode())
                await writer.drain()
                if "Content-Length: 100\r\n" in reply or not reply.startswith("HTTP"):
                    return
        except asyncio.IncompleteReadError, ConnectionError:
            pass
        finally:
            writer.close()

    @staticmethod
    def seen(first, headers, body):
        method, target, _ = first.split(" ")
        path, _, query = target.partition("?")
        kind = headers.get("content-type")
        text = body.decode()
        return {
            "method": method,
            "path": path,
            "query": sorted(urllib.parse.parse_qsl(query, keep_blank_values=True)),
            "content-type": kind,
            "authorization": headers.get("authorization"),
            "body": json.loads(text) if kind and "json" in kind and text else text,
        }


def class_of(error):
    kind = type(error)
    # The name that the users of `aiohttp` see.
    module = kind.__module__.removesuffix(".client_exceptions")
    return f"{module}:{kind.__qualname__}"


async def result(call, client):
    try:
        done = await getattr(client, call["name"])(**call["args"])
    except Exception as error:
        gave = {"error": class_of(error), "text": str(error)}
        response = getattr(error, "response", None)
        # For a broken text it is an object of `aiohttp`, which has no data.
        if isinstance(response, AsyncSlackResponse):
            gave["status"] = response.status_code
            gave["data"] = response.data
            gave["retry-after"] = response.headers.get("Retry-After")
        return gave
    return {"data": done.data, "status": done.status_code, "scopes": done.headers.get("x-oauth-scopes")}


def fill(value, old, new):
    return json.loads(json.dumps(value, ensure_ascii=False).replace(old, new))


async def record(case, folder):
    server = Server(case["answers"])
    listening = await asyncio.start_server(server.talk, "127.0.0.1", 0)
    server.host = f"127.0.0.1:{listening.sockets[0].getsockname()[1]}"
    limit = 1 if WAIT in case["answers"] else 30
    client = AsyncWebClient(token=case["token"], base_url=f"http://{server.host}/api/", timeout=limit)
    gave = [await result(call, client) for call in fill(case["calls"], "{DIR}", folder)]
    listening.close()
    return fill({**case, "requests": server.requests, "gave": gave}, server.host, "{HOST}")


async def main():
    with tempfile.TemporaryDirectory() as folder:
        for name, text in FILES.items():
            (Path(folder) / name).write_text(text)
        done = await asyncio.gather(*(record(case, folder) for case in CASES.values()))
        done = fill(dict(zip(CASES, done)), folder, "{DIR}")
    result = {"files": FILES, "cases": done}
    text = json.dumps(result, indent=1, ensure_ascii=False) + "\n"
    # Rust has no half letters. It reads one as U+FFFD.
    text = text.encode("utf-16", "surrogatepass").decode("utf-16", "replace")
    (HERE / "client.json").write_text(text)


if __name__ == "__main__":
    # The library takes a proxy from the environment, and the server is on this computer.
    for name in [name for name in os.environ if name.lower().endswith("_proxy")]:
        del os.environ[name]
    asyncio.run(main())
