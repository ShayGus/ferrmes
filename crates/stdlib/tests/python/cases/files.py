import os, os.path, stat, shutil, tempfile, pathlib, fnmatch, io, errno
from pathlib import Path, PurePosixPath

[os.path.join("a", "b"), os.path.join("a/", "b"), os.path.join("a", "/b"), os.path.join("a", ""), os.path.join("", "b"), os.path.join("a", "b", "c")]

[os.path.normpath(x) for x in ("a/../b", "//a//b", "///a", "a/./b/", "", "../a/..", "/..", "a/b/../../..")]

[os.path.split(x) for x in ("a/b", "/a", "/", "a/b/", "a", "")], [os.path.dirname("a//b"), os.path.basename("a/b/")]

[os.path.splitext(x) for x in ("a.txt", "a.b.c", ".bashrc", "a/.b", "a.", "a/b.c/d", "..a", "...a.b")]

[os.path.isabs("/a"), os.path.isabs("a"), os.path.commonprefix(["abc", "abd"]), os.path.commonpath(["/a/b", "/a/c"]), os.path.relpath("/a/b/c", "/a/d"), os.path.relpath("/a", "/a"), os.path.normcase("A")]

os.path.commonpath(["/a", "b"])

os.path.relpath("")

[os.path.expanduser("~"), os.path.expanduser("~/x"), os.path.expanduser("a~"), os.path.expanduser("~nobodyatall/x"), os.path.expandvars("$HOME/${HOME}x$NOPE"), os.path.expanduser("~root")]

os.path.join(1, "a")

os.fspath(5)

[os.fspath("a"), os.fspath(Path("a/b")), os.fsencode("é"), os.fsdecode(b"a")]

[os.path.exists(T), os.path.isdir(T), os.path.isfile(T), os.path.islink(T), os.path.exists("nope"), os.path.lexists("nope")]

os.makedirs("a/b/c")
os.makedirs("a/b/c", exist_ok=True)
open("a/x.txt", "w").write("hello")
[sorted(os.listdir("a")), os.path.getsize("a/x.txt"), sorted((e.name, e.is_dir(), e.is_file()) for e in os.scandir("a")), [(r, sorted(d), f) for r, d, f in os.walk("a")]]

os.makedirs("a")
os.makedirs("a")

os.mkdir("x/y")

os.listdir("nope")

os.remove("nope")

os.rmdir("nope")

os.unlink(T)

os.rename("nope", "x")

os.stat("nope")

os.readlink(T)

os.mkdir("a")
os.rmdir("a")
os.chdir("/") if False else os.listdir(".")

open("a", "w").write("1")
open("b", "w").write("22")
os.replace("a", "b")
os.symlink("b", "c")
os.link("b", "d")
[sorted(os.listdir()), os.readlink("c"), os.path.realpath("c"), os.path.islink("c"), os.path.samefile("b", "d"), os.stat("b").st_nlink, open("c").read()]

open("a", "w").write("abc")
os.chmod("a", 0o640)
s = os.stat("a")
[stat.S_ISREG(s.st_mode), stat.S_ISDIR(s.st_mode), stat.S_IMODE(s.st_mode), s.st_size, s[6], stat.filemode(s.st_mode), oct if False else s.st_mode]

open("a", "w").close()
os.utime("a", (100, 200.5))
s = os.stat("a")
[s.st_atime, s.st_mtime, s.st_mtime_ns, os.path.getmtime("a")]

open("a", "w").close()
os.utime("a", ns=(5, 1700000000123456789))
[os.stat("a").st_mtime_ns, os.stat("a").st_atime_ns]

fd = os.open("a", os.O_CREAT | os.O_WRONLY | os.O_EXCL, 0o600)
n = os.write(fd, b"hello")
os.fsync(fd)
os.close(fd)
fd = os.open("a", os.O_RDONLY)
r = [n, os.read(fd, 3), os.lseek(fd, 0, 0), os.read(fd, 100), os.read(fd, 5), os.fstat(fd).st_size]
os.close(fd)
r

os.open("nope", os.O_RDONLY)

os.close(987654)

fd = os.open("a", os.O_CREAT | os.O_WRONLY)
with os.fdopen(fd, "w", encoding="utf-8") as f:
    f.write("é\n")
open("a", "rb").read()

r, w = os.pipe()
os.write(w, b"ab")
os.close(w)
x = [os.read(r, 10), os.read(r, 10)]
os.close(r)
x

[os.sep, os.pathsep, os.linesep, os.name, os.curdir, os.pardir, os.devnull, os.F_OK, os.R_OK, os.W_OK, os.X_OK, os.EX_OK, os.WNOHANG, os.O_APPEND, os.SEEK_END]

[os.access(T, os.W_OK), os.access("nope", os.F_OK), os.getcwd() == T, os.getpid() > 1, os.getppid() >= 0, os.cpu_count() > 0, os.strerror(2), len(os.urandom(5)), os.sysconf("SC_PAGE_SIZE")]

os.kill(99999999, 0)

os.environ["A"] = "1"
os.environ.setdefault("A", "2")
os.environ.update({"B": "3"})
os.putenv("C", "4") if False else None
[os.environ["A"], os.environ.get("NOPE"), os.getenv("B"), os.getenv("NOPE", "d"), "A" in os.environ, os.environ.pop("B"), os.environ.pop("B", None), sorted(os.environ), len(os.environ), dict(os.environ)["A"]]

os.environ["NOPE"]

os.environ["A"] = 5

os.environ.pop("NOPE")

del os.environ["NOPE"]

p = Path("a/b.tar.gz")
[p, str(p), p.name, p.stem, p.suffix, p.suffixes, p.parent, p.parts, list(p.parents), p.with_suffix(".x"), p.with_name("c"), p.with_stem("d"), p / "e", "z" / p, p.joinpath("f", "g"), p.as_posix(), p.is_absolute()]

[Path("a//b/./c/"), Path(""), Path("."), Path("/"), Path("//a"), Path("///a"), Path("a", "b"), Path("a", "/b"), Path("..") / "a", Path(Path("x"), "y"), Path("a/..")]

[Path("a") == Path("a/"), Path("a") == "a", Path("a") < Path("b"), sorted([Path("b"), Path("a/c"), Path("a-b"), Path("a")]), Path("a") in {Path("a"): 1}, hash(Path("a")) == hash(Path("a")), Path("a") != Path("b")]

Path("a") < "b"

Path("a") / 5

Path(5)

Path("a").with_name("")

Path("a").with_name("b/c")

Path("/").with_name("b")

Path("a").with_suffix("b")

Path("/").with_suffix(".b")

Path("a.txt").with_suffix(""), Path("a.txt").with_suffix(".tar.gz"), Path(".bashrc").with_suffix(".x"), Path("a.").suffix, Path("a.").stem

Path("a.b").with_stem("")

[Path("/a/b/c").relative_to("/a"), Path("a/b").relative_to("a/b"), Path("/a/b").relative_to("/a/c", walk_up=True), Path("/a/b").is_relative_to("/a"), Path("/a/b").is_relative_to("/a/bc"), Path("a").is_relative_to("a/")]

Path("/a/b").relative_to("/c")

Path("a").relative_to("/a", walk_up=True)

[Path("a/b.py").match("*.py"), Path("a/b.py").match("a/*.py"), Path("/a/b.py").match("/*.py"), Path("a/b.py").match("b/*.py"), Path("a/b/c.py").full_match("a/**/*.py"), Path("a/b/c.py").full_match("*.py"), Path("A.PY").match("*.py")]

Path("a").match("")

[Path.home(), Path("~/x").expanduser(), Path("x").expanduser(), str(Path.cwd()) == T, Path("a").absolute(), Path("a/../b").resolve(), Path("a/../b").absolute(), Path("/a b/é").as_uri()]

Path("~nobodyatall").expanduser()

p = Path("d/e")
p.mkdir(parents=True)
p.mkdir(exist_ok=True)
f = p / "f.txt"
n = f.write_text("héllo\nx\r\ny\rz", encoding="utf-8")
[n, f.read_text(encoding="utf-8"), f.read_bytes(), f.exists(), f.is_file(), f.is_dir(), p.is_dir(), f.stat().st_size, f.is_symlink(), [str(x) for x in p.iterdir()], f.write_bytes(b"12"), f.read_text()]

Path("a/b").mkdir()

Path("a").mkdir()
Path("a").mkdir()

Path("a").write_text("x")
Path("a").mkdir(exist_ok=True)

Path("nope").read_text()

Path("nope").unlink()

Path("nope").unlink(missing_ok=True)
Path("nope").exists()

Path("a").write_text(5)

Path("a").write_bytes("x")

Path("nope").stat()

list(Path("nope").iterdir())

Path("a").touch()
Path("a").touch()
Path("a").touch(exist_ok=False)

a = Path("a")
a.write_text("1")
b = a.rename("b")
c = b.replace(Path("c"))
d = Path("d")
d.symlink_to("c")
e = Path("e")
e.hardlink_to("c")
c.chmod(0o600)
[b, c, a.exists(), d.is_symlink(), d.readlink(), d.resolve(), e.read_text(), c.samefile(e), c.stat().st_mode, d.lstat().st_size]

for x in ("a/b/c.py", "a/d.py", "e.py", "a/.h/i.py", "a/b/z.txt"):
    Path(x).parent.mkdir(parents=True, exist_ok=True)
    Path(x).write_text("")
[sorted(map(str, Path(".").glob(p))) if False else sorted(str(x) for x in Path(".").glob(p)) for p in ("*.py", "**/*.py", "*/*.py", "a/**", "**", "a/b/*", "nope/*", "a/*/", "*.p?", "[ae]*", "a/d.py", "**/b/*")]

for x in ("a/b/c.py", "a/d.py", "e.py", "a/.h/i.py"):
    Path(x).parent.mkdir(parents=True, exist_ok=True)
    Path(x).write_text("")
[sorted(str(x) for x in Path("a").rglob("*.py")), sorted(str(x) for x in Path(T).rglob("*")), sorted(str(x) for x in Path("a").rglob("b/*")), [(str(r), sorted(d), sorted(f)) for r, d, f in Path("a").walk()][0]]

list(Path("a").glob("/x"))

list(Path("a").glob(""))

with Path("a").open("w") as f:
    f.write("1\n2\n")
with Path("a").open() as f:
    x = f.readlines()
with Path("a").open("ab") as f:
    f.write(b"3")
[x, Path("a").read_text(), repr(f.name), f.mode]

Path("nope").open()

[type(Path("a")).__name__, isinstance(Path("a"), pathlib.PurePath), isinstance(Path("a"), os.PathLike), PurePosixPath("a/b").name, repr(PurePosixPath("a"))]

[fnmatch.fnmatch("a.py", "*.py"), fnmatch.fnmatch("A.PY", "*.py"), fnmatch.fnmatchcase("abc", "a[bx]c"), fnmatch.fnmatchcase("abc", "a[!b]c"), fnmatch.fnmatchcase("a/b", "a*"), fnmatch.filter(["a", "b", "ab"], "a*"), fnmatch.fnmatchcase("[x", "[x"), fnmatch.fnmatchcase("a]", "a[]]"), fnmatch.fnmatchcase("a\nb", "a?b"), fnmatch.fnmatchcase("-", "[a-]")]

open("s", "w").write("data")
os.chmod("s", 0o604)
os.utime("s", (10, 20))
os.mkdir("d")
r = [shutil.copyfile("s", "x"), shutil.copy("s", "y"), shutil.copy2("s", "d"), shutil.copy2("s", Path("z"))]
[r, stat.S_IMODE(os.stat("y").st_mode), os.stat("d/s").st_mtime, open("x").read()]

shutil.copyfile("nope", "x")

open("a", "w").close()
shutil.copyfile("a", "a")

os.mkdir("d")
shutil.copyfile("d", "x")

open("a", "w").close()
os.mkdir("d")
shutil.copyfile("a", "d")

open("a", "w").close()
shutil.copyfile("a", "nope/x")

os.makedirs("t/u")
open("t/a", "w").write("1")
open("t/u/b.pyc", "w").write("2")
os.symlink("a", "t/l")
r = [shutil.copytree("t", "v"), shutil.copytree("t", "w", symlinks=True, ignore=shutil.ignore_patterns("*.pyc"))]
[r, sorted(os.listdir("v")), os.path.islink("v/l"), os.path.islink("w/l"), os.listdir("w/u"), os.listdir("v/u")]

os.mkdir("a")
os.mkdir("b")
shutil.copytree("a", "b")

os.mkdir("a")
os.mkdir("b")
open("a/x", "w").close()
shutil.copytree("a", "b", dirs_exist_ok=True)
os.listdir("b")

shutil.copytree("nope", "b")

os.mkdir("a")
os.symlink("nope", "a/x")
shutil.copytree("a", "b")

os.makedirs("a/b")
shutil.rmtree("a")
shutil.rmtree("nope", ignore_errors=True)
os.listdir()

shutil.rmtree("nope")

open("a", "w").close()
shutil.rmtree("a")

os.mkdir("a")
os.symlink("a", "b")
shutil.rmtree("b")

r = []
shutil.rmtree("nope", onexc=lambda f, p, e: r.append((p, type(e).__name__)))
r

open("a", "w").write("1")
os.mkdir("d")
r = [shutil.move("a", "b"), shutil.move("b", "d"), shutil.move("d", "e")]
[r, os.listdir("e"), os.listdir()]

shutil.move("nope", "x")

open("a", "w").close()
os.mkdir("d")
open("d/a", "w").close()
shutil.move("a", "d")

[shutil.which("sh"), shutil.which("nopenope"), shutil.which("sh", path="/nope"), shutil.which("/bin/sh"), shutil.disk_usage("/").total > 0, len(shutil.disk_usage("/"))]

a = io.StringIO("abc")
b = io.StringIO()
shutil.copyfileobj(a, b)
b.getvalue()

d = tempfile.mkdtemp(prefix="p", suffix="s", dir=T)
fd, n = tempfile.mkstemp(".x", "y", T)
os.write(fd, b"1")
os.close(fd)
r = [os.path.basename(d)[0], d[-1], len(os.path.basename(d)), stat.S_IMODE(os.stat(d).st_mode), os.path.basename(n)[0], n[-2:], stat.S_IMODE(os.stat(n).st_mode), len(os.path.basename(n))]
r

with tempfile.TemporaryDirectory(dir=T) as d:
    open(d + "/x", "w").close()
    r = os.path.isdir(d)
[r, os.path.exists(d), os.path.dirname(d) == T]

with tempfile.NamedTemporaryFile("w", dir=T, suffix=".j", delete=False) as f:
    f.write("abc")
r = [open(f.name).read(), f.name[-2:]]
with tempfile.NamedTemporaryFile(dir=T) as f:
    f.write(b"abc")
    f.flush()
    r += [open(f.name).read(), os.path.exists(f.name)]
r + [os.path.exists(f.name), tempfile.gettempdir()]

tempfile.mkdtemp(dir=T + "/nope") if False else os.path.basename(tempfile.mktemp(dir=T))[:3]

[fnmatch.fnmatchcase(n, p) for n, p in (("a", "**"), ("a[", "a["), ("a[b", "a[*"), ("a]b", "a[]x]b"), ("a!", "a[!]]"), ("ab", "[!"), ("b", "[a-c]"), ("-", "[a-]"), ("é", "?"), ("a/b/c", "a*c"), ("", "*"), ("", "?"), ("\\", "\\"), ("b", "[c-a]"))]

[os.path.normpath(p) for p in ("//a/../b", "///a", "a/..", "../../a/./b//", "", "/..", "//", "a/b/../../..")] + [os.path.relpath(a, b) for a, b in (("/a/b", "/a"), ("/a", "/a/b/c"), ("/a", "/a"), ("x", "x/y"), ("/", "/a"))]
