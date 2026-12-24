import json, os
from pathlib import Path
from hermes_cli import profiles, config_schema, timefmt, approval_mode
import session_keys, storage_limits, storage_errors
import hermes_constants
def told(work):
    try:
        return work()
    except Exception as error:
        return [type(error).__name__, str(error)]

[told(lambda: profiles.normalize_profile_name(n)) for n in ("Work", " main ", "", "a b", "Ä", "default", "x" * 80)]

[told(lambda: profiles.validate_profile_name(n)) for n in ("Work", "work", "", "a b", "default", "x" * 80, "-a", "a-b_1", "hermes", "test")]
