def source_build_environment(source):
    """The environment for the programs that a build starts.

    uv starts the Python of the program folder while this process holds the install lock. That Python would wait for the
    lock to take a generation. A named state folder tells it to take none.
    """
    import os

    from pm.environments import install_state_dir

    return {**os.environ, "HERMES_INSTALL_STATE_DIR": str(install_state_dir(source))}
