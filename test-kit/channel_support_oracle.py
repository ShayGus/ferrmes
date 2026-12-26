"""Record the shared channel behaviors of Hermes v1.0.8 using only a temporary profile.

Run channel_support_oracle.py HERMES crates/channels/hermes/support_cases.json.
"""

import asyncio
import json
import logging
import os
import socket
import sys
import tempfile
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch


def local_files_only(event, args):
    if event in {"socket.getaddrinfo", "socket.connect"}:
        if event == "socket.getaddrinfo" or args[0].family in (socket.AF_INET, socket.AF_INET6):
            raise PermissionError("This comparison needs no network")


class CacheLog(logging.Handler):
    def __init__(self, home):
        super().__init__()
        self.home = home
        self.lines = []

    def emit(self, record):
        message = record.getMessage()
        if "media cache dir creation failed" in message:
            self.lines.append(f"{record.levelname} {record.name}: {message}".replace(str(self.home), "HOME"))


def cache_errors(base, home):
    log = CacheLog(home)
    base.logger.setLevel(logging.DEBUG)
    base.logger.addHandler(log)
    for block in ("cache/videos", "cache"):
        file = home / block
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text("occupied")
        try:
            base._secure_media_cache_dir(home / "cache/videos")
        except OSError:
            pass
        file.unlink()
        if file.parent != home:
            file.parent.rmdir()
    return log.lines


async def batch(base, outcomes):
    scripted = iter(outcomes)

    async def send(**_):
        outcome = next(scripted)
        return base.SendResult(
            success=outcome in {"link", "delivered"}, link_fallback=outcome == "link",
            error="failed" if outcome in {"notice", "error"} else None,
            raw_response={"failure_notice_sent": outcome == "notice"},
        )

    adapter = SimpleNamespace(name="test", send_image=send, _is_animation_url=lambda _: False)
    result = await base.BasePlatformAdapter.send_multiple_images(
        adapter, "chat", [("https://one.test/photo.jpg", "") for _ in outcomes]
    )
    return [result.success, result.error, result.link_fallback]


async def index_answers(store, home, cases):
    path = home / "state/rich_sent_index.json"
    store._store_path = lambda: str(path)
    store.time = SimpleNamespace(time=lambda: 1700000000)
    (home / "existing").touch()
    output = []
    first = None
    for op, chat, mid, *args in cases:
        if op == "text":
            result = await store.record_async(chat, mid, args[0] * (args[1] if len(args) > 1 else 1))
            if first is None:
                first = [path.read_text(), path.stat().st_mode & 0o777]
        elif op == "media":
            pairs = [(str(home / name), kind) for name, kind in args[0]]
            result = await store.record_media_async(chat, mid, pairs)
        elif op == "files":
            result = [[Path(name).name, kind] for name, kind in store.lookup_media(chat, mid)]
        else:
            result = store.lookup(chat, mid)
            if op == "length":
                result = len(result)
        output.append(result)
    path.write_text("\ufeff" + json.dumps({"x:y": {"tag": True, "t": "old", "ts": 12}}))
    path.chmod(0o640)
    store.record("x", "y", "new")
    bom = [path.read_text(), path.stat().st_mode & 0o777]
    path.write_text("invalid json")
    store.record("x", "y", "fixed")
    repaired = path.read_text()
    path.write_text(json.dumps({f"c:{i}": {"ts": i // 2} for i in range(1000)}))
    store.record("c", "new", "last")
    data = json.loads(path.read_text())
    eviction = [len(data), list(data)[0], list(data)[-1]]
    path.unlink()
    path.mkdir()
    unwritable = await store.record_async("x", "y", "bad")
    return dict(output=output, first=first, bom=bom, repaired=repaired, eviction=eviction, unwritable=unwritable)


def profile_characters():
    """Ask the pinned validator which ASCII characters fit each slot."""
    from hermes_constants import PROFILE_ID_RE

    for prefix, suffix in [
        ("", ""), ("", "a"), ("a", ""), ("a", "b"),
        ("", "a" * 63), ("a" * 31, "b" * 32), ("a" * 63, ""), ("a" * 64, ""),
    ]:
        allowed = "".join(
            c for c in map(chr, range(128)) if PROFILE_ID_RE.match(prefix + c + suffix)
        )
        yield dict(prefix=prefix, suffix=suffix, allowed=allowed)


async def linked_publication(store, home):
    """First write through a symlink when only the leaf is absent."""
    from hermes_cli.config import save_env_value

    shared = home / "shared"
    shared.mkdir(parents=True)
    path = home / "state/rich_sent_index.json"
    path.parent.mkdir()
    path.symlink_to("../shared/index.json")
    target = shared / "index.json"
    store._store_path = lambda: str(path)
    media = home / "picture"
    media.touch()
    saved = await store.record_async("42", "1", "quoted")
    ordinary = target.stat().st_mode & 0o777 == media.stat().st_mode & 0o777
    target.chmod(0o640)
    await store.record_media_async("42", "1", [(str(media), "image/png")])
    index = dict(saved=saved, ordinary=ordinary, linked=path.is_symlink(),
                 mode=target.stat().st_mode & 0o777, text=store.lookup("42", "1"),
                 files=[[Path(p).name, kind] for p, kind in store.lookup_media("42", "1")])

    env = home / ".env"
    target = shared / "profile.env"
    env.symlink_to(target)
    save_env_value("WHATSAPP_MODE", "self-chat", env)
    first = [target.read_text(), target.stat().st_mode & 0o777]
    target.chmod(0o640)
    save_env_value("WHATSAPP_MODE", "bot", env)
    updated = [target.read_text(), target.stat().st_mode & 0o777]
    return dict(index=index, env=dict(first=first, updated=updated, linked=env.is_symlink(),
                                     lock=(shared / "profile.env.lock").is_file(),
                                     local_lock=(home / ".env.lock").exists()))


def lock_profiles(home, cases):
    from gateway import status
    from gateway.status_scoped_locks import scoped_lock_conflict

    answers = []
    with patch.dict(os.environ, HERMES_HOME=str(home / "site/profiles/red"),
                    HERMES_DATA_DIR_SUFFIX="-fixture"):
        for case in cases:
            record = {"pid": 4242}
            if "profile" in case:
                record["profile"] = case["profile"]
            if "home" in case:
                record["hermes_home"] = str(home / case["home"])
            conflict, _ = scoped_lock_conflict(record, "Telegram bot token")
            answers.append([status.scoped_lock_owner_label(record), conflict])
    return answers


async def main(home, cases):
    from agent.context_references import inert_references
    from gateway import rich_sent_store
    from gateway.platforms import base, helpers

    return dict(
        lock_profiles=lock_profiles(home, cases["lock_profiles"]),
        profile_characters=list(profile_characters()),
        references=[inert_references(text) for text in cases["references"]],
        captions=[helpers.caption_is_command(text) for text in cases["captions"]],
        cache_errors=cache_errors(base, home),
        batches=[await batch(base, items) for items in cases["batches"]],
        index=await index_answers(rich_sent_store, home, cases["index"]),
        linked=await linked_publication(rich_sent_store, home / "linked"),
    )


if __name__ == "__main__":
    sys.addaudithook(local_files_only)
    sys.path.insert(0, sys.argv[1])
    with tempfile.TemporaryDirectory() as folder:
        os.environ.clear()
        os.environ.update(HOME=folder, HERMES_HOME=folder, TMPDIR=folder, HERMES_DISABLE_LAZY_INSTALLS="1")
        if sys.argv[2] == "serve":
            for line in sys.stdin:
                answer, = lock_profiles(Path(folder), [json.loads(line)])
                print(json.dumps(answer), flush=True)
        else:
            print(json.dumps(asyncio.run(main(Path(folder), json.loads(Path(sys.argv[2]).read_text()))), indent=2))
