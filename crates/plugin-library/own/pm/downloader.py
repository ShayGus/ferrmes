# Adapted from Hermes Agent v1.0.8. Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
def _https_required():
    """`security.require_https_downloads`: refuse even the user's plain-http npm mirror. On when it cannot be read."""
    try:
        from ferrmes_plugin_dependencies import installer_settings
        from hermes_cli.config import cfg_get

        return cfg_get(installer_settings(), "security", "require_https_downloads", default=False) is True
    except Exception:
        return True
