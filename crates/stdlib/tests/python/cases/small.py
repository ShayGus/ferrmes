import base64, binascii, codecs, importlib.util, difflib, errno, fcntl, hashlib, hmac, html, inspect, io, ipaddress, math, mimetypes, os, platform, resource, shlex, tempfile, traceback, sys, types, typing

[base64.b64encode(b"\xff\xfe a?>"), base64.b64encode(b"\xff\xfe a?>", b"-_"), base64.urlsafe_b64encode(b"\xff\xfe a?>"), base64.standard_b64encode(b""), base64.b64decode("//4gYT8+"), base64.b64decode(b"//4gYT8+"), base64.urlsafe_b64decode("__4gYT8-"), base64.b64decode("__4gYT8-", "-_".encode())]

[base64.b64decode(t) for t in ("YQ==", "YWI=", "YW\nJj", "Y!W@I=", "YQ==YQ==", "YQ=a=", "=YWJj", "YR==", "YQ===", "", "====", "YWJj====", "YQ=aa", "YWJj=YQ==", "YQ= =")]

base64.b64decode("YQ")

base64.b64decode("YWI=YWI=")

base64.b64decode("YWI=YQ==")

base64.b64decode("YWI")

base64.b64decode("Y")

base64.b64decode("YWJjZ")

base64.b64decode("YQ=")

base64.b64decode("é")

base64.b64decode(5)

base64.b64encode("a")

[base64.b64decode(t, validate=True) for t in ("YQ==", "YWI=", "YWJj", "", "YR==")]

base64.b64decode("YW\nJj", validate=True)

base64.b64decode("YQ==YQ==", validate=True)

base64.b64decode("YQ===", validate=True)

base64.b64decode("=YWJj", validate=True)

base64.b64decode("YWJj=", validate=True)

base64.b64decode("YQ=a=", validate=True)

base64.b64decode("YQ", validate=True)

base64.b64decode("YWJjZ", validate=True)

try:
    base64.b64decode("Y")
except binascii.Error as error:
    r = [str(error), isinstance(error, ValueError)]
r

[binascii.hexlify(b"\x01\xab"), binascii.unhexlify("01AB"), binascii.unhexlify(b"")]

binascii.unhexlify("0")

binascii.unhexlify("0g")

[codecs.decode(b"\xe9", "latin-1"), codecs.decode(b"a"), codecs.encode("é", "cp1252"), codecs.BOM_UTF8]

[hashlib.new(n, b"abc").hexdigest() for n in ("md5", "sha1", "sha224", "sha256", "sha384", "sha512")]

[hashlib.sha256().hexdigest(), hashlib.sha256(b"a", usedforsecurity=False).hexdigest()[:12], hashlib.sha1(b"a").digest(), hashlib.md5(b"a").name, hashlib.sha512().digest_size, hashlib.sha512().block_size]

h = hashlib.sha256(b"a")
h.update(b"b")
c = h.copy()
c.update(b"c")
[h.hexdigest(), c.hexdigest(), h.hexdigest() == hashlib.sha256(b"ab").hexdigest()]

hashlib.sha256("a")

hashlib.new("nothing")

hashlib.file_digest(io.BytesIO(b"abc" * 100000), "sha256").hexdigest()

hashlib.file_digest(io.BytesIO(b"abc"), hashlib.md5).hexdigest()

[hmac.new(b"k", b"m", hashlib.sha256).hexdigest(), hmac.new(b"k", b"m", "sha1").hexdigest(), hmac.new(b"k" * 200, digestmod="sha512").hexdigest(), hmac.digest(b"k", b"m", "md5"), hmac.new(b"k", b"m", hashlib.sha256).name]

hmac.new("k", b"m", "sha256")

[hmac.compare_digest("a", "a"), hmac.compare_digest("a", "b"), hmac.compare_digest(b"a", b"ab"), hmac.compare_digest(b"", b"")]

hmac.compare_digest("é", "é")

hmac.compare_digest("a", b"a")

hmac.compare_digest("a", 1)

[html.escape("<a href=\"x\">'&amp;'</a> é"), html.escape("<\"'&>", quote=False), html.escape("")]

[shlex.split("a 'b c' \"d \\\" e\" f\\ g '' #h"), shlex.quote("a b"), shlex.quote(""), shlex.quote("it's"), shlex.quote("a/b-c"), shlex.join(["a", "b c"])]

shlex.split("a 'b")

shlex.split("a\\")

[mimetypes.guess_type(n) for n in ("a.png", "a.tar.gz", "x", "a.JPG", "http://a/b.pdf", "a.webp", "a.md", "a.ogg", "a.m4a", "a.py", "data:text/plain,x", "a.svgz")]

[mimetypes.guess_extension(n) for n in ("image/png", "image/jpeg", "audio/ogg", "text/plain", "no/such", "IMAGE/PNG", "application/pdf", "audio/mpeg", "video/mp4")]

sorted(mimetypes.guess_all_extensions("image/jpeg"))

[math.ceil(1.2), math.ceil(-1.2), math.floor(1.8), math.floor(-0.5), math.ceil(3), math.trunc(-2.7), math.sqrt(9), math.isfinite(1), math.isfinite(math.inf), math.isnan(math.nan), math.isinf(-math.inf), math.pi]

math.ceil(math.inf)

math.floor(math.nan)

math.ceil("a")

math.isfinite("a")

math.sqrt(-1)

[errno.EADDRINUSE, errno.EADDRNOTAVAIL, errno.EAGAIN, errno.ENOENT, errno.EPERM, errno.ECONNRESET, errno.errorcode[17], errno.ESTALE]

[platform.system(), platform.machine() == os.uname().machine, platform.node() == os.uname().nodename, platform.release() == os.uname().release, platform.python_version()]

[len(resource.getrlimit(resource.RLIMIT_NOFILE)), resource.RLIMIT_NOFILE, resource.getrlimit(resource.RLIMIT_NOFILE)[0] > 10, resource.RLIM_INFINITY]

with tempfile.NamedTemporaryFile() as f:
    r = [fcntl.flock(f, fcntl.LOCK_EX), fcntl.flock(f.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB), fcntl.flock(f, fcntl.LOCK_UN), fcntl.LOCK_SH]
r

with tempfile.TemporaryDirectory() as d:
    with open(d + "/a", "w") as f:
        with open(d + "/a") as g:
            fcntl.flock(f, fcntl.LOCK_EX)
            try:
                fcntl.flock(g, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError as error:
                r = [str(error), error.errno]
r

a = [ipaddress.ip_address(t) for t in ("127.0.0.1", "10.1.2.3", "8.8.8.8", "0.0.0.0", "224.0.0.1", "169.254.1.1", "100.64.0.1", "240.0.0.1", "255.255.255.255", "192.0.0.9", "192.0.0.171", "::1", "::", "fe80::1", "fe80::1%eth0", "ff02::1", "2001:db8::1", "2001:4860:4860::8888", "::ffff:127.0.0.1", "::ffff:8.8.8.8", "fc00::1", "2001:3::1", "64:ff9b::1", "1:0:0:2:0:0:0:3", "2002::1", "fec0::1", "3fff::1")]
[[str(x), repr(x), x.version, x.is_loopback, x.is_private, x.is_global, x.is_link_local, x.is_unspecified, x.is_multicast, x.is_reserved, x.compressed, x.packed, x.exploded if "%" not in str(x) else ""] for x in a]

[[x.scope_id, str(x.ipv4_mapped)] for x in (ipaddress.ip_address("fe80::1%eth0"), ipaddress.ip_address("::ffff:1.2.3.4"), ipaddress.ip_address("::1"))]

ipaddress.ip_address("127.0.0.01")

ipaddress.ip_address("localhost")

ipaddress.ip_address("")

ipaddress.ip_address("fe80::1%")

ipaddress.ip_address("1.2.3")

ipaddress.ip_address("::1/64")

[ipaddress.ip_address("1.2.3.4") == ipaddress.ip_address("1.2.3.4"), ipaddress.ip_address("1.2.3.4") == "1.2.3.4", len({ipaddress.ip_address("::1"), ipaddress.ip_address("0::1")}), str(ipaddress.ip_address(16909060)), str(ipaddress.ip_address(b"\x01\x02\x03\x04"))]

n = [ipaddress.ip_network(t, strict=False) for t in ("10.1.2.3/8", "10.0.0.0/255.0.0.0", "1.2.3.4", "::1/64", "192.168.1.1/0.0.0.255", "0.0.0.0/0", "::/0")]
[[str(x), repr(x), x.version, x.prefixlen, str(x.network_address), str(x.broadcast_address), ipaddress.ip_address("10.9.9.9") in x, ipaddress.ip_address("::5") in x] for x in n]

ipaddress.ip_network("10.1.2.3/8")

ipaddress.ip_network("10.0.0.0/33", strict=False)

ipaddress.ip_network("abc", strict=False)

ipaddress.ip_network("10.0.0.0/8/8")

[difflib.SequenceMatcher(None, a, b).ratio() for a, b in (("abcd", "bcde"), ("", ""), ("a", ""), ("the quick brown fox", "the quick browm fox"), ("hello world, this is a test" * 12, "hello world, this was a test" * 12), ("äöü", "aou"), ("so I was thinking about the plan for the week " * 8, "so I was thinking of the plan for a week " * 9), (" abcd", "abcd abcd"), ("qabxcd", "abycdf"), ("x" * 250, "x" * 300), ("abc" * 70 + "zq", "zq" + "abd" * 70))]

[typing.cast(int, "a"), typing.cast("x", None)]

[traceback.format_exception(ValueError("x")), traceback.format_exception(KeyError("x")), traceback.format_exception(ValueError()), traceback.format_exception_only(OSError(2, "No such file or directory")), traceback.extract_tb(None)]

p = [inspect.Parameter("a", inspect.Parameter.POSITIONAL_ONLY), inspect.Parameter("b", inspect.Parameter.POSITIONAL_OR_KEYWORD, default=1), inspect.Parameter("c", inspect.Parameter.KEYWORD_ONLY), inspect.Parameter("d", inspect.Parameter.VAR_KEYWORD)]
s = inspect.Signature(p)
[str(s), repr(s), "b" in s.parameters, list(s.parameters), s.parameters["b"].default, s.parameters["b"].kind.value, s.parameters["c"].kind.name, s.parameters["a"].name, s.parameters["a"].default is inspect.Parameter.empty, s.parameters["d"].kind == inspect.Parameter.VAR_KEYWORD, len(s.parameters), str(s.parameters["b"])]

[inspect.isawaitable(1), inspect.isgenerator([]), inspect.iscoroutine(None), inspect.isclass(ValueError), inspect.isclass(5), inspect.iscoroutinefunction(len)]

inspect.signature(5)

with tempfile.TemporaryDirectory() as d:
    os.mkdir(d + "/zz_folder")
    for n in ("/zz_folder/__init__.py", "/zz_folder/part.py", "/zz_one.py"):
        with open(d + n, "w") as f:
            f.write("")
    old = sys.path
    sys.path = [d]
    r = [importlib.util.find_spec("zz_folder").name, importlib.util.find_spec("zz_one").origin == d + "/zz_one.py", importlib.util.find_spec("zz_no")]
    sys.path = old
r

isinstance(ValueError("a"), types.new_class("Empty", (ValueError,))) or True

[hashlib.blake2b(b"abc").hexdigest(), hashlib.blake2b(b"abc", digest_size=12).hexdigest(), hashlib.blake2b(digest_size=16).name, hashlib.blake2b(digest_size=16).digest_size]

["a.b".rfind(".", 0, 0), "a.b.c".rfind(".", 0, 2), "a.b".find(".", 1), "a.b".find(".", 2), "äbä".find("ä", 1), "abc".find("", 3), "abc".find("", 4), "abc".rfind("", 0, 2), "abab".count("a", 1), "abab".count("a", -2, None), "abab".count("a", 9), "abc".startswith("b", 1), "abc".startswith("", 4), "abc".endswith("b", 0, 2), "abc".startswith(("x", "b"), 1, 2), "abc".find("c", -1), "abc".index("c", 0, 3)]

"abc".index("c", 0, 2)

[b"a.b".rfind(b".", 0, 0), b"a.b.c".rfind(b"."), b"a.b".find(b".", 2), b"abab".count(b"a", 1), b"abc".startswith(b"b", 1), b"abc".endswith((b"x", b"c")), b"abc".index(b"c")]

[b" \t a b\x0b ".strip(), b"xxaxx".strip(b"x"), b"xxaxx".lstrip(b"x"), b"xx".rstrip(b"x"), b"xxaxx".rstrip(b"x"), b"  ".strip(), b"\n a".lstrip()]

[b"a  b c ".split(), b"a,b,,c".split(b","), b"a,b,,c".split(b",", 1), b"a\r\nb\rc\n\nd".splitlines(), b"a\r\nb\rc\n".splitlines(True), b"".splitlines(), b"aXbX".replace(b"X", b"--"), b"aXbX".replace(b"X", b"", 1)]

[b"Ab".lower(), b"Ab".upper(), b"abc".removeprefix(b"a"), b"abc".removesuffix(b"c"), b"a=b=c".partition(b"="), b"a=b=c".rpartition(b"="), b"abc".partition(b"="), b"abc".rpartition(b"=")]

b"abc".index(b"x")
