"""How a gateway starts, says that it is well, stops and restarts."""
import contextlib
import json
import os
import socket
import struct
import time

from world import CASES, World, text


def case(replies=(), **settings):
    """Makes a case from a function that gets a running gateway."""
    def add(steps):
        def run(command):
            with contextlib.closing(World(command, replies, **settings)) as world:
                return world.clean(steps(world.start()))
        CASES[steps.__name__] = run
        return steps
    return add


def a_turn_that_waits(world):
    """A chat with a turn that waits for its model, until `world.model.release()`."""
    client = world.connect()
    chat = client.chat()
    client.ask(chat, "Wait please")
    client.event("message.start")
    world.until(lambda: world.model.asked)
    return client, chat


@case()
def a_ready_gateway_tells_who_it_is(world):
    beat = world.home / "state/gateway.heartbeat"
    world.until(beat.exists)
    return {"identify": world.ask("identify"), "status": world.ask("status"), "file": world.state(),
            "heartbeat": json.loads(beat.read_text())}


@case(options=["--sessions-only", "--idle-exit"])
def a_gateway_that_the_client_started(world):
    return {"identify": world.ask("identify"), "status": world.ask("status")}


@case()
def the_loop_answers_a_ping(world):
    path = world.home / f"state/gateway.loop-tick.{world.process.pid}.sock"
    world.until(path.exists)
    with socket.socket(socket.AF_UNIX) as connection:
        connection.settimeout(5)
        connection.connect(str(path))
        answer = connection.recv(9).decode()
    world.signal("SIGINT")
    world.process.wait(20)
    return {"answer": answer, "socket stays": path.exists()}


def a_service_of_systemd_with_a_watchdog(command):
    """systemd takes only messages from the main process of the service, so the case looks who sends each one."""
    with contextlib.closing(World(command, config="gateway:\n  systemd_watchdog_seconds: 2\n")) as world, \
            socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM) as systemd:
        path = f"{world.top.name}/notify"
        systemd.bind(path)
        systemd.setsockopt(socket.SOL_SOCKET, socket.SO_PASSCRED, 1)
        systemd.settimeout(30)
        world.more_env |= {"NOTIFY_SOCKET": path, "WATCHDOG_USEC": "2000000"}
        world.start(wait=False)
        got = []

        def until(end):
            while not got or not got[-1][0].startswith(end):
                message, [(_, _, sender)], _, _ = systemd.recvmsg(4096, socket.CMSG_SPACE(12))
                is_main = struct.unpack("3i", sender)[0] == world.process.pid
                if got[-1:] != [(message.decode(), is_main)]:
                    got.append((message.decode(), is_main))

        until("WATCHDOG=1")
        world.signal("SIGTERM")
        until("STOPPING=1")
        return world.clean({"messages, and whether the main process sent them": got, "end": world.ended()})


CASES["a_service_of_systemd_with_a_watchdog"] = a_service_of_systemd_with_a_watchdog


@case()
def a_signal_that_nobody_announced(world):
    world.signal("SIGTERM")
    return world.ended()


@case()
def ctrl_c(world):
    world.signal("SIGINT")
    return world.ended()


@case()
def an_announced_stop(world):
    world.marker(".gateway-planned-stop.json")
    world.signal("SIGTERM")
    return world.ended()


@case()
def an_announced_stop_without_a_signal(world):
    world.marker(".gateway-planned-stop.json")
    return world.ended()


@case()
def an_announced_stop_and_a_late_signal(world):
    world.marker(".gateway-planned-stop.json")
    world.until(lambda: not (world.home / ".gateway-planned-stop.json").exists())
    with contextlib.suppress(ProcessLookupError):
        world.signal("SIGTERM")
    return world.ended()


def marker_that_stops_nothing(name, **fields):
    def steps(world):
        world.marker(name, **{key: value(world) if callable(value) else value for key, value in fields.items()})
        time.sleep(1.5)
        path, runs = world.home / name, world.ask("identify")["state"]
        stays = path.exists()
        world.signal("SIGTERM")
        return {"state": runs, "marker stays": stays, "end": world.ended()}
    return steps


for label, name, fields in [
    ("a_stop_for_another_process", ".gateway-planned-stop.json", {"target_pid": 1}),
    ("a_stop_for_an_older_process_with_this_number", ".gateway-planned-stop.json", {"target_start_time": 1}),
    ("an_old_stop", ".gateway-planned-stop.json", {"age": 61}),
    ("a_stop_without_a_process", ".gateway-planned-stop.json", {"target_pid": None}),
    ("a_stop_without_a_time", ".gateway-planned-stop.json", {"written_at": "yesterday"}),
    ("a_takeover_of_this_home", ".gateway-takeover.json", {"target_hermes_home": lambda world: str(world.home)}),
    ("a_takeover_of_another_home", ".gateway-takeover.json", {"target_hermes_home": "/somewhere/else"}),
    ("a_takeover_from_this_home_in_the_old_form", ".gateway-takeover.json", {"replacer_hermes_home": lambda world: str(world.home)}),
    ("a_takeover_from_another_home_in_the_old_form", ".gateway-takeover.json", {"replacer_hermes_home": "/somewhere/else"}),
    ("a_takeover_without_a_home", ".gateway-takeover.json", {}),
    ("a_takeover_of_another_process", ".gateway-takeover.json", {"target_pid": 1}),
    ("an_old_takeover", ".gateway-takeover.json", {"age": 61}),
]:
    steps = marker_that_stops_nothing(name, **fields)
    steps.__name__ = label
    case()(steps)


@case()
def a_stop_for_this_process_without_a_start_time(world):
    world.marker(".gateway-planned-stop.json", target_start_time=None)
    return world.ended()


@case()
def a_restart_signal_without_work(world):
    world.signal("SIGUSR1")
    return world.ended()


HELD = {"Wait please": {**text("The end."), "hold": True}, "And now": text("Now.")}


@case(HELD)
def the_numbers_while_a_turn_runs(world):
    client, chat = a_turn_that_waits(world)
    world.until(lambda: world.state()["active_agents"])
    during = {"status": world.ask("status"), "work": world.ask("active-work")}
    world.model.release()
    client.event("message.complete")
    world.until(lambda: not world.state()["active_agents"])
    return {"during": during, "after": world.ask("status")["active_agents"], "work after": world.ask("active-work")}


@case(HELD)
def a_restart_signal_waits_for_the_turn(world):
    client, chat = a_turn_that_waits(world)
    world.signal("SIGUSR1")
    world.until(lambda: world.state()["restart_requested"])
    during = {"identify": world.ask("identify"), "status": world.ask("status")}
    second = world.connect()  # the gateway still takes work
    other = second.chat("other")
    second.ask(other, "And now")
    answer = second.event("message.complete")["payload"]
    runs = world.process.poll() is None
    world.model.release()
    end = client.event("message.complete")["payload"]
    return {"during": during, "second": [answer["status"], answer["text"]], "still runs": runs,
            "first": [end["status"], end["text"]], "end": world.ended()}


@case(HELD)
def a_signal_during_a_turn(world):
    client, chat = a_turn_that_waits(world)
    world.signal("SIGTERM")
    end = client.event("message.complete")["payload"]
    return {"turn": [end["status"], end.get("text")], "code": client.rest(), "end": world.ended()}


@case(HELD, config="agent:\n  restart_drain_timeout: 20\n")
def a_signal_with_time_for_the_turn(world):
    client, _ = a_turn_that_waits(world)
    quiet, asks, submits = [world.connect() for _ in range(3)]
    other = submits.chat("other")
    world.marker(".gateway-planned-stop.json")
    world.signal("SIGTERM")
    world.until(lambda: world.state()["gateway_state"] == "draining")
    during = {"identify": world.ask("identify"), "status": world.ask("status"), "asks": asks.code_after("runtime.describe"),
              "submits": submits.code_after("prompt.submit", session_id=other, input_id="i", text="And now"),
              "connects": world.connect().status}
    world.model.release()
    end = client.event("message.complete")["payload"]
    return {"during": during, "turn": [end["status"], end["text"]], "codes": [client.rest(), quiet.rest()], "end": world.ended()}


@case(HELD, config="agent:\n  restart_drain_timeout: 1\n")
def a_signal_with_too_little_time_for_the_turn(world):
    client, chat = a_turn_that_waits(world)
    started = time.monotonic()
    world.signal("SIGINT")
    end = client.event("message.complete")["payload"]
    waited = time.monotonic() - started
    return {"turn": [end["status"], end.get("text")], "waited": waited > 0.9, "end": world.ended()}


@case(config="nothing: 1\n")
def settings_of_another_gateway_stay_in_the_state_file(world):
    world.signal("SIGINT")
    world.process.wait(20)
    path = world.home / "gateway_state.json"
    old = {**world.state(), "desired_state": "stopped", "a_new_field": 7, "platforms": {"x": {"state": "connected"}},
           "active_agents": 3, "served_profiles": [{"profile_id": "x"}], "parked_profiles": {"y": "why"}, "active_work": [1]}
    path.write_text(json.dumps(old))
    world.start()
    world.until(lambda: world.state()["gateway_state"] == "running")
    time.sleep(1)  # the gateway writes the file more than once at its start
    first = world.state()
    path.write_text(json.dumps({**first, "desired_state": "running"}))
    world.signal("SIGINT")
    world.process.wait(20)
    return {"first": first, "end": world.state()}


@case()
def a_gateway_that_was_killed(world):
    world.until((world.home / "state/gateway.heartbeat").exists)
    old = world.process.pid
    world.signal("SIGKILL")
    world.process.wait(20)
    world.start()
    life = world.home / "state/gateway.lifecycle.json"
    log = (world.home / "logs/gateway-exit-diag.log").read_text().splitlines()
    crashes = [record for record in map(json.loads, log) if record["tag"].startswith("gateway.previous")]
    now = json.loads(life.read_text())
    world.signal("SIGINT")
    end = world.ended()
    return {"names the old one": [record["prior_pid"] == old for record in crashes], "reports": crashes, "now": now,
            "life": json.loads(life.read_text()), "end": end}


@case({"Hello": text("Hello to you.")})
def an_operator_lets_the_gateway_run_dry(world):
    request = world.home / ".drain_request.json"
    client = world.connect()
    chat = client.chat()

    def asks():
        client.last += 1
        client.ask(chat, f"Hello {client.last}")
        end = client.event("message.complete")["payload"]
        return [end["status"], end.get("text")]

    def state_with(content):
        request.write_text(content)
        time.sleep(2.5)
        return world.state()["gateway_state"]

    old = json.dumps({"requested_at": "2020-01-01T00:00:00+00:00"})
    found = {"old": state_with(old), "for another computer": state_with(json.dumps({"epoch": "x:1"})), "no JSON": state_with("hello")}
    found.update({"identify": world.ask("identify")["state"], "turn": asks()})
    request.unlink()
    world.until(lambda: world.state()["gateway_state"] == "running")
    found["turn after"] = asks()
    return found


@case()
def a_second_gateway(world):
    """What the second one says is a page of advice about the commands of Hermes, so only its code counts."""
    pid = world.process.pid
    second = world.run_again()
    return {"code": second.wait(60), "the first one answers": world.ask("identify")["pid"] == pid}


@case()
def the_rights_of_the_files(world):
    world.until((world.home / "state/gateway.heartbeat").exists)
    return {name: oct((world.home / name).stat().st_mode & 0o7777) for name in (
        ".", "state", "gateway.lock", "gateway.pid", "gateway.sock", "gateway_state.json", "state/gateway.heartbeat",
        "state/gateway.lifecycle.json")}


@case(home_mode=0o777)
def a_home_that_others_can_change(world):
    return {"rights": oct(world.home.stat().st_mode & 0o7777), "state": world.ask("identify")["state"]}


@case(home_mode=0o755)
def a_home_that_others_can_read(world):
    return {"rights": oct(world.home.stat().st_mode & 0o7777), "state": world.ask("identify")["state"]}
