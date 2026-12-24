import io, logging, logging.handlers, os, sys
from pathlib import Path
def lines(path):
    return Path(path).read_text()

[logging.getLogger("a.b").name, logging.getLogger("a.b").parent.name, logging.getLevelName(30), logging.getLogger("a.b") is logging.getLogger("a.b")]

handler = logging.StreamHandler(io.StringIO())
handler.setFormatter(logging.Formatter("%(levelname)s %(name)s: %(message)s"))
own = logging.getLogger("case.one")
own.propagate = False
own.setLevel(logging.INFO)
own.addHandler(handler)
own.info("%s", "five 5%")
own.debug("not here")
own.warning("a %s and %d", "text", 7)
handler.stream.getvalue()

handler = logging.handlers.RotatingFileHandler(f"{T}/x.log", maxBytes=60, backupCount=2, encoding="utf-8")
handler.setFormatter(logging.Formatter("%(message)s"))
own = logging.getLogger("case.two")
own.propagate = False
own.setLevel(10)
own.addHandler(handler)
for number in range(12):
    own.info("line number %d of the file ä", number)
handler.close()
own.removeHandler(handler)
[(name, lines(f"{T}/{name}")) for name in sorted(os.listdir(T))]

handler = logging.NullHandler()
handler.name = "here"
[handler.name, handler.get_name(), repr(handler)]
