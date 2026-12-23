"""pytest plugin: writes on each test how many gateway processes it started, or used from an earlier test.

With a bridge program in hkit.json, it also turns the layer on for each test (see `hkit_layer.py`).
"""
import collections
import json
import os
import sys
import time
from io import open  # some tests replace the built-in `open`
from unittest import mock

import pytest
from _pytest.junitxml import mangle_test_address
from _pytest.runner import runtestprotocol

CONF = os.path.join(sys.prefix, "hkit.json")
LOG = json.load(open(CONF)).get("log") if os.path.exists(CONF) else None
_start, _pos, _live = {}, 0, []
MIXED = os.environ.get("HKIT_MIXED") == "1"  # see hkit_layer.py
JOINED = "hkit_layer" in sys.modules  # a test with the layer started this pytest, and its calls count for that test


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
    if call.excinfo:  # pytest shows a failed fixture again in each later test that needs it, with the same gateways
        shared = shared or getattr(call.excinfo.value, "gateways", [])
        call.excinfo.value.gateways = new or shared
    _live.extend(new)
    item.user_properties.append(("gateways_started", len(new)))
    item.user_properties.append(("gateways_shared", len(shared)))


class Layer:
    """A test passes only if Rust answered each call, also when the test itself hides an error."""

    def __init__(self, conf):
        import hkit_layer
        from hkit_definitions import read_by
        self.layer, self.read_by = hkit_layer, read_by
        self.use_a_program = set()  # tests that need no layer: a Rust program is in the place of a Python one
        for program in ("gateway", "store"):
            if conf[program]:
                results = {"gateway": "gateway.json", "store": "storage.json"}[program]
                with open(os.path.join(conf["kit"], "results", results)) as file:
                    self.use_a_program |= {row["name"] for row in json.load(file)}
        os.environ["HKIT_TEST_PROCESS"] = str(os.getpid())
        self.log = os.path.join(sys.prefix, "layer", str(os.getpid()))  # hkit_switch.py finds it by this name
        os.makedirs(os.path.dirname(self.log), exist_ok=True)
        hkit_layer.install()

    @pytest.hookimpl(tryfirst=True)
    def pytest_runtest_protocol(self, item, nextitem):
        *classname, name = mangle_test_address(item.nodeid)
        if ".".join(classname) + "::" + name in self.use_a_program:
            self.remove_log()  # the programs of this test do not join the layer
            return None
        reports = self.run(item, nextitem, "mixed" if MIXED else "")
        if not MIXED and not self.calls() and all(report.passed for report in reports):
            # The test judges a part of Hermes that is not in the folders of the gateway and the storage.
            reports = self.run(item, nextitem, "all code")
            if not self.calls() and all(report.passed for report in reports):
                self.compare_definitions(item, reports)
        for report in reports:
            item.ihook.pytest_runtest_logreport(report=report)
        return True

    def run(self, item, nextitem, mode=""):
        with open(self.log, "w") as file:
            file.write(f"{mode}\n")  # for the programs that the test starts
        self.failed, self.missing = False, []
        self.layer.turn_on(self.log)
        try:
            return runtestprotocol(item, nextitem=nextitem, log=False)
        finally:
            self.layer.turn_off()
            if self.failed:  # a test that stops early can leave its patches behind for the next tests
                mock.patch.stopall()

    def compare_definitions(self, item, reports):
        """The test called no function. Rust must have the same definitions as those that the test reads."""
        bridge = self.layer.BRIDGE
        bridge.log = self.log
        try:
            wrong = [name for name, value in self.read_by(item).items() if not bridge.rules.has_definition(name, value)]
        finally:
            bridge.log = None
        missing = self.calls("-")
        for report in reports[1:]:
            report.user_properties += [("rust_calls", len(self.calls())), ("rust_missing", missing[:1])]
        if wrong:
            reports[1].outcome = "failed"
            reports[1].longrepr = f"NotPorted: {missing[0]}" if missing else f"Rust has another value: {wrong[0]}"

    def calls(self, sign=("+", "-")):
        with open(self.log) as file:
            return [line[1:-1] for line in file if line.startswith(sign)]

    @pytest.hookimpl(wrapper=True)
    def pytest_runtest_makereport(self, item, call):
        report = yield
        if self.layer.BRIDGE.log:
            self.missing = self.missing or self.calls("-")
            if call.excinfo:  # pytest shows a failed fixture again in each later test that needs it
                error = call.excinfo.value
                error.missing = self.missing = self.missing or getattr(error, "missing", [])
            if self.missing and not report.failed and not self.failed:
                report.outcome, report.longrepr = "failed", f"NotPorted: {self.missing[0]}"
            self.failed |= report.failed
            report.user_properties += [("rust_calls", len(self.calls())), ("rust_missing", self.missing[:1]),
                                       ("rust_other_part", self.layer.mode == "all code")]
            if MIXED:
                report.user_properties += [("rust_names", collections.Counter(self.calls("+"))),
                                           ("python_names", collections.Counter(self.calls("=")))]
        return report

    def pytest_unconfigure(self):
        self.layer.remove()
        self.remove_log()

    def remove_log(self):
        if os.path.exists(self.log):
            os.remove(self.log)


def pytest_configure(config):
    with open(CONF) as file:
        conf = json.load(file)
    if conf.get("bridge") and not JOINED:
        config.pluginmanager.register(Layer(conf))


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
