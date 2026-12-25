# Copied from Hermes Agent v1.0.8, file hermes_cli/plugins_install_scan.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Plugin Guard — ``skills_guard`` engine applied to ``hermes plugins install``/``update``.

Plugins run in-process but are *expected* to read their own env keys, call provider APIs
and spawn subprocesses, so: full pattern set on docs/config files (where prompt-injection
lives); the "reads own secret"/"HTTP call with key" family exempt on *code* files;
plugin-sized structural limits; VCS/venv noise skipped. ``safe`` installs, ``caution``
needs confirmation, ``dangerous`` is blocked and ``--force`` does NOT override. The one way past a
finding is a catalog maintainer's review of it at the entry's pin (``reviewed_scan_findings``), which
the CALLER passes in only for a tree checked out at that pin: a reviewed finding leaves the verdict
and is reported beside it with the maintainer's reason; every other finding keeps its severity.
"""

from __future__ import annotations

from typing import Optional
from tools.skills_guard import Finding, ScanResult, format_scan_report

PLUGIN_SCANNER_VERSION = "plugin-guard-v17"


def _dangerous_findings_summary(findings: list[Finding]) -> str:
    """Describe the critical findings that made a plugin install dangerous."""
    critical = [finding for finding in findings if finding.severity == "critical"]
    pattern_ids = sorted({finding.pattern_id for finding in critical})
    names = f" ({', '.join(pattern_ids)})" if pattern_ids else ""
    return f"{len(critical)} critical of {len(findings)} findings{names}"


def should_allow_plugin_install(
    result: ScanResult, force: bool = False) -> tuple[Optional[bool], str]:
    """Map a verdict to ``(allowed, reason)``: True installs, None asks to confirm, False blocks."""
    n = len(result.findings)
    if result.verdict == "safe":
        return True, "Allowed (clean scan)"
    if result.verdict == "caution":
        if force:
            return True, f"Force-installed despite caution verdict ({n} findings)"
        return None, f"Requires confirmation (caution verdict, {n} findings)"
    return False, (
        f"Blocked (dangerous verdict, {_dangerous_findings_summary(result.findings)}). "
        f"--force does not override a dangerous verdict.")

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
