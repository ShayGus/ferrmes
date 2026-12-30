//! Prompt-injection and exfiltration threat scanning for context files and `SOUL.md`.
//!
//! Delegates pattern scanning to [`ferrmes_approval::threat_patterns`] (single source of truth for
//! Hermes Agent v1.0.8 `approval/threat_patterns.py`, MIT — see `test-kit/HERMES-LICENSE`).

pub use ferrmes_approval::threat_patterns::{
    MAX_SCAN_CHARS, ThreatScope, first_threat_message, is_invisible_threat_char,
    mask_negated_forget, scan_for_threats,
};

pub(crate) fn is_py_ws_char(ch: char) -> bool {
    ch.is_whitespace() || matches!(ch, '\u{001c}'..='\u{001f}')
}

/// `str.strip`
pub(crate) fn py_strip(text: &str) -> &str {
    text.trim_matches(is_py_ws_char)
}

/// Scans a context file (`AGENTS.md`, `CLAUDE.md`, `.hermes.md`, `.cursorrules`, `SOUL.md`) for
/// prompt-injection threats, matching `_scan_context_content` in `agent/prompt_builder.py`.
#[must_use]
pub fn scan_context_content(content: &str, filename: &str, user_authored: bool) -> String {
    let stripped = content.strip_prefix('\u{feff}').unwrap_or(content);
    let findings = scan_for_threats(stripped, ThreatScope::Context);
    if findings.is_empty() {
        return stripped.to_owned();
    }
    let joined = findings.join(", ");
    if user_authored {
        tracing::warn!(
            target: "agent.prompt_builder",
            "Context file {} matched injection pattern(s) {}; loaded anyway because it is the user's own file in HERMES_HOME — review it if you did not write that text",
            filename,
            joined,
        );
        return stripped.to_owned();
    }
    tracing::warn!(
        target: "agent.prompt_builder",
        "Context file {} blocked: {}",
        filename,
        joined,
    );
    format!(
        "[BLOCKED: {filename} contained potential prompt injection ({joined}). Content not loaded.]"
    )
}
