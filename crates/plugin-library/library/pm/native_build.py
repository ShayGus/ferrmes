# Copied from Hermes Agent v1.0.8, file pm/native_build.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Native compiler environment for dependency builds from a source checkout.

Windows ARM64 has no wheel for parts of the locked closure (cryptography), so
every sync there compiles from sdists and needs MSVC, Clang, Rust and static
OpenSSL. PM owns the sync, so PM prepares that environment. Otherwise only
callers that remembered to (source activation) could build, and
install.ps1, `hermes update` and repair failed in openssl-sys.
"""

from __future__ import annotations

# From here to the next line of dashes: the own version of ferrmes, from own/pm/native_build.py.
def source_build_environment(source):
    """The environment for the programs that a build starts.

    uv starts the Python of the program folder while this process holds the install lock. That Python would wait for the
    lock to take a generation. A named state folder tells it to take none.
    """
    import os

    from pm.environments import install_state_dir

    return {**os.environ, "HERMES_INSTALL_STATE_DIR": str(install_state_dir(source))}
# ----------------------------------------------------------------------------------------------------

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
