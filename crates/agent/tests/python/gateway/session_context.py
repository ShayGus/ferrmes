from contextvars import ContextVar

_UNSET = object()
_SESSION_KEY = ContextVar("HERMES_SESSION_KEY", default=_UNSET)


def engage_session_context():
    """The program calls it after the import, as the gateway of Hermes does at its start."""
