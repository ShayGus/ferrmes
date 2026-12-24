import signal, os, time

[signal.SIGTERM, str(signal.SIGTERM), signal.SIGTERM == 15, signal.SIGTERM + 0, signal.SIGKILL.name, signal.SIGKILL.value, signal.Signals(2), signal.Signals(15).name, int(signal.SIGHUP), signal.Signals.SIGINT is signal.SIGINT, signal.SIG_DFL, signal.SIG_IGN, isinstance(signal.SIGTERM, int), {signal.SIGTERM: 1}[15], f"{signal.SIGTERM}", signal.SIGCLD]

signal.Signals(99)

signal.Signals("x")

[signal.getsignal(signal.SIGTERM), signal.getsignal(signal.SIGPIPE) is signal.SIG_IGN, signal.getsignal(2) is signal.default_int_handler]

[signal.signal(signal.SIGUSR1, signal.SIG_IGN), signal.getsignal(10), signal.signal(10, signal.SIG_IGN), signal.raise_signal(10), signal.signal(10, signal.SIG_DFL)]

signal.signal(signal.SIGKILL, signal.SIG_IGN)

signal.signal(15, "x")

signal.signal(100, signal.SIG_IGN)

signal.default_int_handler(2, None)

[signal.__dict__.get("SIGTERM"), signal.__dict__.get("nothing"), sorted(k for k, v in signal.__dict__.items() if k.startswith("SIG") and not k.startswith("SIG_") and k != "SIGCLD")]
