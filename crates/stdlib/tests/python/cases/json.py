import json, io, collections, enum
from pathlib import Path

json.loads(' {"a": [1, -2.5, 1e3, 1E-2, true, false, null, "x\\n\\u00e9\\ud83d\\ude00\\/"], "b": {}, "a2": [], "n": 123456789012345678901234567890} ')

[json.loads("NaN") != json.loads("NaN"), json.loads("-Infinity"), json.loads("[Infinity]"), json.loads('{"a": 1, "b": 2, "a": 3}'), json.loads("0"), json.loads("-0"), json.loads("-0.0"), json.loads(b'"\xc3\xa9"'), json.loads(b'\xef\xbb\xbf[1]'), json.loads("1.0"), json.loads("1e400")]

[json.loads(x) for x in ['""', '"\\"\\\\\\b\\f\\r\\t"', '" "', '"\\u0041b"']]

json.loads("")

json.loads("  ")

json.loads("{")

json.loads("[")

json.loads("[1")

json.loads("[1,")

json.loads("[1,]")

json.loads("[1 2]")

json.loads('{"a"')

json.loads('{"a" 1}')

json.loads('{"a": }')

json.loads('{"a": 1,}')

json.loads('{"a": 1 "b"}')

json.loads("{a: 1}")

json.loads("{'a': 1}")

json.loads('{"a": 1, b}')

json.loads('"abc')

json.loads('"ab\nc"')

json.loads('"a\\qb"')

json.loads('"é\\qb"')

json.loads('"a\\u12"')

json.loads('"a\\u12G4 "')

json.loads('"a\\ud800\\u12"')

json.loads('"abc\\')

json.loads('"\\')

json.loads("1 2")

json.loads('{"é": 1}\n\n x')

json.loads("tru")

json.loads("-")

json.loads("01")

json.loads("1.")

json.loads("+1")

json.loads("\ufeff{}")

json.loads(None)

json.loads(5)

json.loads(b"\xff")

json.loads('"a\nb"', strict=False)

try:
    json.loads('{"a":\n [1,\n x]}')
except json.JSONDecodeError as e:
    r = [e.msg, e.doc, e.pos, e.lineno, e.colno, str(e), e.args, isinstance(e, ValueError)]
r

json.dumps({"a": [1, 2.5, True, None, "é\"\\\n\x01\x7f😀/"], "b": {}, "c": [], "d": (1, 2), 5: 1, None: 2, True: 3, 1.5: 4})

[json.dumps("é😀\x7f\u2028", ensure_ascii=False), json.dumps([1, {"a": 2}], separators=(",", ":")), json.dumps({"b": 1, "a": {"d": 1, "c": 2}}, sort_keys=True), json.dumps(1e16), json.dumps(1e-7), json.dumps(0.1), json.dumps(float("inf")), json.dumps(float("nan")), json.dumps(10**20), json.dumps(-0.0), json.dumps("")]

json.dumps({"a": [1, {"b": []}, {}], "c": "d"}, indent=2)

json.dumps([1, [2]], indent=0)

json.dumps([1, [2]], indent="\t", separators=(", ", " = "))

json.dumps([1, 2], indent=None)

json.dumps({"a": {1, 2}})

json.dumps(Path("a"))

json.dumps(b"a")

json.dumps({(1, 2): 3})

json.dumps({(1, 2): 3, "a": 1}, skipkeys=True)

json.dumps({"a": 1, 2: 3}, sort_keys=True)

json.dumps(float("nan"), allow_nan=False)

json.dumps({"p": Path("a/b"), "s": {1}, "n": [Path("c")]}, default=str)

json.dumps({"p": Path("a/b")}, default=lambda x: {"path": str(x)}, indent=1)

json.dumps([collections.Counter("aab"), collections.OrderedDict([("z", 1)]), collections.defaultdict(list, a=[1])])

f = io.StringIO()
json.dump({"a": 1}, f, indent=2)
r = f.getvalue()
[r, json.load(io.StringIO(r)), json.load(io.BytesIO(b"[1]"))]

open("a.json", "w").write('{"x": ["é"]}')
with open("a.json", encoding="utf-8") as f:
    r = json.load(f)
r

[json.dumps(None), json.dumps(True), json.dumps("a"), json.dumps(1), json.loads("null")]

[json.JSONDecoder().raw_decode('{"a": 1} x'), json.JSONDecoder().raw_decode('é [1]x', 2), json.JSONDecoder().decode(" 5 ")]

json.JSONDecoder().raw_decode(" 1")

json.JSONDecoder().raw_decode("", 0)
