def running_hermes_version():
    # The library is built against one base release and ferrmes has no Hermes installation to inspect.
    from hermes_cli import __version__

    return __version__
