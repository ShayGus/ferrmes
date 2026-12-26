# Copied from Hermes Agent v1.0.8, file hermes_cli/skills_config.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Skills configuration for Hermes Agent. `hermes skills` enters this module."""

from typing import Optional
from hermes_cli.config import cfg_get


def _normalize_skill_names(values) -> set[str]:
    """Config value -> set of skill names (mirrors ``agent.skill_utils._normalize_string_set``):
    ``None`` (YAML null) is empty and a bare scalar is a single-item list, NOT its characters.

    See #13026.
    """
    if values is None:
        return set()
    if isinstance(values, str):
        values = [values]
    try:
        return {str(v).strip() for v in values if str(v).strip()}
    except TypeError:
        return set()


def get_disabled_skills(config: dict, platform: Optional[str] = None) -> set[str]:
    """Disabled skill names: the global list unioned with the platform list when given (globally
    disabled stays disabled everywhere; mirrors ``agent.skill_utils.get_disabled_skill_names``)."""
    skills_cfg = config.get("skills") or {}
    if not isinstance(skills_cfg, dict):
        return set()
    from agent.skill_utils import ESSENTIAL_SKILLS
    disabled = _normalize_skill_names(skills_cfg.get("disabled"))
    if platform is not None:
        platform_disabled = cfg_get(skills_cfg, "platform_disabled", platform)
        if platform_disabled is not None:
            disabled = disabled | _normalize_skill_names(platform_disabled)
    return disabled - ESSENTIAL_SKILLS

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
