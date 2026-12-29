def _env_github_token():
    # ferrmes has one launch environment in the install command, not Hermes's routed secret scopes.
    import os

    from ferrmes_library import MissingName

    if "ferrmes_plugin_install" not in __import__("sys").modules:
        raise MissingName("hermes_cli.git_credentials._env_github_token")
    return os.environ.get("GITHUB_TOKEN") or os.environ.get("GH_TOKEN") or None
