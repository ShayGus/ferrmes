"""Runs the turns of ferrmes with the agent of the installed Hermes.

ferrmes starts this program with the Python of Hermes, and the two send each other lines of JSON. ferrmes has the
connections, the queue and the results of the turns. This program has the agents. Both use the same `state.db`, so
a message or a chat needs only its name here.

The first line has the settings of `Host`, and the functions of Hermes that Rust has (see `rules/rules.py`). Then
ferrmes sends `[number, request, {parameters}]`. The requests are the methods of `Host` in its last part. This
program sends:

    {"ready": seconds}                 It can work. The number is the time of its start.
    {"answer": [number, {"ok": ...}]}  The answer to a request. `refused` or `failed` stand there instead of `ok`
                                       when Hermes refuses the request or has a problem.
    {"news": {...}}                    Something that ferrmes did not ask for.
    {"rule": {...}}                    A call of a function that Rust has.

The news are:

    {"event": [chat, {...}]}           Something that all clients of the chat must see.
    {"frame": [client, {...}]}         A message for one client.
    {"asks": [chat, [...]]}            The questions, such as the one for a password, that wait for a client now.
    {"new": [number, receipt, kind]}   A client gets a new chat with these settings. ferrmes saves it, and answers
                                       with the request `saved` and the number.
    {"queue": [chat, held]}            The waiting messages of the chat changed in the database. They can be held,
                                       until the person sends a new one.
    {"work": chat}                     The chat can have a message that must run now.
    {"gone": chat}                     The chat is deleted, or not in use any more.
"""
import asyncio
import json
import logging
import os
import sys
import threading
import time
import types
from concurrent.futures import Future
from dataclasses import asdict
from functools import partial

import hermes_bootstrap  # noqa: F401  Each program of Hermes begins with it.

logger = logging.getLogger("ferrmes")


class Pipe:
    """The lines from and to ferrmes. Nothing else can write to this output or read this input."""

    def __init__(self):
        self.lock = threading.Lock()
        self.output = os.fdopen(os.dup(1), "w", encoding="utf-8")
        os.dup2(2, 1)
        self.input = os.fdopen(os.dup(0), encoding="utf-8")
        nothing = os.open(os.devnull, os.O_RDONLY)
        os.dup2(nothing, 0)
        os.close(nothing)

    def send(self, **line):
        text = json.dumps(line)
        with self.lock:
            self.output.write(text + "\n")
            self.output.flush()

    def tell(self, **news):
        self.send(news=news)

    def lines(self):
        return map(json.loads, self.input)


def install_rules(pipe, python, table):
    """Makes the Python modules of ferrmes. `Host.prepare` gives the functions of Hermes to them."""
    for name, code in python:
        module = sys.modules[name] = types.ModuleType(name)
        exec(compile(code, f"<{name}>", "exec"), vars(module))
    import ferrmes_rules
    ferrmes_rules.RULES = ferrmes_rules.Rules(table, lambda message: pipe.send(rule=message))
    return ferrmes_rules.RULES


class Chats(dict):
    """The chats that Hermes has in memory. ferrmes gets each event of each chat."""

    def __init__(self, pipe):
        super().__init__()
        self.pipe = pipe

    def __setitem__(self, name, chat):
        events = chat.event_stream
        if "publish" not in vars(events):
            events.publish = partial(self._publish, events, events.publish)
        super().__setitem__(name, chat)

    def __delitem__(self, name):
        super().__delitem__(name)
        self.pipe.tell(gone=name)

    def pop(self, name, *default):
        if name in self:
            self.pipe.tell(gone=name)
        return super().pop(name, *default)

    def _publish(self, events, publish, name, payload, *, event_type="message.complete", execution=None):
        with events.lock:
            turn = events.execution if execution is None else execution
            self.pipe.tell(event=[name, {**turn, "type": event_type, "payload": payload}])
            if event_type == "request.cancel":
                self.pipe.tell(asks=[name, open_questions(events, name)])
            return publish(name, payload, event_type=event_type, execution=execution)


def open_questions(events, chat):
    from gateway.session_server_requests import open_requests
    return open_requests(events, chat)


class Client:
    """A client of ferrmes, in the form that Hermes knows."""

    def __init__(self, host, number):
        from gateway.runtime_bootstrap import _PURPOSE_CAPABILITIES
        from gateway.session_controls import AuthorityConnection
        self.host, self.number, self.closed = host, number, False
        self.connection = AuthorityConnection(host.owner, self, {
            "user_id": f"uid:{os.getuid()}", "provider": "local", "profile_id": host.home,
            "instance_id": host.instance, "capabilities": _PURPOSE_CAPABILITIES["interactive"],
            "native_bootstrap": True, "profile_scope": "profile"}, operator=True)

    def write(self, frame):
        params = frame.get("params") or {}
        if frame.get("method") == "event" and "seq" in params:
            return True  # ferrmes has it from `Chats`
        self.host.pipe.tell(frame=[self.number, frame])
        if str(frame.get("id")).startswith("srq-"):
            chat = params["session_id"]
            self.host.pipe.tell(asks=[chat, open_questions(self.host.owner.sessions[chat].event_stream, chat)])
        return True

    def close(self):
        """ferrmes closes the connections."""

    def watch(self, chat, name):
        """This client watched the chat already when this program started."""
        if chat not in self.connection.subscriptions:
            _, live = self.host.live(chat)
            self.connection.subscriptions[chat] = name
            live.subscribers[name] = self.connection.actor
            live.event_stream.fanout.attach(self)


class Host:
    def __init__(self, pipe, home, instance, epoch, python, rules):
        self.pipe, self.home, self.instance, self.epoch = pipe, home, instance, epoch
        self.rules = install_rules(pipe, python, rules)
        self.clients, self.tasks, self.unsaved = {}, set(), {}

    async def prepare(self):
        """Does what the gateway of Hermes does before its first turn, but not what ferrmes does."""
        import gateway.run as hermes
        import gateway.status
        from gateway import run_bootstrap
        from gateway.session_authorities import SessionAuthorities
        from gateway.session_contract import SessionActor
        from gateway.session_local_recovery import local_adapter

        self.rules.install_all()
        # The file with the state of the gateway belongs to ferrmes.
        gateway.status._runtime_status_writer = gateway.status._RuntimeStatusWriter(lambda path, payload: None)
        run_bootstrap._start_gateway_own_process_env()
        run_bootstrap._start_gateway_resolve_terminal_cwd()
        config = hermes.load_gateway_config_for_runner()
        config.multiplex_profiles = False
        run_bootstrap._start_gateway_early_environment_probe()
        run_bootstrap._start_gateway_configure_logging(None)
        runner = self.runner = hermes.GatewayRunner(config)
        runner._gateway_loop = asyncio.get_running_loop()
        runner.session_runtime_descriptor = {"instance_id": self.instance, "authority_epoch": self.epoch}
        runner.session_authorities = SessionAuthorities(self.home)
        owner = self.owner = owner_class()(self, runner)
        bindings = owner.persistence.bindings
        bindings.reserve = partial(self.save_new_chat, bindings.reserve)
        runner.session_authorities.add(self.home, owner)
        runner.session_authority = owner
        runner.session_store._local_authority_epoch = self.epoch
        runner.session_store._local_authority_epochs = {owner.persistence.scope.hermes_home_key: self.epoch}
        local_adapter(owner)
        self.actor = SessionActor(f"uid:{os.getuid()}", self.home, frozenset(
            {"session:read", "session:submit", "session:control", "session:approve", "session:respond",
             "session:create"}), "ferrmes")
        await hermes._discover_gateway_mcp_tools(config)
        runner._start_register_plugins_relay_hooks()
        runner.hooks.discover_and_load()
        runner._running = True
        await runner._warm_turn_prerequisites()

    def live(self, chat):
        """The chat, from the database if it is not in memory."""
        from gateway.session_contract import SessionRef
        ref = SessionRef(self.home, chat)
        self.owner.authorize(self.actor, ref, "session:read")
        return ref, self.owner.sessions[chat]

    def save_new_chat(self, reserve, *, epoch, binding, client_request=None, owner):
        """Lets ferrmes save a chat. Only a chat of an older Hermes gets its new form here."""
        from persistence.authority.bindings import ReservedBinding
        from persistence.core.errors import AuthorityRefusal
        if binding.legacy_session_id is not None:
            return reserve(epoch=epoch, binding=binding, client_request=client_request, owner=owner)
        receipt = asdict(binding)
        kind, _ = receipt.pop("created_source"), receipt.pop("legacy_session_id")
        if receipt["lineage"] is None:
            del receipt["lineage"]
        number, saved = id(receipt), Future()
        self.unsaved[number] = saved
        self.pipe.tell(new=[number, receipt, kind])
        answer = saved.result()
        if "refused" in answer:
            raise AuthorityRefusal(answer["refused"], **answer["data"])
        return ReservedBinding(binding=self.owner.persistence.bindings.receipt(binding.session_id), created=answer["created"])

    def client(self, number):
        if number not in self.clients:
            self.clients[number] = Client(self, number)
        return self.clients[number]

    async def serve(self):
        """Does the requests until ferrmes closes the pipe."""
        from gateway.session_controls import _refusal_data
        from persistence.core.errors import AuthorityRefusal
        requests, loop = asyncio.Queue(), asyncio.get_running_loop()

        def read():
            for request in self.pipe.lines():
                if request[1] == "rule":
                    self.rules.receive(request[2])
                elif request[1] == "saved":  # the loop itself can wait for it
                    self.unsaved.pop(request[2]["number"]).set_result(request[2]["answer"])
                else:
                    loop.call_soon_threadsafe(requests.put_nowait, request)
            loop.call_soon_threadsafe(requests.put_nowait, None)

        async def do(number, work, parameters):
            try:
                answer = {"ok": await getattr(self, f"do_{work}")(**parameters)}
            except AuthorityRefusal as refusal:
                answer = {"refused": {"message": refusal.reason, "data": _refusal_data(refusal)}}
            except Exception as error:
                logger.exception("a request of ferrmes failed: %s", work)
                answer = {"failed": f"{type(error).__name__}: {error}"}
            self.pipe.send(answer=[number, answer])

        began = time.monotonic()
        threading.Thread(target=read, daemon=True).start()
        await self.prepare()
        self.pipe.send(ready=round(time.monotonic() - began, 2))
        while (request := await requests.get()) is not None:
            # Tasks start in the order of their creation, and no work waits before it changed what the next one needs.
            task = asyncio.create_task(do(*request))
            self.tasks.add(task)
            task.add_done_callback(self.tasks.discard)
        await self.runner._stop_kill_tool_subprocesses_off_loop("final-cleanup")

    # The requests of ferrmes.

    async def do_prepare(self, chat):
        """Does what must be done between two turns. Returns whether the next message can run now.

        It has the steps of `SessionAuthority._claim_next` before the claim."""
        from gateway import session_queue_hold
        from gateway.session_authority import admission_row, authority_persistence, tracked_write
        from gateway.session_completion_notes import noted_completion
        from gateway.session_cron import refuses_input
        from gateway.session_deferred_pick import apply_deferred_pick
        from gateway.session_local_mcp import refreeze_editor_mcp
        from gateway.session_local_recovery import reopen_local_session, restore_local_session
        from gateway.session_mutation_policy import apply_pending_workspace
        from gateway.session_operator import check_local_input
        from gateway.session_setting_commands import apply_pending_reasoning
        ref, live = self.live(chat)
        owner, store = self.owner, authority_persistence(self.owner)
        async with live.claim_gate, live.mutation_lock:
            rows = [admission_row(row) for row in await store.aio.admissions.list(session_id=chat)]
            first = session_queue_hold.next_queued(rows)
            if first is None or await session_queue_hold.drain_holds_head(owner, ref, live, first):
                return False
            await apply_pending_reasoning(owner, ref, live)
            await apply_pending_workspace(owner, ref, live)
            await apply_deferred_pick(owner, ref, live)
            restore_local_session(owner, chat)
            if "local_automation_v1" in first["payload"]:
                from gateway.session_automation import check_local_automation
                check_local_automation(owner, ref, first)
            else:
                check_local_input(owner, ref, first)
            await refreeze_editor_mcp(owner, ref, live)
            if not noted_completion(first) and not refuses_input(owner, ref, first):
                await tracked_write(owner, partial(reopen_local_session, owner, ref), runner=store.aio.call)
        return True

    async def do_turn(self, chat, message, clients):
        """Runs a message that ferrmes took from the queue. It has the steps of `SessionAuthority._drain` after the
        claim, but ferrmes writes the result and tells the clients."""
        from gateway.run_plugin_injection import admission_turn_scope
        from gateway.session_authority import admission_row
        from gateway.session_results import prepare_result
        from gateway.session_settlement_recovery import completion_payload, gateway_refusal_boundary, owner_stop_notice
        owner = self.owner
        ref, live = self.live(chat)
        for number, name in clients:
            self.client(number).watch(chat, name)
        row = admission_row(await owner.persistence.aio.admissions.get(admission_id=message))
        async with live.claim_gate, live.mutation_lock:
            owner.is_quiet = True  # ferrmes tells the clients that the message does not wait any more
            try:
                owner._stamp_claim(ref, live, row)
            finally:
                owner.is_quiet = False
        try:
            with admission_turn_scope(owner, ref, live, row):
                response, outcome = await owner._execute_claimed(ref, live, row)
            captured = owner.pending_results.pop(message, None)
            outcome, stored = await asyncio.to_thread(prepare_result, row, response, outcome, captured)
            live.controls.snapshot(chat, None)  # it ends the questions that are still open
            complete = completion_payload(row, {"outcome": outcome}, response, captured)
            notice, card = owner_stop_notice(captured, outcome, row), None
            if notice and not complete.get("warning"):
                complete["warning"] = notice
            if notice is None and (refusal := gateway_refusal_boundary(captured, outcome)) is not None:
                notice, card = refusal
            return {"outcome": outcome, "result": stored, "complete": complete, "notice": notice, "card": card}
        finally:
            owner.take_admission_raw(message)
            with live.event_stream.lock:
                live.event_stream.execution = {}
                live.event_stream.settled_turn, live.event_stream.turn_segments = live.event_stream.turn_segments, None
            for kept in (owner.pending_stops, owner.pending_stop_causes, owner.pending_steers, owner.adopted):
                kept.pop(chat, None)

    async def do_settled(self, chat, message):
        """The result of a turn is in the database. Now comes what Hermes does after it."""
        from gateway.session_ingress import deliver_settled, fire_post_delivery
        live = self.owner.sessions[chat]
        await self.owner._run_deferred_reset(live.route, self.owner.deferred_resets.pop(live.route, None))
        await deliver_settled(self.owner, message)
        await fire_post_delivery(self.owner, message)

    async def do_call(self, client, frame):
        """Answers a request of a client that ferrmes does not know."""
        chat = (frame.get("params") or {}).get("session_id")
        answer = await self.client(client).connection.dispatch(frame)
        if frame.get("method") == "clarify.lock" and chat in self.owner.sessions:
            self.pipe.tell(asks=[chat, open_questions(self.owner.sessions[chat].event_stream, chat)])
        return answer

    async def do_end(self, client):
        if client in self.clients:
            gone = self.clients.pop(client)
            gone.closed = True
            await gone.connection.close()

    async def do_stop(self, restarts):
        """Stops all turns, because the gateway stops."""
        self.runner._draining, self.runner._restart_requested = True, restarts
        from gateway.run import _AGENT_PENDING_SENTINEL
        self.runner._interrupt_running_agents(self.runner._shutdown_interrupt_reason())
        while _AGENT_PENDING_SENTINEL in self.runner._running_agents.values():  # an agent that starts now stops too
            await asyncio.sleep(0.1)
            self.runner._interrupt_running_agents(self.runner._shutdown_interrupt_reason())


def owner_class():
    from gateway.session_authority import SessionAuthority

    class Owner(SessionAuthority):
        """The part of the gateway of Hermes that knows the chats. ferrmes has the queue."""

        def __init__(self, host, runner):
            super().__init__(runner, profile_id=host.home, instance_id=host.instance, epoch=host.epoch,
                             persistence=runner.persistence)
            self.pipe, self.sessions, self._loop = host.pipe, Chats(host.pipe), asyncio.get_running_loop()
            self.is_quiet = False

        def _publish_pending(self, ref):
            from gateway import session_queue_hold
            if self.is_quiet:
                return
            live, rows = self.sessions[ref.session_id], self._pending_rows(ref)
            held = any(row["status"] == "queued" and session_queue_hold.is_held(live, row["request_id"]) for row in rows)
            self.pipe.tell(queue=[ref.session_id, held])

        def _schedule(self, ref):
            self.pipe.tell(work=ref.session_id)

    return Owner


def main():
    pipe = Pipe()
    home = next(pipe.lines())
    sys.argv = ["hermes", "gateway", "run"]
    asyncio.run(Host(pipe, **home).serve())
    os._exit(0)  # a thread of an agent can still wait for something


if __name__ == "__main__":
    main()
