def repo_root():
    # The program folder: it takes the place of the checkout of Hermes, and holds the environment of the separate Python.
    from pathlib import Path
    import sys

    return Path(sys.executable).resolve().parents[2]


def install_root():
    from pm.paths import repo_root

    return repo_root()
