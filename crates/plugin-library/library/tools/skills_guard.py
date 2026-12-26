# Copied from Hermes Agent v1.0.8, file tools/skills_guard.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Skills Guard — regex static scan of externally-sourced skills plus a trust-aware install policy.

Trust: builtin (never scanned), trusted (openai/anthropics/... repos: caution allowed), community (any
findings block unless --force). ``scan_skill`` -> ``should_allow_install`` -> ``format_scan_report``.
Known gap: language write APIs (open(..., 'w'), Path.write_text, shutil.copy*, fs.writeFileSync) aimed at
agent-config files surface only the low *_ref finding — static regexes cannot tie the call to a dynamic
destination; future coverage belongs as a fourth "mechanical" tier next to agent_config_mod_shell."""

from dataclasses import dataclass, field

INSTALL_POLICY = {
    #                  safe      caution    dangerous
    "builtin":       ("allow",  "allow",   "allow"),
    "trusted":       ("allow",  "allow",   "block"),
    "community":     ("allow",  "block",   "block"),
    # "ask" = error to the agent (retry without the flagged content); when guard_agent_created is on or for background review.
    "agent-created": ("allow",  "allow",   "ask"),
}
VERDICT_INDEX = {"safe": 0, "caution": 1, "dangerous": 2}


@dataclass
class Finding:
    pattern_id: str
    severity: str       # "critical" | "high" | "medium" | "low"
    category: str       # "exfiltration" | "injection" | "destructive" | "persistence" | "network" | ...
    file: str
    line: int
    match: str
    description: str


@dataclass
class ScanResult:
    skill_name: str
    source: str
    trust_level: str    # "builtin" | "trusted" | "community" | "agent-created"
    verdict: str        # "safe" | "caution" | "dangerous"
    findings: list[Finding] = field(default_factory=list)
    scanned_at: str = ""
    summary: str = ""
    scan_provenance: dict = field(default_factory=dict)


_SEVERITY_ORDER = {"critical": 0, "high": 1, "medium": 2, "low": 3}


def should_allow_install(result: ScanResult, force: bool = False) -> tuple[bool | None, str]:
    """``(allowed, reason)`` from verdict + trust; *force* overrides every block except a dangerous verdict on
    community/trusted sources. ``allowed`` is None when policy says "ask"."""
    decision = INSTALL_POLICY.get(result.trust_level, INSTALL_POLICY["community"])[VERDICT_INDEX.get(result.verdict, 2)]
    n = len(result.findings)
    hard_block = result.verdict == "dangerous" and result.trust_level in ("community", "trusted")
    if decision == "allow":
        return True, f"Allowed ({result.trust_level} source, {result.verdict} verdict)"
    if force and not hard_block:
        return True, f"Force-installed despite {result.verdict} verdict ({n} findings)"
    if decision == "ask":
        return None, f"Requires confirmation ({result.trust_level} source + {result.verdict} verdict, {n} findings)"
    blocked = f"Blocked ({result.trust_level} source + {result.verdict} verdict, {n} findings). "
    return False, blocked + ("--force does not override a dangerous verdict." if hard_block else "Use --force to override.")


def _one_line(text: object) -> str:
    """*text* with every unprintable character (newline, ESC, a bidi or zero-width mark) shown as its
    escape: the name, source, paths and matches come from the scanned tree, and must not be able to
    start a report row of their own."""
    # Keep literal escape spellings distinct from the controls they represent.
    return "".join(c if c.isprintable() and c != "\\" else c.encode("unicode_escape").decode("ascii")
                   for c in str(text))


def format_scan_report(result: ScanResult) -> str:
    """Compact multi-line report for CLI/chat display; findings sorted critical → low."""
    lines = [f"Scan: {_one_line(result.skill_name)} ({_one_line(result.source)}/{result.trust_level})  "
             f"Verdict: {result.verdict.upper()}"]
    if result.findings:
        for f in sorted(result.findings, key=lambda f: _SEVERITY_ORDER.get(f.severity, 4)):
            lines.append(f"  {f.severity.upper().ljust(8)} {f.category.ljust(14)} "
                         f"{f'{_one_line(f.file)}:{f.line}'.ljust(30)} \"{_one_line(f.match[:60])}\"")
        lines.append("")
    allowed, reason = should_allow_install(result)
    status = "ALLOWED" if allowed is True else "NEEDS CONFIRMATION" if allowed is None else "BLOCKED"
    return "\n".join(lines + [f"Decision: {status} — {reason}"])

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
