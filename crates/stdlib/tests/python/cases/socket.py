import socket, os

[int(socket.AF_INET), int(socket.AF_INET6), int(socket.AF_UNIX), int(socket.AF_UNSPEC), int(socket.SOCK_STREAM), int(socket.SOCK_DGRAM), socket.SOL_SOCKET, socket.SO_REUSEADDR, socket.SO_KEEPALIVE, socket.SO_PEERCRED, socket.SO_RCVTIMEO, socket.IPPROTO_TCP, socket.IPPROTO_IPV6, socket.IPV6_V6ONLY, socket.TCP_KEEPIDLE, socket.TCP_KEEPINTVL, socket.TCP_KEEPCNT, int(socket.MSG_PEEK), socket.SHUT_RD, socket.SHUT_WR, socket.SHUT_RDWR]

[isinstance(socket.gethostname(), str), socket.gethostname() == os.uname().nodename]

[(int(a), int(b), c, d, e) for a, b, c, d, e in socket.getaddrinfo("127.0.0.1", 80, type=socket.SOCK_STREAM)]

[(int(a), int(b), c, d, e) for a, b, c, d, e in socket.getaddrinfo("::1", "443", socket.AF_INET6, socket.SOCK_STREAM)]

[(int(a), int(b), c, d, e) for a, b, c, d, e in socket.getaddrinfo(None, 0, socket.AF_INET, socket.SOCK_STREAM)]

[len(socket.getaddrinfo("127.0.0.1", 80)), socket.getaddrinfo("127.0.0.1", None, socket.AF_INET, socket.SOCK_STREAM)[0][4]]

try:
    socket.getaddrinfo("no-such-host.invalid", 80, flags=socket.AI_NUMERICHOST)
except socket.gaierror as error:
    r = [type(error).__name__, error.errno, error.strerror, str(error), isinstance(error, OSError)]
r

s = socket.socket()
[int(s.family), int(s.type), s.proto, s.gettimeout(), s.fileno() > 2, s.close(), s.fileno(), s.close()]

s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
s.setsockopt(socket.SOL_SOCKET, socket.SO_KEEPALIVE, 1)
s.setsockopt(socket.IPPROTO_TCP, socket.TCP_KEEPIDLE, 30)
s.setsockopt(socket.IPPROTO_TCP, socket.TCP_KEEPINTVL, 10)
s.setsockopt(socket.IPPROTO_TCP, socket.TCP_KEEPCNT, 3)
s.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, True)
[s.getsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR), s.getsockopt(socket.SOL_SOCKET, socket.SO_KEEPALIVE), s.getsockopt(socket.IPPROTO_TCP, socket.TCP_KEEPIDLE), s.getsockopt(socket.IPPROTO_TCP, socket.TCP_KEEPINTVL), s.getsockopt(socket.IPPROTO_TCP, socket.TCP_KEEPCNT), s.getsockopt(socket.SOL_SOCKET, socket.SO_TYPE), s.getsockopt(socket.SOL_SOCKET, socket.SO_ERROR), s.close()]

s = socket.socket(socket.AF_INET6, socket.SOCK_STREAM)
s.setsockopt(socket.IPPROTO_IPV6, socket.IPV6_V6ONLY, 0)
first = s.getsockopt(socket.IPPROTO_IPV6, socket.IPV6_V6ONLY)
s.bind(("::", 0))
[first, s.getsockname()[0], s.getsockname()[2:], s.close()]

s = socket.socket()
s.bind(("", 0))
[s.getsockname()[0], s.getsockname()[1] > 0, s.close()]

s = socket.socket()
s.bind(("127.0.0.1", 0))
s.listen()
port = s.getsockname()[1]
c = socket.create_connection(("127.0.0.1", port), timeout=5)
p, address = s.accept()
c.sendall(b"hello")
first = [p.recv(3, socket.MSG_PEEK), p.recv(100), address == c.getsockname(), c.getpeername() == ("127.0.0.1", port), c.gettimeout()]
c.shutdown(socket.SHUT_WR)
first.append(p.recv(10))
first.append(p.send(b"abc"))
first.append(c.recv(10))
[x.close() for x in (p, c, s)]
first

s = socket.socket()
s.bind(("127.0.0.1", 0))
port = s.getsockname()[1]
s.close()
try:
    socket.create_connection(("127.0.0.1", port), 2)
except OSError as error:
    r = [type(error).__name__, error.errno, str(error)]
r

s = socket.socket()
s.bind(("127.0.0.1", 0))
port = s.getsockname()[1]
s.close()
c = socket.socket()
r = [c.connect_ex(("127.0.0.1", port)), c.close()]
r

s = socket.socket()
s.bind(("127.0.0.1", 0))
s.listen(1)
s.settimeout(0.05)
try:
    s.accept()
except TimeoutError as error:
    r = [type(error).__name__, str(error), error.errno, s.gettimeout(), isinstance(error, socket.timeout)]
s.close()
r

s = socket.socket()
s.bind(("127.0.0.1", 0))
s.listen(1)
s.setblocking(False)
try:
    s.accept()
except OSError as error:
    r = [type(error).__name__, str(error), error.errno, s.gettimeout()]
s.setblocking(True)
r.append(s.gettimeout())
s.close()
r

s = socket.socket()
s.close()
s.getsockname()

socket.socket().settimeout(-1)

socket.socket().bind("127.0.0.1")

socket.socket().bind(("127.0.0.1", 70000))

socket.socket().connect(("127.0.0.1", -1))

socket.socket().connect(["127.0.0.1", 80])

s = socket.socket()
s.bind(("127.0.0.1", 0))
t = socket.socket()
try:
    t.bind(s.getsockname())
except OSError as error:
    r = [type(error).__name__, error.errno, str(error)]
r

path = os.path.join(T, "s")
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.bind(path)
s.listen(5)
c = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
c.connect(path)
p, address = s.accept()
who = p.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12)
r = [s.getsockname() == path, address, c.getpeername() == path, who == b''.join([os.getpid().to_bytes(4, 'little'), os.getuid().to_bytes(4, 'little'), os.getgid().to_bytes(4, 'little')])]
[x.close() for x in (p, c, s)]
r

s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.connect(os.path.join(T, "nothing"))

s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.connect("x" * 200)

s = socket.socket()
s.bind(("127.0.0.1", 0))
s.listen()
c = socket.create_connection(s.getsockname())
p, _ = s.accept()
out = p.makefile("wb")
r = [out.write(b"one\ntwo\n"), out.flush(), out.close(), p.close()]
into = c.makefile("rb")
r += [into.readline(), into.readline(), into.readline()]
r

with socket.socket() as s:
    r = s.fileno() > 0
[r, s.fileno()]

s = socket.socket()
number = s.detach()
t = socket.socket(socket.AF_INET, socket.SOCK_STREAM, 0, number)
[number > 2, s.fileno(), t.fileno() == number, t.close()]

s = socket.socket()
s.setsockopt(socket.SOL_SOCKET, 9999, 1)

s = socket.socket()
s.setsockopt(socket.SOL_SOCKET, socket.SO_RCVTIMEO, bytes(8) + (50000).to_bytes(8, "little"))
s.bind(("127.0.0.1", 0))
s.listen()
s.accept()
