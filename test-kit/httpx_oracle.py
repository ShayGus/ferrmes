"""Asks `httpx`, as Hermes v1.0.8 uses it for Telegram and WhatsApp Business, what is right for the Rust package `ferrmes-channels`.

    httpx_oracle.py SCENARIOS

Run it with the Python of the test environment (see README.md). A false server on this computer gives the answers, and
nothing here talks to a real server. The answers are JSON, one for each scenario:

    requests  what the server got. The mark between the parts of an upload is always BOUNDARY.
    results   what the caller got: an answer, or the kind and the text of the error.
    body_hex  exact payload bytes before content decoding, excluding HTTP framing.
    json_text json.dumps of the parsed value as a string, so the recording can contain
              lone surrogate halves, nonfinite numbers and unbounded integers.
"""

import asyncio
import json
import math
import os
import re
import socket
import struct
import sys
import tempfile
import time
import urllib.request
from contextlib import ExitStack
from ipaddress import ip_address
from pathlib import Path

for name in set(os.environ) - {"PATH", "TMPDIR"}:
    del os.environ[name]
# On macOS, Python also asks the settings of the computer.
urllib.request.getproxies = urllib.request.getproxies_environment

import httpx

OWN_COMPUTER = ("127.0.0.1", "::1", "localhost", "", None)
TEST_NAMES = {"one.test": ["127.0.0.1"], "two.test": ["127.0.0.1", "127.0.0.2"]}
USUAL_ANSWER = {"text": "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}"}


def stay_on_this_computer():
    """Some DNS servers have an answer for each name. So no name is looked up, and no request can leave."""
    look_up = socket.getaddrinfo

    def look_up_here(host, *arguments, **options):
        host = host.decode() if isinstance(host, bytes) else host
        if host in TEST_NAMES:
            return [found for address in TEST_NAMES[host] for found in look_up(address, *arguments, **options)]
        if host not in OWN_COMPUTER:
            raise socket.gaierror(socket.EAI_NONAME, "Name or service not known")
        return look_up(host, *arguments, **options)

    def loopback_only(event, args):
        if event == "socket.connect" and args[0].family in (socket.AF_INET, socket.AF_INET6):
            if not ip_address(args[1][0]).is_loopback:
                raise PermissionError("non-loopback connection")

    sys.addaudithook(loopback_only)
    socket.getaddrinfo = look_up_here


class Server:
    """Gives the next answer to each request. An answer has these keys:

    text or hex  the bytes of the answer
    parts        more texts, with a pause of "pause" seconds before each
    then         "close", "reset" or "wait" after the answer. Without it, the connection takes the next request.
    stands_still seconds in which this thread does nothing after the text, each part that is not empty, and the end of the
                 connection. The client runs in it too, so what the server did waits for the client.
    """

    def __init__(self, scenario):
        self.answers = list(scenario.get("server", []))
        self.reads = scenario.get("server_reads", "at once")
        self.requests, self.open, self.handlers = [], [], set()

    async def start(self):
        # A small buffer, so that a server that reads nothing stops the client soon.
        listener = socket.socket()
        listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        listener.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 65536)
        listener.bind(("127.0.0.1", 0))
        self.server = await asyncio.start_server(self.serve, sock=listener, limit=65536)
        self.port = listener.getsockname()[1]

    async def serve(self, reader, writer):
        self.handlers.add(asyncio.current_task())
        self.open.append(writer)
        try:
            while self.reads != "never" and await self.answer(reader, writer):
                pass
            if self.reads == "never":
                await asyncio.Event().wait()
        except (asyncio.IncompleteReadError, ConnectionError):
            pass

    async def answer(self, reader, writer):
        head = (await reader.readuntil(b"\r\n\r\n")).decode("latin-1")
        line, *lines = head.strip().split("\r\n")
        headers = {name.lower(): value for name, value in (line.split(": ", 1) for line in lines)}
        # The word is the usual one in HTTP/1.1, so it says nothing.
        assert headers.pop("connection", "keep-alive") == "keep-alive"
        body = await self.body(reader, int(headers.get("content-length", 0)))
        self.requests.append(shown_request(line, headers, body))
        answer = self.answers.pop(0) if self.answers else USUAL_ANSWER
        writer.write(bytes.fromhex(answer["hex"]) if "hex" in answer else answer.get("text", "").encode())
        stands_still = answer.get("stands_still", 0)
        time.sleep(stands_still)
        for part in answer.get("parts", []):
            await asyncio.sleep(answer["pause"])
            writer.write(part.encode())
            time.sleep(stands_still if part else 0)
        await writer.drain()
        if answer.get("then") == "reset":
            writer.get_extra_info("socket").setsockopt(socket.SOL_SOCKET, socket.SO_LINGER, struct.pack("ii", 1, 0))
        if answer.get("then") in ("close", "reset"):
            writer.close()
            if stands_still:
                # The socket closes in the next round of the loop.
                await asyncio.sleep(0)
                time.sleep(stands_still)
            return False
        if answer.get("then") == "wait":
            await asyncio.Event().wait()
        return True

    async def body(self, reader, length):
        parts = []
        while length:
            part = await reader.readexactly(min(length, 65536))
            length -= len(part)
            parts.append(part)
            if self.reads == "slowly":
                await asyncio.sleep(0.05)
        return b"".join(parts)

    async def stop(self):
        self.server.close()
        # A request that deliberately never answers must not outlive its scenario.
        for task in self.handlers:
            task.cancel()
        for writer in self.open:
            writer.transport.abort()
        for result in await asyncio.gather(*self.handlers, return_exceptions=True):
            if isinstance(result, BaseException) and not isinstance(result, asyncio.CancelledError):
                raise result
        await self.server.wait_closed()


def shown_request(line, headers, body):
    boundary = re.fullmatch(r"multipart/form-data; boundary=(\S+)", headers.get("content-type", ""))
    if boundary:
        headers["content-type"] = "multipart/form-data; boundary=BOUNDARY"
        # Each library has its own length for the mark, so the length of the body says nothing.
        assert int(headers.pop("content-length")) == len(body)
        body = body.replace(boundary[1].encode(), b"BOUNDARY")
    text = body.decode()
    return {"line": line, "headers": dict(sorted(headers.items())), "body": text if len(text) <= 2000 else f"{len(text)} letters"}


def full_port():
    """A port that lets nobody in, because its queue is full."""
    listener = socket.create_server(("127.0.0.1", 0), backlog=0)
    waiting = []
    for _ in range(3):
        client = socket.socket()
        client.setblocking(False)
        client.connect_ex(listener.getsockname())
        waiting.append(client)
    return listener, waiting


def free_port():
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        return probe.getsockname()[1]


def time_limits(values):
    return httpx.Timeout(values) if not isinstance(values, dict) else httpx.Timeout(**{"timeout": 5, **values})


def upload(field, home, files):
    if "file" not in field:
        return None, field["text"]
    data = field["text"] * field.get("times", 1)
    if field.get("on_disk"):
        path = home / "upload"
        path.write_text(data)
        data = files.enter_context(path.open("rb"))
    return (field["file"], data, field["type"]) if "type" in field else (field["file"], data)


class CaptureBody(httpx.AsyncByteStream):
    """Observe the payload before httpx decodes its Content-Encoding."""

    def __init__(self, stream, data):
        self.stream = stream
        self.data = data

    async def __aiter__(self):
        async for block in self.stream:
            self.data.extend(block)
            yield block

    async def aclose(self):
        await self.stream.aclose()


async def capture(response):
    data = bytearray()
    response.extensions["recorded_body"] = data
    response.stream = CaptureBody(response.stream, data)


async def send(client, step, home, filled, files):
    options = {name: step[name] for name in ("json", "headers") if name in step}
    if "form" in step:
        options["data"] = dict(step["form"])
    if "upload" in step:
        options["files"] = [(field["name"], upload(field, home, files)) for field in step["upload"]]
    if "time_limits" in step:
        options["timeout"] = time_limits(step["time_limits"])
    await asyncio.sleep(step.get("after", 0))
    try:
        answer = await client.request(step.get("method", "GET"), filled(step["url"]), **options)
    except (httpx.HTTPError, RuntimeError) as error:
        return {"error": type(error).__name__, "text": str(error)}
    result = {
        "status": answer.status_code,
        "body_hex": answer.extensions["recorded_body"].hex(),
        "text": answer.text,
    }
    try:
        # Keep NaN and isolated surrogate halves as JSON text. The outer
        # recording stays valid JSON for a strict reader.
        result["json_text"] = json.dumps(answer.json(), ensure_ascii=True)
    except ValueError as error:
        result["json_error"] = str(error)
    return result


async def scenario_answer(scenario):
    server = Server(scenario)
    await server.start()
    full, waiting = full_port()
    ports = {"SERVER": server.port, "CLOSED": free_port(), "FULL": full.getsockname()[1]}

    def filled(text):
        for name, port in ports.items():
            text = text.replace(f"${name}", str(port))
        return text

    def hidden(text):
        for name, port in ports.items():
            text = re.sub(rf"(?<!\d){port}(?!\d)", f"${name}", text)
        return text

    os.environ.update({name: filled(value) for name, value in scenario.get("env", {}).items()})
    results = []
    try:
        options = {"timeout": time_limits(scenario.get("time_limits", 5))}
        if "proxy" in scenario:
            options |= {"proxy": filled(scenario["proxy"])}
        if "most_connections" in scenario:
            options["limits"] = httpx.Limits(max_connections=scenario["most_connections"])
        async with httpx.AsyncClient(**options, event_hooks={"response": [capture]}) as client:
            with tempfile.TemporaryDirectory() as home, ExitStack() as files:
                for step in scenario["steps"]:
                    if step == "close":
                        await client.aclose()
                        continue
                    together = step if isinstance(step, list) else [step]
                    results += await asyncio.gather(*(send(client, one, Path(home), filled, files) for one in together))
    except Exception as error:
        results.append({"raised": str(error)})
    finally:
        for name in scenario.get("env", {}):
            del os.environ[name]
        for one in (full, *waiting):
            one.close()
        await server.stop()
    answer = {"name": scenario["name"], "requests": server.requests, "results": results}
    return json.loads(hidden(json.dumps(answer)))


def channel_value(value):
    """Independent Python projection for live random cases only (ferrmes-r6p)."""
    if isinstance(value, str):
        return value.encode("utf-16-le", "surrogatepass").decode("utf-16-le", "replace")
    if isinstance(value, list):
        return [channel_value(element) for element in value]
    if isinstance(value, dict):
        return {channel_value(k): channel_value(v) for k, v in value.items()}
    if isinstance(value, float) and not math.isfinite(value):
        return str(value)
    if type(value) is int and not -(1 << 63) <= value < (1 << 64):
        return str(value)
    return value


def runs_alone(scenario):
    return "env" in scenario or any("stands_still" in answer for answer in scenario.get("server", []))


async def main():
    if sys.argv[1] == "serve":
        for line in sys.stdin:
            answer = await scenario_answer(json.loads(line))
            # The permanent recordings below always contain the original
            # json_text. Generated comparisons use the channel's result type.
            for result in answer["results"]:
                if "json_text" in result:
                    value = json.loads(result["json_text"])
                    result["json_text"] = json.dumps(channel_value(value), ensure_ascii=True)
            print(json.dumps(answer, ensure_ascii=True), flush=True)
        return
    scenarios = json.loads(Path(sys.argv[1]).read_text())
    # They wait most of the time. But the environment and the thread are one for all, so only the ones that touch neither run
    # side by side.
    together = [scenario for scenario in scenarios if not runs_alone(scenario)]
    answers = await asyncio.gather(*(scenario_answer(scenario) for scenario in together))
    by_name = {answer["name"]: answer for answer in answers}
    for scenario in scenarios:
        if runs_alone(scenario):
            by_name[scenario["name"]] = await scenario_answer(scenario)
    print(json.dumps([by_name[scenario["name"]] for scenario in scenarios], ensure_ascii=True, indent=1))


stay_on_this_computer()
asyncio.run(main())
