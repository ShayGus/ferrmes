# Adapted from Hermes Agent v1.0.8. Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
def _resolve_target_environment(*, python=None, target_env=None):
    from packaging.markers import default_environment
    from pm.workspace import _target_environment

    if target_env is not None:
        return target_env, True
    if python is not None:
        return _target_environment(python), True
    # Ferrmes builds and loads with the Python executing the admission code.
    return default_environment(), True


def _recorded_extras():
    # The program folder is what `hermes pm install` makes for a user who names no extra.
    return ["all"]
