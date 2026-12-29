# Copied from Hermes Agent v1.0.8, file hermes_cli/plugin_catalog.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Plugin catalog — curated, Nous-approved Hermes plugins shipped with the repo.

One YAML file per entry under the in-tree ``plugin-catalog/`` directory, pinned to an exact
40-character commit SHA. Presence in the directory IS the human-merged approval gate; SHA bumps are
new, re-reviewed PRs; ``removed.yaml`` is the kill list (installs of a removed name/repo are refused
with the recorded reason). Full policy: ``plugin-catalog/README.md``.

Live refresh: the docs build publishes the same data as ONE JSON document
(``apps/docs/scripts/extract-plugins.py`` → ``/docs/api/plugin-catalog.json``, like the skills index), so
an installed Hermes sees new entries and removals without updating. The doc is built from the same merged
directory on ``main``, so it is trusted only as served over HTTPS by the docs host or its GitHub Pages
origin (redirects elsewhere are refused). A fetch failure reuses the last valid
cached copy regardless of age, then falls back to the in-tree copy when no valid cache exists.
"""

from __future__ import annotations

import re
from dataclasses import dataclass, field
from typing import Any

_NAME_RE = re.compile(r"^[a-z0-9_-]{1,64}$")


@dataclass
class CatalogCapabilities:
    provides_tools: list[str] = field(default_factory=list)
    provides_hooks: list[str] = field(default_factory=list)
    provides_middleware: list[str] = field(default_factory=list)
    requires_env: list[str] = field(default_factory=list)


@dataclass(frozen=True)
class ReviewedScanFinding:
    """One install-scanner finding a catalog maintainer read at the entry's pin and judged harmless.

    Keyed by the scanner's ``pattern_id``, the finding's ``file`` (relative to the plugin dir, as the
    scanner reports it) and the 1-based ``lines`` the maintainer read: the file's bytes are bound to
    the pin, so those lines are too, and an occurrence at any other line (a broadened pattern, a new
    match) is not the one reviewed. ``reason`` is shown wherever the finding is reported. It binds to
    the entry's ``sha`` only: an install at any other commit, or from a URL, never sees it."""
    pattern_id: str
    file: str
    lines: tuple[int, ...]
    reason: str


@dataclass
class PluginCatalogEntry:
    name: str                 # catalog key, [a-z0-9_-]{1,64}
    repo: str                 # https:// git URL
    sha: str                  # 40-hex pinned commit — mandatory
    description: str
    maintainer: str
    tier: str = "community"
    category: str = "desktop"
    requires_hermes: str = ""
    subdir: str = ""
    docs_url: str = ""
    version: str = ""            # human label for the pinned sha ("1.4.0"); cosmetic, never parsed
    image: str = ""              # https image URL on a GitHub host; shown on catalog cards
    screenshots: list[str] = field(default_factory=list)  # GitHub-hosted https URLs; gallery on /marketplace/<name>
    readme: bool = False         # the Marketplace renders the README from the pinned commit on the entry's page
    platforms: list[str] = field(default_factory=list)  # empty = all OSes
    title: str = ""              # human name ("NVIDIA App"); empty = derived from ``name``
    onboarding: bool = False     # curated: offered on the desktop onboarding card
    default: bool = False        # installed and enabled once in every home (official/verified only); a
    #                              ``default: ">=X"`` spec is resolved against the running Hermes here
    capabilities: CatalogCapabilities = field(default_factory=CatalogCapabilities)
    known_issues: list[str] = field(default_factory=list)  # #124058: informational; drivers come from plugin-catalog/*.yaml
    # Maintainer-set: scanner findings reviewed at ``sha`` that stop counting toward the scan verdict there.
    reviewed_scan_findings: tuple[ReviewedScanFinding, ...] = ()
    # Lookup-time, not catalog data: True when the live catalog could not be read and this entry is the
    # copy shipped with the checkout (see ``plugins_cmd_catalog.stale_catalog_pin``).
    shipped_fallback: bool = field(default=False, compare=False)

    @property
    def install_identifier(self) -> str:
        """``_install_plugin_core`` identifier (``repo#subdir`` for monorepo entries)."""
        return f"{self.repo}#{self.subdir}" if self.subdir else self.repo

    def to_dict(self) -> dict[str, Any]:
        caps = self.capabilities
        return {
            "name": self.name, "repo": self.repo, "sha": self.sha, "description": self.description,
            "maintainer": self.maintainer, "tier": self.tier, "category": self.category,
            "requires_hermes": self.requires_hermes,
            "subdir": self.subdir, "docs_url": self.docs_url, "version": self.version, "image": self.image,
            "screenshots": list(self.screenshots), "readme": self.readme,
            "platforms": list(self.platforms), "title": self.title, "onboarding": self.onboarding,
            "default": self.default,
            "capabilities": {
                "provides_tools": list(caps.provides_tools), "provides_hooks": list(caps.provides_hooks),
                "provides_middleware": list(caps.provides_middleware), "requires_env": list(caps.requires_env),
            },
            "known_issues": list(self.known_issues),
        }

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
