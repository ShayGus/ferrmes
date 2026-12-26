# Copied from Hermes Agent v1.0.8, file gateway/session_worker_reservation.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Private owner-side reservation for a concrete already-started admission.

The producer retains the Popen handle and holds the child's bootstrap pipe until
this returns. Public worker.register remains idle-only for unreserved callers.
"""

import os


def owner_worker_subject():
    """The subject a managed worker's adoption ticket carries: the owner's own OS identity. The
    control channel mints a worker ticket only for a same-user peer (``uid:<n>`` / ``sid:<sid>``)."""
    if os.name == 'nt':
        from gateway.runtime_bootstrap_windows import _process_sid
        return 'sid:' + _process_sid(os.getpid())
    return f'uid:{os.getuid()}'  # windows-footgun: ok — POSIX branch

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
