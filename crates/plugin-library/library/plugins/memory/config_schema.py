# Copied from Hermes Agent v1.0.8, file plugins/memory/config_schema.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Declarative config schema for memory provider plugins: each declares its fields in
a ``config_schema.py`` beside ``__init__.py``; one generic renderer and one
``GET/PUT /api/memory/providers/{name}/config`` pair drive the UI. Schema files are
loaded by path, never imported as a package, so DISCOVERING a panel never pulls the
provider's runtime into the web server; they may import only this pure-data module.
Only ``STORAGE_PROVIDER`` reads/writes load the provider itself (in the plugin host when
``plugins.isolation`` is ``host``). ``web_server`` owns read/write, dispatching on ``storage``: a flat JSON file
core reads and writes, or ``provider``, where the provider's ``read_config_fields`` /
``write_config_fields`` own the file layout (``agent.memory_provider.MemoryProvider``).
"""

from __future__ import annotations

from dataclasses import dataclass, field as dataclass_field

# Field kinds understood by the generic renderer.
KIND_TEXT = "text"
KIND_SELECT = "select"
KIND_SECRET = "secret"
KIND_BOOL = "bool"
KIND_NUMBER = "number"
KIND_JSON = "json"
# Storage backends understood by web_server (see its read/write dispatch).
STORAGE_FLAT_JSON = "flat_json"
STORAGE_PROVIDER = "provider"


@dataclass(frozen=True)
class ProviderFieldOption:
    """A single choice for a ``select`` field."""

    value: str
    label: str
    description: str = ""


@dataclass(frozen=True)
class ProviderField:
    """One configurable field. Non-secret kinds live under ``key`` in the provider's storage;
    ``secret`` in the env store under ``env_key`` (a ``STORAGE_PROVIDER`` writer also receives it
    and may persist it too), never read back (only ``is_set``). ``aliases``/``env_fallbacks`` read
    legacy values; ``inline`` marks the compact-panel subset (rest: modal, by ``group``)."""

    key: str
    label: str
    kind: str = KIND_TEXT
    default: str = ""
    description: str = ""
    placeholder: str = ""
    options: tuple[ProviderFieldOption, ...] = ()
    env_key: str | None = None
    aliases: tuple[str, ...] = ()
    env_fallbacks: tuple[str, ...] = ()
    inline: bool = False
    group: str = ""
    # Longer help text surfaced as an info tooltip next to the field label.
    info: str = ""
    # Placement hint a STORAGE_PROVIDER provider may read from its own schema; core ignores it (the
    # "host" default keeps existing schema files valid).
    scope: str = "host"

    @property
    def is_secret(self) -> bool:
        return self.kind == KIND_SECRET

    def allowed_values(self) -> set[str]:
        return {opt.value for opt in self.options}


@dataclass(frozen=True)
class ProviderConfigSchema:
    """A provider plugin's declared config surface."""

    name: str
    label: str
    storage: str = STORAGE_FLAT_JSON
    # Optional link to the provider's config docs, shown in the full-config modal.
    docs_url: str = ""
    fields: tuple[ProviderField, ...] = dataclass_field(default_factory=tuple)

    def inline_fields(self) -> tuple[ProviderField, ...]:
        return tuple(f for f in self.fields if f.inline)

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
