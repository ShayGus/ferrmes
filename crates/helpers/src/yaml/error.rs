use std::fmt::Write;

use ferrmes_base::rules::HermesError;
use libyaml_safer::{Error, ErrorKind, Mark};
use serde_json::Value;

/// What is wrong with a text of YAML, in the words of `ruamel.yaml`.
#[derive(Debug)]
pub struct YamlError {
    class: &'static str,
    context: Option<String>,
    problem: String,
    at: Option<Mark>,
    /// `str(error)`.
    text: String,
}

const CONSTRUCTOR: &str = "ruamel.yaml.constructor:ConstructorError";

impl YamlError {
    /// An error with one place.
    pub(super) fn at(class: &'static str, source: &str, problem: String, at: Mark) -> Self {
        let text = format!("{problem}\n{}", place(source, at));
        Self {
            class,
            context: None,
            problem,
            at: Some(at),
            text,
        }
    }

    /// An error in a thing that begins at another place.
    pub(super) fn inside(
        class: &'static str,
        source: &str,
        (context, begin): (&str, Mark),
        problem: String,
        at: Mark,
    ) -> Self {
        let context = if (begin.line, begin.column) == (at.line, at.column) {
            context.to_owned()
        } else {
            format!("{context}\n{}", place(source, begin))
        };
        let text = format!("{context}\n{problem}\n{}", place(source, at));
        Self {
            class,
            context: Some(context),
            problem,
            at: Some(at),
            text,
        }
    }

    pub(super) fn constructor(source: &str, problem: String, at: Mark) -> Self {
        Self::at(CONSTRUCTOR, source, problem, at)
    }

    pub(super) fn mapping(source: &str, begin: Mark, problem: &str, at: Mark) -> Self {
        let context = ("while constructing a mapping", begin);
        Self::inside(CONSTRUCTOR, source, context, problem.to_owned(), at)
    }

    pub(super) fn duplicate(source: &str, begin: Mark, problem: String, at: Mark) -> Self {
        let class = "ruamel.yaml.constructor:DuplicateKeyError";
        let context = ("while constructing a mapping", begin);
        let mut error = Self::inside(class, source, context, problem, at);
        error.text.push_str(
            "\n\nTo suppress this check see:\n    https://yaml.dev/doc/ruamel.yaml/api/#Duplicate_keys\n",
        );
        error
    }

    /// A value that Python itself refuses, such as the 40th day of a month.
    pub(super) fn value(text: &str) -> Self {
        let text = text.to_owned();
        Self {
            class: "builtins:ValueError",
            context: None,
            problem: String::new(),
            at: None,
            text,
        }
    }

    pub(super) fn letter(letter: char, index: usize) -> Self {
        let text = format!(
            "unacceptable character #x{:04x}: special characters are not allowed\n  in \"<unicode string>\", position {index}",
            u32::from(letter)
        );
        Self {
            class: "ruamel.yaml.reader:ReaderError",
            context: None,
            problem: String::new(),
            at: None,
            text,
        }
    }

    pub(super) fn of_library(source: &str, error: &Error) -> Self {
        let class = match error.kind() {
            ErrorKind::Parser => "ruamel.yaml.parser:ParserError",
            ErrorKind::Composer => "ruamel.yaml.composer:ComposerError",
            ErrorKind::Reader => "ruamel.yaml.reader:ReaderError",
            _ => "ruamel.yaml.scanner:ScannerError",
        };
        let Some(at) = error.problem_mark() else {
            return Self::value(error.problem());
        };
        let begin = error.context_mark().map_or(0, |begin| begin.column);
        let problem = in_python(error, &found(source, at, begin));
        match (error.context(), error.context_mark()) {
            (Some(context), Some(begin)) if !problem.starts_with("mapping values") => {
                Self::inside(class, source, (context, begin), problem, at)
            }
            _ => Self::at(class, source, problem, at),
        }
    }

    /// The line of the error, from 1.
    pub fn line(&self) -> Option<u64> {
        self.at.map(|at| at.line + 1)
    }

    pub fn text(&self) -> &str {
        &self.text
    }
}

/// `ruamel.yaml` keeps the parts of the text in fields. Its `__str__` joins them, so the marks are texts here.
impl From<YamlError> for HermesError {
    fn from(error: YamlError) -> Self {
        let line = error.line();
        let place = error
            .text
            .rsplit_once(&format!("{}\n", error.problem))
            .map(|(_, it)| it.to_owned());
        let new = Self::new(error.class, error.text);
        if error.at.is_none() {
            return new;
        }
        new.with("context", error.context)
            .with("context_mark", Value::Null)
            .with("problem", error.problem)
            .with("problem_mark", place)
            .with("note", Value::Null)
            .with("warn", Value::Null)
            .with("problem_line", line)
    }
}

/// The same fault in the words of the scanner that is written in Python.
fn in_python(error: &Error, found: &str) -> String {
    match error.problem() {
        "did not find expected ',' or ']'" => format!("expected ',' or ']', but got '{found}'"),
        "did not find expected ',' or '}'" => format!("expected ',' or '}}', but got '{found}'"),
        "did not find expected key" | "did not find expected '-' indicator" => {
            format!(
                "expected <block end>, but found '{}'",
                if found == ":" {
                    "<block mapping start>"
                } else {
                    found
                }
            )
        }
        "did not find expected node content" => {
            format!("expected the node content, but found '{found}'")
        }
        "found character that cannot start any token" => {
            format!(
                "found character '{}' that cannot start any token",
                if found == "\t" { "\\t" } else { found }
            )
        }
        "found unknown escape character" => format!("found unknown escape character '{found}'"),
        "mapping values are not allowed in this context" => {
            "mapping values are not allowed here".to_owned()
        }
        "mapping keys are not allowed in this context" => {
            "mapping keys are not allowed here".to_owned()
        }
        "block sequence entries are not allowed in this context" => {
            "sequence entries are not allowed here".to_owned()
        }
        "did not find expected <document start>" => {
            format!("expected '<document start>', but found '{found}'")
        }
        "did not find expected alphabetic or numeric character" => {
            format!("expected alphabetic or numeric character, but found '{found}'")
        }
        other => other.to_owned(),
    }
}

/// The parts of the text before and after a place. The library counts the bytes.
fn split(source: &str, at: Mark) -> (&str, &str) {
    let index = usize::try_from(at.index).unwrap_or(usize::MAX);
    source.split_at_checked(index).unwrap_or((source, ""))
}

/// The token or the letter at this place, in a thing that begins in the column `begin`.
fn found(source: &str, at: Mark, begin: u64) -> String {
    let (_, after) = split(source, at);
    let mut rest = after.chars();
    let Some(letter) = rest.next() else {
        return "<stream end>".to_owned();
    };
    let next = rest.next().unwrap_or(' ');
    match letter {
        '-' if next.is_whitespace() => "-".to_owned(),
        '"' | '\'' | '|' | '>' => "<scalar>".to_owned(),
        '&' => "<anchor>".to_owned(),
        '*' => "<alias>".to_owned(),
        '!' => "<tag>".to_owned(),
        letter if letter.is_alphanumeric() => {
            let is_key = after.lines().next().is_some_and(|line| line.contains(':'));
            match (is_key, at.column > begin) {
                (true, true) => "<block mapping start>",
                (true, false) => "?",
                (false, _) => "<scalar>",
            }
            .to_owned()
        }
        letter => letter.to_string(),
    }
}

/// `str(mark)`: the place, and the line of the text with a pointer below it.
fn place(source: &str, at: Mark) -> String {
    const SIDE: usize = 36;
    let is_end = |letter: &char| "\0\r\n\u{85}\u{2028}\u{2029}".contains(*letter);
    let (before, after) = split(source, at);
    let before: Vec<char> = before.chars().rev().take_while(|it| !is_end(it)).collect();
    let after: Vec<char> = after.chars().take_while(|it| !is_end(it)).collect();
    let part = |letters: &[char]| {
        if letters.len() > SIDE {
            (" ... ", SIDE - 4)
        } else {
            ("", letters.len())
        }
    };
    let ((head, left), (tail, right)) = (part(&before), part(&after));
    let shown: String = before[..left].iter().rev().chain(&after[..right]).collect();
    let mut text = format!(
        "  in \"<unicode string>\", line {}, column {}:\n    {head}{shown}{tail}\n",
        at.line + 1,
        at.column + 1
    );
    let pointer = 4 + left + head.len();
    // To write into a text cannot fail.
    write!(text, "{:pointer$}^ (line: {})", "", at.line + 1).ok();
    text
}
