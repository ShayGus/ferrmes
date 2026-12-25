# Copied from Hermes Agent v1.0.8, file hermes_cli/web_server_profiles.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Profile-scoped helpers: profile discovery fallback, profile dir/MCP-server writes,
the profile/config scope context managers, skills-hub and tools/analytics catalog helpers.
"""

from fastapi import HTTPException
from pathlib import Path
from typing import Optional
from hermes_cli.config import get_process_hermes_home


def _is_current_profile(profile: Optional[str]) -> bool:
    """None/""/"current" all mean the dashboard's own profile."""
    requested = (profile or "").strip()
    return not requested or requested.lower() == "current"


def serving_profile_name() -> str:
    """This process's OWN profile name — but only when that name provably resolves back
    to the process home.

    The dashboard SPA needs an explicit scope for requests it fires before the profile
    switcher has resolved: a destructive route now 400s on an unnamed profile as soon as
    the host serves more than one, and "" would otherwise mean "whichever home this
    process launched with" anyway. Naming it is only safe if the name cannot resolve
    ELSEWHERE, so a custom HERMES_HOME outside ``profiles/`` (``get_active_profile_name()``
    answers ``"custom"``) returns "" and keeps the old unnamed behaviour rather than
    risking a wrong-profile write.
    """
    from hermes_cli import profiles as profiles_mod
    try:
        name = (profiles_mod.get_active_profile_name() or "").strip()
        if not name or name == "custom":
            return ""
        return name if profiles_mod.profile_matches_home(name, get_process_hermes_home()) else ""
    except Exception:
        return ""


def _is_other_profile(profile: Optional[str]) -> bool:
    """True when ``profile`` names a profile other than this process's own."""
    if _is_current_profile(profile):
        return False
    try:
        target = _resolve_profile_dir(profile.strip())
    except HTTPException:
        return True
    return target.resolve() != get_process_hermes_home().resolve()


def _resolve_profile_dir(name: str) -> Path:
    """Validate ``name`` and resolve to its directory or raise an HTTPException."""
    from hermes_cli import profiles as profiles_mod
    try:
        profiles_mod.validate_profile_name(name)
    except ValueError as e:
        raise HTTPException(status_code=400, detail=str(e))
    if not profiles_mod.profile_exists(name):
        raise HTTPException(status_code=404, detail=f"Profile '{name}' does not exist.")
    return profiles_mod.get_profile_dir(name)

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
