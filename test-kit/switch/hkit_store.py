"""Storage switch: the contract tests of Hermes run on a store in another program (see `crates/base/src/rules/wire.py` for the format).

The test side. The product verbs (`store.sessions.create(...)`) go to the program over a Unix socket. The test's own
helpers, which write rows with SQL, stay in Python and use the same state.db file.
"""
import atexit
import functools
import json
import logging
import os
import socket
import subprocess
import tempfile
import threading
import time
from contextlib import contextmanager
from pathlib import Path

from ferrmes_wire import Codec
from persistence.authority import coordination

SEAMS = {"seed_session", "seed_message", "seed_deferred_rebuild", "set_session_archived", "seed_ledger_admission",
         "seed_local_receipt", "seed_retirement", "seed_state_feature"}


REAL_TIME = time.time
PENDING = coordination.DELEGATION_MAX_DURABLE_PENDING  # read before a test can change it


class Verb:
    """A name that goes to the store program. A test can still put its own function in its place."""

    def __init__(self, name):
        self.name = name

    def __get__(self, o, cls=None):
        return self if o is None else o.__getattr__(self.name)


class Client:
    def __init__(self, command, env):
        self.dir = tempfile.mkdtemp(prefix="hks.")
        self.path = os.path.join(self.dir, "s")
        self.proc = subprocess.Popen([*command, self.path], env=env, stdin=subprocess.DEVNULL)
        self.codec = Codec(get_ref=lambda v: make_ref(self, v))
        self.local, self.socks, self.lock = threading.local(), [], threading.Lock()
        end = time.monotonic() + 30
        while not os.path.exists(self.path):
            if self.proc.poll() is not None or time.monotonic() > end:
                raise RuntimeError(f"the store program did not start (exit code {self.proc.poll()})")
            time.sleep(0.01)

    def verb(self, args, kwargs, **req):
        """One product verb: encode, call, answer the test's own functions, copy the records that the store filled in."""
        c = self.codec.twin()
        c.functions = []
        req["args"], req["kwargs"] = [c.enc(a) for a in args], {k: c.enc(v) for k, v in kwargs.items()}
        if type(time.time) is not type(REAL_TIME) or time.time is not REAL_TIME:
            req["now"] = time.time()
        if os.environ.get("TZ") != "UTC":
            req["tz"] = os.environ.get("TZ")
        if coordination.DELEGATION_MAX_DURABLE_PENDING != PENDING:
            req["limits"] = {"DELEGATION_MAX_DURABLE_PENDING": coordination.DELEGATION_MAX_DURABLE_PENDING}
        return self.call(_c=c, _out=kwargs, **req)

    def call(self, _c=None, _out=None, **req):
        f = getattr(self.local, "f", None)
        if f is None:
            s = socket.socket(socket.AF_UNIX)
            s.connect(self.path)
            f = self.local.f = s.makefile("rwb")
            with self.lock:
                self.socks.append(s)
        while True:
            f.write(json.dumps(req).encode() + b"\n")
            f.flush()
            line = f.readline()
            if not line:
                raise RuntimeError("the store program closed the connection")
            ans = json.loads(line)
            if "call" not in ans:
                break
            try:
                req = {"ok": _c.enc(_c.functions[ans["call"]](*[self.codec.dec(a) for a in ans.get("args", [])]))}
            except BaseException as e:
                req = {"error": _c.enc_error(e)}
        for level, logger, message in ans.get("log") or ():
            logging.getLogger(logger).log(logging.getLevelNamesMapping()[level], "%s", message)
        for name, record in (ans.get("out") or {}).items():
            for k, v in record["f"].items():
                setattr(_out[name], k, self.codec.dec(v))
        if "error" in ans:
            raise self.codec.dec_error(ans["error"])
        return self.codec.dec(ans.get("ok"))

    def close(self):
        for s in self.socks:
            s.close()
        self.proc.terminate()
        self.proc.wait(20)


class Ref:
    """An open thing that lives in the store program: a read snapshot, or a stream of rows."""

    def __init__(self, client, number, props):
        self._c, self._n, self._props = client, number, props

    def _do(self, op, *args, **kwargs):
        return self._c.verb(args, kwargs, ref=self._n, verb=op)

    def __enter__(self):
        return self._do("__enter__")

    def __exit__(self, *exc):
        self._do("__exit__", None, None, None)

    def __iter__(self):
        return self

    def __next__(self):
        done, value = self._do("__next__")
        if done:
            raise StopIteration
        return value

    def __call__(self, *args, **kwargs):
        return self._do("__call__", *args, **kwargs)

    def close(self):
        self._do("close")

    def __getattr__(self, name):
        if name.startswith("_"):
            raise AttributeError(name)
        return self._do(name) if name in self._props else lambda *a, **k: self._do(name, *a, **k)


def make_ref(client, v):
    verbs = {n: Verb(n) for n in (*v.get("props", ()), *v.get("verbs", ()))}
    return type("Ref", (Ref,), verbs)(client, v["$ref"], v.get("props", ()))


class Repository:
    def __new__(cls, store, name, python):
        # A class with the same verbs, because Hermes checks with isinstance() that a repository has every verb.
        verbs = {v: Verb(v) for v in dir(python) if not v.startswith("_")}
        return object.__new__(type(type(python).__name__, (cls,), verbs))

    def __init__(self, store, name, python):
        self._store, self._name, self._python = store, name, python

    def __getattr__(self, verb):
        if verb in SEAMS:
            return getattr(self._python, verb)
        if verb.startswith("_") or not hasattr(self._python, verb):
            raise AttributeError(verb)
        if not callable(getattr(self._python, verb)):
            return self._store._call(self._name, verb, (), {}, get=True)

        def call(*args, **kwargs):
            return self._store._call(self._name, verb, args, kwargs)

        return functools.update_wrapper(call, getattr(self._python, verb))  # some tests read the signature


_client = None


def shared_client(command):
    """One store program for all tests of a file. `begin` gives it a new empty home before each test."""
    global _client
    if _client is None or _client.proc.poll() is not None:
        _client = Client(command, dict(os.environ))
        atexit.register(_client.close)
    return _client


def remote_backend_class():
    from persistence import AwaitableStore
    from persistence.sqlite._backend import CAPABILITY_ATTRIBUTES
    from tests.contracts._sqlite_seams import ContractSQLiteBackend

    class RemoteStore:
        def __init__(self, backend, python):
            self._backend, self._py, self._client = backend, python, backend._client
            self.scope, self.store_path, self.read_only = python.scope, python.store_path, python.read_only
            self.executor = python.executor
            self.capabilities = backend.capabilities
            self.aio = AwaitableStore(self)
            self._n = self._client.call(op="open", backend=backend._number, store=str(python.store_path), scope=self._client.codec.enc(python.scope))
            for a in CAPABILITY_ATTRIBUTES:
                if hasattr(python, a):
                    setattr(self, a, Repository(self, a, getattr(python, a)))

        def _call(self, repo, verb, args, kwargs, **kw):
            return self._client.verb(args, kwargs, handle=self._n, repo=repo, verb=verb, **kw)

        def serves_same_store(self, other):
            return isinstance(other, RemoteStore) and self._client.call(op="same_store", handle=self._n, other=other._n)

        def ready(self):
            self._call(None, "ready", (), {})

        def __getattr__(self, name):  # holder(), owner_profile, require_open(): test plumbing on the same file
            if name.startswith("__") or name == "_py":
                raise AttributeError(name)
            return getattr(self._py, name)

    class RemoteBackend(ContractSQLiteBackend):
        def __init__(self, stores, *, root, client, number):
            super().__init__(stores, root=root)
            self._client, self._number = client, number
            self.capabilities = client.call(op="capabilities", backend=number)

        def _python(self, scope):
            return ContractSQLiteBackend.open(self, scope)

        def open(self, scope):
            return RemoteStore(self, self._python(scope))

        def session_db(self, scope):
            return self._python(scope).holder()

        def begin_epoch(self, scope, instance_id):
            return self._client.call(op="begin_epoch", backend=self._number, store=str(self._python(scope).store_path), scope=self._client.codec.enc(scope), instance_id=instance_id)

        def close_store_under(self, scope):
            self._client.call(op="close_store_under", backend=self._number, home=str(self._stores[scope.hermes_home_key].parent))
            super().close_store_under(scope)

        def reopen(self):
            self._client.call(op="reopen", backend=self._number)
            super().reopen()

        def open_store_admin(self, target, *, read_only=True):
            return self._admin("open_store_admin", target, read_only)

        def open_profile_repair(self, scope, *, read_only):
            return self._admin("open_profile_repair", scope, read_only)

        def _admin(self, op, target, read_only):
            from persistence import ProfileScope
            path = str(self._python(target).store_path) if isinstance(target, ProfileScope) else str(target)
            return self._client.call(op=op, backend=self._number, store=path, target=self._client.codec.enc(target), read_only=read_only)

        def close(self):
            self._client.call(op="close", backend=self._number)
            super().close()

    return RemoteBackend


@contextmanager
def open_remote(command, scopes):
    from hermes_constants import get_hermes_home
    from persistence.sqlite import _registry

    root = Path(tempfile.mkdtemp(prefix="remote-backend-", dir=get_hermes_home()))
    stores = {}
    for scope in scopes:
        home = root / "profiles" / scope.name
        home.mkdir(parents=True, exist_ok=True)
        stores[scope.hermes_home_key] = home / "state.db"
    previous = os.environ.get("HERMES_HOME")
    os.environ["HERMES_HOME"] = str(root)
    client = shared_client(command)
    number = client.call(op="begin", home=str(root))
    try:
        backend = remote_backend_class()(stores, root=root, client=client, number=number)
        try:
            yield backend
        finally:
            backend.close()
            _registry.close_all()
    finally:
        if client.proc.poll() is None:
            client.call(op="end", backend=number)
        if previous is None:
            os.environ.pop("HERMES_HOME", None)
        else:
            os.environ["HERMES_HOME"] = previous
