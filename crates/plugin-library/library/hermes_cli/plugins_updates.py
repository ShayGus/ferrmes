# Copied from Hermes Agent v1.0.8, file hermes_cli/plugins_updates.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Plugin update checks — the standard, read-only 'is it outdated?' verb.

Address resolution per plugin, in order, no derivation ever (settled
2026-09-03, plugin-auto-update plan):
  1. saved sidecar tag + matching manifest update_url → fetch the feed yml
  2. manifest update_url differs from the saved tag (or appeared where
     none was saved) → NEEDS-FIXING: fetch refused, tag untouched
  3. no update_url anywhere + git row → git ls-remote vs revision
  4. neither → manual/unupdatable
Plus the pip world, stateless: entry-point discovery → installed version
vs PyPI latest. NEVER mutates anything — no pulls, no row writes, no
saved-tag changes.
"""

from __future__ import annotations


def https_update_url(url: object) -> str:
    """Normalize a manifest ``update_url``; raises ValueError unless it is ``https://``.

    The feed picks which commit of the trusted origin gets installed and the gateway fetches
    it unattended every check interval, so a plaintext ``http://`` (MITM → an old vulnerable
    commit), ``file://`` or ``ftp://`` feed is refused at install, at trust-update-url AND at
    the fetch itself (rows saved before this rule existed).
    """
    text = str(url or "").strip()
    if not text.lower().startswith("https://"):
        raise ValueError(f"update_url must be an https:// URL, got {text!r}")
    return text

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
