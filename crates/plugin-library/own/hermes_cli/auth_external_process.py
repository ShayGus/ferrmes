def env_writer_launch_denylist():
    # This is the launch-only set of Hermes v1.0.8 without a plugin-registered auth profile.
    return frozenset(("COPILOT_CLI_PATH", "HERMES_COPILOT_ACP_ARGS", "HERMES_COPILOT_ACP_COMMAND"))
