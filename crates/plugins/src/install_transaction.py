"""Finishes the changes of plugins that a stopped process left in the home.

ferrmes and Hermes share the plugins of a home, so ferrmes takes the lock, the journal and the recovery of Hermes. A change
that either of them did not finish is finished here, or all is as it was before the change.
"""

from pathlib import Path

from hermes_cli.runtime_state import recover_publication, runtime_lock
from pm.environments import _publication_may_expose_plugin_code, _warn_publication_recovery_failure, installs_root


def recover_stopped_installations() -> None:
    """Hermes does this for its own checkout at each start. A process of ferrmes cannot know the checkout that wrote a
    journal, so it takes each one of this home."""
    for journal in sorted(installs_root().glob("*/publication.json")):
        installation = journal.parent
        try:
            # The holder of the lock is at work and finishes its own journal. Like Hermes, a start waits for it for ten
            # seconds.
            with runtime_lock(installation) as held:
                if held:
                    _recover(installation)
        except (RuntimeError, OSError) as error:
            raise RuntimeError(f"{error}; run `hermes pm repair`") from error


def _recover(installation: Path) -> None:
    try:
        recover_publication(installation)
    except RuntimeError as error:
        if _publication_may_expose_plugin_code(installation):
            raise
        _warn_publication_recovery_failure(installation, error)
