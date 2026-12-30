//! The helper program that gives `sudo` its password, so the input of the command stays free.
//!
//! The rules and the shell texts are copied from `terminal_backends/sudo_askpass.py` of Hermes Agent v1.0.8 (MIT, see
//! `test-kit/HERMES-LICENSE`).

use std::sync::LazyLock;

use regex::Regex;

use crate::sudo::{Form, Kind, Reading, parts, rewrite};
use crate::text::{Quotes, split_words};

/// The text before each command with `sudo`. It makes the helper, reads the password from the input and serves it.
const PROLOGUE: &str = include_str!("data/askpass_prologue.sh");
/// Ends with 0 when `sudo` of this computer can use a helper.
pub(crate) const CAPABILITY_PROBE: &str = include_str!("data/askpass_probe.sh");
const PROLOGUE_START: &str = "__hermes_sudo_pw=; __hermes_sudo_o=(-S -p '')\n";
/// The place for the time limit. It is known only when the command starts.
const TIME_LIMIT: &str = "__HERMES_SUDO_ASKPASS_T__";
/// How much longer than the command the helper can live.
const EXTRA_SECONDS: i64 = 30;

pub(crate) const BEFORE_SUDO: &str = "SUDO_ASKPASS=\"$__hermes_sudo_dir/a\" ";
pub(crate) const AFTER_SUDO: &str = " \"${__hermes_sudo_o[@]}\"";

static REDIRECTION: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[0-9]*(?:[<>]|&>)").ok());
/// A redirection whose file is the next word.
static OPEN_REDIRECTION: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[0-9]*(?:<<<|<<-?|<>|>>|>\||<|>)$").ok());

fn matches(pattern: &LazyLock<Option<Regex>>, text: &str) -> bool {
    pattern
        .as_ref()
        .is_some_and(|pattern| pattern.is_match(text))
}

pub(crate) fn prologue(count: usize, has_background: bool, words: &[String]) -> String {
    let checks = words.iter().fold(String::new(), |checks, word| {
        checks + "  ( SUDO_ASKPASS=/bin/false " + word + " -A -V ) </dev/null >/dev/null 2>&1 &&\n"
    });
    PROLOGUE
        .replace("@SUDO_CHECKS@", &checks)
        .replace("@COUNT@", &count.to_string())
        .replace("@TIMEOUT@", TIME_LIMIT)
        .replace("@BG@", if has_background { "1" } else { "0" })
}

/// Puts the time limit into the prologue. Another command stays as it is, also when it has the same word.
pub(crate) fn fill_time_limit(command: &str, seconds: f64) -> String {
    if !command.starts_with(PROLOGUE_START) {
        return command.to_owned();
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "`int()` of Python cuts the part after the point"
    )]
    let seconds = (seconds as i64).saturating_add(EXTRA_SECONDS);
    command.replacen(TIME_LIMIT, &seconds.to_string(), 1)
}

/// Whether a `sudo` of the line already says where its password comes from.
pub(crate) fn has_own_input(command: &str) -> bool {
    // The first word is `sudo`, the second one is the option that the rewrite added.
    counted_words(command)
        .1
        .iter()
        .any(|words| names_own_input(words.get(2..).unwrap_or_default()))
}

fn names_own_input(words: &[String]) -> bool {
    let mut is_value = false;
    for raw in words {
        if std::mem::take(&mut is_value) {
            continue;
        }
        if matches(&REDIRECTION, raw) {
            is_value = matches(&OPEN_REDIRECTION, raw);
            continue;
        }
        if raw.contains(['$', '`']) {
            // The value of a variable can be the option.
            return true;
        }
        let parsed = split_words(raw, Quotes::Removed).unwrap_or_default();
        let [word] = parsed.as_slice() else {
            return true;
        };
        if matches!(word.as_str(), "--stdin" | "--askpass") {
            return true;
        }
        if word == "--" || word == "-" || !word.starts_with('-') {
            return false;
        }
        if word.starts_with("--") {
            is_value = takes_value(word);
            continue;
        }
        for (at, letter) in word.char_indices().skip(1) {
            if matches!(letter, 'S' | 'A') {
                return true;
            }
            if "ugpCDrtUTRhc".contains(letter) {
                is_value = at + letter.len_utf8() == word.len();
                break;
            }
        }
    }
    false
}

fn takes_value(option: &str) -> bool {
    matches!(
        option,
        "--user"
            | "--group"
            | "--prompt"
            | "--close-from"
            | "--chdir"
            | "--chroot"
            | "--role"
            | "--type"
            | "--other-user"
            | "--command-timeout"
            | "--host"
            | "--login-class"
    )
}

fn is_part_of_redirection(text: &str, start: usize, end: usize) -> bool {
    text[..start].ends_with(['<', '>']) || text[end..].starts_with('>')
}

/// The number of `sudo` in the line, and the words of each one. The first word is `sudo` itself.
fn counted_words(command: &str) -> (usize, Vec<Vec<String>>) {
    let (marked, count) = rewrite(command, Form::Askpass);
    if count == 0 {
        return (0, Vec::new());
    }
    let words_of = |chunk: &str| {
        let mut words = Vec::new();
        for part in parts(chunk, Reading::Words) {
            let is_new_line = part.kind == Kind::Space && part.text == "\n";
            match part.kind {
                Kind::Operator
                    if part.text == "&"
                        && is_part_of_redirection(chunk, part.start, part.end()) => {}
                Kind::Operator | Kind::Comment => break,
                _ if is_new_line => break,
                Kind::Word => words.push(part.text.to_owned()),
                _ => {}
            }
        }
        words
    };
    let lists = marked.split(BEFORE_SUDO).skip(1).map(words_of).collect();
    (count, lists)
}

/// The different words that stand for `sudo` in the line. Nothing when the prologue cannot check one of them.
pub(crate) fn sudo_words(command: &str) -> Option<Vec<String>> {
    let (count, lists) = counted_words(command);
    if count == 0 || lists.len() != count {
        return None;
    }
    let mut found: Vec<String> = Vec::new();
    for list in lists {
        let word = list.into_iter().next()?;
        if word.contains(['$', '`']) {
            return None;
        }
        if !found.contains(&word) {
            found.push(word);
        }
    }
    Some(found)
}

/// Whether a `sudo` can still ask for the password after the shell has ended. In doubt the answer is yes.
pub(crate) fn has_background_sudo(command: &str) -> bool {
    let (marked, count) = rewrite(command, Form::Askpass);
    if count == 0 {
        return false;
    }
    let parts = parts(&marked, Reading::Words);
    // The groups of these two are not followed here.
    if parts
        .iter()
        .any(|part| part.kind == Kind::Word && matches!(part.text, "case" | "coproc"))
    {
        return true;
    }
    let mut depth = 0_usize;
    let (mut in_list, mut in_group) = (false, false);
    for part in parts {
        match (part.kind, part.text) {
            (Kind::Operator, "(") | (Kind::Word, "{") => depth += 1,
            (Kind::Operator, ")") | (Kind::Word, "}") => depth = depth.saturating_sub(1),
            (Kind::Operator, "&") => {
                if !is_part_of_redirection(&marked, part.start, part.end()) && (in_list || in_group)
                {
                    return true;
                }
            }
            (Kind::Operator, ";" | ";;") | (Kind::Space, "\n") if depth == 0 => in_list = false,
            (Kind::Word, word) if word == BEFORE_SUDO.trim_end() => {
                in_list = true;
                in_group = in_group || depth > 0;
            }
            _ => {}
        }
    }
    false
}
