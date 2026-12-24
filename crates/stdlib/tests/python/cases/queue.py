import queue, weakref, collections, threading, time, io

q = queue.Queue(maxsize=2)
[q.put(1), q.put_nowait(2), q.full(), q.qsize(), q.empty(), q.maxsize, q.unfinished_tasks, q.get(), q.get_nowait(), q.empty()]

q = queue.Queue(maxsize=1)
q.put(None)
try:
    q.put_nowait(1)
except queue.Full as error:
    r = [str(error), type(error).__name__, isinstance(error, queue.Empty)]
r

queue.Queue().get_nowait()

queue.Queue().get(block=False)

queue.Queue().get(timeout=0.01)

queue.Queue().get(True, 0.01)

queue.Queue().get(timeout=-1)

q = queue.Queue(1)
q.put(1)
q.put(2, timeout=0.01)

q = queue.SimpleQueue()
[q.put(3), q.put(4, True, 1), q.qsize(), q.get(), q.get(timeout=1), q.empty()]

queue.SimpleQueue().get_nowait()

q = queue.Queue()
[q.put(5), q.get(), q.task_done(), q.join(), q.unfinished_tasks]

queue.Queue().task_done()

q = queue.Queue()
t = threading.Timer(0.01, q.put, ["late"])
[t.start(), q.get(timeout=5)]

d = collections.deque([1])
r = weakref.ref(d)
[r() is d, r == weakref.ref(d), isinstance(r, weakref.ref), type(r).__name__]

d = collections.deque([1])
r = weakref.ref(d)
d = None
[r(), r() is None]

weakref.ref("a")

weakref.ref([])

weakref.ref(5)

a = io.StringIO("a")
b = io.StringIO("b")
s = weakref.WeakSet([a])
r = [len(s), a in s, b in s, s.add(b), len(s), s.discard(a), s.discard(a), len(s), [x.getvalue() for x in s], bool(s), "x" in s]
b = None
r + [len(s), list(s), bool(s)]

s = weakref.WeakSet()
try:
    s.remove(io.StringIO())
except KeyError as error:
    r = type(error).__name__
r

weakref.WeakSet().pop()

a = io.StringIO("a")
b = io.StringIO("b")
d = weakref.WeakKeyDictionary()
d[a] = 1
r = [d.setdefault(b, 2), d.setdefault(b, 3), d[a], d.get(b), len(d), list(d.values()), a in d, [k.getvalue() for k in d], d.get(io.StringIO(), "no")]
a = None
r + [len(d), list(d.values()), d.pop(b), d.pop(b, "none"), len(d)]

d = weakref.WeakKeyDictionary()
d["a"] = 1

d = weakref.WeakValueDictionary()
a = io.StringIO("a")
d[("x", 1)] = a
r = [d.get(("x", 1)) is a, d[("x", 1)].getvalue(), ("x", 1) in d, d.get("y"), list(d.keys()), len(d)]
a = None
r + [d.get(("x", 1)), len(d), list(d.items())]

weakref.WeakValueDictionary()["k"]

d = weakref.WeakValueDictionary()
d["a"] = 5

q = queue.Queue()
q.shutdown()
q.put(1)

q = queue.Queue(1)
q.put(1)
t = threading.Timer(0.01, q.get)
[t.start(), q.put(2, timeout=5), q.get(), q.qsize()]
