# Hermes keeps the values of `.env` in the environment of the process, or in the scope of the profile, and looks there.
# The environment of ferrmes has only those of the home it started with, as they were at the start. So this reads the file
# of the active home, as the gateway does for its settings.
def _env_ref_lookup(name):
    """The value behind ``${VAR}`` or ``${env:VAR}`` in config.yaml, or None."""
    import os

    from hermes_cli.profile_env import load_env_file
    from hermes_constants import get_hermes_home

    values = load_env_file(get_hermes_home() / ".env")
    return values[name] if name in values else os.environ.get(name)
