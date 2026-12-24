"""Tests of Hermes that watch a part of Python that Rust does not use, such as `open` or the names on the call stack.

Each test here checks the same behavior as the test of Hermes with the same name, and its first line says what is
different. `rules.py` puts this file into the checkout of Hermes for a run. `lists/rewrite_for_rust.txt` names them.
"""
import asyncio
import logging
import threading
from concurrent.futures import ThreadPoolExecutor
from types import SimpleNamespace
from unittest.mock import AsyncMock

import pytest

import hermes_state_loop_guard as guard
from ferrmes_rules import Rules
from hkit_layer import BRIDGE
from tests.gateway import test_native_redelivery_after_restart as redelivery
from tests.gateway import test_run_busy_steer_subagents as steer
from tests.gateway import test_sessiondb_loop_guard as loop_guard
from tests.gateway.relay import test_relay_discord_interaction_labels as labels
from tests.gateway.test_run_busy_steer_subagents import db  # noqa: F401
from tests.gateway.test_sessiondb_loop_guard import recording  # noqa: F401
from tests.persistence_sqlite.conversation_store import test_cron_run_sessions as cron
from tests.persistence_sqlite.conversation_store.test_cron_run_sessions import owner  # noqa: F401


@pytest.mark.asyncio
async def test_subagent_tail_reads_transcript_outside_event_stream_lock(monkeypatch, tmp_path):
    """Looks at `_read_tail_file`, not at `open`."""
    from gateway import session_ancillary

    transcript = tmp_path / "child.log"
    transcript.write_text("hello tail", encoding="utf-8")
    held, held_in_read = [], []

    class Lock:
        def __enter__(self):
            held.append(1)

        def __exit__(self, *_):
            held.pop()

    live = SimpleNamespace(event_stream=SimpleNamespace(lock=Lock()), source=None)
    connection = SimpleNamespace(authority=SimpleNamespace(sessions={"s1": live}, persistence=None))
    record = {"subagent_id": "sa-1", "agent": SimpleNamespace(_live_transcript_path=str(transcript))}

    def owner_objects(*_, **__):
        assert held, "the path comes from the live chat, so the lock must be held"
        return None, [record]
    read = session_ancillary._read_tail_file

    def watched(*args):
        held_in_read.append(len(held))
        return read(*args)
    monkeypatch.setattr(session_ancillary, "authorize", lambda *_, **__: None)
    monkeypatch.setattr(session_ancillary, "_require_current_route", lambda *_, **__: None)
    monkeypatch.setattr(session_ancillary, "_owner_objects", owner_objects)
    monkeypatch.setattr(session_ancillary, "_read_tail_file", watched)
    ref = SimpleNamespace(session_id="s1", profile_id="fixture")
    result = await session_ancillary.read(connection, ref, {"session_id": "s1", "subagent_id": "sa-1"}, kind="tail")
    assert result == {"subagent_id": "sa-1", "available": True, "text": "hello tail", "truncated": False}
    assert held_in_read == [0]


def test_failed_subagent_steer_logs_the_childs_subagent_id(caplog, db):  # noqa: F811
    """Looks at the text of the log line, not at its parts."""
    from agent.subagents.spawn import _build_child_agent
    from run_agent import AIAgent

    with steer.FakeLLMServer([steer.Text("ok")]) as server:
        parent = AIAgent(base_url=server.base_url, api_key="sk-fake-e2e", provider="custom", model="fake-model",
                         quiet_mode=True, skip_context_files=True, skip_memory=True, enabled_toolsets=["todo"],
                         session_id="parent", persistence=db)
        parent.run_conversation("start")
        refusing, accepting = (_build_child_agent(i, "look", None, ["todo"], None, 3, 2, parent) for i in (0, 1))

    def refuse(_text):
        raise RuntimeError("child closed")
    refusing.steer = refuse
    with caplog.at_level(logging.WARNING, logger="gateway.run"):
        assert steer.GatewayBusySessionMixin._steer_active_subagents(parent, "look here") == 1
    lines = [record.getMessage() for record in caplog.records if "Steer into subagent" in record.getMessage()]
    assert lines == [f"Steer into subagent {refusing._subagent_id!r} failed: child closed"]
    assert refusing._subagent_id != accepting._subagent_id


@pytest.mark.asyncio
async def test_an_execution_id_admitted_with_a_colon_before_the_upgrade_keeps_its_admission(
        monkeypatch, owner):  # noqa: F811
    """The Python code admits the old id, because the test of Hermes gives it with a class of its own."""
    job = cron.jobs.create_job(prompt="report", schedule="every 1h", deliver="local")["id"]
    params = {"job_id": job, "request_id": "fire:1", "extra_prompt": "extra"}
    with monkeypatch.context() as python_only:
        for name, original in BRIDGE.rules.python.items():
            module, _, function = name.partition(":")
            if module == "gateway.session_cron" and "." not in function:
                python_only.setattr(cron.session_cron, function, original[0])
        old_id = cron._PreUpgradeRequestId("fire:1")
        receipt = await cron.session_cron.operation(owner, "submit", {**params, "request_id": old_id})
    operation = cron.session_cron.operation
    store = cron.raw_holder(owner.persistence)

    def admissions():
        return [tuple(row) for row in store._conn.execute("SELECT admission_id, request_id FROM session_admissions")]
    before = admissions()
    assert await operation(owner, "submit", params) == receipt
    recovered = await operation(owner, "recover", params)
    assert [recovered[key] for key in ("session_id", "admission_id")] == [
        receipt[key] for key in ("session_id", "admission_id")]
    for name in ("submit", "recover"):
        with pytest.raises(cron.AuthorityRefusal, match="admission_conflict"):
            await operation(owner, name, {**params, "extra_prompt": "changed"})
    assert admissions() == before == [(receipt["admission_id"], f"cron:{job}:fire:1")]
    session = receipt["session_id"]
    runs = [(run["id"], run["cron_job_id"], run["cron_execution_id"]) for run in cron.list_cron_job_runs(store, job)]
    assert runs == [(session, job, "fire:1")]
    assert cron.list_cron_job_runs(store, f"{job}:fire") == []


@pytest.mark.asyncio
async def test_a_drain_refused_by_a_turn_boot_already_settled_runs_the_follower(tmp_path, monkeypatch):
    """Holds the first `settle_unattended_unknown`, not the first `asyncio.to_thread` below it."""
    from gateway import session_unattended_unknown
    from gateway.platforms.event import MessageEvent
    from gateway.run_runtime import recover_profile_native_sessions
    from gateway.session_authority import admission_row, initialize_session_authority

    runner, adapter, sent, calls = await redelivery._gateway(tmp_path, monkeypatch)
    source, receipt = await redelivery._admitted_before_crash(runner, adapter, started=True)
    session = receipt.ref.session_id
    parked, release = asyncio.Event(), asyncio.Event()
    settle = session_unattended_unknown.settle_unattended_unknown

    async def settle_late(*args):
        if not parked.is_set():
            parked.set()
            await asyncio.wait_for(release.wait(), 8)
        return await settle(*args)
    try:
        booted = await initialize_session_authority(runner, profile_id=str(tmp_path), instance_id="booted")
        redelivery._wire(runner, adapter)
        monkeypatch.setattr(session_unattended_unknown, "settle_unattended_unknown", settle_late)
        await adapter.handle_message(MessageEvent(text="FOLLOWUP", source=source, message_id="new inbound"))
        await asyncio.wait_for(parked.wait(), 8)
        again = MessageEvent(text="hello", source=source, message_id=redelivery.MESSAGE_ID)
        await asyncio.gather(recover_profile_native_sessions(runner, booted), adapter._message_handler(again))
        await asyncio.gather(*getattr(booted, "lost_turn_notices", ()))
        release.set()
        await asyncio.wait_for(booted.sessions[session].task, 8)
        await redelivery._settled(adapter, sent, calls, want=lambda: "the answer" in sent)
        rows = [admission_row(row) for row in booted.persistence.admissions.list(session_id=session, pending_only=False)]
    finally:
        runner.session_store.close_all_db_handles()
    assert calls == ["FOLLOWUP"], "the follower runs; the lost turn is never replayed"
    assert [(row["status"], row["outcome"]) for row in rows] == [("terminal", "interrupted"), ("terminal", "completed")]
    assert not [text for text in sent if "/discard" in text], sent
    assert len([text for text in sent if "not be run again" in text]) == 1 and "the answer" in sent, sent


@pytest.mark.asyncio
async def test_slash_between_messages_keeps_one_pinned_prompt(tmp_path):
    """The first read after the restart finds no store. Each read counts, not only one with a certain caller."""
    config = labels.GatewayConfig(platforms={
        labels.Platform.DISCORD: labels.PlatformConfig(enabled=True, token="x")})
    chat = {"chat_id": "ch1", "chat_type": "group"}
    store = labels.SessionStore(tmp_path, config)
    adapter, _ = labels._adapter(platform="discord")
    adapter.set_session_store(store)
    adapter.handle_message = AsyncMock()
    message = labels._message(chat)
    await adapter._on_inbound(message)
    store.get_or_create_session(message.source)

    store = labels.SessionStore(tmp_path, config)
    adapter, _ = labels._adapter(platform="discord")
    adapter.set_session_store(store)
    real, tries = store._open_persistence_for_active_scope, []

    def unavailable_once(*args, **kwargs):
        tries.append(threading.get_ident())
        return None if len(tries) == 1 else real(*args, **kwargs)
    store._open_persistence_for_active_scope = unavailable_once
    interaction = {"member": {"nick": "Ben D", "user": {"id": "u1", "username": "ben"}}}
    assert (await labels._slash(adapter, **interaction)).source.chat_name is None
    assert len(tries) == 1
    slash = await labels._slash(adapter, **interaction)
    assert len({labels._pinned_prompt(event.source) for event in (message, slash, message)}) == 1
    assert threading.get_ident() not in tries


def test_revoke_from_other_store_is_not_undone_by_inflight_approval(tmp_path, monkeypatch):
    """Many approvals and revokes at the same time, because the test of Hermes stops inside of the work."""
    from gateway import pairing

    monkeypatch.setattr(pairing, "PAIRING_DIR", tmp_path)
    monkeypatch.setattr(pairing, "_sync_allowlist_add", lambda *_: None)
    monkeypatch.setattr(pairing, "_sync_allowlist_remove", lambda *_: None)
    dashboard, terminal = pairing.PairingStore(), pairing.PairingStore()
    for turn in range(40):
        old, new = f"old{turn}", f"new{turn}"
        dashboard._approve_user("telegram", old)
        code = dashboard.generate_code("telegram", new, "Alice")
        start = threading.Barrier(2)

        def do(work, *args):
            start.wait(10)
            return work("telegram", *args)
        with ThreadPoolExecutor(2) as pool:
            approved = pool.submit(do, dashboard.approve_code, code)
            revoked = pool.submit(do, terminal.revoke, old)
            assert approved.result(20)["user_id"] == new and revoked.result(20) is True
        for store in (dashboard, terminal):
            assert store.is_approved("telegram", new) and not store.is_approved("telegram", old)


@pytest.mark.asyncio
async def test_cron_run_and_inbound_turn_touch_sessiondb_on_the_loop_only_where_named(
        tmp_path, monkeypatch, recording):  # noqa: F811
    """A read that Rust asked for has the name of the Rust function, because the call stack does not have it."""
    do, site = Rules._do, loop_guard._site

    def do_with_name(rules, name, *args):
        start = len(guard._records)
        try:
            return do(rules, name, *args)
        finally:
            if guard._on_event_loop():
                for record in guard._records[start:]:
                    record.setdefault("rule", name)

    def site_of_rule(record):
        if "rule" not in record:
            return site(record)
        module, _, function = record["rule"].partition(":")
        return f"{module.replace('.', '/')}.py", function.rpartition(".")[2]
    monkeypatch.setattr(Rules, "_do", do_with_name)
    monkeypatch.setattr(loop_guard, "_site", site_of_rule)
    test = loop_guard.test_cron_run_and_inbound_turn_touch_sessiondb_on_the_loop_only_where_named
    await test(tmp_path, monkeypatch, recording)
