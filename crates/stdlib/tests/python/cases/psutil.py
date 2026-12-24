import os, psutil, subprocess, time

p = psutil.Process()
[p.pid == os.getpid(), p.is_running(), p.status() in ("running", "sleeping", "disk-sleep"), p.ppid() == os.getppid(), len(p.cmdline()) > 0, len(p.name()) > 0, p.username(), list(p.uids()), p.uids().real == os.getuid(), p.uids()._fields, p.memory_info().rss > 1000000, p.memory_info()._fields, p.exe() != "", p.cwd() == os.getcwd()]

p = psutil.Process()
[abs(p.create_time() - time.time()) < 100, p._proc.create_time(monotonic=True) > 0, abs(p._proc.create_time() - p.create_time()) < 0.01, abs(p.create_time() - p._proc.create_time(monotonic=True) - psutil.boot_time()) < 0.01, p == psutil.Process(p.pid), p == psutil.Process(1), hash(p) == hash(psutil.Process(p.pid)), psutil.boot_time() == int(psutil.boot_time())]

psutil.Process(99999999)

psutil.Process(-1)

psutil.Process("a")

psutil.Process(1.5)

psutil.Process(2 ** 40)

try:
    psutil.Process(99999999)
except psutil.Error as error:
    r = [error.pid, error.name, error.msg, isinstance(error, psutil.NoSuchProcess), isinstance(error, psutil.AccessDenied), error.args]
r

[psutil.pid_exists(os.getpid()), psutil.pid_exists(99999999), psutil.pid_exists(-1), psutil.LINUX, psutil.WINDOWS, psutil.STATUS_ZOMBIE, psutil.CONN_LISTEN]

psutil.Process(1).wait(0)

psutil.Process(1).wait(timeout=0.01)

c = subprocess.Popen(["sleep", "30"])
time.sleep(0.05)
p = psutil.Process(c.pid)
r = [p.name(), p.cmdline(), p.status(), p.ppid() == os.getpid(), [x.pid == c.pid for x in psutil.Process().children()], p.is_running()]
p.terminate()
r.append(int(p.wait(5)))
r

c = subprocess.Popen(["sh", "-c", "sleep 30 & sleep 31; true"])
time.sleep(0.1)
p = psutil.Process(c.pid)
all = p.children(recursive=True)
r = [sorted(x.cmdline() for x in all), len(psutil.Process().children()), len(psutil.Process().children(recursive=True)), [x.pid for x in p.children()] == [x.pid for x in all], all[0].parent() == p]
for x in all:
    x.kill()
p.kill()
r += [int(p.wait(timeout=5))]
c.wait()
[r, p.is_running()]

c = subprocess.Popen(["sleep", "30"])
p = psutil.Process(c.pid)
c.kill()
c.wait()
try:
    r = p.status()
except psutil.NoSuchProcess as error:
    r = [error.pid == c.pid, error.msg, error.name]
r + [p.is_running(), p.wait(1)]

c = subprocess.Popen(["sleep", "30"])
time.sleep(0.05)
p = psutil.Process(c.pid)
n = p.name()
c.kill()
c.wait()
r = []
for f in ("cmdline", "terminate", "kill", "ppid", "username", "children", "memory_info"):
    try:
        getattr(p, f)()
    except psutil.Error as error:
        r.append([f, type(error).__name__, error.msg, error.name, error.pid == p.pid])
r

a = subprocess.Popen(["sleep", "0.1"])
b = subprocess.Popen(["sleep", "30"])
g, l = psutil.wait_procs([psutil.Process(a.pid), psutil.Process(b.pid)], timeout=0.5)
r = [[x.pid == a.pid for x in g], [x.pid == b.pid for x in l], g[0].returncode]
b.kill()
g, l = psutil.wait_procs(l, timeout=3)
r + [int(g[0].returncode), l]

c = subprocess.Popen(["sh", "-c", "exit 3"])
time.sleep(0.1)
p = psutil.Process(c.pid)
r = [p.status(), p.is_running(), p.cmdline() if False else 0]
r + [int(p.wait())]

m = psutil.virtual_memory()
[m.total > 10 ** 8, m._fields, 0 < m.percent < 100, m.available < m.total, m.used + m.available == m.total, type(m.percent).__name__]

with psutil.Process().oneshot():
    r = psutil.Process().status() != ""
r

psutil.wait_procs([], timeout=-1)
