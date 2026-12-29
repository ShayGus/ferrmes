def _resolve_git_executable():
    # The ferrmes program folder has no PM-managed tools. The resolver avoids uninstalled macOS Git stubs.
    from hermes_platform.resolver.git import is_usable_git_executable, resolve_usable_git
    from os.path import isfile

    return resolve_usable_git() or next(
        (git for git in ("/usr/bin/git", "/usr/local/bin/git", "/bin/git") if isfile(git) and is_usable_git_executable(git)),
        None,
    )


def _config_value(*keys, default):
    # The gateway reads this config in Rust. The separate command uses the same local and managed files.
    from hermes_cli.config import cfg_get, get_config_path
    from hermes_cli.config_backend import read_config_doc, user_config_ignored
    from hermes_cli.managed_scope import load_managed_config

    try:
        managed = cfg_get(load_managed_config(), *keys, default=None)
        if managed is not None:
            return managed
        return default if user_config_ignored() else cfg_get(read_config_doc(get_config_path()), *keys, default=default)
    except (OSError, ValueError):
        return default
