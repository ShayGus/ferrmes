import re

[re.search(r"b+", "aabbcc"), re.search("x", "abc"), re.match("a", "ba"), re.match("a", "ab").span(), re.fullmatch("a|ab", "ab").group(), re.fullmatch("a", "ab")]

m = re.search(r"(?P<year>\d{4})-(\d\d)(x)?", "é am 2024-05!")
[m.group(), m.group(1), m.group("year"), m.group(1, 2), m[2], m["year"], m.groups(), m.groups("-"), m.groupdict(), m.start(), m.end(), m.span("year"), m.span(3), m.start(2), m.lastindex, m.lastgroup, m.string, m.re.pattern, m.pos, m.endpos, m.expand(r"\2/\g<year>\n\g<1>")]

m = re.search("a", "a")
m.group(1)

m = re.search("a", "a")
m.group("x")

[re.sub(r"(\w)(\d)", r"\2\1", "a1 b2"), re.sub("a", "b", "aaa", count=2), re.sub("x*", "-", "abxd"), re.sub("", "-", "éa"), re.subn("a", lambda m: m.group().upper() + str(m.start()), "banana"), re.sub("a", r"\\", "ba"), re.sub("a", r"\.", "ba")]

re.sub("a", r"\3", "b")

re.sub("a", r"\q", "b")

re.sub("a", r"\g<no>", "b")

[re.split(r"[,;]", "a,b;c"), re.split(r"([,;])", "a,b;c", maxsplit=1), re.split("x", "abc"), re.split(r"\s*", "a b"), re.split("(a)|b", "xbyaz")]

[re.findall(r"\d+", "1 22 333"), re.findall(r"(\w)=(\w)?", "a=1 b="), re.findall(r"(a)|b", "ab"), [m.span() for m in re.finditer("a|", "bab")], re.findall(r"(?<=a)b", "ab b"), re.findall(r"\bx\b", "x ax x")]

p = re.compile("A.b$", re.I | re.S | re.M)
[p, p.pattern, p.flags, p.groups, p.groupindex, p.search("xa\nB\nq").span(), p == re.compile("A.b$", re.I | re.S | re.M), re.compile(p) is p, re.compile("a").flags]

p = re.compile("a")
[p.search("aba", 1).start(), p.search("aba", 1, 2), p.match("ba", 1).pos, p.match("éa", 1).span(), p.findall("aaaa", 1, 3), p.fullmatch("bab", 1, 2).endpos]

re.compile("^b").search("ab", 1)

[re.compile("(?i)ab").flags, re.search("(?i)ab", "AB").group(), re.search("(?s).", "\n").group(), re.search("(?i:a)b", "Ab").group()]

[re.escape("a.b*c d-e_f/g:h@é#&~\n"), re.escape("")]

[re.search(r"\w+", "né1_").group(), re.search(r"\w+", "né1_", re.ASCII).group(), re.search(r"\d", "٣", re.A), re.search(r"\d", "٣").group(), re.search(r"\s", "\x1c").group(), re.search(r"\s", "\u00a0", re.A)]

[re.search(r"a{,2}", "aaa").group(), re.search(r"a{2}", "aaa").group(), re.search(r"a{", "a{").group(), re.search(r"{a}", "{a}").group(), re.search(r"x{1,}?", "xx").group(), re.search("(a)(?(1)b|c)", "ab").group(), re.search(r"(?P<q>['\"]).*?(?P=q)", "x 'y' z").group(), re.search(r"(.)\1", "abb").group()]

[re.search(r"""
    \d+  # a number
    \ x  # and a space
""", "12 x", re.X).group(), re.search("[]a]+", "x]a").group(), re.search("[^]a]+", "x]a").group(), re.search(r"[\w.-]+@[\w-]+", "to a.b-c@d-e now").group()]

re.compile("a[b")

re.compile("(a")

re.compile("a)")

re.compile("*a")

re.compile("a**")

re.compile("a\\")

re.compile(r"\q")

re.compile("[b-a]")

re.compile("a\n(b")

re.compile("(?P<n>a)(?P<n>b)")

try:
    re.compile("x(")
except re.error as e:
    r = [e.msg, e.pattern, e.pos, str(e)]
r

re.search("a", 5)

re.search("a", None)

[re.search(r"\Aa\Z", "a\n"), re.search(r"a$", "a\n").span(), re.search(r"(?m)^b$", "a\nb\nc").span(), re.search("a.c", "a\nc"), re.search("(?:ab)+?", "abab").span()]

[bool(re.search("[\U0001F300-\U0001FAFF]", "x🎉")), re.sub(r"[^\x20-\x7e]", "", "aé\tb"), re.search(r"[\u4e00-\u9fff]+", "ab漢字").group(), re.search(r"\u00e9\x41", "éA").group()]
