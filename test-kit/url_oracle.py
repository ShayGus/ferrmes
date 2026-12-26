"""Record the Hermes v1.0.8 address checks, redirects and media downloads.

Run url_oracle.py HERMES crates/channels/hermes/url_cases.json or use serve for
a stream of address cases. Only the loopback server receives a connection.
"""

import asyncio
import ipaddress
import json
import logging
import os
import socket
import sys
import tempfile
from pathlib import Path
from unittest.mock import patch


def local(event, args):
    if event == "socket.connect" and args[0].family in (socket.AF_INET, socket.AF_INET6):
        if not ipaddress.ip_address(args[1][0]).is_loopback:
            raise PermissionError("non-loopback connection")
    if event == "socket.getaddrinfo" and args[0] not in ("127.0.0.1", "::1", None):
        raise PermissionError("unexpected DNS lookup")


class Log(logging.Handler):
    def __init__(self, *loggers):
        super().__init__()
        self.lines = []
        for logger in loggers:
            logger.propagate = False
            logger.setLevel(logging.DEBUG)
            logger.handlers = [self]

    def emit(self, record):
        self.lines.append(f"{record.levelname} {record.name}: {record.getMessage()}")

    def take(self):
        lines, self.lines = self.lines, []
        return lines


def lookup(addresses):
    def resolve(host, port=None):
        if addresses is None:
            raise socket.gaierror(socket.EAI_NONAME, "Name or service not known")
        return [(socket.AF_INET6 if ":" in ip else socket.AF_INET, socket.SOCK_STREAM, 6, "", (ip, port))
                for ip in addresses]
    return resolve


def decision(case, log):
    from hermes_cli import config, managed_scope
    from utils import url_safety as policy
    from gateway.platforms.base import safe_url_for_log

    def overlay(config):
        return {name: {**config.get(name, {}), **case.get("managed", {}).get(name, {})}
                for name in ("security", "browser")}

    addresses = case.get("addresses")
    variables = {"HERMES_ALLOW_PRIVATE_URLS": case.get("override", "")}
    if case.get("proxy"):
        variables["HTTPS_PROXY"] = "http://127.0.0.1:1"
    policy._reset_allow_private_cache()
    with (patch.dict(os.environ, variables),
          patch.object(config, "read_raw_config", return_value=case.get("profile", {})),
          patch.object(managed_scope, "apply_managed_overlay", side_effect=overlay),
          patch.object(policy, "_getaddrinfo", lookup(addresses))):
        log.take()
        url = case["url"]
        allowed = policy.is_safe_url(url)
        result = {"allowed": allowed, "log": log.take(), "safe": safe_url_for_log(url)}
        if name := case.get("connect"):
            with patch.object(policy, "_getaddrinfo", lookup(case.get("next", addresses))):
                try:
                    result["connect"] = policy._resolved_http_connect_ips(
                        name, 443, "https" if url.startswith("https:") else "http")
                except policy.SSRFConnectionBlocked as exc:
                    result["connect_error"] = str(exc)
        return result


async def media(case, log):
    from gateway.platforms import base
    from utils import url_safety as policy

    replies = iter(case["responses"])
    requests, delays, handlers = [], [], set()

    async def serve(reader, writer):
        handlers.add(asyncio.current_task())
        try:
            header = await reader.readuntil(b"\r\n\r\n")
            first, *lines = header.decode().strip().split("\r\n")
            headers = dict(line.split(": ", 1) for line in lines)
            requests.append([first, headers["User-Agent"], headers["Accept"]])
            item = next(replies)
            data = bytes.fromhex(item.get("body", ""))
            status = item.get("status", "200 OK")
            head = f"HTTP/1.1 {status}\r\nConnection: close\r\n"
            if "location" in item:
                head += f"Location: {item['location']}\r\n"
            if item.get("chunked"):
                head += "Transfer-Encoding: chunked\r\n"
                data = ("%x\r\n" % len(data)).encode() + data + b"\r\n0\r\n\r\n"
            else:
                head += f"Content-Length: {len(data)}\r\n"
            writer.write((head + "\r\n").encode() + data)
            await writer.drain()
        finally:
            writer.close()
            await writer.wait_closed()

    async def delay(seconds):
        delays.append(seconds)

    from types import SimpleNamespace
    server = await asyncio.start_server(serve, "127.0.0.1", 0)
    port = str(server.sockets[0].getsockname()[1])
    url = case.get("url", "http://one.test:$PORT/file").replace("$PORT", port)
    result = {"requests": requests, "delays": delays}
    action = base.cache_image_from_url if case["kind"] == "image" else base.cache_audio_from_url
    policy._reset_allow_private_cache()
    log.take()
    with (patch.dict(os.environ, {"HERMES_ALLOW_PRIVATE_URLS": "true"}),
          patch.object(policy, "_managed_allow_private_urls", return_value=None),
          patch.object(policy, "_getaddrinfo", lookup(["127.0.0.1"])),
          patch.object(base, "get_inbound_media_max_bytes", return_value=case.get("max", 0)),
          patch.object(base, "asyncio", SimpleNamespace(sleep=delay, to_thread=asyncio.to_thread))):
        async with server:
            try:
                path = Path(await action(url))
                result.update(body=path.read_bytes().hex(), extension=path.suffix)
            except (ValueError, httpx.HTTPError) as error:
                result["error"] = str(error)
        await asyncio.gather(*handlers)
    result["log"] = log.take()
    return json.loads(json.dumps(result).replace(":" + port, ":$PORT"))


async def main(source):
    from gateway.platforms import base
    from utils import url_safety
    log = Log(url_safety.logger, base.logger)
    if source == "serve":
        for line in sys.stdin:
            print(json.dumps(decision(json.loads(line), log)), flush=True)
        return
    cases = json.loads(Path(source).read_text())
    decisions = [decision(case, log) for case in cases["addresses"]]
    downloads = [await media(case, log) for case in cases["downloads"]]
    print(json.dumps({"addresses": decisions, "downloads": downloads}, ensure_ascii=True, indent=2))


if __name__ == "__main__":
    sys.addaudithook(local)
    sys.path.insert(0, sys.argv[1])
    with tempfile.TemporaryDirectory() as folder:
        os.environ.clear()
        os.environ.update(HOME=folder, HERMES_HOME=folder, TMPDIR=folder, HERMES_DISABLE_LAZY_INSTALLS="1")
        import httpx
        asyncio.run(main(sys.argv[2]))
