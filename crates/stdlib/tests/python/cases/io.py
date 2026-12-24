import io, os

with open("a", "w") as f:
    r = [f.write("a\nbé\n"), f.tell(), f.name, f.mode, f.closed, f.encoding, f.writable(), f.readable()]
r + [f.closed]

open("a", "w").write("one\ntwo\r\nthree\rfour")
f = open("a")
r = [f.readline(), f.readline(), f.read(3), f.read(), f.read(), f.readline()]
f.close()
r

open("a", "w", newline="").write("one\ntwo\r\nthree\rfour")
[open("a").read(), open("a", newline="").read(), open("a", newline="").readlines(), open("a", newline="\n").readlines(), open("a", newline="\r").readlines(), open("a", "rb").readlines(), list(open("a"))]

open("a", "w", newline="\r\n").write("a\nb")
open("a", "rb").read()

open("a", "wb").write(b"a\xffb")
open("a", encoding="utf-8").read()

open("a", "wb").write(b"a\xffb\xc3")
[open("a", encoding="utf-8", errors="replace").read(), open("a", encoding="utf-8", errors="ignore").read(), open("a", encoding="latin-1").read(), open("a", errors="backslashreplace").read()]

open("a", "w", encoding="ascii").write("é")

open("a", "wb").write(b"\xef\xbb\xbfabc")
[open("a", encoding="utf-8-sig").read(), open("a", encoding="utf-8").read()]

open("nope")

open(T)

open("a", "x").close()
open("a", "x")

open("a", "q")

open("a", "rw")

open("a", "")

open("a", "rb", encoding="utf-8")

open("a", encoding="nope") if False else open("a", "wb", buffering=0).write(b"abc")

f = open("a", "w")
f.read()

f = open("a", "wb")
f.write("a")

f = open("a", "w")
f.write(b"a")

f = open("a", "w")
f.close()
f.write("a")

f = open("a", "w+")
f.write("hello world")
f.seek(0)
r = [f.read(5), f.tell()]
f.seek(6)
r.append(f.read())
f.seek(0, 2)
f.write("!")
f.seek(0)
r + [f.read(), f.seek(3), f.truncate(), f.seek(0), f.read()]

f = open("a", "wb+")
f.write(b"0123456789")
f.seek(-3, 2)
r = [f.read(), f.tell(), f.seek(2), f.read(2), f.seek(1, 1), f.read(1)]
f.close()
r

open("a", "w").write("ab")
f = open("a", "a")
r = [f.tell(), f.write("c"), f.tell()]
f.close()
r + [open("a").read()]

f = open("a", "w")
f.writelines(["a", "b\n"])
f.flush()
r = [open("a").read(), f.fileno() > 2, f.isatty(), f.seekable()]
r

s = io.StringIO()
r = [s.write("abc"), s.getvalue(), s.tell(), s.seek(1), s.read(), s.read()]
s.seek(0)
s.write("X")
r + [s.getvalue(), s.truncate(2), s.getvalue(), s.closed]

s = io.StringIO("a\nb\r\nc")
[s.readline(), s.readlines(), list(io.StringIO("x\ny")), io.StringIO("a\r\nb", newline=None).read()]

b = io.BytesIO(b"abc\ndef")
[b.read(2), b.readline(), b.read(), b.getvalue(), b.seek(0), b.read(-1), len(b.getbuffer()), io.BytesIO().read()]

b = io.BytesIO()
b.write(b"abc")
b.seek(5)
b.write(b"x")
b.getvalue()

b = io.BytesIO()
b.write("a")

s = io.StringIO()
s.write(b"a")

s = io.StringIO("a")
s.close()
s.read()

io.StringIO(5)

b = io.BytesIO(b"abc")
b.seek(-1)

s = io.StringIO("abc")
s.seek(1, 1)

[isinstance(io.StringIO(), io.TextIOBase), isinstance(io.BytesIO(), io.IOBase), isinstance(open("a", "w"), io.TextIOWrapper), isinstance(open("a", "wb"), io.BufferedIOBase), issubclass(io.UnsupportedOperation, OSError) if False else io.DEFAULT_BUFFER_SIZE > 0, io.SEEK_SET, io.SEEK_END]

half = b"a\xe9\xc3\xbc\nb".decode("ascii", "surrogateescape")
paper = io.StringIO()
paper.write(half)
paper.seek(0)
[paper.readline() + paper.read() == half, paper.getvalue().encode("ascii", "surrogateescape"), io.StringIO(half).read(4).encode("ascii", "surrogateescape")]
