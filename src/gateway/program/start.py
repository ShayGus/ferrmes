# ferrmes starts Python with these lines. `host.py` and the other Python code of ferrmes come through the socket.
# The arguments of the command line are the ones for Hermes, and `hermes_bootstrap` can start Python again with them.
import hermes_bootstrap, json, os, socket, sys, types
pipe = socket.socket(fileno=os.dup(0))
lines = pipe.makefile(encoding="utf-8")
first = json.loads(lines.readline())
for name, code in first.pop("python"):
    module = sys.modules[name] = types.ModuleType(name)
    exec(compile(code, f"<{name}>", "exec"), vars(module))
sys.modules["ferrmes_host"].main(pipe, lines, **first)
