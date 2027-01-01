# The bridge of ferrmes runs inside the gateway, so bridge.pid can name the gateway. Hermes would end it. Everything else
# is as in Hermes.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
def _is_ferrmes(pid):
    try:
        program = os.readlink(f"/proc/{pid}/exe")
    except OSError:
        return False
    return os.path.basename(program).startswith("ferrmes")


def _kill_stale_bridge_by_pidfile(session_path: Path) -> None:  # noqa: F821 (the copied part below has it)
    """Kill an orphaned bridge recorded in ``bridge.pid``, after :func:`_bridge_pid_is_ours`."""
    from gateway.status import _pid_exists
    from plugins.platforms.whatsapp.adapter import _bridge_pid_is_ours, _read_bridge_pidfile, _unlink_quietly
    from plugins.platforms.whatsapp.adapter import _IS_WINDOWS, _SIGKILL, _wait_pids_exit, logger
    pid_file = session_path / "bridge.pid"
    if not pid_file.exists():
        return
    pid, recorded_start, _ = _read_bridge_pidfile(session_path)
    if pid is None:
        _unlink_quietly(pid_file)
        return
    if _is_ferrmes(pid):
        return
    if _bridge_pid_is_ours(pid, recorded_start):
        with suppress(OSError):  # ProcessLookupError / PermissionError included
            os.kill(pid, signal.SIGTERM)
            logger.info("[whatsapp] Killed stale bridge PID %d from pidfile", pid)
        if not _IS_WINDOWS:
            if _wait_pids_exit([pid]) and _bridge_pid_is_ours(pid, recorded_start):
                with suppress(OSError):
                    os.kill(pid, _SIGKILL)
                    logger.warning("[whatsapp] SIGKILLed stale bridge PID %d after it ignored SIGTERM", pid)
                # It may hold this session's WhatsApp socket on another port: let it die before a respawn.
                _wait_pids_exit([pid], timeout=1.0)
    elif _pid_exists(pid):
        reason = ("legacy pidfile lacks a start-time fingerprint and cmdline substring evidence can name a stranger"
                  if recorded_start is None else "it is no longer the bridge (recycled onto an unrelated process)")
        logger.warning("[whatsapp] Not killing pidfile PID %d: %s; "
                       "skipping to avoid killing a stranger.", pid, reason)
    _unlink_quietly(pid_file)
