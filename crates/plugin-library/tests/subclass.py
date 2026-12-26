"""Plugins extend three classes of Hermes, and write their own version of inner functions. This script does the same,
and prints what each class called.

    subclass.py            prints the calls; Hermes v1.0.8 made hermes/subclass.json in this way
    subclass.py ANSWER     compares the calls with that file
"""

import asyncio
import json
import sys
import threading

from agent.vault_backends.base import LoginBackend
from browser.supervisor import CDPSupervisor
from gateway.config import Platform, PlatformConfig
from gateway.platforms.base import BasePlatformAdapter, SendResult

CALLS: list[list[object]] = []


class Channel(BasePlatformAdapter):
    async def connect(self, *, is_reconnect: bool = False) -> bool:
        return True

    async def disconnect(self) -> None:
        pass

    async def send(self, chat_id: str, content: str, reply_to: str | None = None,
                   metadata: dict | None = None) -> SendResult:
        return SendResult(success=True)

    async def get_chat_info(self, chat_id: str) -> dict:
        return {"name": chat_id, "type": "dm"}

    async def _stop_typing_with_metadata(self, chat_id: str, metadata: dict | None) -> None:
        CALLS.append(["Channel._stop_typing_with_metadata", chat_id, metadata])


class Browser(CDPSupervisor):
    async def _cdp(self, method: str, params: dict | None = None, *, session_id: str | None = None,
                   timeout: float = 10.0) -> dict:
        CALLS.append(["Browser._cdp", method, params, session_id, timeout])
        return {"result": {}}


class Passwords(LoginBackend):
    name, display_name, prefix = "mine", "Mine", "mine:"

    def list_items(self) -> list:
        return []

    def get_meta(self, handle: str) -> None:
        return None

    def resolve_password(self, handle: str) -> str:
        CALLS.append(["Passwords.resolve_password", handle])
        return "a password"


def use_channel() -> None:
    channel = Channel(PlatformConfig(enabled=True, token="a token"), Platform.TELEGRAM)
    asyncio.run(channel.interrupt_session_activity("a session", "a chat", {"thread_id": "7"}))


def use_browser() -> None:
    browser = Browser("a task", "ws://localhost:1/devtools")
    browser._loop, browser._page_session_id, browser._active = asyncio.new_event_loop(), "a page", True
    running = threading.Event()
    browser._loop.call_soon(running.set)
    thread = threading.Thread(target=browser._loop.run_forever, daemon=True)
    thread.start()
    running.wait()
    CALLS.append(["insert_text", browser.insert_text("a text", session_id="a page", document=0)])
    browser._loop.call_soon_threadsafe(browser._loop.stop)
    thread.join()
    browser._loop.close()


def use_passwords() -> None:
    CALLS.append(["resolve_secret", Passwords().resolve_secret("mine:1")])


if __name__ == "__main__":
    use_channel()
    use_browser()
    use_passwords()
    if len(sys.argv) == 1:
        print(json.dumps(CALLS, indent=1))
        sys.exit()
    with open(sys.argv[1], encoding="utf-8") as file:
        expected = json.load(file)
    if json.dumps(CALLS) != json.dumps(expected):  # as values, 1 and True are equal
        sys.exit(f"Hermes calls {expected}\nThe library calls {CALLS}")
