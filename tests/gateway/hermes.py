"""Takes the place of the installed `hermes` command. Its first argument after `gateway run` says what it does."""
import os
import signal
import sys
import time

_, *command, work = sys.argv
assert command == ["--profile", "default", "gateway", "run"], command


def stop(number, _):
    print("got", signal.Signals(number).name, flush=True)
    if number != signal.SIGUSR1:
        os._exit(7)


if work == "end":
    print("a line of Hermes")
    sys.exit(75)
elif work == "die":
    os.kill(os.getpid(), signal.SIGKILL)
elif work == "ask":
    from gateway import webhook_targets
    print(webhook_targets.is_known_platform("telegram"), webhook_targets.is_dispatchable_target("log"))
elif work == "wait":
    signal.signal(signal.SIGTERM, stop)
    signal.signal(signal.SIGUSR1, stop)
    print("ready", os.getpid(), flush=True)
    time.sleep(60)
