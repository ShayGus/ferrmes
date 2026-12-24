import operator, functools, itertools, collections, types, copy, contextlib
from collections import deque, Counter, OrderedDict

[operator.add(1, 2), operator.add("a", "b"), operator.add([1], [2]), operator.add((1,), (2,)), operator.add(b"a", b"b"), 1 + 2.5]

[7 // 2, -7 // 2, 7 % -3, -7 % 3, 7.5 // 2, -7.5 % 2, 7 / 2, 2 ** 10, 2 ** -1, 1 << 5, 5 >> 1, 6 & 3, 6 | 3, 6 ^ 3, True | False, True & 1]

["ab" * 3, 2 * [1, 2], (1,) * 2, b"x" * 0]

{1, 2} | {3} == {1, 2, 3}, {1, 2} & {2}, {1, 2} - {2}, {1, 2} ^ {2, 3} == {1, 3}, {"a": 1} | {"a": 2, "b": 3}

1 + "a"

"a" + 1

[1] + (2,)

(1,) + [2]

b"a" + "b"

1 / 0

1 // 0

1 % 0

1.5 % 0

1 << -1

[1, 2, 3][5]

(1, 2)[5]

"abc"[5]

b"abc"[5]

{"a": 1}["b"]

{"a": 1}[(1, 2)]

[1, 2]["a"]

"ab"["a"]

None[0]

x = [0, 1, 2, 3, 4, 5]
[x[1:3], x[::-1], x[::2], x[-2:], x[:-2], x[5:1:-2], x[10:], x[-1], "hello"[1:3], (1, 2, 3)[1:], b"abc"[:2], b"abc"[1]]

[1, 2][::0]

x = [0, 1, 2, 3, 4, 5]
x[1:3] = ["a", "b", "c"]
x[0] = 9
del x[-1]
del x[1:3]
x

x = [1]
x[4] = 2

x = {"a": 1}
del x["b"]

x = {"a": 1, "b": 2}
del x["a"]
x["c"] = 3
x

["a" in "abc", 1 in [1, 2], 3 in (1, 2), "a" in {"a": 1}, 2 in {1}, b"b" in b"abc", 98 in b"abc", "" in ""]

1 in "abc"

1 in 5

[operator.eq(1, 1.0), operator.ne("a", "b"), operator.lt(1, 2), operator.le(2, 2), operator.gt("b", "a"), operator.ge((1, 2), (1, 1)), {1} < {1, 2}, {1, 3} <= {1, 2}, float("nan") < 1]

1 < "a"

[] < {}

[operator.truth([]), operator.truth("a"), operator.not_(0), operator.is_(None, None), operator.is_not(None, 1), operator.is_(True, True), operator.is_([], [])]

x = []
operator.is_(x, x)

operator.attrgetter("a")(types.SimpleNamespace(a=5)), operator.attrgetter("a.b", "c")(types.SimpleNamespace(a=types.SimpleNamespace(b=1), c=2))

operator.attrgetter("b")(types.SimpleNamespace(a=5))

operator.itemgetter(1)([1, 2]), operator.itemgetter(0, "a") if False else operator.itemgetter(0, 1)("ab")

operator.methodcaller("upper")("abc"), operator.methodcaller("replace", "a", "b")("aa")

operator.call(len, [1, 2]), operator.concat("a", "b"), operator.neg(5), operator.index(True)

operator.index("a")

"%s and %r, %d%%" % ("a", "b", 5)

["%5d|%-5d|%05d|%+d|% d" % (1, 2, 3, 4, 5), "%x %X %#x %o" % (255, 255, 255, 8), "%.2f %e %g %G" % (1.234, 12345.678, 0.00001, 1e20), "%10.3s|" % "abcdef", "%(a)s-%(b)05.1f" % {"a": 1, "b": 2.25}, "%c%c" % (65, "b"), "%*d" % (5, 3), "%.*f" % (2, 3.14159)]

["%g" % x for x in (100000, 1000000, 1234567, 0.0001, 0.00001234, 1.5, 100.0, 1e100, 0.0)]

["%s" % None, "%s" % [1, "a"], "%s" % (1,), "%r" % ((1, 2),), "%a" % "é", "%d" % 3.9, "%i" % True, "%f" % 1, "%F" % float("inf"), "%05d" % -3, "%5.1f" % -2.25]

"%d" % "a"

"%x" % 1.5

"%s %s" % ("a",)

"%s" % ("a", "b")

"abc" % 5

"%z" % 5

"%" % 5

"%(a)s" % 5

"%(a)s" % {"b": 1}

"%f" % "a"

"%c" % "ab"

"abc" % {"a": 1}

f = functools.partial(max, 5)
[f(3), f(9), f.args, f.keywords]

f = functools.partial(dict, a=1, b=2)
[f(b=3, c=4), f.keywords, functools.partial(f, a=5)()]

functools.partial()

functools.partial(5)

functools.reduce(lambda a, b: a + b, [1, 2, 3], 10), functools.reduce(lambda a, b: a * b, [1, 2, 3])

functools.reduce(lambda a, b: a + b, [])

calls = []
def f(x):
    calls.append(x)
    return x * 2
g = functools.lru_cache(maxsize=2)(f)
[g(1), g(1), g(2), g(3), g(1), g.cache_info()[0], g.cache_info()[1], g.cache_info()[3], calls]

calls = []
def f(x, y=1):
    calls.append(x)
    return x + y
g = functools.cache(f)
r = [g(1), g(1), g(1, y=2), g(1, y=2)]
g.cache_clear()
g(1)
[r, calls]

list(itertools.chain([1], "ab", (2,))), list(itertools.chain.from_iterable([[1], [2, 3]]))

list(itertools.repeat("a", 3)), list(itertools.islice(itertools.repeat(1), 2)), list(itertools.repeat(1, -1))

c = itertools.count()
[next(c), next(c), list(itertools.islice(c, 3)), next(itertools.count(5, 2)), list(itertools.islice(itertools.count(1.5, 0.5), 2))]

list(itertools.islice("abcdefg", 2)), list(itertools.islice("abcdefg", 2, 4)), list(itertools.islice("abcdefg", 2, None)), list(itertools.islice("abcdefg", 0, None, 2)), list(itertools.islice("abcdefg", 1, 6, 3))

itertools.islice([1], -1)

itertools.islice([1], 0, 1, 0)

list(itertools.compress("abcd", [1, 0, True])), list(itertools.filterfalse(lambda x: x > 1, [1, 2, 0])), list(itertools.filterfalse(None, [1, 0, ""])), list(itertools.takewhile(lambda x: x < 3, [1, 2, 3, 1])), list(itertools.dropwhile(lambda x: x < 3, [1, 2, 3, 1]))

list(itertools.combinations("abc", 2)), list(itertools.combinations([1], 2)), list(itertools.product("ab", [1, 2])), list(itertools.product([0, 1], repeat=2)), list(itertools.zip_longest([1, 2], "a", fillvalue="-")), list(itertools.pairwise([1, 2, 3])), list(itertools.batched("abcde", 2))

list(itertools.starmap(pow, [])), list(itertools.accumulate([1, 2, 3])), list(itertools.accumulate([1, 2, 3], lambda a, b: a * b, initial=10)), [(k, list(g)) for k, g in itertools.groupby([1, 1, 2, 1])], [(k, list(g)) for k, g in itertools.groupby(["a", "bb", "cc"], key=len)]

i = itertools.chain([1])
[next(i), next(i, "end")]

d = deque([1, 2, 3], maxlen=3)
d.append(4)
d.appendleft(0)
[d, list(d), len(d), d.maxlen, 2 in d, d[0], d[-1], bool(d), deque()]

d = deque([1, 2, 3, 2])
d.extend([5, 6])
d.extendleft([7, 8])
d.rotate(2)
d.remove(2)
d.insert(1, "x")
[d.pop(), d.popleft(), d.count(2), d.index(3), d, d.copy(), d == deque(d), list(reversed(list(d)))]

d = deque()
d.pop()

d = deque()
d.popleft()

d = deque([1])
d[5]

d = deque([1])
d.remove(3)

d = deque([1])
d.index("a")

d = deque([1, 2])
for x in d:
    d.append(x)

d = deque([3, 1])
d.clear()
d[0:1] if False else [d, bool(d)]

c = Counter("abracadabra")
[c, c["a"], c["z"], c.most_common(2), c.total(), dict(c), sorted(c), len(c), "z" in c]

c = Counter()
c["x"] += 1
c["x"] += 1
c.update(["y", "x"])
c.subtract({"y": 3})
[c, c.get("y"), list(c.items()), Counter(a=1) + Counter(a=2, b=-1), Counter({"a": 3, "b": 1}) == {"a": 3, "b": 1}, list(Counter(a=2).elements())]

[OrderedDict([("a", 1), ("b", 2)]) == {"a": 1, "b": 2}, dict(OrderedDict(a=1)), collections.defaultdict(list)["x"]]

d = collections.defaultdict(list)
d["a"].append(1)
d["a"].append(2)
[dict(d), d.get("b"), len(d), "a" in d]

d = collections.defaultdict(None)
d["a"]

n = types.SimpleNamespace(a=1, b="x")
n.c = 3
del n.a
[n, n.b, n.__dict__, hasattr(n, "a"), getattr(n, "z", 5), n == types.SimpleNamespace(b="x", c=3)]

n = types.SimpleNamespace(a=1)
n.zz

n = types.SimpleNamespace(a=1)
del n.zz

n = types.SimpleNamespace(a=1)
n.__dict__["b"] = 2
[n.b, types.SimpleNamespace(), types.MappingProxyType({"a": 1})["a"]]

a = [1, [2]]
b = copy.copy(a)
c = copy.deepcopy(a)
a[1].append(3)
[b, c, copy.copy({"a": 1}), copy.deepcopy((1, [2])), copy.deepcopy({"a": {"b": [1]}}), copy.copy("x"), copy.deepcopy({1, 2})]

a = []
a.append(a)
b = copy.deepcopy(a)
[b is a, b[0] is b]

x = [1]
y = copy.deepcopy([x, x])
z = copy.deepcopy(types.SimpleNamespace(a=x))
x.append(2)
[y[0] is y[1], z, copy.deepcopy(deque([x], maxlen=2)), copy.copy(types.SimpleNamespace(a=x)).a is x]

r = []
with contextlib.nullcontext(5) as x:
    r.append(x)
async with contextlib.nullcontext() as x:
    r.append(x)
with contextlib.suppress(ValueError, KeyError):
    {}["a"]
with contextlib.suppress(LookupError):
    r.append(1)
    [][0]
r

with contextlib.suppress(ValueError):
    {}["a"]

r = []
with contextlib.ExitStack() as s:
    s.callback(r.append, 1)
    s.callback(r.append, 2)
    s.enter_context(contextlib.suppress(ValueError))
    s.push(lambda t, e, b: r.append(str(e)))
    raise ValueError("x")
r

r = []
s = contextlib.ExitStack()
s.callback(r.append, 1)
t = s.pop_all()
s.close()
r.append(0)
t.close()
r

r = []
async def f(x):
    r.append(x)
async with contextlib.AsyncExitStack() as s:
    s.push_async_callback(f, 1)
    s.callback(r.append, 2)
    r.append(await s.enter_async_context(contextlib.nullcontext(3)))
r

with contextlib.ExitStack() as s:
    s.callback(lambda: 1 / 0)

import io
with contextlib.closing(io.StringIO("abc")) as f:
    x = f.read()
[x, f.closed]
