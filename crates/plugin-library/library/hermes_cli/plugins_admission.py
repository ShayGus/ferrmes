# Copied from Hermes Agent v1.0.8, file hermes_cli/plugins_admission.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Submit proposed plugin selections to the independent PM publisher."""

from __future__ import annotations

from pathlib import Path
from typing import Iterable, Optional


class AdmissionRefused(RuntimeError):
    """The candidate set was refused; config and environment untouched."""


class SelectionRaced(AdmissionRefused):
    """Another writer changed the plugin selection while PM prepared this one; nothing was published,
    so re-reading the selection and proposing again is safe."""


class DependencyConflict(AdmissionRefused):
    """PM's resolver proved the candidate set cannot co-install with the pinned dependency set.

    The raw ``uv lock`` output names hashed workspace members, not the plugin the user asked for, so
    the message leads with the plugin and keeps the resolver's cause for the details.
    """

    def __init__(self, cause: str, *, plugin: Optional[str] = None):
        self.cause = cause
        self.plugin = plugin
        who = f"Plugin '{plugin}'" if plugin else "The plugin selection"
        super().__init__(
            f"{who} conflicts with the dependencies pinned by Hermes core or an enabled plugin, "
            f"so it was not admitted. Resolver: {cause}")


def admit_plugin_set_change(
    candidate_enabled: set,
    candidate_disabled: set,
    *,
    active_plugins_dir: Optional[Path] = None,
    extra_dirs: Iterable[Path] = (),
    expected_config: str | None = None,
    plugin: Optional[str] = None,
    settled: Iterable[str] = (),
) -> None:
    """PM discovers and validates the proposed union under its install lock.

    No config or dependency selection is written by this application process. *plugin* names the
    plugin being admitted so a resolver conflict is reported against it (:class:`DependencyConflict`).
    *settled* names the plugins the user just decided on, so an update never undoes that decision.
    """
    from hermes_constants import get_hermes_home
    from pm.client import sync_venv
    from pm.plugin_inputs import Selection

    home = Path(active_plugins_dir).parent if active_plugins_dir is not None else get_hermes_home()
    try:
        sync_venv(explicit=True, plugins=Selection({
            "home": str(home.resolve()), "enabled": sorted(candidate_enabled),
            "disabled": sorted(candidate_disabled), "extra_dirs": [str(Path(d).resolve()) for d in extra_dirs],
            "settled": sorted(settled),
            **({"expected_config": expected_config} if expected_config is not None else {}),
        }))
    except Exception as exc:
        from pm.publication import SelectionChanged
        from pm.workspace import ResolutionConflict

        if isinstance(exc, ResolutionConflict):
            raise DependencyConflict(exc.cause, plugin=plugin) from exc
        raise (SelectionRaced if isinstance(exc, SelectionChanged) else AdmissionRefused)(str(exc)) from exc

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
