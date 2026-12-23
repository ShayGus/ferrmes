"""pytest plugin: writes one line of JSON for each test that ends, so that a stopped run keeps its results."""
import json
import os
import sys

from hkit_pytest import JOINED

CONF = json.load(open(os.path.join(sys.prefix, "hkit.json")))
_reports = {}


def pytest_runtest_logreport(report):
    seen = _reports.setdefault(report.nodeid, {"result": "passed", "why": "", "s": 0.0})
    seen["s"] += report.duration
    if report.failed and seen["result"] == "passed":
        seen["result"] = "failed" if report.when == "call" else "error"
        crash = getattr(report.longrepr, "reprcrash", None)
        seen["why"] = (crash.message if crash else str(report.longrepr))[:500]
    elif report.skipped and seen["result"] == "passed":
        seen["result"] = "xfailed" if hasattr(report, "wasxfail") else "skipped"
        seen["why"] = str(report.longrepr[2] if isinstance(report.longrepr, tuple) else report.longrepr)[:300]
    if report.when == "teardown":
        extra = {name: value for name, value in report.user_properties if name.startswith(("rust_", "python_", "gateways_"))}
        _write({"id": report.nodeid, **_reports.pop(report.nodeid), **extra})


def pytest_collectreport(report):
    if report.failed:
        _write({"id": report.nodeid, "result": "not collected", "why": str(report.longrepr)[-500:], "s": 0.0})


def _write(row):
    if not JOINED:
        with open(CONF["results"], "a") as file:
            file.write(json.dumps(row) + "\n")


def pytest_collection_modifyitems(items):
    """HKIT_TESTS names a file with one test function in each line. Then only these tests run."""
    if "HKIT_TESTS" in os.environ and not JOINED:
        with open(os.environ["HKIT_TESTS"]) as file:
            names = set(file.read().splitlines())
        items[:] = [item for item in items if item.nodeid.partition("[")[0] in names]
