//! Keys in the output of a command.
//!
//! The output of most commands is a program or a log, where `MAX_TOKENS=100` is no key. Only for a command that shows
//! variables or a file with keys, each `NAME=value` counts. The rules are the ones of `redact_terminal_output` in
//! `agent/redact.py` of Hermes Agent v1.0.8.

use std::sync::LazyLock;

use crate::{
    Options, Redactor, UNAVAILABLE, fields,
    pattern::{Flags, Pattern, Result, anywhere},
    python::{is_space, lines_with_ends},
};

impl Redactor {
    /// Hides the keys in the output of `command`. `is_in_hermes_home` says if a path of the command is in the folder of
    /// this profile or in the one of all profiles. It gets only a path whose name is the one of a `config.yaml`.
    /// `always` is the one of [`Options`].
    #[must_use]
    pub fn redact_terminal(
        &self,
        output: &str,
        command: Option<&str>,
        is_in_hermes_home: impl Fn(&str) -> bool,
        always: bool,
    ) -> String {
        if output.is_empty() || !(self.is_on || always) {
            return output.to_owned();
        }
        let is_key_file =
            command.is_some_and(|command| reads_key_file(command, &is_in_hermes_home));
        let is_program = !is_key_file && !command.is_some_and(shows_variables);
        let options = Options {
            always,
            code_file: is_program,
            secret_file: is_key_file,
            ..Options::default()
        };
        let search = || {
            let text = self.search(output.to_owned(), options, None)?;
            if is_program && text.contains(':') && text.contains(['\'', '"']) {
                return redact_diagnostics(&text);
            }
            Ok(text)
        };
        search().unwrap_or_else(|_: fancy_regex::Error| UNAVAILABLE.to_owned())
    }
}

/// Hides the fields of a printed `dict` in the lines where pytest and Python explain an error.
fn redact_diagnostics(text: &str) -> Result<String> {
    static OF_PYTEST: LazyLock<Pattern> =
        LazyLock::new(|| anywhere(r"^([ \t]*E[ \t]{2,})(.*)$", Flags::NONE));
    static OF_PYTHON: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            r"^((?:[A-Za-z_]\w*\.)*[A-Za-z_]\w*(?:Error|Exception|Warning):[ \t]*)(.*)$",
            Flags::NONE,
        )
    });
    let mut changed = String::with_capacity(text.len());
    for line in lines_with_ends(text) {
        let body = ["\r\n", "\n", "\r"]
            .iter()
            .find_map(|end| line.strip_suffix(end))
            .unwrap_or(line);
        let found = match OF_PYTEST.find(body, 0)? {
            Some(found) => Some(found),
            None => OF_PYTHON.find(body, 0)?,
        };
        if let Some(found) = found {
            changed.push_str(found.group(1));
            changed.push_str(&fields::redact_diagnostic(found.group(2).to_owned())?);
            changed.push_str(&line[body.len()..]);
        } else {
            changed.push_str(line);
        }
    }
    Ok(changed)
}

/// The parts of a command between `|`, `;` and `&` outside quotes. A `\` is a part of a path of Windows here.
fn parts(command: &str) -> impl Iterator<Item = &str> {
    let mut quote = None;
    command
        .split(move |sign| match quote {
            Some(open) => {
                if sign == open {
                    quote = None;
                }
                false
            }
            None if matches!(sign, '\'' | '"') => {
                quote = Some(sign);
                false
            }
            None => matches!(sign, '|' | ';' | '&'),
        })
        .map(|part| part.trim_matches(is_space))
        .filter(|part| !part.is_empty())
}

fn words(part: &str) -> impl Iterator<Item = &str> {
    part.split(is_space).filter(|word| !word.is_empty())
}

/// If a part of the command prints the variables of the shell.
fn shows_variables(command: &str) -> bool {
    const COMMANDS: [&str; 5] = ["env", "printenv", "set", "export", "declare"];
    parts(command).any(|part| {
        let first = match first_word(part) {
            Ok(first) => first,
            // The quotes have no end, so the shell cannot run it. Hermes splits at each space then.
            Err(Unfinished) => words(part).next().map(str::to_owned),
        };
        first.is_some_and(|first| COMMANDS.contains(&first.as_str()))
    })
}

#[derive(Debug, PartialEq, Eq)]
struct Unfinished;

/// The first item of Python's `shlex.split(part)`, which reads the whole text and fails if a quote has no end.
fn first_word(part: &str) -> std::result::Result<Option<String>, Unfinished> {
    let mut first = None;
    let mut word = None::<String>;
    let mut signs = part.chars();
    while let Some(sign) = signs.next() {
        match sign {
            ' ' | '\t' | '\r' | '\n' => {
                if first.is_none() {
                    first = word.take();
                }
                word = None;
            }
            '\\' => word
                .get_or_insert_default()
                .push(signs.next().ok_or(Unfinished)?),
            '\'' | '"' => {
                let word = word.get_or_insert_default();
                loop {
                    match signs.next().ok_or(Unfinished)? {
                        end if end == sign => break,
                        '\\' if sign == '"' => {
                            let next = signs.next().ok_or(Unfinished)?;
                            if !matches!(next, '\\' | '"') {
                                word.push('\\');
                            }
                            word.push(next);
                        }
                        other => word.push(other),
                    }
                }
            }
            _ => word.get_or_insert_default().push(sign),
        }
    }
    Ok(first.or(word))
}

/// If a part of the command prints a file with keys. This finds no hidden way, such as `$(cat .env)`.
fn reads_key_file(command: &str, is_in_hermes_home: &impl Fn(&str) -> bool) -> bool {
    const READERS: [&str; 14] = [
        "cat",
        "head",
        "tail",
        "type",
        "bat",
        "less",
        "more",
        "nl",
        "zcat",
        "tac",
        "view",
        "batcat",
        "get-content",
        "gc",
    ];
    /// Their first argument is a pattern or a program.
    const FILTERS: [&str; 3] = ["grep", "awk", "sed"];
    parts(command).any(|part| {
        let mut words = words(part);
        let reader = words.next().unwrap_or_default();
        let reader = reader.rsplit('/').next().unwrap_or_default().to_lowercase();
        let is_filter = FILTERS.contains(&reader.as_str());
        if !is_filter && !READERS.contains(&reader.as_str()) {
            return false;
        }
        words
            .filter_map(|word| match word.strip_prefix('-') {
                None => Some(word),
                Some(_) if is_filter => None,
                Some(option) => value_of_option(option),
            })
            .skip(usize::from(is_filter))
            .any(|path| is_key_file(path, is_in_hermes_home))
    })
}

/// PowerShell can have the value of an option after a colon: `-Path:~\_netrc`.
fn value_of_option(option: &str) -> Option<&str> {
    let (name, value) = option.split_once(':')?;
    let is_name = !name.is_empty() && name.bytes().all(|sign| sign.is_ascii_alphabetic());
    (is_name && !value.is_empty()).then_some(value)
}

fn is_key_file(path: &str, is_in_hermes_home: &impl Fn(&str) -> bool) -> bool {
    const NAMES: [&str; 21] = [
        ".env",
        ".env.local",
        ".env.development",
        ".env.production",
        ".env.test",
        ".env.staging",
        ".envrc",
        ".bashrc",
        ".bash_profile",
        ".bash_login",
        ".profile",
        ".zshrc",
        ".zprofile",
        ".zlogin",
        ".zshenv",
        ".netrc",
        "_netrc",
        ".pgpass",
        ".npmrc",
        ".pypirc",
        ".git-credentials",
    ];
    /// Hermes writes copies of its configuration with these names.
    const COPIES: [&str; 2] = ["config.yaml.good.", "config.yaml.corrupt."];
    let path = path.trim_matches(['"', '\'']).replace('\\', "/");
    let without = |path: &str, starts: [&str; 2]| {
        starts
            .iter()
            .find_map(|start| path.strip_prefix(start))
            .map(str::to_owned)
    };
    let in_home = without(&path, ["$HERMES_HOME/", "${HERMES_HOME}/"]);
    let is_in_home = in_home.is_some();
    let path = in_home.unwrap_or(path);
    let path = without(&path, ["$HOME/", "${HOME}/"]).unwrap_or(path);
    if path.contains('$') {
        return false;
    }
    let small = path.to_lowercase();
    let mut parts = small.split('/').filter(|part| !part.is_empty());
    let Some(name) = parts.next_back() else {
        return false;
    };
    if NAMES.contains(&name) {
        return true;
    }
    if matches!(name, "credentials" | "config") {
        return parts.next_back() == Some(".aws");
    }
    (name == "config.yaml" || COPIES.iter().any(|start| name.starts_with(start)))
        && (is_in_home || parts.any(|part| part == ".hermes") || is_in_hermes_home(&path))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The parts of `shlex.split` that a command for `env` can have. The answers are the ones of Python 3.14.
    #[test]
    fn the_first_word_is_the_one_of_python() {
        for (part, first) in [
            ("env", Ok(Some("env"))),
            ("'env' x", Ok(Some("env"))),
            (r"e\nv", Ok(Some("env"))),
            (r#""e\nv" x"#, Ok(Some(r"e\nv"))),
            (r#""a\"b" x"#, Ok(Some(r#"a"b"#))),
            ("'' env", Ok(Some(""))),
            ("# env", Ok(Some("#"))),
            ("env 'a", Err(Unfinished)),
            (r"env \", Err(Unfinished)),
        ] {
            assert_eq!(
                first_word(part),
                first.map(|first| first.map(str::to_owned))
            );
        }
    }
}
