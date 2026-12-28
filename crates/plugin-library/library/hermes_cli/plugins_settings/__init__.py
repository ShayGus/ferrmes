# Copied from Hermes Agent v1.0.8, file hermes_cli/plugins_settings/__init__.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Plugin-declared settings (#46600, #87934): a manifest ``config_schema`` turned into fields and edits.

Modules:

- ``fields`` — the schema as renderable fields (type, current value, choices) and the validated
  writer; the Desktop/TUI Plugins hub and the CLI editor both read and write through it.
- ``cli`` — ``hermes plugins config <name>``: the interactive terminal editor over those fields.
"""

from hermes_cli.plugins_settings.fields import save_plugin_settings, secret_env_name

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
