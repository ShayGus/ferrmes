# Copied from Hermes Agent v1.0.8, file hermes_cli/left_core_migration/__init__.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Move a home onto the catalog plugin of a feature that left core.

A feature (gateway platform, toolset, bundled plugin) that moves from core into a standalone catalog
plugin keeps its names, config keys and env vars, so migrating is only "install the plugin". Each row of
:data:`LEFT_CORE` names the catalog plugin and a read-only predicate "does this home use it". The
contract is the one memory providers established (``memory_provider_migration``, whose helpers this
reuses; memory is not a row because its plugin name comes from ``memory.provider``, not a table):

* ``hermes update`` installs the plugin for every profile home sharing the venv that uses the feature.
* Agent start and gateway start retry once per process for the active home (Desktop users update
  through the app and never run ``hermes update``), honouring ``security.allow_lazy_installs``, and
  again in that process when the home's ``.env`` or config.yaml changed since (credentials added to a
  served profile after boot).
* After a failed attempt (catalog miss or unreachable, failed install) agent starts skip the row for
  an hour, doubling with each further failure up to a week, so an offline
  machine pays the network round trip once, not on every ``hermes chat``, and a home whose install
  cannot succeed stops failing every hour. ``hermes update`` and a gateway start (the user starting or
  restarting the gateway to serve the platform) always retry.
* A home gets the plugin automatically at most once, by this migrator or the default-plugin installer
  (``_left_core_installed`` / ``_default_plugins_installed`` in its config.yaml): ``hermes plugins remove``
  afterwards is the user's choice and sticks.
* Installs hold the default-plugin installer's machine lock (``default_plugins.installer_lock``) and
  re-check the home after taking it, so a gateway start beside the detached default-plugin child installs
  a plugin once and never reports the other installer's tree as a failure.

Installs go through the normal catalog install path at the reviewed pin (kill list, dependency
constraints, enable). Unattended dependency consent covers only these rows: the feature shipped in
core, so its users already accepted its dependencies. Agent/gateway start always installs with it
(nothing can answer a prompt there); ``hermes update`` in a terminal still asks. Every outcome
reaches the user (terminal, Desktop, chat); an outcome no terminal shows waits in the home for its next
turn someone sees (:func:`claim_kept_notices`).

Modules:

* ``homes``: read-only reads of one home (config, platform blocks, ``.env``, plugin lists and trees).
* ``platform_use``: gateway-platform "this home uses it" predicates and their notices.
* ``feature_use``: predicates for bundled plugins, the Singularity backend, agent imports and Camofox.
* ``provider_use``: inference-provider and host predicates over every route a home configures.
* ``rows``: :class:`LeftCoreFeature` and the :data:`LEFT_CORE` table.
* ``hints``: install hints and reserved names other modules print or check.
* ``locks``: installer-lock wait budgets and :func:`installs_held`.
* ``notices``: kept and deferred outcome notices.
* ``migrate``: installing the plugins: ``hermes update`` migration and the start/first-use recovery.
"""

from __future__ import annotations

from hermes_cli.left_core_migration.hints import legacy_plugin_alias, legacy_plugin_keys

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
