# The function is from Hermes Agent v1.0.8, with small changes. Copyright (c) 2025 Nous Research. MIT License: see
# HERMES-LICENSE.
def require_readable_config_before_write(config_path=None):
    """Refuse to replace an existing config.yaml that cannot be read or parsed; return the mapping. Fails closed.

    Hermes: hermes_cli/config.py. There the settings can also be the frozen ones of a worker. ferrmes has no such worker.
    """
    from hermes_cli.config import get_config_path
    from hermes_cli.config_strict_read import require_readable_strict_config

    return require_readable_strict_config(config_path or get_config_path())
