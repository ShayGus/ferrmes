"""Recreate selected channel recordings in temporary homes, never overwrite them."""

import argparse
from difflib import unified_diff
from pathlib import Path
import signal
import subprocess
import sys

from channel_process import Recording, terminated


ROOT = Path(__file__).resolve().parents[1]
KIT = ROOT / "test-kit"
HERMES = KIT / "hermes"
LIB = ROOT / "crates" / "channels"
DATA = LIB / "hermes"
MODULES = ROOT / "target" / "channel-kit" / "wa-oracle" / "node_modules"


def recordings(modules):
    for channel in ("base", "retry", "sms"):
        suffix = "scenarios" if channel == "sms" else "cases"
        yield channel, DATA / f"{channel}_answers.json", [
            "channel", HERMES, channel, DATA / f"{channel}_{suffix}.json",
        ]
    yield "whatsapp_business", DATA / "whatsapp_business_answers.json", [
        "channel", HERMES, "whatsapp_cloud", DATA / "whatsapp_business_scenarios.json",
    ]
    setup = DATA / "whatsapp_business_setup.json"
    yield "whatsapp_business", setup, ["whatsapp_business_setup", HERMES, setup]
    yield "whatsapp_business", DATA / "whatsapp_business_cli.json", [
        "whatsapp_cli", HERMES, "--cloud",
    ]
    yield "base", LIB / "src/notices.json", ["channel", HERMES, "notices"]
    yield "httpx", DATA / "httpx_answers.json", ["httpx", DATA / "httpx_scenarios.json"]
    yield "certificates", DATA / "certificates.json", ["certificates"]
    yield "support", DATA / "support_answers.json", ["channel_support", HERMES, DATA / "support_cases.json"]
    yield "mime", LIB / "src/python/mime_types.json", ["mime", "--types"]
    yield "mime", DATA / "mime_answers.json", ["mime"]
    for channel in ("url", "a2a", "api_server", "webhook", "email"):
        yield channel, DATA / f"{channel}_answers.json", [channel, HERMES, DATA / f"{channel}_cases.json"]
    yield "a2a", DATA / "a2a_lifecycle.json", ["a2a", HERMES, "lifecycle"]
    for channel in ("webhook", "email"):
        yield channel, DATA / f"{channel}_protocol.json", [channel, HERMES, DATA / f"{channel}_wire.json"]
    yield "email", DATA / "email_regression_answers.json", ["email", HERMES, DATA / "email_regressions.json"]
    yield "relay", DATA / "relay_answers.json", ["relay"]
    yield "relay", LIB / "src/relay/commands.json", ["relay", "--commands"]
    yield "telegram", DATA / "telegram_answers.json", ["telegram", HERMES, "cases", DATA / "telegram_cases.json"]
    yield "telegram", LIB / "src/telegram/markdown/latex.json", ["telegram", HERMES, "macros"]
    yield "telegram", LIB / "src/telegram/notices.json", ["telegram", HERMES, "notices"]
    yield "telegram", DATA / "telegram_setup.json", ["telegram_setup", HERMES]
    for name in ("whatsapp", "whatsapp_conversion", "whatsapp_build"):
        yield "whatsapp", DATA / f"{name}_answers.json", ["whatsapp", HERMES, DATA / f"{name}_cases.json", modules]
    for channel in ("whatsapp", "webhook"):
        yield f"{channel}_cli", DATA / f"{channel}_cli.json", [f"{channel}_cli", HERMES]


def check(expected, command):
    name, *args = command
    with Recording(f"{name}-reference-") as session:
        (session.home / "profile").mkdir()
        status, out, err = session.run(
            ROOT, [KIT / f"{name}_oracle.py", *args], timeout=600, extra={"PYTHONHASHSEED": "0"},
        )
    if status:
        print(err, file=sys.stderr)
        return False
    saved = expected.read_text(encoding="utf-8")
    if saved == out:
        return True
    sys.stderr.writelines(unified_diff(
        saved.splitlines(keepends=True), out.splitlines(keepends=True),
        fromfile=str(expected.relative_to(ROOT)), tofile=f"{name} reference", n=2,
    ))
    return False


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--modules", type=Path, default=MODULES, help="WhatsApp bridge node_modules")
    groups = sorted({group for group, _, _ in recordings(MODULES)})
    parser.add_argument("--only", choices=groups, nargs="+", default=groups, help="check just these groups")
    args = parser.parse_args()
    success = True
    for group, path, command in recordings(args.modules.resolve()):
        if group not in args.only:
            continue
        try:
            matched = check(path, command)
        except (OSError, subprocess.TimeoutExpired) as error:
            print(error, file=sys.stderr)
            matched = False
        print("ok" if matched else "FAILED", path.relative_to(ROOT), flush=True)
        success &= matched
    return 0 if success else 1


if __name__ == "__main__":
    signal.signal(signal.SIGTERM, terminated)
    sys.exit(main())
