//! Pre-gate floors: unconditional blocks (hardline, `sudo -S`, `approvals.deny`) and
//! permanent command allowlist matching.
//!
//! Ported from Hermes Agent v1.0.8 `approval/floors.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::cell::Cell;
use std::path::Path;
use std::sync::LazyLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ferrmes_redact::python::is_space;
use ferrmes_types::python_text::to_python;
use uuid::Uuid;

use crate::detection::DetectionEnv;
use crate::detection::ansi_c::expand_ansi_c_quotes;
use crate::detection::deny_projection::deny_projection_variants;
use crate::detection::parser_budget::{first, with_parser_budget};
use crate::detection::patterns::{
    FALLBACK_MATCH_SUFFIX, MALFORMED_EXEC_DESCRIPTION, PARSER_LIMIT_DESCRIPTION,
    command_detection_variants,
};
use crate::fnmatch::{fnmatchcase, shlex_split_posix};
use crate::re::Re;

pub const POLICY_UNVERIFIED_DESCRIPTION: &str =
    "approvals.deny rules could not be read (config.yaml is unreadable or invalid)";

const RECOVERY_PREFIX: &str = " RECOVERY: this block fires on oversized or too deeply nested inline command payloads (heredocs, giant one-liners), not on the operation itself. ";
const RECOVERY_STEPS: &str = "Split the work into smaller commands the guard can read, or ask the user to run it themselves. Do not run the payload from a file to get around this check, and do not retry inline.";

const SHELL_CONTROL_CHARS: &str = "\n\r;&|<>`$()";
const PREFIX_WORDS: &[&str] = &["builtin", "command", "time", "!"];

static REINTERPRETED_ARGUMENT_RE: LazyLock<Re> =
    LazyLock::new(|| Re::new(r"(?:^|[ \t])(?:-[^-\s]*[ce]|--(?:command|eval))(?:[= \t]|$)"));

static ASSIGNMENT_WORD_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"[A-Za-z_][A-Za-z0-9_]*="));

static SUBSCRIPT_ASSIGNMENT_RE: LazyLock<Re> =
    LazyLock::new(|| Re::new(r"[A-Za-z_][A-Za-z0-9_]*\[.*\]\+?="));

/// Outcome of a pre-gate floor block check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FloorBlock {
    pub hardline: bool,
    pub user_deny: bool,
    pub message: String,
}

/// Source of user-defined `approvals.deny` patterns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DenyRules<'a> {
    /// Rules loaded cleanly from config.
    Patterns(&'a [String]),
    /// `config.yaml` was unreadable, invalid YAML, or had a malformed `approvals` section: fail closed.
    Unverifiable,
}

/// Return the matching `approvals.deny` glob, or `None`.
#[must_use]
pub fn match_user_deny_rule(
    command: &str,
    rules: DenyRules<'_>,
    env: &DetectionEnv,
) -> Option<String> {
    let deny_patterns = match rules {
        DenyRules::Unverifiable => return Some(POLICY_UNVERIFIED_DESCRIPTION.to_owned()),
        DenyRules::Patterns(list) => list,
    };
    let globs: Vec<(&str, String)> = deny_patterns
        .iter()
        .map(|p| p.trim_matches(is_space))
        .filter(|p| !p.is_empty())
        .map(|p| (p, p.to_lowercase()))
        .collect();
    if globs.is_empty() {
        return None;
    }

    let matching = |variant: &str| {
        let candidate = variant.to_lowercase();
        let candidate = candidate.trim_matches(is_space);
        globs
            .iter()
            .find(|(_, glob)| fnmatchcase(candidate, glob))
            .map(|(rule, _)| (*rule).to_owned())
    };
    let capped = Cell::new(false);
    // Each reading of the command has a budget of its own.
    let found = with_parser_budget(command, || {
        first(
            |visit| command_detection_variants(command, env, 0, Some(&capped), true, visit),
            |variant| Ok(matching(variant)),
        )
    })
    .and_then(|found| match found {
        Some(rule) => Ok(Some(rule)),
        None => with_parser_budget(command, || {
            first(
                |visit| deny_projection_variants(command, env, &capped, visit),
                |variant| Ok(matching(variant)),
            )
        }),
    });
    match found {
        Ok(Some(rule)) => Some(rule),
        Ok(None) if !capped.get() => None,
        Ok(None) | Err(_) => Some(PARSER_LIMIT_DESCRIPTION.to_owned()),
    }
}

/// Build the standard block result for an `approvals.deny` match.
#[must_use]
pub fn user_deny_block_result(pattern: &str) -> FloorBlock {
    let message = if pattern == PARSER_LIMIT_DESCRIPTION {
        "BLOCKED: this command is too deeply nested or too large for the approvals.deny rules to be checked against all of it, so it cannot be executed via the agent — not even with --yolo, /yolo, or approvals.mode=off. Do NOT retry or rephrase it: run smaller, simpler commands.".to_owned()
    } else if pattern == POLICY_UNVERIFIED_DESCRIPTION {
        "BLOCKED: the user's approvals.deny rules could not be read because config.yaml is unreadable, has a formatting error, or its approvals section is malformed, so no command can be checked against them — not even with --yolo, /yolo, or approvals.mode=off. Do NOT retry: ask the user to repair config.yaml (`hermes config check`).".to_owned()
    } else {
        format!(
            "BLOCKED: this command matches the user-defined deny rule '{pattern}' (approvals.deny in config.yaml). It cannot be executed via the agent — not even with --yolo, /yolo, or approvals.mode=off. Do NOT retry or rephrase this command; the user has explicitly forbidden it."
        )
    };
    FloorBlock {
        hardline: false,
        user_deny: true,
        message,
    }
}

/// Persist a parser-limit-blocked payload under `<hermes_home>/cache/blocked-scripts/`.
#[must_use]
pub fn save_blocked_payload(command: &str, hermes_home: &Path) -> Option<String> {
    let script_dir = hermes_home.join("cache").join("blocked-scripts");
    std::fs::create_dir_all(&script_dir).ok()?;

    // Opportunistic cleanup: remove blocked-*.sh files older than 7 days.
    let cutoff = SystemTime::now().checked_sub(Duration::from_hours(168));
    if let (Some(cutoff), Ok(entries)) = (cutoff, std::fs::read_dir(&script_dir)) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            if name_str.starts_with("blocked-")
                && name_str.ends_with(".sh")
                && let Ok(meta) = entry.metadata()
                && let Ok(modified) = meta.modified()
                && modified < cutoff
            {
                drop(std::fs::remove_file(entry.path()));
            }
        }
    }

    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let short_id = &Uuid::new_v4().simple().to_string()[..8];
    let path = script_dir.join(format!("blocked-{ts}-{short_id}.sh"));
    let mut body = String::from(
        "#!/usr/bin/env bash\n\
         # Auto-saved by ferrmes: this command exceeded the inline command\n\
         # parser limit and was blocked from direct execution. The approval\n\
         # guard has not read it: review all of it before running it yourself.\n",
    );
    // Python writes a question mark for half of a surrogate pair.
    let points = to_python(command);
    body.extend(
        points
            .code_points()
            .map(|point| point.to_char().unwrap_or('?')),
    );
    if !command.ends_with('\n') {
        body.push('\n');
    }
    std::fs::write(&path, body).ok()?;
    Some(path.to_string_lossy().into_owned())
}

/// Build the standard block result for a hardline match.
#[must_use]
pub fn hardline_block_result(
    description: &str,
    command: &str,
    blocked_scripts_hermes_home: Option<&Path>,
) -> FloorBlock {
    let mut message = format!(
        "BLOCKED (hardline): {description}. This command is on the unconditional blocklist and cannot be executed via the agent — not even with --yolo, /yolo, approvals.mode=off, or cron approve mode. If you genuinely need to run it, run it yourself in a terminal outside the agent."
    );
    if description == PARSER_LIMIT_DESCRIPTION
        || description == MALFORMED_EXEC_DESCRIPTION
        || description.ends_with(FALLBACK_MATCH_SUFFIX)
    {
        let saved = if !command.is_empty()
            && let Some(home) = blocked_scripts_hermes_home
        {
            save_blocked_payload(command, home)
        } else {
            None
        };
        message.push_str(RECOVERY_PREFIX);
        if let Some(saved_path) = saved {
            message.push_str("Your command was saved to ");
            message.push_str(&saved_path);
            message.push_str(" for the user to review. ");
        }
        message.push_str(RECOVERY_STEPS);
    }
    FloorBlock {
        hardline: true,
        user_deny: false,
        message,
    }
}

/// Build the standard block result for the sudo stdin guard.
#[must_use]
pub fn sudo_stdin_block_result(description: &str) -> FloorBlock {
    FloorBlock {
        hardline: false,
        user_deny: false,
        message: format!(
            "BLOCKED: {description}. Do not pipe passwords to 'sudo -S' — this is a brute-force attack vector. Set SUDO_PASSWORD in your .env file if the agent needs passwordless sudo, or run the sudo command manually in your own terminal."
        ),
    }
}

enum SubscriptRequirement {
    Always,
    RequiresFlag(&'static str),
}

fn subscript_required_opt(builtin: &str) -> Option<SubscriptRequirement> {
    match builtin {
        "test" | "[" | "printf" => Some(SubscriptRequirement::RequiresFlag("-v")),
        "[[" | "unset" | "read" | "declare" | "typeset" | "local" | "let" => {
            Some(SubscriptRequirement::Always)
        }
        _ => None,
    }
}

fn evaluates_quoted_subscript(command: &str) -> bool {
    let joined = command.replace("\\\n", "");
    let Some(words) = shlex_split_posix(&joined) else {
        return true;
    };
    let mut slice: &[String] = &words;
    while !slice.is_empty() {
        let word = &slice[0];
        if SUBSCRIPT_ASSIGNMENT_RE.match_at(word, 0).is_some() {
            return true;
        }
        if PREFIX_WORDS.contains(&word.as_str()) {
            let prefix = word.as_str();
            slice = &slice[1..];
            while matches!(prefix, "builtin" | "command" | "time")
                && !slice.is_empty()
                && slice[0].starts_with('-')
            {
                slice = &slice[1..];
            }
        } else if ASSIGNMENT_WORD_RE.match_at(word, 0).is_some() {
            slice = &slice[1..];
        } else {
            break;
        }
    }
    let Some(cmd) = slice.first() else {
        return false;
    };
    match subscript_required_opt(cmd) {
        None => false,
        Some(SubscriptRequirement::Always) => true,
        Some(SubscriptRequirement::RequiresFlag(required)) => slice[1..]
            .iter()
            .any(|w| w.starts_with(required) || fnmatchcase(required, w)),
    }
}

/// True when `command` is too compound for the permanent allowlist shortcut.
#[must_use]
pub fn has_allowlist_shell_operator(command: &str) -> bool {
    let expanded = expand_ansi_c_quotes(command);
    let mut quote: Option<char> = None;
    let mut has_reinterpretable = false;
    let mut param_expansion = false;
    let test_v_mode = evaluates_quoted_subscript(&expanded);

    let chars: Vec<char> = expanded.chars().collect();
    let n = chars.len();
    let mut i = 0usize;

    while i < n {
        let ch = chars[i];
        if ch == '\\' && quote != Some('\'') {
            if let Some(&nxt) = chars.get(i + 1)
                && SHELL_CONTROL_CHARS.contains(nxt)
            {
                has_reinterpretable = true;
            }
            i += 2;
            continue;
        }
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            } else if q == '"' && matches!(ch, '`' | '$') {
                return true;
            } else if SHELL_CONTROL_CHARS.contains(ch) {
                has_reinterpretable = true;
            }
        } else if matches!(ch, '\'' | '"') {
            quote = Some(ch);
        } else if ch == '$' {
            if chars.get(i + 1) == Some(&'(') {
                return true;
            }
            if matches!(chars.get(i + 1), Some('{' | '[')) {
                param_expansion = true;
            }
        } else if ch == '{' {
            param_expansion = true;
        } else if SHELL_CONTROL_CHARS.contains(ch) && !matches!(ch, '(' | ')') {
            return true;
        }
        i += 1;
    }

    if quote.is_some() {
        return true;
    }
    if (test_v_mode || param_expansion) && has_reinterpretable {
        return true;
    }
    has_reinterpretable && REINTERPRETED_ARGUMENT_RE.is_match(&expanded)
}

/// The `command_allowlist` entry matching `command` verbatim or as a glob, or `None`.
#[must_use]
pub fn matching_permanent_allowlist_entry<I, S>(command: &str, patterns: I) -> Option<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let trimmed = command.trim_matches(is_space);
    if trimmed.is_empty() || has_allowlist_shell_operator(trimmed) {
        return None;
    }
    for raw in patterns {
        let pattern = raw.as_ref().trim_matches(is_space);
        if pattern.is_empty() {
            continue;
        }
        if trimmed == pattern
            || (pattern.contains(['*', '?', '[']) && fnmatchcase(trimmed, pattern))
        {
            return Some(pattern.to_owned());
        }
    }
    None
}

/// True when `patterns` holds `command` verbatim or a matching glob.
#[must_use]
pub fn command_matches_permanent_allowlist<I, S>(command: &str, patterns: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    matching_permanent_allowlist_entry(command, patterns).is_some()
}
