//! Reads the words of a command as `argparse` of Python 3.14 does.
//!
//! `clap` has other rules for abbreviations, for numbers with a minus and for a word that nobody knows, and it writes
//! other errors.

use std::{
    ffi::{OsStr, OsString},
    iter::Peekable,
    os::unix::ffi::{OsStrExt as _, OsStringExt as _},
    path::PathBuf,
    process::ExitCode,
};

use ferrmes_storage::str_repr;

/// A command with its options. The help text begins with the usage.
pub(super) struct Command {
    /// `hermes sessions repair`.
    pub(super) name: &'static str,
    pub(super) help: &'static str,
    pub(super) options: &'static [Flag],
    /// The words that must stand without an option, in their order: the name of each, and the values that it can have.
    pub(super) words: &'static [(&'static str, &'static [&'static str])],
}

pub(super) struct Flag {
    pub(super) name: &'static str,
    /// `-y` for `--yes`.
    pub(super) short: Option<&'static str>,
    pub(super) takes: Takes,
    pub(super) is_required: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Takes {
    Nothing,
    Text,
    Integer,
    Number,
    OneOf(&'static [&'static str]),
}

impl Flag {
    pub(super) const fn plain(name: &'static str) -> Self {
        Self::with(name, Takes::Nothing)
    }

    pub(super) const fn with(name: &'static str, takes: Takes) -> Self {
        Self {
            name,
            short: None,
            takes,
            is_required: false,
        }
    }

    pub(super) const fn short(self, short: &'static str) -> Self {
        Self {
            short: Some(short),
            ..self
        }
    }

    pub(super) const fn required(self) -> Self {
        Self {
            is_required: true,
            ..self
        }
    }

    /// The name in an error.
    fn label(&self) -> String {
        match self.short {
            // Hermes gives the short name of `--yes` last, and `argparse` the one of `--help` first.
            Some(short) if self.name == HELP.name => format!("{short}/{}", self.name),
            Some(short) => format!("{}/{short}", self.name),
            None => self.name.to_owned(),
        }
    }
}

const HELP: Flag = Flag::plain("--help").short("-h");

/// What the person wrote behind the command.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Arguments {
    /// The options with their values. The last one of a name counts.
    options: Vec<(&'static str, Option<OsString>)>,
    pub(super) words: Vec<String>,
    /// The words that nobody knows.
    pub(super) unknown: Vec<OsString>,
}

impl Arguments {
    /// A word that the command must have, by its place.
    pub(super) fn word(&self, at: usize) -> &str {
        self.words.get(at).map_or("", String::as_str)
    }

    pub(super) fn has(&self, name: &str) -> bool {
        self.options.iter().any(|(known, _)| *known == name)
    }

    pub(super) fn value(&self, name: &str) -> Option<&OsString> {
        let mut options = self.options.iter().rev();
        options
            .find(|(known, _)| *known == name)
            .and_then(|(_, value)| value.as_ref())
    }

    pub(super) fn path(&self, name: &str) -> Option<PathBuf> {
        self.value(name).map(PathBuf::from)
    }

    pub(super) fn text(&self, name: &str) -> Option<&str> {
        self.value(name)?.to_str()
    }

    /// The options in a conflicting pair, in the order the person supplied them.
    pub(super) fn conflict(&self, names: [&str; 2]) -> Option<(&str, &str)> {
        let mut found = self
            .options
            .iter()
            .filter_map(|(name, _)| names.contains(name).then_some(*name));
        let first = found.next()?;
        Some((first, found.find(|name| *name != first)?))
    }

    /// A number that is too large for the type gets the last one that fits.
    pub(super) fn integer(&self, name: &str) -> Option<i64> {
        integer(self.text(name)?)
    }

    pub(super) fn number(&self, name: &str) -> Option<f64> {
        number(self.text(name)?)
    }
}

/// Why no command runs.
#[derive(Debug, PartialEq)]
pub(super) enum Stop {
    /// The person asked for this text.
    Help(&'static str),
    /// The text for stderr. The exit code is 2.
    Mistake(String),
}

/// An option at the start of a word, with the value that the same word has.
struct Found<'a> {
    option: &'a Flag,
    value: Option<OsString>,
    /// The value comes after `=`, and not directly behind a short name.
    is_after_equals: bool,
}

impl Command {
    pub(super) fn parse(
        &self,
        words: impl IntoIterator<Item = OsString>,
    ) -> Result<Arguments, Stop> {
        let mut words = words.into_iter().peekable();
        let mut arguments = Arguments::default();
        let mut only_words = false;
        while let Some(word) = words.next() {
            let text = word.to_string_lossy();
            if !only_words && text == "--" {
                only_words = true;
                if self.words.is_empty() {
                    arguments.unknown.push(word);
                }
                continue;
            }
            if only_words || self.is_value(&word)? {
                if let Some((name, values)) = self.words.get(arguments.words.len()) {
                    self.check_choice(name, values, &text)?;
                    arguments.words.push(text.into_owned());
                } else {
                    arguments.unknown.push(word);
                }
                continue;
            }
            match self.find(&word)? {
                None => arguments.unknown.push(word),
                Some(found) => self.take(found, &mut words, &mut arguments)?,
            }
        }
        self.check_required(&arguments)?;
        Ok(arguments)
    }

    fn take<'a>(
        &'a self,
        mut found: Found<'a>,
        words: &mut Peekable<impl Iterator<Item = OsString>>,
        arguments: &mut Arguments,
    ) -> Result<(), Stop> {
        loop {
            let option = found.option;
            if option.takes != Takes::Nothing {
                let value = match found.value {
                    Some(value) => value,
                    None => self.next_value(option, words)?,
                };
                self.check_value(option, &value.to_string_lossy())?;
                arguments.options.push((option.name, Some(value)));
                return Ok(());
            }
            let Some(more) = found.value else {
                if option.name == HELP.name {
                    return Err(Stop::Help(self.help));
                }
                arguments.options.push((option.name, None));
                return Ok(());
            };
            // `-yy` is two options in one word.
            let letters = match more.as_bytes() {
                [] | [b'-', ..] => None,
                letters => letters.split_first(),
            };
            let Some((letter, rest)) = letters.filter(|_| !found.is_after_equals) else {
                let problem = format!(
                    "ignored explicit argument {}",
                    str_repr(&*more.to_string_lossy())
                );
                return Err(self.mistake_of(option, &problem));
            };
            if option.name == HELP.name {
                return Err(Stop::Help(self.help));
            }
            arguments.options.push((option.name, None));
            let short = [b'-', *letter];
            let is_next =
                |option: &&Flag| option.short.is_some_and(|name| name.as_bytes() == short);
            let Some(next) = self.options().find(is_next) else {
                arguments
                    .unknown
                    .push(OsString::from_vec([b"-", more.as_bytes()].concat()));
                return Ok(());
            };
            found = Found {
                option: next,
                value: (!rest.is_empty()).then(|| OsStr::from_bytes(rest).to_owned()),
                is_after_equals: false,
            };
        }
    }

    fn next_value(
        &self,
        option: &Flag,
        words: &mut Peekable<impl Iterator<Item = OsString>>,
    ) -> Result<OsString, Stop> {
        let is_value = match words.peek() {
            None => false,
            Some(next) => next != "--" && self.is_value(next)?,
        };
        words
            .next_if(|_| is_value)
            .ok_or_else(|| self.mistake_of(option, "expected one argument"))
    }

    fn options(&self) -> impl Iterator<Item = &Flag> {
        [&HELP].into_iter().chain(self.options)
    }

    /// Whether the word is no option, also not one that nobody knows.
    fn is_value(&self, word: &OsStr) -> Result<bool, Stop> {
        let text = word.to_string_lossy();
        Ok(!text.starts_with('-')
            || text == "-"
            || self.find(word)?.is_none() && (is_negative_number(&text) || text.contains(' ')))
    }

    /// Looks for the option by its name, or by the start of its name if only one option begins with it.
    /// A value can be a path, so it keeps its bytes.
    fn find(&self, word: &OsStr) -> Result<Option<Found<'_>>, Stop> {
        let mut parts = word.as_bytes().splitn(2, |byte| *byte == b'=');
        let name = String::from_utf8_lossy(parts.next().unwrap_or_default());
        let name = &*name;
        let value = parts
            .next()
            .map(|value| OsStr::from_bytes(value).to_owned());
        let is_named = |option: &&Flag| option.name == name || option.short == Some(name);
        if let Some(option) = self.options().find(is_named) {
            return Ok(Some(Found {
                option,
                is_after_equals: value.is_some(),
                value,
            }));
        }
        if !name.starts_with("--") {
            return Ok(self.options().find_map(|option| {
                let rest = word.as_bytes().strip_prefix(option.short?.as_bytes())?;
                Some(Found {
                    option,
                    value: Some(OsStr::from_bytes(rest).to_owned()),
                    is_after_equals: false,
                })
            }));
        }
        let mut fitting = self
            .options()
            .filter(|option| option.name.starts_with(name));
        let Some(option) = fitting.next() else {
            return Ok(None);
        };
        let others: Vec<_> = fitting.map(|option| option.name).collect();
        if others.is_empty() {
            return Ok(Some(Found {
                option,
                is_after_equals: value.is_some(),
                value,
            }));
        }
        Err(self.mistake(&format!(
            "ambiguous option: {} could match {}, {}",
            word.display(),
            option.name,
            others.join(", ")
        )))
    }

    fn check_value(&self, option: &Flag, value: &str) -> Result<(), Stop> {
        let (kind, is_right) = match option.takes {
            Takes::Nothing | Takes::Text => return Ok(()),
            Takes::OneOf(values) => return self.check_choice(&option.label(), values, value),
            Takes::Integer => ("int", integer(value).is_some()),
            Takes::Number => ("float", number(value).is_some()),
        };
        if is_right {
            return Ok(());
        }
        Err(self.mistake_of(
            option,
            &format!("invalid {kind} value: {}", str_repr(value)),
        ))
    }

    fn check_choice(&self, name: &str, values: &[&str], value: &str) -> Result<(), Stop> {
        if values.is_empty() || values.contains(&value) {
            return Ok(());
        }
        let values: Vec<_> = values.iter().map(|value| str_repr(*value)).collect();
        Err(self.mistake(&format!(
            "argument {name}: invalid choice: {} (choose from {})",
            str_repr(value),
            values.join(", ")
        )))
    }

    fn check_required(&self, arguments: &Arguments) -> Result<(), Stop> {
        let options = self
            .options
            .iter()
            .filter(|option| option.is_required && !arguments.has(option.name))
            .map(Flag::label);
        let words = self.words.iter().skip(arguments.words.len());
        let missing: Vec<_> = words
            .map(|(name, _)| (*name).to_owned())
            .chain(options)
            .collect();
        if missing.is_empty() {
            return Ok(());
        }
        Err(self.mistake(&format!(
            "the following arguments are required: {}",
            missing.join(", ")
        )))
    }

    fn mistake_of(&self, option: &Flag, problem: &str) -> Stop {
        self.mistake(&format!("argument {}: {problem}", option.label()))
    }

    pub(super) fn mistake(&self, problem: &str) -> Stop {
        let usage = self
            .help
            .split_once("\n\n")
            .map_or(self.help, |(usage, _)| usage);
        Stop::Mistake(format!("{usage}\n{}: error: {problem}", self.name))
    }
}

/// The error of the root command for words that no command knows.
pub(super) fn unknown(words: &[OsString]) -> Stop {
    let words: Vec<_> = words.iter().map(|word| word.to_string_lossy()).collect();
    Stop::Mistake(format!(
        "{}\nferrmes: error: unrecognized arguments: {}",
        super::USAGE,
        words.join(" ")
    ))
}

fn is_negative_number(word: &str) -> bool {
    let is_digits = |text: &str| {
        text.split('_')
            .all(|part| !part.is_empty() && part.bytes().all(|sign| sign.is_ascii_digit()))
    };
    word.strip_prefix('-')
        .is_some_and(|number| match number.split_once('.') {
            None => is_digits(number),
            Some((whole, part)) => (whole.is_empty() || is_digits(whole)) && is_digits(part),
        })
}

/// Python allows space around a number and one `_` between two digits.
fn without_underscores(text: &str) -> Option<String> {
    let text = text.trim();
    let signs = text.as_bytes();
    let is_digit = |at: Option<usize>| {
        at.and_then(|at| signs.get(at))
            .is_some_and(u8::is_ascii_digit)
    };
    let is_correct = signs.iter().enumerate().all(|(at, sign)| {
        *sign != b'_' || is_digit(at.checked_sub(1)) && is_digit(at.checked_add(1))
    });
    is_correct.then(|| text.replace('_', ""))
}

fn integer(text: &str) -> Option<i64> {
    let text = without_underscores(text)?;
    let (is_negative, digits) = match text.strip_prefix('-') {
        Some(digits) => (true, digits),
        None => (false, text.strip_prefix('+').unwrap_or(&text)),
    };
    if digits.is_empty() || !digits.bytes().all(|sign| sign.is_ascii_digit()) {
        return None;
    }
    let most = if is_negative { i64::MIN } else { i64::MAX };
    Some(text.parse().unwrap_or(most))
}

fn number(text: &str) -> Option<f64> {
    without_underscores(text)?.parse().ok()
}

impl Stop {
    pub(super) fn end(self) -> ExitCode {
        match self {
            Self::Help(text) => {
                print!("{text}");
                ExitCode::SUCCESS
            }
            Self::Mistake(text) => {
                eprintln!("{text}");
                ExitCode::from(2)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMMAND: Command = Command {
        name: "hermes sessions recover",
        help: "",
        options: &[
            Flag::with("--source", Takes::Text).short("-s"),
            Flag::plain("--yes").short("-y"),
        ],
        words: &[],
    };

    /// `argparse` of Python gives the words of the system to Hermes, also when they are no text.
    #[test]
    fn a_path_keeps_its_bytes() {
        let path = PathBuf::from(OsString::from_vec(b"old/caf\xe9=1.db".to_vec()));
        for before in ["--source=", "--so=", "-s=", "-s", "-ys"] {
            let mut word = OsString::from(before);
            word.push(&path);
            let arguments = COMMAND.parse([word]).unwrap();
            assert_eq!(arguments.path("--source"), Some(path.clone()), "{before}");
        }
        let unknown = OsString::from_vec(b"-y\xe9".to_vec());
        let arguments = COMMAND.parse([unknown.clone()]).unwrap();
        assert_eq!(arguments.unknown, [OsString::from_vec(b"-\xe9".to_vec())]);
    }
}
