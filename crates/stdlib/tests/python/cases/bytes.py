b = b"12 (a) b) S 1 2"
s = b" \t a  b\n c \x0b"

[b.rsplit(b")", 1), b.rsplit(b")", 1)[1].split(), b.split(b")", 1), b.split(b")"), b.rsplit(b")"), b.split(b"x"), b"".split(b"x")]

[s.split(), s.split(None, 1), s.rsplit(None, 1), s.split(None, 0), b"".split(), b"  ".split(), s.rsplit()]

b.split(b"")

[s.strip(), s.lstrip(), s.rstrip(), b.strip(b"12 "), b.lstrip(b"1"), b.rstrip(b"2 1"), b"".strip()]

[b.find(b")"), b.rfind(b")"), b.find(b")", 6), b.find(b")", 0, 5), b.find(b")", -3), b.find(b"x"), b.index(b"("), b.count(b")"), b.find(40)]

b.index(b"x")

[b.partition(b")"), b.rpartition(b")"), b.partition(b"x"), b.rpartition(b"x")]

[b"a\r\nb\nc\rd".splitlines(), b"a\nb\n".splitlines(True), b"aXa".lower(), b"aXa".upper(), b"abab".replace(b"ab", b"c"), b"abab".replace(b"ab", b"c", 1), b"ab" * 3]

[b.startswith((b"x", b"1")), b.endswith((b"x", b"y")), b.removeprefix(b"12"), b.removesuffix(b" 2"), b.removesuffix(b"x"), 49 in b, b"(a" in b, b"" in b""]

["a.b.a".find("a", 1), "a.b.a".find("a", 1, 4), "a.b.a".find("a", -1), "a.b.a".rfind("a", 0, 4), "éa.b.a".find("a", -3), "a.b.a".index("b", 0, 3), "abc".find("c", 0, -1)]

["a;b;c".count(";", 0, 2), "a;b;c".count(";", 2), "éa;b".count("a", 1, 2), "abc".count("", 1), "abc".count("a", 9), "ab".count("b", -1), b.count(b")", 6), b.count(b")", 0, 5), b"ab".count(b"b", 5)]

["a.b".startswith("b", 2), "a.b".startswith(("x", "."), 1), "a.b".startswith("a", 1), "éa".startswith("a", 1), "abc".endswith("b", 0, 2), "abc".endswith("c", 0, -1), "abc".startswith("", 3), "abc".startswith("", 4), b.startswith(b"(a", 3), b.endswith(b"12", 0, 2)]

["abc".find("", 4), "abc".find("", 3), "abc".rfind("b", 2), "abc".find("b", 2, 1), b"abc".find(b"", 4)]

["aé€😀\\".encode("raw-unicode-escape"), b"\xe9 \xc3\xbc".decode("ascii", "surrogateescape").encode("raw-unicode-escape")]

d, e = {"b": 1, "a": 2}, {"a": 3}
[sorted(d.keys() - e.keys()), sorted({"a", "c"} - d.keys()), d.keys() == {"a", "b"}, d.keys() == e.keys(), sorted(d.keys() | {"x"}), sorted(d.keys() & e.keys()), list(d.keys()), "a" in d.keys(), len(d.keys()), sorted(d.keys()), e.keys() <= d.keys(), [k for k in d.keys()], list(d), bool({}.keys())]
