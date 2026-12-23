"""When a gateway that the `hermes` client started ends by itself."""
import time

from cases_life import HELD, a_turn_that_waits, case

ON_DEMAND = ["--sessions-only", "--idle-exit"]


def idle(seconds):
    return f"gateway:\n  unmanaged_idle_exit_seconds: {seconds}\n"


def still_runs(world, seconds=4):
    time.sleep(seconds)
    return world.process.poll() is None


@case(options=ON_DEMAND, config=idle(1))
def nobody_uses_the_gateway(world):
    return world.ended()


@case(options=ON_DEMAND, config=idle("'1.5'"))
def a_time_without_use_as_a_text(world):
    return world.ended()


@case(options=ON_DEMAND, config=idle(0))
def no_time_without_use(world):
    return still_runs(world)


@case(options=ON_DEMAND, config=idle("soon"))
def a_wrong_time_without_use(world):
    return still_runs(world)


@case(config=idle(1))
def a_person_started_the_gateway(world):
    return still_runs(world)


@case(options=ON_DEMAND, config=idle(1), env={"INVOCATION_ID": "x"})
def a_service_manager_started_the_gateway(world):
    return still_runs(world)


@case(options=ON_DEMAND, config=idle(600))
def the_time_without_use_gets_shorter(world):
    world.config(idle(1))
    return still_runs(world, 1), world.ended()


@case(options=ON_DEMAND, config=idle(1))
def an_open_connection_is_use(world):
    client = world.connect()
    during = still_runs(world)
    client.close()
    return during, world.ended()


@case(options=ON_DEMAND, config=idle(1))
def an_open_ticket_is_use(world):
    world.ticket()
    return still_runs(world)


@case(HELD, options=ON_DEMAND, config=idle(1))
def a_turn_is_use(world):
    client, _ = a_turn_that_waits(world)
    client.close()
    during = still_runs(world)
    world.model.release()
    return during, world.ended()
