# Copied from Hermes Agent v1.0.8, file hermes_cli/profile_provision.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""The one way to create a profile: ``provision_profile(ProfileCreateRequest) -> ProvisionResult``.

``hermes_cli.profiles.create_profile`` does the core directory work; this module runs every step
after it in a fixed order. Post-create steps are best-effort: a failing step is listed in
``warnings`` (credential mirroring reports per item in ``mirrored``) and never undoes the create.

Defaults are the Desktop bot page's "Share keys & accounts with the main profile" (ticked): the
launch profile's provider/tool keys (bot tokens and allowlists stripped) and its model unless one is
picked, so a profile made on any surface answers its first chat. Logins are shared by NOT copying
``auth.json``: a profile without one reads the default root's (``hermes_cli.auth`` fallback). That only
shares the source's logins (a clone's, else the launch profile's) when the source reads the root's
too (it is the root or has no ``auth.json``), so a named source's own ``auth.json`` is copied instead.
Opt-outs: ``share_auth=False`` (auth copied once, single-use OAuth grants dropped) and
``mirror_credentials=False`` (no keys, logins or model copied; the root's logins stay readable through
the same fallback). Clones keep their own ``.env`` (a comment-only one takes the launch profile's keys).
"""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path
from typing import Optional


@dataclass(frozen=True)
class ProfileCreateRequest:
    """Everything any surface can ask of a create. Defaults are the bare core create."""

    name: str
    clone_from: Optional[str] = None
    clone_all: bool = False
    clone_config: bool = False
    clone_channels: bool = False
    no_skills: bool = False
    sync_imports: bool = False
    description: Optional[str] = None
    soul: Optional[str] = None
    alias: bool = True                 # ~/.local/bin/<name> wrapper when the name is free
    quiet: bool = True                 # bundled-skill seeding prints its own failures when False
    # Bot-page defaults (see module docstring); every surface exposes both opt-outs.
    mirror_credentials: bool = True    # launch .env keys / voice / model (and auth.json unless shared)
    share_auth: bool = True            # read the root's auth.json instead of copying one (source reads the root's)
    model: str = ""                    # explicit model pin (with provider)
    provider: str = ""
    model_validate_in: Optional[Path] = None  # home whose catalog vouches for the pick (default: the profile)
    mcp_servers: tuple = ()            # hermes_cli.web_models.MCPServerCreate entries
    keep_skills: tuple[str, ...] = ()  # non-empty: disable every installed skill not listed

    @property
    def fresh(self) -> bool:
        """No source profile: the new profile gets bundled skills instead of a copy of the source's."""
        return not (self.clone_from or self.clone_all or self.clone_config)

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
