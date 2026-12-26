# In Hermes the home is one part of `hermes_scope._STATE`. The other parts are the keys, the terminal settings and the
# person of the call. They wait for the parts of ferrmes that set them.
def get_hermes_home_override() -> str | None:
    """Return the active context-local Hermes home override, if any."""
    from ferrmes_library import HOME

    return HOME.get() or None
