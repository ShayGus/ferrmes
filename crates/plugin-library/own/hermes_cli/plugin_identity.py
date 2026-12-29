# Adapted from Hermes Agent v1.0.8. Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
def bundled_plugins_dir():
    import os
    from pathlib import Path

    from pm.paths import repo_root

    return Path(os.getenv("HERMES_BUNDLED_PLUGINS") or repo_root() / "plugins")
