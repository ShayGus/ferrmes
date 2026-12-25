# Copied from Hermes Agent v1.0.8, file hermes_cli/profiles_remove.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Profile directory removal: wait out the live owner, then rmtree with a short retry."""

from __future__ import annotations

from pathlib import Path


def delete_incomplete_message(canon: str, profile_dir: Path | None) -> str | None:
    """The one refusal every surface gives for a profile whose delete did not finish
    (``named_profile_delete_incomplete``), else None."""
    from hermes_constants import named_profile_delete_incomplete
    if profile_dir is None or not named_profile_delete_incomplete(profile_dir):
        return None
    return (f"Deletion of profile '{canon}' did not finish: {profile_dir} still holds its files. "
            f"Keep it with `hermes profile rename {canon} <new-name>`, or finish deleting it with "
            f"`hermes profile delete {canon}`.")

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
