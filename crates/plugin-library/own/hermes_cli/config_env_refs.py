# Hermes puts the values of `.env` into the environment of the process, or into the scope of the profile, and looks there.
# ferrmes keeps them out of both. So it reads the file of the active home, as the gateway of ferrmes does for its settings.
def _env_ref_lookup(name):
    """The value behind ``${VAR}`` or ``${env:VAR}`` in config.yaml, or None."""
    import os

    from hermes_cli.profile_env import load_env_file
    from hermes_constants import get_hermes_home

    values = load_env_file(get_hermes_home() / ".env")
    return values[name] if name in values else os.environ.get(name)
