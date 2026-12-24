import urllib.parse as u
from urllib.parse import urlsplit, urlparse, urljoin, quote, unquote

urlsplit("https://user:pa%20ss@Example.COM:8080/a/b;c?x=1&y=2#frag")

p = urlsplit("https://user:pass@Example.COM:8080/a/b;c?x=1&y=2#frag")
[p.scheme, p.netloc, p.path, p.query, p.fragment, p.hostname, p.port, p.username, p.password, p.geturl(), p[1], len(p), tuple(p), p == urlsplit("https://user:pass@Example.COM:8080/a/b;c?x=1&y=2#frag")]

[urlsplit(x) for x in ("", "a", "/a?b", "//host/x", "mailto:a@b", "HTTP://x", "a:b:c", "1a:b", "http:///x", "  http://x y ", "ht\ntp://a\tb", "x://", "http://a?b?c#d#e", "http://[::1]:80/", "://a", "file:///etc/x", "tel:+123")]

[urlparse(x) for x in ("http://a/b;c;d?e", "http://a/b;x/c;d", "ftp://a/b;t=i", "foo://a/b;c")]

[(urlsplit(x).hostname, urlsplit(x).port) for x in ("http://A:80", "http://[FE80::1%Eth0]:8", "http://a", "http://a:", "//:5", "http://a@b@C", "x")]

urlsplit("http://a:x/").port

urlsplit("http://a:99999/").port

urlsplit("http://[::1/")

urlsplit("http://[1.2.3.4]/")

urlsplit("http://[zz]/")

urlsplit("http://x[::1]/")

urlsplit("http://a\u2100b/")

p = urlsplit("http://a/b?c")
[p._replace(query="", path="/x").geturl(), p._replace(scheme="https"), p._asdict()]

[u.urlunsplit(("http", "a", "b", "c", "d")), u.urlunsplit(("", "", "//a", "", "")), u.urlunsplit(["file", "", "/x", "", ""]), u.urlunsplit(("x", "", "y", "", "")), u.urlunparse(("http", "a", "/b", "p", "q", "f")), u.urlunsplit(urlsplit("http://a/b?c#d"))]

[urljoin("http://a/b/c/d;p?q", x) for x in ("g", "./g", "g/", "/g", "//g", "?y", "g?y", "#s", "g#s", ";x", "", ".", "./", "..", "../", "../g", "../..", "../../../g", "g:h", "http:g", "g/./h", "g/../h", "/../g")]

[urljoin("", "a"), urljoin("a", "b"), urljoin("http://a", "b"), urljoin("http://a/b/", "c"), urljoin("mailto:a", "b"), urljoin("ws://a/b", "c"), urljoin("http://a//b//c", "d"), urljoin("http://a?x", "?y")]

[quote("a b/c?é~_.-"), quote("a/b", safe=""), quote("a+b&c", "+&"), quote(b"\xff a"), u.quote_plus("a b/c+"), u.quote_plus(" ", safe=" "), quote("é", encoding="latin-1"), quote("")]

[unquote("a%20b%2Fc%C3%A9"), unquote("%zz%"), unquote("%ff"), unquote("%C3é%A9"), unquote("a+b"), u.unquote_plus("a+b%2B"), u.unquote_to_bytes("%ff%00a"), unquote(b"%41"), unquote("%e9", encoding="latin-1")]

[u.parse_qs("a=1&b=2&a=3&c=&d"), u.parse_qs("a=1&c=&d", keep_blank_values=True), u.parse_qsl("a=1&b=%20x+y&a=2"), u.parse_qsl(""), u.parse_qsl("a=1;b=2", separator=";"), u.parse_qsl("a=b=c")]

u.parse_qsl("a&b=1", strict_parsing=True)

u.parse_qsl("a=1&b=2&c=3", max_num_fields=2)

[u.urlencode({"a": 1, "b": "x y", "c": "é&"}), u.urlencode([("a", None), ("b", True), ("c", b"\xff")]), u.urlencode({"a": [1, 2]}), u.urlencode({"a": [1, "x"], "b": "cd"}, doseq=True), u.urlencode({"a": "x y"}, quote_via=quote), u.urlencode({"a": "/"}, safe="/")]

u.urlencode([(1, 2, 3)])

[u.urldefrag("http://a/b#c"), u.urldefrag("http://a/b")]
