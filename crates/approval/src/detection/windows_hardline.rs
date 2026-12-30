//! Windows hardline rules (volume wipes, drive-root deletes, power-off).
//!
//! Ported from Hermes Agent v1.0.8 `approval/detection/windows_hardline.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::sync::LazyLock;

use ferrmes_redact::pattern::Flags;

use crate::re::Re;

const HARDLINE_DRIVE_ROOT: &str = r"[a-z]:/+(?:\*(?:\.\*)?)?";
const HARDLINE_DRIVE_QUOTED: &str = concat!(
    r#"["\'](?:"#,
    r"[a-z]:/+(?:\*(?:\.\*)?)?",
    r#")["\'](?:(?:\.\.?)?/)*(?:\.\.?)?(?:\*(?:\.\*)?)?(?=\s|$|[)`;|&<>])"#
);
const PS_RECURSE_HL: &str = r"-r(?:e(?:c(?:u(?:r(?:s(?:e)?)?)?)?)?)?\b";
pub(crate) const PS_INCLUDE_NARROWS: &str = concat!(
    r#"(?!(?!(?:[^\r\n;&|]*\s)?(?:/s\b|--(?:\s|$)))"#,
    r#"(?:[^\r\n;&|#"\'`)]|"[^"\n]*"|\'[^\'\n]*\')*[^\S\r\n]-inc[a-z]*(?::|\s+)"#,
    r#"["\']?(?=[^\s,;&|"\'$`(){}@]*[^\s,;&|"\'$`(){}@*?.])[^\s,;&|"\'$`(){}@]+["\']?(?!\s*,)(?:[\s;&|)]|$))"#
);
const CMDLET_END: &str = r"(?![\w.\\/-])";
const PS_NOT_WHATIF: &str = concat!(
    r#"(?!(?=(?:[^\r\n;&|"\'`(){}$@#]*[^\r\n;&|"\'`(){}$@#\s,])?\s+-whatif(?:\s|["\']?$))"#,
    r#"(?![^\r\n;&|"\'`(){}$@#]*-whatif:)"#,
    r#"(?![^\r\n;&|]*\s(?:clear-disk|(?:restart|stop)-computer)(?![\w.\\/-])))"#
);
const PS_WHATIF_GUARDED: &str =
    r"(?<![\w.\\/-])(?:clear-disk|(?:restart|stop)-computer)(?![\w.\\/-])";

static WHATIF_STATEMENT_UNGUARDED_RE: LazyLock<Re> = LazyLock::new(|| {
    Re::with(
        &format!("{PS_WHATIF_GUARDED}{PS_NOT_WHATIF}"),
        Flags::IGNORE_CASE,
    )
});

static WHATIF_OTHER_HARDLINE_RE: LazyLock<Re> = LazyLock::new(|| {
    Re::with(
        concat!(
            r"(?<![\w.\\/$-])(?:format-volume|format(?:\.com)?|remove-item|ri|rm|rd|rmdir|del|erase|mkfs(?:\.\w+)?|dd|kill|",
            r"shutdown|reboot|halt|poweroff|init|telinit|systemctl)(?![\w-])",
        ),
        Flags::IGNORE_CASE,
    )
});

/// What ends a statement of `PowerShell`.
const STATEMENT_ENDS: &[char] = &['\r', '\n', '\u{85}', '\u{2028}', '\u{2029}', ';', '&', '|'];

/// Whether every guarded PowerShell cmdlet in `command` carries its own real `-WhatIf` preview
/// and no other destructive verb appears anywhere.
#[must_use]
pub(crate) fn whatif_preview_is_real(command: &str) -> bool {
    !WHATIF_OTHER_HARDLINE_RE.is_match(command)
        && !command
            .split(STATEMENT_ENDS)
            .any(|statement| WHATIF_STATEMENT_UNGUARDED_RE.is_match(statement))
}

fn win_cmdpos(cmdpos: &str) -> String {
    format!(
        r#"(?:\r[^\S\r]*|{cmdpos})(?:(?:[^\s;&|"\'`]*[\\/])?(?:powershell|pwsh|cmd)(?:\.exe)?(?:[^\S\r\n]+(?:-(?!f(?:i(?:le?)?)?(?:[\s:]|$))|/)[^\s"\']+(?:[^\S\r\n]+\w+(?=[^\S\r\n]+[-/"\']))?)*[^\S\r\n]+["\']?)?"#
    )
}

#[must_use]
pub(crate) fn windows_whatif_strict_patterns(cmdpos: &str) -> Vec<(&'static str, String)> {
    let wc = win_cmdpos(cmdpos);
    vec![
        (
            "system shutdown/reboot (PowerShell)",
            format!(r"{wc}(?:restart|stop)-computer{CMDLET_END}"),
        ),
        (
            "wipe disk (Clear-Disk)",
            format!(r"{wc}clear-disk{CMDLET_END}"),
        ),
    ]
}

#[must_use]
pub(crate) fn windows_hardline_patterns(cmdpos: &str) -> Vec<(String, &'static str)> {
    let wc = win_cmdpos(cmdpos);
    vec![
        (
            format!(r"{wc}(?:restart|stop)-computer{CMDLET_END}{PS_NOT_WHATIF}"),
            "system shutdown/reboot (PowerShell)",
        ),
        (
            format!(r"{wc}format-volume{CMDLET_END}"),
            "format filesystem (Format-Volume)",
        ),
        (
            format!(r"{wc}format(?:\.com)?\s+[a-z]:"),
            "format drive (format.com)",
        ),
        (
            format!(r"{wc}clear-disk{CMDLET_END}{PS_NOT_WHATIF}"),
            "wipe disk (Clear-Disk)",
        ),
        (
            format!(
                r#"{wc}(?:remove-item|ri|rm|rd|rmdir|del|erase)\b(?=[^\r\n;&|]*\s(?:/s\b|{PS_RECURSE_HL})){PS_INCLUDE_NARROWS}[^\r\n;&|]*[\s,](?:{HARDLINE_DRIVE_QUOTED}|{HARDLINE_DRIVE_ROOT}(?:\s|$|[)`;|&"\'<>,]))"#
            ),
            "recursive delete of drive root",
        ),
        (
            format!(
                r"{cmdpos}rm\s+{PS_INCLUDE_NARROWS}(?:-[^\s]*\s+)*(?:{HARDLINE_DRIVE_QUOTED}|{HARDLINE_DRIVE_ROOT}(?:\s|$|[)`;|&<>]))"
            ),
            "recursive delete of drive root",
        ),
    ]
}
