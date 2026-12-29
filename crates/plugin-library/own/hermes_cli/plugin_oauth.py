def _hermes_owned_env(name):
    # A plugin that names such a variable as its own could get the key in it sent to the address in its manifest.
    from ferrmes_env_names import NAMES
    from hermes_cli.setup_hidden_env import is_setup_hidden_env

    return name in NAMES or is_setup_hidden_env(name)
