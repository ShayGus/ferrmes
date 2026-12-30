//! Shutdown or reboot sent to another machine over `ssh` (approval prompt, not hardline floor).
//!
//! Ported from Hermes Agent v1.0.8 `approval/detection/remote_power.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::cell::Cell;
use std::sync::LazyLock;

use ferrmes_redact::python::is_space;

use crate::detection::DetectionEnv;
use crate::detection::parser_budget::{BudgetResult, first};
use crate::detection::patterns::{
    HARDLINE_PATTERNS_COMPILED, deobfuscate_shell_word_for_detection,
    iter_shell_command_word_spans, shell_command_segment,
};
use crate::detection::wrappers::hardline_detection_variants;
use crate::fnmatch::shlex_split_posix;
use crate::re::Re;

pub(crate) const POWER_DESCRIPTIONS: &[&str] = &[
    "system shutdown/reboot",
    "init 0/6 (shutdown/reboot)",
    "systemctl poweroff/reboot",
    "telinit 0/6 (shutdown/reboot)",
];

const SSH_VALUE_OPTIONS: &str = "BbcDEeFIiJLlmOoPpQRSWw";
const SSH_NO_COMMAND_OPTIONS: &str = "GVNO";
const MAX_REMOTE_CHECKS: usize = 64;
const MAX_REMOTE_CHARS: usize = 16_384;
const MAX_DEPTH: usize = 3;
const SYSTEM_BIN_DIRS: &[&str] = &[
    "",
    "/bin",
    "/usr/bin",
    "/usr/local/bin",
    "/sbin",
    "/usr/sbin",
];
const DATA_COMMANDS: &[&str] = &[
    "echo",
    "printf",
    "last",
    "lastb",
    "grep",
    "egrep",
    "fgrep",
    "zgrep",
    "cat",
    "head",
    "tail",
    "wc",
    "journalctl",
    "uptime",
    "who",
    "w",
    "ls",
    "date",
    "hostname",
    "uname",
    "true",
    "false",
    "test",
    "[",
];

static POWER_WORD_RE: LazyLock<Re> = LazyLock::new(|| {
    Re::new(r"(?<![\w.-])(?:reboot|poweroff|shutdown|halt|kexec)(?![\w-])|init\s+[06]\b")
});

static REDIRECT_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"[0-9]*[<>]|&>"));

static WORD_RE: LazyLock<Re> =
    LazyLock::new(|| Re::new(r#"\s*+((?:"(?:[^"\\]|\\.)*+"|'[^']*+'|[^\s"']++)++)"#));

fn strip_quotes_and_bs(text: &str) -> String {
    text.chars()
        .filter(|&c| c != '\'' && c != '"' && c != '\\')
        .collect()
}

fn names_power_word(text: &str) -> bool {
    POWER_WORD_RE.is_match(&strip_quotes_and_bs(text))
}

enum RemoteCmd {
    None,
    Unreadable,
    Command(String),
}

fn remote_command(rest: &str) -> RemoteCmd {
    let mut pos = 0usize;
    let mut value_next = false;
    let mut options = true;
    let mut host_seen = false;

    while let Some(found) = WORD_RE.match_at(rest, pos) {
        let word = found.get(1).map_or("", |word| word.as_str());
        if REDIRECT_RE.match_at(word, 0).is_some() {
            return RemoteCmd::Unreadable;
        }
        if value_next {
            value_next = false;
        } else if options && word == "--" {
            options = false;
        } else if options && word.starts_with('-') && word.len() > 1 {
            let letters: Vec<char> = word[1..].chars().collect();
            for (i, &letter) in letters.iter().enumerate() {
                if SSH_NO_COMMAND_OPTIONS.contains(letter) {
                    return RemoteCmd::None;
                }
                if SSH_VALUE_OPTIONS.contains(letter) {
                    value_next = i == letters.len() - 1;
                    break;
                }
            }
        } else if !host_seen {
            host_seen = true;
        } else {
            let remote = rest[pos..].trim_matches(is_space);
            let joined = match shlex_split_posix(remote) {
                Some(parts) => parts.join(" "),
                None => remote.to_owned(),
            };
            return RemoteCmd::Command(joined);
        }
        pos = found.place(0).end;
    }
    RemoteCmd::None
}

fn only_data_commands(remote: &str) -> BudgetResult<bool> {
    let spans = iter_shell_command_word_spans(remote).collect::<BudgetResult<Vec<_>>>()?;
    if spans.is_empty() {
        return Ok(false);
    }
    for (_, _, word) in spans {
        let clean = word.trim_matches(['"', '\'']);
        let (dir, name) = match clean.rsplit_once('/') {
            Some((d, n)) => (d, n),
            None => ("", clean),
        };
        if !(DATA_COMMANDS.contains(&name) && SYSTEM_BIN_DIRS.contains(&dir)) {
            return Ok(false);
        }
    }
    Ok(true)
}

fn power_verdict(remote: &str, env: &DetectionEnv) -> BudgetResult<bool> {
    let verdict = first(
        |visit| hardline_detection_variants(remote, env, Some(&Cell::new(false)), visit),
        |variant| {
            let lowered = variant.to_lowercase();
            let is_power = HARDLINE_PATTERNS_COMPILED.iter().any(|rule| {
                POWER_DESCRIPTIONS.contains(&rule.description) && rule.is_match(&lowered)
            });
            Ok(is_power.then_some(()))
        },
    )?;
    Ok(verdict.is_some())
}

/// True when `text` contains an `ssh <host> <command>` whose remote command powers off/reboots.
pub(crate) fn matches_ssh_remote_power(text: &str, env: &DetectionEnv) -> BudgetResult<bool> {
    let mut checks = [0usize; 2];
    search_ssh_remote_power(text, env, 0, &mut checks)
}

fn search_ssh_remote_power(
    text: &str,
    env: &DetectionEnv,
    depth: usize,
    checks: &mut [usize; 2],
) -> BudgetResult<bool> {
    if !strip_quotes_and_bs(text).contains("ssh") || !names_power_word(text) {
        return Ok(false);
    }
    for word in iter_shell_command_word_spans(text) {
        let (_, end, word) = word?;
        let last = word.rsplit(['/', '\\']).next().unwrap_or(word);
        let deob = deobfuscate_shell_word_for_detection(last)?;
        let name = deob.trim_matches(['"', '\'']).to_lowercase();
        if name.strip_suffix(".exe").unwrap_or(&name) != "ssh" {
            continue;
        }
        let segment = shell_command_segment(text, end)?;
        match remote_command(&segment) {
            RemoteCmd::Unreadable => {
                if names_power_word(&segment) {
                    return Ok(true);
                }
            }
            RemoteCmd::None => {}
            RemoteCmd::Command(remote) => {
                if remote.is_empty() || !names_power_word(&remote) {
                    continue;
                }
                checks[1] += segment.chars().count();
                if checks[1] > MAX_REMOTE_CHARS {
                    return Ok(true);
                }
                if only_data_commands(&remote)? {
                    continue;
                }
                checks[0] += 1;
                if checks[0] > MAX_REMOTE_CHECKS {
                    return Ok(true);
                }
                if power_verdict(&remote, env)? {
                    return Ok(true);
                }
                if depth < MAX_DEPTH && search_ssh_remote_power(&remote, env, depth + 1, checks)? {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}
