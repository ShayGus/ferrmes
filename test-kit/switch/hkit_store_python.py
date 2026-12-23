"""The storage of Python Hermes behind the storage wire. It proves that the wire changes no test result, and it is the
example for the Rust side. usage: python -m hkit_store_python [--empty] SOCKET

With --empty no product verb works. A test that still passes then does not check the store."""
import copy
import dataclasses
import itertools
import json
import logging
import os
import socket
import sys
import threading
import time
from pathlib import Path

from ferrmes_wire import Codec


clock = threading.local()
_time = time.time
time.time = lambda: _time() if getattr(clock, "now", None) is None else clock.now

from persistence.authority import coordination  # noqa: E402  (after the clock)

LIMITS = {"DELEGATION_MAX_DURABLE_PENDING": coordination.DELEGATION_MAX_DURABLE_PENDING}




LOG = []


class Keep(logging.Handler):
    def emit(self, record):
        LOG.append([record.levelname, record.name, record.getMessage()])  # also from the writer's own thread


logging.getLogger().addHandler(Keep())
logging.getLogger().setLevel(logging.INFO)
EMPTY = "--empty" in sys.argv


class Server:
    def __init__(self):
        from persistence.sqlite import SQLiteBackend
        self.Backend = SQLiteBackend
        self.backends = {}
        self.handles, self.refs, self.count = {}, {}, itertools.count(1)
        self.lock = threading.Lock()
        self.codec = Codec(make_ref=self.make_ref)

    def make_ref(self, v):
        kind = "iterator" if hasattr(v, "__next__") else "context" if hasattr(v, "__enter__") else "object"
        if kind == "object" and not type(v).__module__.startswith("persistence"):
            raise TypeError(f"the storage wire cannot carry {type(v)!r}")
        n = next(self.count)
        self.refs[n] = v
        props = [] if kind != "object" else [a for a in dir(v) if not a.startswith("_") and not callable(getattr(v, a, None))]
        verbs = [] if kind != "object" else [a for a in dir(v) if not a.startswith("_") and a not in props]
        return {"$ref": n, "kind": kind, "props": props, "verbs": verbs}

    def open(self, r, scope):
        backend = self.backends[r["backend"]]
        with self.lock:
            backend._stores.setdefault(scope.hermes_home_key, Path(r["store"]))
        return backend.open(scope)

    def do(self, r, f, out):
        c, op = self.codec.twin(), r.get("op")

        def test_function(number):
            def call(*args):
                f.write(json.dumps({"call": number, "args": [self.codec.enc(a) for a in args]}).encode() + b"\n")
                f.flush()
                ans = json.loads(f.readline())
                if "error" in ans:
                    raise c.dec_error(ans["error"])
                return c.dec(ans["ok"])
            return call

        c.get_fn = test_function
        if op == "begin":
            os.environ["HERMES_HOME"] = r["home"]
            n = next(self.count)
            self.backends[n] = self.Backend({})
            return n
        backend = self.backends.get(r.get("backend"))
        if op == "end":
            from persistence.sqlite import _registry
            backend.close()
            return _registry.close_all()
        if op == "capabilities":
            return backend.capabilities
        if op == "open":
            n = next(self.count)
            self.handles[n] = self.open(r, c.dec(r["scope"]))
            return n
        if op == "same_store":
            return self.handles[r["handle"]].serves_same_store(self.handles[r["other"]])
        if op == "begin_epoch":
            from functools import partial
            from tests.contracts._sqlite_seams import _begin_epoch
            return int(self.open(r, c.dec(r["scope"])).holder()._execute_write(partial(_begin_epoch, instance_id=r["instance_id"])))
        if op == "close_store_under":
            from persistence_assembly import close_stores_under
            return close_stores_under(Path(r["home"])) and None
        if op == "close":
            return backend.close()
        if op in ("open_store_admin", "open_profile_repair"):
            target = c.dec(r["target"])
            if hasattr(target, "hermes_home_key"):
                self.open(r, target)
            return getattr(backend, op)(target, read_only=r["read_only"])
        if op == "reopen":
            return backend.reopen()
        if EMPTY:
            raise RuntimeError("this verb is not in the store program yet")
        args, kwargs = [c.dec(a) for a in r.get("args", [])], {k: c.dec(v) for k, v in r.get("kwargs", {}).items()}
        out.update({k: (v, copy.copy(v)) for k, v in kwargs.items() if dataclasses.is_dataclass(v) and not v.__dataclass_params__.frozen})
        coordination.DELEGATION_MAX_DURABLE_PENDING = r.get("limits", LIMITS).get("DELEGATION_MAX_DURABLE_PENDING", LIMITS["DELEGATION_MAX_DURABLE_PENDING"])
        clock.now = r.get("now")
        if r.get("tz", "UTC") != os.environ.get("TZ"):
            os.environ["TZ"] = r.get("tz") or "UTC"
            time.tzset()
        if "ref" in r:
            o = self.refs[r["ref"]]
            if r["verb"] == "__next__":
                try:
                    return False, next(o)
                except StopIteration:
                    return True, None
            v = getattr(o, r["verb"])
            return v(*args, **kwargs) if callable(v) else v
        o = self.handles[r["handle"]]
        if r.get("repo"):
            o = getattr(o, r["repo"])
        v = getattr(o, r["verb"])
        return v if r.get("get") else v(*args, **kwargs)

    def serve(self, conn):
        f = conn.makefile("rwb")
        for line in f:
            r, filled = json.loads(line), {}
            try:
                out = {"ok": self.codec.enc(self.do(r, f, filled))}
            except BaseException as e:
                try:
                    out = {"error": self.codec.enc_error(e)}
                except TypeError:
                    out = {"error": {"$": "RuntimeError", "args": [f"{type(e).__name__}: {e}"], "attrs": {}}}
            clock.now = None
            log = [LOG.pop(0) for _ in range(len(LOG))]
            if log:
                out["log"] = log
            changed = {k: self.codec.enc(v) for k, (v, before) in filled.items() if v != before}
            if changed:
                out["out"] = changed
            f.write(json.dumps(out).encode() + b"\n")
            f.flush()


if __name__ == "__main__":
    server = Server()
    s = socket.socket(socket.AF_UNIX)
    path = sys.argv[-1]
    s.bind(path + ".tmp")
    s.listen(64)
    os.rename(path + ".tmp", path)
    while True:
        threading.Thread(target=server.serve, args=(s.accept()[0],), daemon=True).start()
