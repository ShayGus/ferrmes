//! What is wrong with a message, with the words of `pydantic`.

use std::fmt::Write as _;

use ferrmes_objects::{Error, Val};

/// The class of the error in Python.
pub const CLASS: &str = "pydantic_core._pydantic_core:ValidationError";
/// Where the error keeps its problems.
pub const PROBLEMS: &str = "_problems";
const HELP: &str = "https://errors.pydantic.dev/2.14/v/";
/// The most signs of a value in the text of an error.
const LONGEST_INPUT: usize = 50;

/// One wrong value.
pub struct Problem {
    pub kind: &'static str,
    /// The names and the numbers on the way to the value.
    pub place: Vec<Val>,
    pub text: String,
    pub input: Val,
    /// The numbers and the words that are in the text.
    pub parts: Vec<(&'static str, Val)>,
}

impl Problem {
    pub fn new(kind: &'static str, text: impl Into<String>, input: &Val) -> Self {
        Self {
            kind,
            place: Vec::new(),
            text: text.into(),
            input: input.clone(),
            parts: Vec::new(),
        }
    }

    pub fn with(mut self, name: &'static str, value: impl Into<Val>) -> Self {
        self.parts.push((name, value.into()));
        self
    }

    /// The same problem, seen from one step further outside.
    pub fn at(mut self, step: impl Into<Val>) -> Self {
        self.place.insert(0, step.into());
        self
    }

    fn row(&self) -> Val {
        let mut row = vec![
            ("type", Val::from(self.kind)),
            ("loc", Val::tuple(self.place.iter().cloned())),
            ("msg", self.text.as_str().into()),
            ("input", self.input.clone()),
        ];
        if !self.parts.is_empty() {
            row.push(("ctx", self.parts.iter().cloned().collect()));
        }
        row.push(("url", format!("{HELP}{}", self.kind).into()));
        row.into_iter().collect()
    }

    fn show(&self, class: &str, to: &mut String) {
        if !self.place.is_empty() {
            let place: Vec<_> = self.place.iter().map(Val::to_text).collect();
            to.push('\n');
            to.push_str(&place.join("."));
        }
        let Self {
            kind, text, input, ..
        } = self;
        let input = shorten(&input.repr());
        // Writing to a text cannot fail.
        let _ = write!(
            to,
            "\n  {text} [type={kind}, input_value={input}, input_type={class}]\n    \
             For further information visit {HELP}{kind}"
        );
    }
}

/// The error for a class with this name. `class` says the class of a value.
pub fn error(title: &str, problems: &[Problem], class: impl Fn(&Val) -> String) -> Error {
    let count = problems.len();
    let many = if count == 1 { "" } else { "s" };
    let mut text = format!("{count} validation error{many} for {title}");
    for problem in problems {
        let class = class(&problem.input);
        let class = class.rsplit([':', '.']).next().unwrap_or_default();
        problem.show(class, &mut text);
    }
    let rows: Val = problems.iter().map(Problem::row).collect();
    Error::new(CLASS, text.as_str())
        .with_text(text)
        .with(PROBLEMS, rows)
        .with("title", title)
}

/// A long value has only its start and its end in the text.
fn shorten(text: &str) -> String {
    if text.len() <= LONGEST_INPUT {
        return text.to_owned();
    }
    let half = LONGEST_INPUT.div_ceil(2);
    let start = &text[..text.floor_char_boundary(half)];
    let end = &text[text.ceil_char_boundary(text.len() + 1 - half)..];
    format!("{start}...{end}")
}

/// `'a', 'b' or 'c'`.
pub fn choices(values: &[Val]) -> String {
    let words: Vec<_> = values.iter().map(Val::repr).collect();
    match words.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
        None => String::new(),
    }
}
