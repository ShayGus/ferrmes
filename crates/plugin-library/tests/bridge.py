"""`_kill_stale_bridge_by_pidfile` with a process that has the name of the bridge of Hermes, and with one of ferrmes."""
import os
import shutil
import subprocess
import tempfile
from pathlib import Path

from gateway.status import get_process_start_time
from plugins.platforms.whatsapp.adapter import _kill_stale_bridge_by_pidfile

for name, stays in [("node", False), ("ferrmes", True)]:
    with tempfile.TemporaryDirectory() as folder:
        session = Path(folder)
        program = shutil.copy(os.path.realpath(shutil.which("sleep")), session / name)
        # Some systems have one program for all small tools, and it looks at its name.
        process = subprocess.Popen(["sleep", "60"], executable=program)
        try:
            record = session / "bridge.pid"
            record.write_text(f"{process.pid}\n{get_process_start_time(process.pid)}\n3000")
            _kill_stale_bridge_by_pidfile(session)
            found = (process.poll() is None, record.exists())
            if found != (stays, stays):
                raise SystemExit(f"{name}: {found}")
        finally:
            process.kill()
            process.wait()
