# Copied from Hermes Agent v1.0.8, file utils/__init__.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Small helpers that several top-level packages share and that know nothing about Hermes as a product.

- ``utils.files``: files on disk: atomic writes and replaces, temp files, directory sync,
  cleanup, file mode and owner, file signatures for caches, JSON and YAML file helpers.
- ``utils.urls``: base URL hostname, path and origin, and domain matching.
- ``utils.env``: truthy strings, numeric env vars, and proxy env var normalization.

Existing callers import from ``utils``; new code imports from the submodule. Tests patch a name in
the module that defines it.
"""

from utils.env import env_float, env_int, env_var_enabled, is_truthy_value, normalize_proxy_url
from utils.files import (
    atomic_json_write,
    atomic_replace,
    atomic_roundtrip_yaml_save,
    atomic_roundtrip_yaml_update,
    atomic_write_text,
    atomic_yaml_write,
    fast_safe_load,
    file_cache_version,
    file_signature,
    fsync_directory,
    load_yaml_file_readonly,
    mkstemp_beside,
    publish_new_file,
    racy_content_digest,
    read_json_or_empty,
    unlink_files_older_than,
)
from utils.urls import base_url_host_matches, base_url_hostname, base_url_origin, base_url_path

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
