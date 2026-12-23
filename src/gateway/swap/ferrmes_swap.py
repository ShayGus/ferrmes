"""Starts ferrmes in the place of the gateway of Hermes.

`ferrmes swap on` wrote this file and `ferrmes.pth` next to it, and `ferrmes swap off` deletes both. Python loads it at
its start when the command line has the word `gateway`. Hermes itself does not change.
"""
import functools
import importlib.util
import os
import sys

FERRMES, HERMES = "<ferrmes>", "<hermes>"
# As the process got them. Hermes takes the profile out of the first one, and puts the settings of the user into the
# second one. ferrmes starts Hermes again, and it does both.
ARGUMENTS, ENVIRON = sys.argv[1:], dict(os.environ)


def profile(arguments):
    """The words that choose a profile, and the other words."""
    for index, word in enumerate(arguments):
        if word in ("-p", "--profile") or word.startswith("--profile="):
            end = index + 1 + ("=" not in word)
            return arguments[index:end], arguments[:index] + arguments[end:]
    return [], arguments


def become_ferrmes(arguments):
    """Runs ferrmes in this process. It returns only when that is not possible, and then Hermes runs its own gateway."""
    for stream in (sys.stdout, sys.stderr):
        if stream:
            stream.flush()
    try:
        os.execve(FERRMES, ["ferrmes", *arguments], {**ENVIRON, "FERRMES_HERMES": HERMES})
    except OSError as error:
        print(f"ferrmes: cannot start {FERRMES}, so Hermes runs its own gateway: {error}", file=sys.stderr, flush=True)


def is_hermes():
    """Whether this Python runs the `hermes` command. Another way to start it also comes to `run_gateway`."""
    before = sys.orig_argv[:sys.orig_argv.index("gateway")]
    return os.path.basename(sys.argv[0]) == "hermes" or any("hermes_cli.main" in word for word in before)


def with_ferrmes(run_gateway):
    """`hermes gateway start` and `restart` can also run the gateway in their own process, with this function."""
    @functools.wraps(run_gateway)
    def run(verbose=0, quiet=False, replace=False, force=False, idle_exit=False, sessions_only=False, listen=None):
        flags = {"--quiet": quiet, "--replace": replace, "--force": force, "--idle-exit": idle_exit,
                 "--sessions-only": sessions_only, "--accept-hooks": "--accept-hooks" in ARGUMENTS,
                 "--external-supervisor": os.environ.get("HERMES_GATEWAY_EXTERNAL_SUPERVISOR") == "1",
                 "--no-supervise": True}  # Hermes has looked for a supervisor before it calls this function
        become_ferrmes([*profile(ARGUMENTS)[0], "gateway", "run", *["-v"] * verbose,
                        *(flag for flag, is_on in flags.items() if is_on), *(["--listen", listen] if listen else [])])
        return run_gateway(verbose, quiet, replace, force, idle_exit, sessions_only, listen)
    return run


class Change:
    """A finder of `sys.meta_path` that changes `hermes_cli.gateway` at its import."""

    def find_spec(self, name, path=None, target=None):
        if name != "hermes_cli.gateway":
            return None
        sys.meta_path.remove(self)
        spec = importlib.util.find_spec(name)
        exec_module = spec.loader.exec_module

        def run_and_change(module):
            exec_module(module)
            module.run_gateway = with_ferrmes(module.run_gateway)

        spec.loader.exec_module = run_and_change
        return spec


if "FERRMES_GATEWAY" not in ENVIRON:  # ferrmes itself starts the Python of Hermes with it
    words = profile(ARGUMENTS)[1]
    if words[:2] == ["gateway", "run"] and is_hermes() and {"-h", "--help"}.isdisjoint(words):
        become_ferrmes(ARGUMENTS)
    sys.meta_path.insert(0, Change())
