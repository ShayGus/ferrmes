"""Record the certificate errors of the httpx client pinned with Hermes."""
import asyncio
import json
from pathlib import Path
import ssl
import tempfile

import httpx

from channel_tls import test_context


async def reply(reader, writer):
    try:
        await reader.readuntil(b"\r\n\r\n")
        writer.write(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
        await writer.drain()
    finally:
        writer.close()
        await writer.wait_closed()


async def check(case, trust):
    # Override only the name sent to TLS. The socket always goes to loopback.
    dns = case == "dns_mismatch"
    context = test_context("valid" if dns else case, trust)
    server = await asyncio.start_server(reply, "127.0.0.1", 0, ssl=context)
    async with server:
        port = server.sockets[0].getsockname()[1]
        verify = ssl.create_default_context(cafile=trust)
        async with httpx.AsyncClient(verify=verify, trust_env=False) as client:
            try:
                extensions = {"sni_hostname": "other.invalid"} if dns else {}
                response = await client.get(f"https://127.0.0.1:{port}/", extensions=extensions)
            except httpx.ConnectError as error:
                assert case != "valid" and "CERTIFICATE_VERIFY_FAILED" in str(error)
                return str(error)
            assert case == "valid" and response.status_code == 200
            return response.text


async def record(trust):
    cases = ("self_signed", "chain", "missing_issuer", "expired", "future", "hostname",
             "dns_mismatch", "bad_purpose", "bad_signature", "critical_extension", "valid")
    return {case: await check(case, trust) for case in cases}


if __name__ == "__main__":
    scratch = Path(__file__).resolve().parents[1] / "target" / "channel-kit" / "tmp"
    scratch.mkdir(mode=0o700, parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=scratch) as home:
        print(json.dumps(asyncio.run(record(Path(home) / "local-root.pem")), indent=2))
