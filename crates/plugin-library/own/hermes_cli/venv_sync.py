# Adapted from Hermes Agent v1.0.8. Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
def collect_superseded_generations(project_root):
    """Delete the environments that nothing uses any more. ferrmes has no second Python and no updater that leave more."""
    import logging

    from hermes_cli.runtime_state import collect_generations

    logger = logging.getLogger("hermes_cli.venv_sync")
    try:
        removed = collect_generations(project_root)
    except (OSError, ValueError) as exc:
        # Reclaiming space must never turn a committed update into a failure.
        logger.warning("dependency generation cleanup skipped: %s", exc)
        return
    if removed:
        logger.info("collected %d unused dependency generations", len(removed))
