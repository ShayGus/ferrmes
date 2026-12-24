from contextvars import ContextVar

_UNSET = object()
_SESSION_KEY = ContextVar("HERMES_SESSION_KEY", default=_UNSET)
