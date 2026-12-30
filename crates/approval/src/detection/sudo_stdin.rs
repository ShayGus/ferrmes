//! Sudo stdin password-guessing guard (`sudo -S` / `--stdin`).
//!
//! Ported from Hermes Agent v1.0.8 `approval/detection/sudo_stdin.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::cell::Cell;
use std::sync::LazyLock;

use crate::detection::DetectionEnv;
use crate::detection::env_split::{env_split_payload, split_env_string};
use crate::detection::parser_budget::{
    BudgetResult, ScanOptions, first, scan_shell, with_parser_budget,
};
use crate::detection::patterns::{
    PARSER_LIMIT_DESCRIPTION, command_parser_limit_exceeded, deobfuscate_shell_word_for_detection,
    is_env_assignment, iter_shell_command_starts, iter_shell_command_word_spans,
    normalize_command_for_detection, read_shell_word, shell_command_segment, shell_segment_tokens,
};
use crate::detection::wrappers::{
    hardline_detection_variants, long_option, option_kind, program_name, short_bundle,
    skip_redirects, wrapper_prefix_end,
};
use crate::re::Re;

pub const SUDO_STDIN_DESCRIPTION: &str = "sudo password guessing via stdin (sudo -S/--stdin)";

const SUDO_WORDS: &[&str] = &["sudo", "sudoedit"];

static CASE_WORD_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"\bcase\b"));

static ENV_EXPANSION_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"\$\{[A-Za-z_][A-Za-z0-9_]*\}"));

static SUDO_STDIN_FALLBACK_RE: LazyLock<Re> =
    LazyLock::new(|| Re::new(r#"\bsudo(?:edit)?\b[^;&|\n]*?\s['\"]*-(?:[A-Za-z]*S|-st)"#));

static STDIN_FLAG_HINT_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"-[A-Za-z]*S|--st"));

fn sudo_requests_stdin(segment: &str) -> BudgetResult<bool> {
    let (_, mut pos, _) = read_shell_word(segment, 0)?;
    loop {
        let skipped = skip_redirects(segment, pos)?;
        let (start, next_pos, word) = read_shell_word(segment, skipped)?;
        pos = next_pos;
        if start == pos {
            return Ok(false);
        }
        let deob = deobfuscate_shell_word_for_detection(word)?;
        let token = long_option("sudo", &deob);
        if token == "--" || token == "-" {
            return Ok(false);
        }
        if !token.starts_with('-') {
            if is_env_assignment(&token) {
                continue;
            }
            return Ok(false);
        }
        if token.starts_with("--") {
            if token.split('=').next().unwrap_or(&token) == "--stdin" {
                return Ok(true);
            }
        } else if short_bundle("sudo", &token).0.contains('S') {
            return Ok(true);
        }
        if !token.contains('=') && option_kind("sudo", &token).is_some() {
            let skipped_val = skip_redirects(segment, pos)?;
            pos = read_shell_word(segment, skipped_val)?.1;
        }
    }
}

fn case_bodies_marked(variant: &str) -> BudgetResult<String> {
    if !CASE_WORD_RE.is_match(variant) {
        return Ok(variant.to_owned());
    }
    let opts = ScanOptions {
        subst_unquoted: true,
        brace: true,
        comments: true,
        ..ScanOptions::default()
    };
    let mut marked = String::with_capacity(variant.len());
    let mut end = 0;
    for step in scan_shell(variant, 0, None, opts) {
        let step = step?;
        if step.bare_char(variant) == Some(')') {
            marked.push_str(&variant[end..=step.start]);
            marked.push('\n');
            end = step.start + 1;
        }
    }
    marked.push_str(&variant[end..]);
    Ok(marked)
}

fn env_split_operand(tokens: &[String]) -> Option<String> {
    let mut index = 1usize;
    while index < tokens.len() {
        let token = &tokens[index];
        if token == "--" || !token.starts_with('-') {
            return None;
        }
        let following = tokens.get(index + 1).map_or("", String::as_str);
        if token.starts_with("--") {
            let (name, equals, value) = match token.find('=') {
                Some(pos) => (&token[..pos], true, &token[pos + 1..]),
                None => (token.as_str(), false, ""),
            };
            if name == "--split-string" {
                return Some(if equals {
                    value.to_owned()
                } else {
                    following.to_owned()
                });
            }
            index += if equals || option_kind("env", token).is_none() {
                1
            } else {
                2
            };
            continue;
        }
        let (_, owner, rest) = short_bundle("env", token);
        if owner.as_deref() == Some("-S") {
            return Some(if rest.is_empty() {
                following.to_owned()
            } else {
                rest.to_owned()
            });
        }
        index += if owner.is_some() && rest.is_empty() {
            2
        } else {
            1
        };
    }
    None
}

fn unprojected_env_split_runs_sudo(variant: &str, start: usize, word: &str) -> BudgetResult<bool> {
    if program_name(&deobfuscate_shell_word_for_detection(word)?) != "env" {
        return Ok(false);
    }
    let seg = shell_command_segment(variant, start)?;
    let Some(tokens) = shell_segment_tokens(&seg, 0) else {
        return Ok(false);
    };
    if tokens.is_empty() || env_split_payload(&tokens, 0, false, None)?.is_some() {
        return Ok(false);
    }
    let Some(operand) = env_split_operand(&tokens) else {
        return Ok(false);
    };
    if !operand.contains('$') {
        return Ok(false);
    }
    let stripped = ENV_EXPANSION_RE.replace_all(&operand, |_| String::new());
    let words: Vec<String> = split_env_string(&stripped)
        .unwrap_or_default()
        .into_iter()
        .filter(|w| !is_env_assignment(w))
        .collect();
    let Some(first) = words.first() else {
        return Ok(false);
    };
    let program = program_name(&deobfuscate_shell_word_for_detection(first)?);
    Ok(SUDO_WORDS.contains(&program.as_str()))
}

/// If a sudo word inside of a leading chain of wrappers (`xargs sudo -S id`) reads its password from stdin.
fn wrapper_chain_requests_stdin(variant: &str) -> BudgetResult<bool> {
    for start in iter_shell_command_starts(variant) {
        let mut wrappers = Vec::new();
        wrapper_prefix_end(variant, start?, Some(&mut wrappers))?;
        for offset in wrappers {
            let (_, _, word) = read_shell_word(variant, offset)?;
            let name = program_name(&deobfuscate_shell_word_for_detection(word)?);
            if SUDO_WORDS.contains(&name.as_str())
                && sudo_requests_stdin(&shell_command_segment(variant, offset)?)?
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn variant_requests_stdin(variant: &str) -> BudgetResult<bool> {
    for word in iter_shell_command_word_spans(variant) {
        let (start, _, word) = word?;
        let name = program_name(&deobfuscate_shell_word_for_detection(word)?);
        if SUDO_WORDS.contains(&name.as_str())
            && sudo_requests_stdin(&shell_command_segment(variant, start)?)?
        {
            return Ok(true);
        }
        if unprojected_env_split_runs_sudo(variant, start, word)? {
            return Ok(true);
        }
    }
    wrapper_chain_requests_stdin(variant)
}

fn scan(command: &str, env: &DetectionEnv) -> BudgetResult<Option<&'static str>> {
    if command_parser_limit_exceeded(command) {
        return Ok(Some(PARSER_LIMIT_DESCRIPTION));
    }
    let capped = Cell::new(false);
    let found = first(
        |visit| {
            visit(command)?;
            hardline_detection_variants(command, env, Some(&capped), visit)
        },
        |variant| {
            let marked = case_bodies_marked(variant)?;
            let found = variant_requests_stdin(variant)?
                || (marked != variant && variant_requests_stdin(&marked)?);
            Ok(found.then_some(SUDO_STDIN_DESCRIPTION))
        },
    )?;
    Ok(found.or_else(|| capped.get().then_some(PARSER_LIMIT_DESCRIPTION)))
}

fn may_request_sudo_stdin(command: &str, env: &DetectionEnv) -> bool {
    if command.contains(['$', '`', '{']) {
        return true;
    }
    let norm = normalize_command_for_detection(command, env);
    let text: String = norm
        .chars()
        .filter(|&c| c != '\\' && c != '\'' && c != '"')
        .collect();
    text.to_lowercase().contains("sudo") && STDIN_FLAG_HINT_RE.is_match(&text)
}

/// `(is_blocked, description)` for a command that makes `sudo` read a password from stdin.
#[must_use]
pub fn check_sudo_stdin_guard(command: &str, env: &DetectionEnv) -> (bool, Option<&'static str>) {
    if env.sudo_password_configured || !may_request_sudo_stdin(command, env) {
        return (false, None);
    }
    let found = with_parser_budget(command, || scan(command, env)).unwrap_or_else(|_| {
        SUDO_STDIN_FALLBACK_RE
            .is_match(command)
            .then_some(SUDO_STDIN_DESCRIPTION)
    });
    (found.is_some(), found)
}
