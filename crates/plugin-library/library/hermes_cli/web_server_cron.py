# Copied from Hermes Agent v1.0.8, file hermes_cli/web_server_cron.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Dashboard cron helpers: per-profile scheduler I/O, job validation/normalisation, cron fire and
gateway forwarding.
"""

import inspect
from fastapi import HTTPException
from pathlib import Path
from typing import Optional


def _cron_default_profile() -> str:
    """Profile to target when a cron request carries no explicit ``profile``.

    A desktop pool backend runs one process per profile, but these endpoints route storage through
    the profiles tree via ``_cron_profile_home`` — a hardcoded "default" would write a non-default
    profile's job into ~/.hermes. ``custom`` (HERMES_HOME outside the profiles tree) has no
    profile-dir equivalent, so it keeps the legacy "default" fallback.
    """
    try:
        from hermes_cli.profiles import get_active_profile_name
        name = get_active_profile_name()
    except Exception:
        return "default"
    return "default" if name in ("default", "custom") else name


def _cron_profile_home(profile: Optional[str]) -> tuple[str, Path]:
    """Resolve a profile query value to (profile_name, HERMES_HOME). A profile a plugin runs
    elsewhere answers 409 to every request that resolves its profile here: each cron request (an
    omitted profile is the backend's own), and a session or file request that names the profile.
    A session or file request with no profile uses the backend's own home and does not ask here."""
    from hermes_cli import profiles as profiles_mod
    raw = (profile or _cron_default_profile()).strip() or "default"
    try:
        canon = profiles_mod.normalize_profile_name(raw)
        profiles_mod.validate_profile_name(canon)
    except ValueError as e:
        raise HTTPException(status_code=400, detail=str(e))
    if not profiles_mod.profile_exists(canon):
        raise HTTPException(status_code=404, detail=f"Profile '{canon}' does not exist.")
    from hermes_cli.profiles_run_elsewhere import run_elsewhere_for_home
    home = profiles_mod.get_profile_dir(canon)
    if (elsewhere := run_elsewhere_for_home(home)) is not None:  # by home: the name may be a link to a marked one
        raise HTTPException(status_code=409, detail=elsewhere.message())
    return canon, home


async def _run_cron_dashboard_io(func, *args, **kwargs):
    """Run cron dashboard profile/job I/O outside the FastAPI event loop."""
    from starlette.concurrency import run_in_threadpool
    if inspect.iscoroutinefunction(func):
        raise TypeError("_run_cron_dashboard_io only accepts sync callables")
    result = await run_in_threadpool(func, *args, **kwargs)
    if inspect.isawaitable(result):
        raise TypeError("_run_cron_dashboard_io sync callable returned an awaitable")
    return result

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
