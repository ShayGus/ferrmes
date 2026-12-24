# ferrmes starts Python with these lines. The other Python code of ferrmes comes through the socket, and the
# last module of it has the function `main`.
# The arguments of the command line are the ones for Hermes, and `hermes_bootstrap` can start Python again with them.
import hermes_bootstrap, json, os, socket, sys, types
pipe = socket.socket(fileno=os.dup(0))
first = json.loads(pipe.makefile(encoding="utf-8").readline())  # the next line of ferrmes answers a call, so it comes later
for name, code in first.pop("python"):
    module = sys.modules[name] = types.ModuleType(name)
    exec(compile(code, f"<{name}>", "exec"), vars(module))
module.main(pipe, **first)
