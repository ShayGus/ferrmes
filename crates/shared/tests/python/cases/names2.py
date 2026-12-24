import json, os, pathlib, fcntl
from hermes_cli import auth, config_backend

with config_backend.path_write_lock(pathlib.Path(T) / "config.yaml"):
    r = sorted(os.listdir(T))
r

lock = auth._auth_store_lock()
with lock:
    r = 1
r

from hermes_cli.config_schema import RuntimeSection
[RuntimeSection.parse(value).nofile_soft_limit for value in ({}, {"nofile_soft_limit": 77}, {"nofile_soft_limit": "x"}, {"nofile_soft_limit": 0})]

import hermes_logging
q = hermes_logging._BoundedLogQueue(2)
[q.put_nowait(1), q.put_nowait(2), q.put_nowait(3), q.get(), q.get(), q.unfinished_tasks, q.empty(), q.put_nowait(None), q.get_nowait()]

import os
from utils import env
from agent import proxy_bypass
os.environ.update({"HTTPS_PROXY": "http://127.0.0.1:81", "https_proxy": "http://127.0.0.1:81", "NO_PROXY": "127.0.0.1,localhost", "no_proxy": "127.0.0.1,localhost"})
env.normalize_proxy_env_vars()
r = [proxy_bypass.first_proxy_env_value(), os.environ["HTTPS_PROXY"], os.environ["no_proxy"], proxy_bypass.should_bypass_proxy(["api.line.me"]), proxy_bypass.should_bypass_proxy("localhost"), proxy_bypass.no_proxy_entries()]
r

import os
from hermes_cli import env_loader
os.environ.update({"HTTPS_PROXY": "http://127.0.0.1:81", "https_proxy": "http://127.0.0.1:81", "HERMES_HOME": T})
open(T + "/.env", "w").write("A_KEY=1\nLINE_TOKEN='x y'\n")
env_loader.load_hermes_dotenv(hermes_home=T)
sorted(name for name in os.environ if name not in ("LC_CTYPE", "PWD"))

import getpass, pwd, os, grp
[getpass.getuser(), pwd.getpwuid(0).pw_dir, pwd.getpwnam("root").pw_name, grp.getgrgid(0).gr_name, os.defpath, os.getgrouplist("root", 0)]

from hermes_cli import version_info
version_info.get_version_info().base_version

import difflib
[difflib.get_close_matches("modle", ["model", "mode", "other", "modem"]), difflib.get_close_matches("x", ["y"]), difflib.get_close_matches("aaa", ["aab", "aac"], n=1, cutoff=0.1)]

import calendar, email.utils, tomllib, stat
[calendar.timegm((2024, 2, 30, 1, 2, 3)), email.utils.parsedate_to_datetime("Wed, 21 Oct 2015 07:28:00 GMT").isoformat(), email.utils.parsedate_to_datetime("Wed, 21 Oct 2015 07:28:00 +0200").isoformat(), email.utils.parsedate_to_datetime("Wed, 21 Oct 2015 07:28:00 -0000").isoformat(), tomllib.loads("a = 1\n[b]\nc = [1.5, 'x']\n"), stat.S_IEXEC]

import os
os.mkfifo("p")
os.chown("p", -1, -1)
[os.listxattr("p"), os.stat("p").st_mode]

import glob
[open(name, "w").close() for name in ("a.txt", "b.txt", ".c.txt", "a[1].txt")]
[sorted(glob.glob("*.txt")), sorted(glob.glob(T + "/a*")) == [T + "/a.txt", T + "/a[1].txt"], glob.glob(".c*"), glob.escape("a[1]*"), glob.glob("none*"), glob.glob(glob.escape("a[1]") + ".txt")]
