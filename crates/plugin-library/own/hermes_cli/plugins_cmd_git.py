# Git error handling uses the Rust redactor and does not depend on the agent's redaction registry.
# Adapted from Hermes Agent v1.0.8. Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
def _safe_git_error(result, source_url=""):
    from sys import modules

    from ferrmes_library import MissingName
    from hermes_cli.plugins_cmd_git import _scrub_git_url

    install = modules.get("ferrmes_plugin_install")
    if install is None or not hasattr(install, "redact"):
        raise MissingName("hermes_cli.plugins_cmd_git._safe_git_error")
    error = (result.stderr or result.stdout or "").strip()
    if source_url:
        error = error.replace(source_url, _scrub_git_url(source_url))
    return install.redact(error)
