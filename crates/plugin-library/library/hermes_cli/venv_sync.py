# Copied from Hermes Agent v1.0.8, file hermes_cli/venv_sync.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Pre-venv entry point for PM's dependency transaction.

Stdlib-only at import: launch (``hermes_bootstrap``) imports it before dependencies exist.
All checkout roots use PM's selected generation and facts; sealed payloads
remain build-owned. ``--check`` is passive and never provisions tools.
"""

from __future__ import annotations

# From here to the next line of dashes: the own version of ferrmes, from own/hermes_cli/venv_sync.py.
# Adapted from Hermes Agent v1.0.8. Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
def collect_superseded_generations(project_root):
    """Delete the environments that nothing uses any more. ferrmes has no second Python and no updater that leave more."""
    import logging

    from hermes_cli.runtime_state import collect_generations

    logger = logging.getLogger("hermes_cli.venv_sync")
    try:
        removed = collect_generations(project_root)
    except (OSError, ValueError) as exc:
        # Reclaiming space must never turn a committed update into a failure.
        logger.warning("dependency generation cleanup skipped: %s", exc)
        return
    if removed:
        logger.info("collected %d unused dependency generations", len(removed))
# ----------------------------------------------------------------------------------------------------

if __name__ == "__main__":
    raise __import__("ferrmes_library").MissingName("the program hermes_cli.venv_sync")

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
