import json, os, re
from pathlib import Path
from persistence.core import canonical, context, errors, io_guard, keys
from persistence.sqlite._state import keys as ids
def told(work):
    try:
        return work()
    except Exception as error:
        return [type(error).__name__, str(error), error.args, getattr(error, "cause", None), getattr(error, "reason", None), getattr(error, "field", None), getattr(error, "detail", None)]

[keys.profile_from_session_key_namespace(n) for n in ("main", "main~", "work", "")]

[keys.session_key_profile(k) for k in ("agent:main:x", "agent:main~:x:y", "agent:work:x", "agent::x", "agent:main", "x:y:z", "", None, 5)]

[canonical.canonical_dumps(v) for v in ({"b": 1, "a": [1.5, None, True, "é\n"]}, [], "x", 5)]

[told(lambda: canonical.canonical_json(v)) for v in ({"b": 1, "a": {}}, [1], None, {"a": float("nan")}, {"a": {1, 2}}, {})]

[ids.cron_request_id("j", 5), ids.prefix_range("cron:a:"), ids.cron_request_range("j:k")]

[ids.cron_run_from_request(*a) for a in (("cron:a:b",), ("cron:a:b:c",), ("cron:a:b:c", "a:b"), ("cron:a:b:c", "a"), ("cron:a:b", "x"), ("cron::b",), ("cron:a:",), ("x",), (None,), (5,))]

[ids.legacy_cron_run_job(s) for s in ("cron_job_1_20250101_101010", "cron_x_2025", None, "", 7)]

[ids.admission_fingerprint(canonical_target="a", payload={"b": [1, 2.5], "a": "é"}), ids.local_identity("p", None, "r")]

ids.admission_fingerprint(canonical_target="a", payload={"b": float("inf")})

ids.admission_fingerprint("a", {})

[ids.profile_from_session_key(k) for k in ("agent:main:x", "agent::x", "agent:main~", "agent", "", None, "agent:work", "x:y")]

[told(lambda: make()) for make in (lambda: errors.NotFound("session", "a'b"), lambda: str(errors.SessionRowMissing("s1")), lambda: str(errors.Conflict("row", "1")), lambda: str(errors.CompressionClosed("s", "t")), lambda: str(errors.AuthorityRefusal("not_found")))]

def go(error):
    raise error
[told(lambda: go(e)) for e in (errors.SessionRowMissing("s1"), errors.CompressionClosed("s", "t"), errors.CompressionBusy("s"), errors.CompressionInProgress("s"), errors.TurnLeaseLost("s", "text"), errors.SessionWriteGuarded("s"), errors.ExportTooLarge("s", 5, 12000), errors.CapabilityUnsupported("x"))]

def go(error):
    raise error
[told(lambda: go(e)) for e in (errors.AuthorityRefusal("a", field="f\n g" * 40, detail="  d\x00e  "), errors.FenceStale(errors.StaleFenceKind.STALE_EPOCH, "a", "b"), errors.UnknownExecution("a", "b"), errors.ProofRejected("a", "b"), errors.HandoffUnsettled("session_busy"), errors.RetiredSessionError("s"), errors.busy_refusal(errors.CompressionInProgress("s")), errors.busy_refusal(ValueError()))]

[isinstance(errors.CompressionInProgress("s"), errors.MUTATION_GUARD_REFUSALS), isinstance(errors.StoreReplaced("x"), errors.STORE_FAILURES), isinstance(errors.AuthorityRefusal("x"), (errors.STORE_FAILURES, ValueError)), issubclass(errors.StoreReplaced, RuntimeError)]

[errors._one_line(*a) for a in ((None, 5), ("a  b\nc", 80), ("abcdef", 3), ("\x01", 5), (5, 5))]

os.makedirs(T + "/a/b")
os.symlink(T + "/a", T + "/l")
[context.canonical_home_key(Path(T + p)) for p in ("/a/b", "/l/b", "/a/../a/b", "/x/y", "/l")] + [context.canonical_home_key(Path(T + p)) for p in ("/a/b", "/l/b")]

os.makedirs(T + "/a")
s = context.ProfileScope(T + "/a", "one")
[s, s == context.ProfileScope(Path(T + "/a/../a"), "two"), s == 5, s.hermes_home_key, hash(s) == hash(s.hermes_home_key), told(lambda: context.ProfileScope("", "x")), told(lambda: context.ProfileScope(T, ""))]

lock = io_guard.MemoryLock("one")
before = [lock.locked(), io_guard.held_sections()]
with lock:
    inside = [lock.locked(), len(io_guard.held_sections()), io_guard.held_sections()[0].split()[0]]
[before, inside, lock.locked(), io_guard.held_sections(), lock.acquire(False), lock.acquire(False), lock.release()]

io_guard.set_mode("raise")
lock = io_guard.MemoryLock("one")
lock.acquire()
result = told(lambda: io_guard.check_storage_io("read"))
io_guard.set_mode("off")
more = told(lambda: io_guard.check_storage_io("read"))
lock.release()
[result[0], result[1].split(":")[0], more, io_guard.set_mode("warn")]

one, two = io_guard.MemoryLock("one"), io_guard.MemoryLock("two")
one.acquire(); two.acquire(); one.release()
names = [s.split()[0] for s in io_guard.held_sections()]
two.release()
[names, io_guard.held_sections(), len(io_guard.allowlist()) > 0, len(io_guard._root_prefixes())]
