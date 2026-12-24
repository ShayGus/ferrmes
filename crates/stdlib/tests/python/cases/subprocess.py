import subprocess, asyncio, os, sys, signal, time, pathlib, io

subprocess.run(["echo", "hi"], capture_output=True)

r = subprocess.run(["sh", "-c", "echo out; echo err >&2; exit 3"], capture_output=True, text=True)
[r, r.returncode, r.stdout, r.stderr, r.args, type(r).__name__]

subprocess.run(["sh", "-c", "exit 3"], check=True)

subprocess.run(["sh", "-c", "kill -9 $$"], check=True, stdin=subprocess.DEVNULL)

try:
    subprocess.run(["sh", "-c", "echo a; echo b >&2; exit 4"], check=True, capture_output=True)
except subprocess.CalledProcessError as e:
    r = [str(e), e.returncode, e.cmd, e.output, e.stdout, e.stderr, e.args, repr(e), isinstance(e, subprocess.SubprocessError)]
r

try:
    subprocess.run(["sh", "-c", "echo a; exec sleep 5"], capture_output=True, text=True, timeout=0.3)
except subprocess.TimeoutExpired as e:
    r = [str(e), e.cmd, e.timeout, e.output, e.stdout, e.stderr, e.args, repr(e)]
r

subprocess.run("echo $0 a b; printf 'x\\r\\ny\\rz'", shell=True, stdout=subprocess.PIPE, text=True)

subprocess.run(["no-such-program"])

subprocess.run(["/etc/passwd"])

subprocess.run(["true"], cwd="/nowhere")

subprocess.run(["cat"], input="hé\n", capture_output=True, encoding="utf-8")

subprocess.run(["cat"], input=b"x" * 200000, stdout=subprocess.PIPE).stdout == b"x" * 200000

subprocess.run(["cat"], input="a", capture_output=True)

subprocess.run(["cat"], input=b"a", capture_output=True, text=True)

subprocess.run(["cat"], input=b"a", stdin=subprocess.PIPE)

subprocess.run(["cat"], stdout=subprocess.PIPE, capture_output=True)

subprocess.run(["true"], input=b"x" * 200000)

subprocess.run(["sh", "-c", "echo $A-$HOME; pwd"], env={"A": "b", "PATH": "/bin:/usr/bin"}, cwd=T, capture_output=True, text=True).stdout.replace(T, "T")

os.environ["ZZ"] = "from here"
subprocess.run(["sh", "-c", "echo $ZZ"], capture_output=True).stdout

subprocess.run(["sh", "-c", "echo a; echo b >&2; echo c"], stdout=subprocess.PIPE, stderr=subprocess.STDOUT)

subprocess.run(["true", 5])

subprocess.run(["true"], env={"a": 5})

subprocess.run(["printf", "\\377"], capture_output=True, text=True)

subprocess.run(["printf", "\\377"], capture_output=True, text=True, errors="replace").stdout

subprocess.run([pathlib.Path("/bin/echo"), b"x"], capture_output=True)

subprocess.run(pathlib.Path("/bin/true"))

subprocess.check_output(["echo", "x"], text=True, stderr=subprocess.DEVNULL)

subprocess.check_output(["false"])

subprocess.check_output(["false"], stdout=1)

[subprocess.call(["false"]), subprocess.check_call(["true"])]

subprocess.check_call(["false"])

p = subprocess.Popen(["sleep", "5"])
r = [p.poll(), p.returncode, p.terminate(), p.wait(), p.poll(), p.returncode, p.kill(), p.args, p.stdin, repr(p), isinstance(p.pid, int)]
r

p = subprocess.Popen(["sleep", "5"])
try:
    p.wait(timeout=0.05)
except subprocess.TimeoutExpired as e:
    r = [str(e), e.output]
p.send_signal(signal.SIGINT)
r + [p.wait(timeout=5)]

p = subprocess.Popen(["cat"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
r = [p.stdin.write("one\n"), p.stdout.readline(), p.stdin.write("two\nthree"), p.stdin.close(), p.stdout.read(), p.wait(), p.stdout.close(), p.text_mode, p.stdout.closed]
r

p = subprocess.Popen(["sh", "-c", "echo a; echo b; echo c"], stdout=subprocess.PIPE)
r = [line for line in p.stdout]
r + [p.wait()]

p = subprocess.Popen(["sh", "-c", "echo a; sleep 0.4; echo b"], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
try:
    p.communicate(timeout=0.15)
except subprocess.TimeoutExpired as e:
    r = [e.output, e.stderr]
r + [p.communicate(), p.returncode, p.stdout.closed]

with subprocess.Popen(["echo", "w"], stdout=subprocess.PIPE) as p:
    r = p.stdout.read()
[r, p.returncode, p.stdout.closed]

f = open(T + "/log", "wb")
r = [subprocess.run(["echo", "into"], stdout=f).returncode, f.close()]
r + [open(T + "/log").read()]

fd = os.open(T + "/log2", os.O_WRONLY | os.O_CREAT)
r = [subprocess.Popen(["sh", "-c", "echo a; echo b >&2"], stdout=fd, stderr=subprocess.STDOUT).wait(), os.close(fd)]
r + [open(T + "/log2").read()]

p = subprocess.Popen(["sh", "-c", "echo $$; ps -o sid= -p $$; ps -o pgid= -p $$; sleep 0.1 &"], stdout=subprocess.PIPE, start_new_session=True, text=True)
r = p.communicate()[0].split()
[r[0] == r[1] == r[2] == str(p.pid), p.returncode]

p = subprocess.Popen(["sh", "-c", "sleep 1 &"], start_new_session=True)
t = time.monotonic()
[p.wait(), time.monotonic() - t < 0.6]

p = subprocess.Popen(["sh", "-c", "ps -o pgid= -p $$; umask"], stdout=subprocess.PIPE, process_group=0, umask=0o27, text=True)
r = p.communicate()[0].split()
[r[0] == str(p.pid), r[1]]

e = subprocess.TimeoutExpired("cmd", 5, output="o")
[str(e), e.stdout, e.cmd, e.args, repr(e)]

e = subprocess.CalledProcessError(-15, ["a", "b"])
[str(e), str(subprocess.CalledProcessError(-90, "x")), str(subprocess.CalledProcessError(2, "x")), e.args]

subprocess.CompletedProcess(["a"], 1, "o").check_returncode()

[subprocess.PIPE, subprocess.STDOUT, subprocess.DEVNULL, asyncio.subprocess.PIPE, subprocess.CompletedProcess(["a"], 0)]

p = await asyncio.create_subprocess_exec("sh", "-c", "echo a; echo b >&2; exit 2", stdout=asyncio.subprocess.PIPE, stderr=asyncio.subprocess.PIPE)
r = await p.communicate()
[r, p.returncode, await p.wait(), isinstance(p.pid, int)]

p = await asyncio.create_subprocess_exec("cat", stdin=asyncio.subprocess.PIPE, stdout=asyncio.subprocess.PIPE)
await p.communicate(b"to cat")

p = await asyncio.create_subprocess_exec("sleep", "5")
r = [p.returncode, p.kill()]
r + [await p.wait(), p.returncode]

p = await asyncio.create_subprocess_exec("true")
await p.wait()
p.kill()

await asyncio.create_subprocess_exec("no-such-program")
