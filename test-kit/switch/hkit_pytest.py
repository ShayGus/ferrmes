"""pytest plugin: writes on each test how many gateway processes it started, or used from an earlier test."""
import json
import os
import sys
import time

CONF = os.path.join(sys.prefix, "hkit.json")
LOG = json.load(open(CONF)).get("log") if os.path.exists(CONF) else None
_start, _pos, _live = {}, 0, []


def _new():
    global _pos
    if not LOG or not os.path.exists(LOG):
        return []
    with open(LOG) as f:
        f.seek(_pos)
        text = f.read()
    end = text.rfind("\n") + 1
    _pos += len(text[:end].encode())
    return [r for r in map(json.loads, text[:end].splitlines()) if os.getpid() in r["up"]]


def pytest_sessionstart(session):
    global _pos
    _pos = os.path.getsize(LOG) if LOG and os.path.exists(LOG) else 0


def pytest_runtest_makereport(item, call):
    if call.when != "call" and not (call.when == "setup" and call.excinfo):
        return
    new = _new()
    shared = [r for r in _live if os.path.exists(f"/proc/{r['pid']}")]
    _live.extend(new)
    item.user_properties.append(("gateways_started", len(new)))
    item.user_properties.append(("gateways_shared", len(shared)))


def pytest_plugin_registered(plugin):
    """Put the store program in the place of the `sqlite` backend of tests/contracts."""
    store = json.load(open(CONF)).get("store") if os.path.exists(CONF) else None
    path = (getattr(plugin, "__file__", None) or "").replace("\\", "/")
    if store and path.endswith("tests/contracts/conftest.py"):
        from functools import partial
        from hkit_store import open_remote
        plugin._BACKEND_FACTORIES["sqlite"] = partial(open_remote, store, plugin._SCOPES)


def _stop_gateways(home):
    """Stop the gateways that a finished `hermes -z` left behind in this home."""
    pids = []
    for d in os.listdir("/proc"):
        try:
            if d.isdigit() and int(d) != os.getpid() and f"HERMES_HOME={home}/".encode() in open(f"/proc/{d}/environ", "rb").read():
                os.kill(int(d), 15)
                pids.append(d)
        except OSError:
            pass
    end = time.time() + 10
    while time.time() < end and any(os.path.exists(f"/proc/{d}/environ") for d in pids):
        time.sleep(0.1)


def pytest_collection_modifyitems(items):
    """HKIT_SMALL=1: the provider tests start up to 38 gateways and keep all of them (about 380 MB each). Stop each one early."""
    if os.environ.get("HKIT_SMALL") != "1":
        return
    helpers = sys.modules.get("tests.e2e.core.providers._catalog_helpers")
    if not helpers:
        return
    real = helpers.run_hermes

    def run_hermes(home, *args, **kw):
        try:
            return real(home, *args, **kw)
        finally:
            _stop_gateways(home)
    for m in {i.module for i in items if hasattr(i, "module")} | {helpers}:
        if getattr(m, "run_hermes", None) is real:
            m.run_hermes = run_hermes
