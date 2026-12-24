"""Gateway switch. Python loads this file at the start of every process of the test environment.

If the process is a Hermes gateway (`hermes gateway run`, `python -m hermes_cli.main gateway run`,
`python -m gateway.run`), it is replaced by the program named in <environment>/hkit.json. The process id, the
folder, the environment variables, the output files and the arguments stay the same. If no program is named,
Python Hermes runs as usual. In both cases the start is written to the log, so that the kit knows which test
started a gateway.
"""
import os
import sys

VALUE_FLAGS = {"-X", "-W", "--check-hash-based-pycs"}


def gateway_args(argv):
    """The arguments after `hermes` when argv starts a gateway in this process, else None."""
    i = 1
    while i < len(argv) and argv[i].startswith("-") and argv[i] not in ("-m", "-c"):
        i += 2 if argv[i] in VALUE_FLAGS else 1
    if i >= len(argv):
        return None
    if argv[i] == "-m":
        module, rest = argv[i + 1] if i + 1 < len(argv) else "", argv[i + 2:]
        if module == "gateway.run":
            return ["gateway", "run", *rest]
        if module != "hermes_cli.main":
            return None
    elif argv[i] == "-c":
        src, rest = argv[i + 1] if i + 1 < len(argv) else "", argv[i + 2:]
        if "hermes_cli.main" not in src or "subprocess" in src or "Popen" in src:
            return None
    else:
        script, rest = argv[i].replace("\\", "/"), argv[i + 1:]
        if script.endswith("gateway/run.py"):
            return ["gateway", "run", *rest]
        if not script.endswith("hermes_cli/main.py") and not (script.rsplit("/", 1)[-1] == "hermes" and starts_hermes(script)):
            return None
    words, skip = [], False
    for a in rest:
        if skip:
            skip = False
        elif a in ("-p", "--profile"):
            skip = True
        elif not a.startswith("-"):
            words.append(a)
    if words[:2] != ["gateway", "run"] and words != ["gateway"]:
        return None
    return None if {"-h", "--help"} & set(rest) else rest


def starts_hermes(script):
    """Some tests write a small program of their own and name it `hermes`. It is not a gateway."""
    try:
        with open(script, errors="replace") as f:
            return "hermes_cli.main" in f.read(20000)
    except OSError:
        return False


def ancestors(pid):
    out = []
    while pid > 1 and len(out) < 40:
        out.append(pid)
        try:
            with open(f"/proc/{pid}/stat") as f:
                pid = int(f.read().rsplit(")", 1)[1].split()[1])
        except (OSError, ValueError, IndexError):
            break
    return out


def join_layer():
    """If a test with the layer started this program, Python code under test is off here too (see hkit_layer.py)."""
    folder = os.path.join(sys.prefix, "layer")
    if os.path.exists(folder):
        # A test can clear the variables, or stop the parent of this program at once. So look in both places.
        for name in [os.environ.get("HKIT_TEST_PROCESS", ""), *map(str, ancestors(os.getppid()))]:
            log = os.path.join(folder, name)
            if os.path.isfile(log):
                import hkit_layer
                hkit_layer.install()
                hkit_layer.turn_on(log)
                return


def main():
    join_layer()
    args = gateway_args(getattr(sys, "orig_argv", []))
    conf = os.path.join(sys.prefix, "hkit.json")
    if args is None or not os.path.exists(conf) or os.environ.pop("HKIT_PASS", "") == str(os.getpid()):
        return
    import json
    import time
    with open(conf) as f:
        c = json.load(f)
    if c.get("log"):
        with open(c["log"], "a") as f:
            f.write(json.dumps({"t": time.time(), "pid": os.getpid(), "up": ancestors(os.getppid()), "args": args}) + "\n")
    target = c.get("gateway")
    if target:
        env = dict(os.environ, HKIT_PYTHON=sys.executable, HKIT_CHECKOUT=c["checkout"], HKIT_ARGV=json.dumps(sys.orig_argv),
                   FERRMES_HERMES=os.path.join(sys.prefix, "bin", "hermes"),  # as `ferrmes swap on` gives it
                   **c["variables"])
        # argv[0] is "hermes", so that Hermes recognises the process in the process list
        os.execve(target, ["hermes", *args], env)


try:
    main()
except Exception as e:  # a broken switch must be loud, not silent
    sys.stderr.write(f"hkit switch failed: {e!r}\n")
    os._exit(97)
