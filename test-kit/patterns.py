#!/usr/bin/env python3
"""Writes the search patterns of `agent.redact*` of Hermes into `crates/helpers/src/redact/patterns.rs`.

There are more than 100 of them, and each letter counts. So no pattern is written by hand.

usage: patterns.py
"""
import importlib
import os
import re
import subprocess
import sys
from pathlib import Path

KIT = Path(__file__).resolve().parent
HERMES, PYTHON = KIT / "hermes", KIT / "venv/bin/python"
TARGET = KIT.parent / "crates/helpers/src/redact/patterns.rs"
MODULES = ["agent.redact"] + [f"agent.redact_{name}" for name in (
    "connstr", "control_split", "credential_stores", "db_url", "discord", "headers", "partial_keys", "secret_sources",
    "spaced_cfg", "zhipu", "approval_display")] + ["agent.redaction.field_dumps"]
# The first two depend on the plugins, so Rust puts them together itself. Rust counts equal letters without the third.
# Hermes does not use the others.
SKIPPED = {"_PREFIX_RE", "_PREFIX_SUB_RE", "_APPROVAL_SAME_CHAR_RUN_RE", "_URL_USERINFO_RE", "_URL_WITH_QUERY_RE"}
FLAGS = {re.IGNORECASE: "i", re.MULTILINE: "m", re.DOTALL: "s"}


def written(pattern):
    """The pattern with numbers in place of names for the groups that it reads again, and with `\\x{...}` for `\\u....`."""
    numbers = pattern.groupindex
    text = re.sub(r"\(\?P=(\w+)\)", lambda found: f"(?:\\{numbers[found[1]]})", pattern.pattern)
    text = re.sub(r"\(\?\(([a-z]\w*)\)", lambda found: f"(?({numbers[found[1]]})", text)
    text = re.sub(r"\\u([0-9a-f]{4})", r"\\x{\1}", text)
    return "".join(f"\\x{{{ord(letter):x}}}" if ord(letter) < 32 else letter for letter in text)


def quoted(text):
    """`text` as a raw text of Rust."""
    signs = "#" * next(count for count in range(9) if '"' + "#" * count not in text)
    return f'r{signs}"{text}"{signs}'


def main():
    if Path(sys.prefix) != KIT / "venv":
        os.execv(PYTHON, [PYTHON, __file__, *sys.argv[1:]])
    sys.path.insert(0, str(HERMES))
    rows = {}
    for module in MODULES:
        for name, value in vars(importlib.import_module(module)).items():
            if isinstance(value, re.Pattern) and name not in SKIPPED:
                rows.setdefault(name.strip("_").removesuffix("_RE"), (f"{module}:{name}", value))
    dotted, anchored = importlib.import_module("agent.redact_spaced_cfg")._patterns()
    rows |= {"SPACED_DOTTED": ("agent.redact_spaced_cfg:_patterns", dotted)}
    rows |= {"SPACED_ANCHORED": ("agent.redact_spaced_cfg:_patterns", anchored)}
    colons, npm = importlib.import_module("agent.redact_credential_stores")._CREDENTIAL_STORE_RES
    rows |= {"STORE_COLONS": ("agent.redact_credential_stores:_CREDENTIAL_STORE_RES", colons)}
    rows |= {"STORE_NPM": ("agent.redact_credential_stores:_CREDENTIAL_STORE_RES", npm)}
    lines = ["//! The search patterns that find secrets. `test-kit/patterns.py` writes this file from the code of Hermes.\n\n",
             "use crate::pattern::Pattern;\n\n"]
    for name, (source, value) in sorted(rows.items()):
        flags = "".join(sign for flag, sign in FLAGS.items() if value.flags & flag)
        lines.append(f"/// `{source}`\npub(super) static {name}: Pattern = Pattern::new({quoted(written(value))}, \"{flags}\");\n\n")
    starts = importlib.import_module("agent.redact")._PREFIX_PATTERNS
    lines.append("/// How the known kinds of keys begin and go on. It is `agent.redact:_PREFIX_PATTERNS`.\n")
    lines.append(f"pub(super) const KEYS: [&str; {len(starts)}] = [{', '.join(map(quoted, starts))}];\n")
    TARGET.write_text("".join(lines))
    subprocess.run(["rustfmt", "--edition", "2024", TARGET], check=True)
    print(len(rows), "patterns and", len(starts), "kinds of keys")


main()
