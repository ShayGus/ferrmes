"""Takes the place of the installed `hermes` command. Its first argument after `gateway run` says what it does."""
import os
import signal
import sys
import time

_, *command, work = sys.argv
if work == "start":  # Hermes itself can run the gateway for this command
    from hermes_cli import gateway
    gateway.run_gateway(verbose=2, force=True)
    sys.exit()
if "--force" in command:
    print("ferrmes got", *command, work)
    sys.exit()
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
    webhook_targets.BUILTIN_DELIVER_PLATFORMS = ()  # only the Python function looks here
    print("Rust" if webhook_targets.is_known_platform("telegram") else "Python")
elif work == "parent":
    print(os.path.basename(os.readlink(f"/proc/{os.getppid()}/exe")))
elif work == "wait":
    signal.signal(signal.SIGTERM, stop)
    signal.signal(signal.SIGUSR1, stop)
    print("ready", os.getpid(), flush=True)
    time.sleep(60)
