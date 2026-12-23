import functools
from os.path import realpath

from hkit_bridge import CONF


@functools.cache
def source_path(path):
    return realpath(path) if path and not path.startswith("<") else path


ROOT = source_path(CONF["checkout"]).rstrip("/") + "/"
