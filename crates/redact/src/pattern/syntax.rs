//! Writes a pattern of Python's `re` in the syntax of `fancy-regex`.
//!
//! The two differ in small things: which letters `\w` takes, where `$` is, and what `{,5}` or `{3}+` means.

use std::fmt::Write as _;

use crate::python::{is_letter, repr};

/// The classes of `re`, without their brackets.
struct Classes {
    digit: &'static str,
    space: &'static str,
    /// The one of Rust has more characters, for example accents that stand alone.
    word: &'static str,
}

const CLASSES: Classes = Classes {
    digit: r"\d",
    space: r"\s\x1c-\x1f",
    word: r"\p{L}\p{N}_",
};
/// With the flag `re.ASCII`.
const ASCII_CLASSES: Classes = Classes {
    digit: "0-9",
    space: r"\t-\r\x20",
    word: "A-Za-z0-9_",
};
/// Python takes each of these for each other one when the case does not count. Rust does not know the last two.
const FORMS_OF_I: &[char] = &['i', 'I', '\u{130}', '\u{131}'];
/// These letters of ASCII also have forms outside of it.
const FORMS: [&[char]; 3] = [FORMS_OF_I, &['k', 'K', '\u{212a}'], &['s', 'S', 'ſ']];
/// `fancy-regex` writes out each repetition, and `\w` needs about 45 KB each time. With a `(?>)` in it, it counts the
/// repetitions while it searches. This needs no memory, but is slower.
const MOST_COPIES: u64 = 100;
/// The start of a pattern for which the case does not count.
const IGNORES_CASE: &str = "(?i)";
/// The number in `re` for no limit.
const NO_LIMIT: u64 = u32::MAX as u64;

/// How a pattern searches.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each one is a flag of Python"
)]
#[derive(Clone, Copy, Debug)]
pub struct Flags {
    /// `re.IGNORECASE`
    pub ignore_case: bool,
    /// `re.MULTILINE`
    pub multi_line: bool,
    /// `re.DOTALL`
    pub dot_all: bool,
    /// `re.ASCII`
    pub ascii: bool,
    /// `re.VERBOSE`
    pub verbose: bool,
}

impl Flags {
    pub const NONE: Self = Self {
        ignore_case: false,
        multi_line: false,
        dot_all: false,
        ascii: false,
        verbose: false,
    };
    pub const IGNORE_CASE: Self = Self {
        ignore_case: true,
        ..Self::NONE
    };
    pub const IGNORE_CASE_DOT_ALL: Self = Self {
        dot_all: true,
        ..Self::IGNORE_CASE
    };
    pub const DOT_ALL: Self = Self {
        dot_all: true,
        ..Self::NONE
    };
    pub const MULTI_LINE: Self = Self {
        multi_line: true,
        ..Self::NONE
    };
    pub const IGNORE_CASE_MULTI_LINE: Self = Self {
        ignore_case: true,
        ..Self::MULTI_LINE
    };
}

/// Why a pattern cannot be used. The author of a plugin reads it in the log, so the texts are the ones of Python.
#[derive(Debug, thiserror::Error)]
pub enum PatternError {
    #[error("{0}")]
    Syntax(String),
    /// Python has no `re.error` for these, but another exception.
    #[error("{0}")]
    Other(&'static str),
    #[error(transparent)]
    Engine(#[from] fancy_regex::Error),
}

type Result<T> = std::result::Result<T, PatternError>;

/// What a pattern has to find.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Precision {
    /// The same as in Python. The numbers and names of the groups stay.
    Exact,
    /// All that the exact pattern finds, and some more. It does not look around, has no groups to remember and no
    /// upper limit for a repetition, so its search is much faster and needs less memory.
    Rough,
}

/// Writes `pattern` for `fancy-regex`.
pub(super) fn translate(pattern: &str, flags: Flags, precision: Precision) -> Result<String> {
    let mut translator = Translator {
        pattern,
        at: 0,
        flags,
        is_rough: precision == Precision::Rough,
        flags_of_all: String::new(),
        text: String::with_capacity(pattern.len() * 2),
        last: Last::Nothing,
        open: Vec::new(),
        names: Vec::new(),
        groups: Vec::new(),
        later_groups: Vec::new(),
        groups_before_look: None,
        width: Widths::default(),
        copies: None,
        has_uneven_look: false,
    };
    if flags.ignore_case {
        translator.text.push_str(IGNORES_CASE);
    }
    while let Some(sign) = translator.next() {
        translator.add(sign)?;
    }
    if let Some(open) = translator.open.last() {
        return Err(translator.error("missing ), unterminated subpattern", open.at));
    }
    translator.check_flags_of_all()?;
    for (group, at) in &translator.later_groups {
        if *group > translator.groups.len() {
            return Err(translator.error(&format!("invalid group reference {group}"), *at));
        }
    }
    if translator.has_uneven_look {
        let text = "look-behind requires fixed-width pattern";
        return Err(PatternError::Syntax(text.to_owned()));
    }
    Ok(translator.text)
}

struct Translator<'p> {
    pattern: &'p str,
    /// The place of the next sign in `pattern`.
    at: usize,
    flags: Flags,
    /// The letters of each `(?i)`.
    flags_of_all: String,
    is_rough: bool,
    text: String,
    last: Last,
    open: Vec<Open>,
    names: Vec<(&'p str, usize)>,
    /// The width of each group. It is not known before the end of the group.
    groups: Vec<Option<Width>>,
    /// The groups in `(?(1)…)` that can also come later, with the place of the number.
    later_groups: Vec<(usize, usize)>,
    /// In a look back, the number of groups before it.
    groups_before_look: Option<usize>,
    width: Widths,
    /// Where the last part starts that is written out more than one time, and the most copies of a letter until now.
    copies: Option<(usize, u64)>,
    /// If a look back has no fixed width.
    has_uneven_look: bool,
}

/// How many letters a part of the pattern takes: the least and the most.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Width(u64, u64);

impl Width {
    const ONE: Self = Self(1, 1);

    fn and(self, next: Self) -> Self {
        Self(self.0.saturating_add(next.0), self.1.saturating_add(next.1))
    }

    fn or(self, other: Self) -> Self {
        Self(self.0.min(other.0), self.1.max(other.1))
    }

    fn times(self, least: u64, most: u64) -> Self {
        Self(self.0.saturating_mul(least), self.1.saturating_mul(most))
    }
}

/// The width of a group that has no end yet.
#[derive(Clone, Copy, Default)]
struct Widths {
    /// The branches before the last `|`.
    branches: Option<Width>,
    /// This branch without its last item.
    before: Width,
    last: Width,
}

impl Widths {
    fn add(&mut self, item: Width) {
        self.before = self.before.and(self.last);
        self.last = item;
    }

    fn whole(self) -> Width {
        let branch = self.before.and(self.last);
        self.branches.map_or(branch, |others| others.or(branch))
    }
}

/// What the text ends with, for a `*` that comes next.
enum Last {
    /// Nothing, or a place such as `^`.
    Nothing,
    /// Something that can repeat. It starts here in the text.
    Item(usize),
    Repetition,
}

/// A group without its end.
struct Open {
    /// Its place in the pattern.
    at: usize,
    /// Its place in the text.
    start: usize,
    kind: Kind,
    flags_outside: Flags,
    width_outside: Widths,
    groups_before_look_outside: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Usual,
    /// A group with this number.
    Group(usize),
    LookAhead,
    LookBack,
    /// `(?(1)…)`
    Choice,
}

impl<'p> Translator<'p> {
    fn rest(&self) -> &'p str {
        &self.pattern[self.at..]
    }

    fn next(&mut self) -> Option<char> {
        let sign = self.rest().chars().next()?;
        self.at += sign.len_utf8();
        Some(sign)
    }

    fn take(&mut self, start: &str) -> bool {
        let is_there = self.rest().starts_with(start);
        if is_there {
            self.at += start.len();
        }
        is_there
    }

    /// The next sign, with the one after it if it is a `\`. It is empty at the end.
    fn token(&mut self) -> Result<&'p str> {
        let at = self.at;
        if self.next() == Some('\\') {
            self.after_backslash(at)?;
        }
        Ok(&self.pattern[at..self.at])
    }

    /// Takes the text before `end`, and `end` itself. `what` is for the person if there is no `end`.
    fn take_until(&mut self, end: &str, what: &str, start: usize) -> Result<&'p str> {
        let from = self.at;
        loop {
            let at = self.at;
            match self.token()? {
                "" => return Err(self.error(&format!("missing {end}, unterminated {what}"), start)),
                token if token == end => return Ok(&self.pattern[from..at]),
                _ => {}
            }
        }
    }

    /// An error with its place, as Python writes it.
    fn error(&self, text: &str, at: usize) -> PatternError {
        let before = &self.pattern[..at];
        let mut text = format!("{text} at position {}", before.chars().count());
        if self.pattern.contains('\n') {
            let line = before.matches('\n').count() + 1;
            let start = before.rfind('\n').map_or(0, |at| at + 1);
            let column = before[start..].chars().count() + 1;
            write!(text, " (line {line}, column {column})").ok();
        }
        PatternError::Syntax(text)
    }

    fn add(&mut self, sign: char) -> Result<()> {
        if self.flags.verbose {
            if matches!(sign, '\t'..='\r' | ' ') {
                return Ok(());
            }
            if sign == '#' {
                let comment = self.rest().split_inclusive('\n').next();
                self.at += comment.map_or(0, str::len);
                return Ok(());
            }
        }
        let line_start = if self.flags.multi_line {
            "(?m:^)"
        } else {
            r"\A"
        };
        let line_end = if self.flags.multi_line {
            "(?m:$)"
        } else if self.is_rough {
            ""
        } else {
            r"(?=\n?\z)"
        };
        let any = if self.flags.dot_all {
            "(?s:.)"
        } else {
            r"[^\n]"
        };
        let at = self.at - sign.len_utf8();
        match sign {
            '\\' => self.add_escape(at)?,
            '[' => self.add_class(at)?,
            '(' => self.open_group(at)?,
            ')' => self.close_group(at)?,
            '|' => {
                let is_choice = |open: &Open| open.kind == Kind::Choice;
                if self.width.branches.is_some() && self.open.last().is_some_and(is_choice) {
                    let text = "conditional backref with more than two branches";
                    return Err(self.error(text, at));
                }
                self.text.push('|');
                self.last = Last::Nothing;
                self.width = Widths {
                    branches: Some(self.width.whole()),
                    ..Widths::default()
                };
            }
            '^' => self.add_place(line_start),
            '$' => self.add_place(line_end),
            '.' => self.add_item(any),
            '*' => self.repeat(0, NO_LIMIT, at)?,
            '+' => self.repeat(1, NO_LIMIT, at)?,
            '?' => self.repeat(0, 1, at)?,
            '{' => match self.take_count()? {
                Some((least, most)) => self.repeat(least, most, at)?,
                None => self.add_letter(sign),
            },
            _ => self.add_letter(sign),
        }
        Ok(())
    }

    fn add_item(&mut self, item: &str) {
        self.last = Last::Item(self.text.len());
        self.width.add(Width::ONE);
        self.text.push_str(item);
    }

    /// A class of `re`, such as `\w`. Python never looks for other forms of its letters. Rust does if the case does not
    /// count, and then finds `K` (U+212A) with `[a-z]`.
    fn class_of_re(&self, signs: &str) -> String {
        if self.flags.ignore_case {
            format!("(?-i:[{signs}])")
        } else {
            format!("[{signs}]")
        }
    }

    fn add_place(&mut self, place: &str) {
        self.last = Last::Nothing;
        self.width.add(Width::default());
        self.text.push_str(place);
    }

    fn add_letter(&mut self, letter: char) {
        let mut item = String::new();
        if !self.flags.ignore_case {
            push_letter(&mut item, letter);
        } else if self.flags.ascii {
            item.push_str("(?-i:[");
            push_letter(&mut item, letter);
            push_other_case(&mut item, letter, letter);
            item.push_str("])");
        } else if FORMS_OF_I.contains(&letter) {
            item.push('[');
            item.extend(FORMS_OF_I);
            item.push(']');
        } else {
            push_letter(&mut item, letter);
        }
        self.add_item(&item);
    }

    fn classes(&self) -> Classes {
        if self.flags.ascii {
            ASCII_CLASSES
        } else {
            CLASSES
        }
    }

    fn repeat(&mut self, least: u64, most: u64, at: usize) -> Result<()> {
        let start = match self.last {
            Last::Item(start) => start,
            Last::Nothing => return Err(self.error("nothing to repeat", at)),
            Last::Repetition => return Err(self.error("multiple repeat", at)),
        };
        let times = if most == NO_LIMIT { least } else { most };
        let (place, known) = self.copies.unwrap_or((0, 1));
        let inner = if place >= start { known } else { 1 };
        let copies = inner.saturating_mul(times);
        let is_large = times > 1 && copies > MOST_COPIES;
        if times > 1 {
            self.copies = Some((start, if is_large { known } else { known.max(copies) }));
        }
        // `fancy-regex` refuses to repeat a part that takes nothing, such as `(?:\b)*`.
        let takes_nothing = self.width.last.1 == 0;
        // For Python, `(?:a+){2}+` is not in `aa`: the first `a+` gives nothing back for the second one. Without a
        // second one that has to be there, or with one letter for each, there is nothing to give back.
        let keeps_each = least > 1 && self.width.last != Width::ONE || self.width.last.0 == 0;
        self.width.last = self.width.last.times(least, most);
        self.last = Last::Repetition;
        let is_lazy = self.take("?");
        let is_possessive = !is_lazy && self.take("+");
        if self.is_rough {
            if !takes_nothing {
                let least = if is_large { least.min(1) } else { least };
                let most = if most == 1 { most } else { NO_LIMIT };
                self.push_count(least, most);
            } else if least == 0 {
                self.text.truncate(start);
            }
            return Ok(());
        }
        // `fancy-regex` keeps a step for each round of a loop until its end, also if the loop gives nothing back. With
        // blocks of a thousand rounds, it keeps one for each block. Without such a group, `regex` searches for the loop
        // and needs no steps.
        let is_long_loop = is_possessive
            && most == NO_LIMIT
            && least <= 1
            && !keeps_each
            && ["(?=", "(?!", "(?<", "(?>"]
                .iter()
                .any(|group| self.text[start..].contains(group));
        if is_possessive && keeps_each {
            self.text.insert_str(start, "(?>");
            self.text.push(')');
        } else if is_large || takes_nothing || is_long_loop {
            self.text.insert_str(start, "(?:(?>)");
            self.text.push(')');
        }
        if is_long_loop {
            self.text.insert_str(start, "(?>");
            self.text.push_str("{1,1000})");
        }
        self.push_count(least, most);
        if is_lazy {
            self.text.push('?');
        } else if is_possessive {
            // In `fancy-regex`, `{3}+` is not one that gives nothing back.
            self.text.insert_str(start, "(?>");
            self.text.push(')');
        }
        Ok(())
    }

    fn push_count(&mut self, least: u64, most: u64) {
        if most == NO_LIMIT {
            write!(self.text, "{{{least},}}").ok();
        } else {
            write!(self.text, "{{{least},{most}}}").ok();
        }
    }

    /// The rest of `{2,5}`. Without a number it is no count, but the sign itself.
    fn take_count(&mut self) -> Result<Option<(u64, u64)>> {
        let Some((count, _)) = self.rest().split_once('}') else {
            return Ok(None);
        };
        let (least, most) = count.split_once(',').unwrap_or((count, count));
        let is_number = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
        if count.is_empty() || !is_number(least) || !is_number(most) {
            return Ok(None);
        }
        let number = |text: &str, none: u64| match text {
            "" => Ok(none),
            _ => match text.parse() {
                Ok(number) if number < NO_LIMIT => Ok(number),
                _ => Err(PatternError::Other("the repetition number is too large")),
            },
        };
        let (least, most) = (number(least, 0)?, number(most, NO_LIMIT)?);
        if least > most {
            return Err(self.error("min repeat greater than max repeat", self.at));
        }
        self.at += count.len() + 1;
        Ok(Some((least, most)))
    }

    fn add_escape(&mut self, at: usize) -> Result<()> {
        let sign = self.after_backslash(at)?;
        let Classes { digit, space, word } = self.classes();
        match sign {
            'd' => self.add_item(&self.class_of_re(digit)),
            'D' => self.add_item(&self.class_of_re(&format!("^{digit}"))),
            's' => self.add_item(&self.class_of_re(space)),
            'S' => self.add_item(&self.class_of_re(&format!("^{space}"))),
            'w' => self.add_item(&self.class_of_re(word)),
            'W' => self.add_item(&self.class_of_re(&format!("^{word}"))),
            'b' | 'B' if self.is_rough => self.add_place(""),
            'b' => {
                let word = self.class_of_re(word);
                self.add_place(&format!("(?:(?<={word})(?!{word})|(?<!{word})(?={word}))"));
            }
            'B' => {
                let word = self.class_of_re(word);
                self.add_place(&format!("(?:(?<={word})(?={word})|(?<!{word})(?!{word}))"));
            }
            'A' => self.add_place(r"\A"),
            'Z' | 'z' => self.add_place(r"\z"),
            '1'..='9' => {
                let digits = self.pattern.as_bytes().get(at + 1..at + 4);
                let is_octal = |digit: &u8| matches!(digit, b'0'..=b'7');
                if digits.is_some_and(|digits| digits.iter().all(is_octal)) {
                    let letter = self.escaped_letter(sign, at)?;
                    self.add_letter(letter);
                    return Ok(());
                }
                if self.rest().starts_with(|next: char| next.is_ascii_digit()) {
                    self.at += 1;
                }
                let number = self.number_of(&self.pattern[at + 1..self.at], at + 1)?;
                self.add_back_reference(number, at)?;
            }
            _ => {
                let letter = self.escaped_letter(sign, at)?;
                self.add_letter(letter);
            }
        }
        Ok(())
    }

    fn after_backslash(&mut self, at: usize) -> Result<char> {
        self.next()
            .ok_or_else(|| self.error("bad escape (end of pattern)", at))
    }

    fn add_back_reference(&mut self, number: usize, at: usize) -> Result<()> {
        let Some(width) = self.groups[number - 1] else {
            return Err(self.error("cannot refer to an open group", at));
        };
        self.check_group_in_look(number)?;
        if self.is_rough {
            self.add_item("(?s:.*)");
        } else {
            self.add_item(&format!(r"(?:\{number})"));
        }
        self.width.last = width;
        Ok(())
    }

    /// Python does not know the width of a group that is in the same look back.
    fn check_group_in_look(&self, number: usize) -> Result<()> {
        let Some(before) = self.groups_before_look else {
            return Ok(());
        };
        let text = match self.groups.get(number - 1) {
            None | Some(None) => "cannot refer to an open group",
            Some(_) if number > before => {
                "cannot refer to group defined in the same lookbehind subpattern"
            }
            Some(_) => return Ok(()),
        };
        Err(self.error(text, self.at))
    }

    /// The letter that the `\` at `at` and `sign` stand for, in a class or not.
    fn escaped_letter(&mut self, sign: char, at: usize) -> Result<char> {
        let length = match sign {
            'a' => return Ok('\x07'),
            'f' => return Ok('\x0c'),
            'n' => return Ok('\n'),
            'r' => return Ok('\r'),
            't' => return Ok('\t'),
            'v' => return Ok('\x0b'),
            'x' => 2,
            'u' => 4,
            'U' => 8,
            'N' => return self.named_letter(at),
            '0'..='7' => {
                let digits = self.rest().bytes().take(2);
                self.at += digits
                    .take_while(|digit| matches!(digit, b'0'..=b'7'))
                    .count();
                let digits = &self.pattern[at + 1..self.at];
                return u8::from_str_radix(digits, 8).map(char::from).map_err(|_| {
                    let text = format!(r"octal escape value \{digits} outside of range 0-0o377");
                    self.error(&text, at)
                });
            }
            _ if sign.is_ascii_alphanumeric() => {
                return Err(self.error(&format!(r"bad escape \{sign}"), at));
            }
            _ => return Ok(sign),
        };
        let digits = self.rest().bytes().take(length);
        let count = digits.take_while(u8::is_ascii_hexdigit).count();
        self.at += count;
        let escape = &self.pattern[at..self.at];
        if count < length {
            return Err(self.error(&format!("incomplete escape {escape}"), at));
        }
        u32::from_str_radix(&escape[2..], 16)
            .ok()
            .and_then(char::from_u32)
            .ok_or_else(|| self.error(&format!("bad escape {escape}"), at))
    }

    /// The letter of `\N{EM DASH}`.
    fn named_letter(&mut self, at: usize) -> Result<char> {
        if !self.take("{") {
            return Err(self.error("missing {", self.at));
        }
        let name = self.take_name("}", "character name")?;
        unicode_names2::character(name)
            .ok_or_else(|| self.error(&format!("undefined character name {}", repr(name)), at))
    }

    fn add_class(&mut self, at: usize) -> Result<()> {
        const NO_END: &str = "unterminated character set";
        let is_negative = self.take("^");
        let mut ranges = Vec::new();
        let mut classes = String::new();
        let mut is_first = true;
        loop {
            let start = self.at;
            let first = self.token()?;
            if first.is_empty() {
                return Err(self.error(NO_END, at));
            }
            if first == "]" && !is_first {
                break;
            }
            is_first = false;
            let from = self.member(first, start)?;
            // A `-` in front of the end is only a sign.
            if self.rest().starts_with("-]") || !self.take("-") {
                match from {
                    Member::Letter(letter) => ranges.push((letter, letter)),
                    Member::Class(class) => classes.push_str(&class),
                }
                continue;
            }
            let start = self.at;
            let last = self.token()?;
            if last.is_empty() {
                return Err(self.error(NO_END, at));
            }
            match (from, self.member(last, start)?) {
                (Member::Letter(from), Member::Letter(to)) if from <= to => ranges.push((from, to)),
                _ => {
                    // Python looks only at the first two signs of an escape for this place.
                    let count = first.chars().count() + last.chars().count();
                    let before = self.pattern[..self.at].char_indices().rev().nth(count);
                    let text = format!("bad character range {first}-{last}");
                    return Err(self.error(&text, before.map_or(start, |(at, _)| at)));
                }
            }
        }
        let class = self.class(is_negative, &classes, &ranges);
        self.add_item(&class);
        Ok(())
    }

    /// The text of `[…]` with these classes of `re` and these letters.
    fn class(&self, is_negative: bool, classes: &str, ranges: &[(char, char)]) -> String {
        let mut letters = String::new();
        for (first, last) in ranges {
            push_letter(&mut letters, *first);
            if first < last {
                letters.push('-');
                push_letter(&mut letters, *last);
            }
        }
        let not = if is_negative { "^" } else { "" };
        if !self.flags.ignore_case {
            return format!("[{not}{classes}{letters}]");
        }
        for (first, last) in ranges {
            push_other_case(&mut letters, *first, *last);
        }
        if self.flags.ascii {
            return self.class_of_re(&[not, classes, &letters].concat());
        }
        for forms in FORMS {
            let is_there = |form| {
                let mut ranges = ranges.iter();
                ranges.any(|(first, last)| (first..=last).contains(&form))
            };
            if forms.iter().any(is_there) {
                letters.extend(forms);
            }
        }
        if classes.is_empty() {
            format!("[{not}{letters}]")
        } else if ranges.iter().all(|(_, last)| last.is_ascii()) {
            self.class_of_re(&[not, classes, &letters].concat())
        } else if !is_negative {
            format!("(?:{}|[{letters}])", self.class_of_re(classes))
        } else if self.is_rough {
            self.class_of_re(&format!("^{classes}"))
        } else {
            format!(
                "(?:(?![{letters}]){})",
                self.class_of_re(&format!("^{classes}"))
            )
        }
    }

    /// The part of a class that starts at `at` with `token`.
    fn member(&mut self, token: &str, at: usize) -> Result<Member> {
        let mut signs = token.chars();
        let first = signs.next().unwrap_or_default();
        let Some(sign) = signs.next() else {
            return Ok(Member::Letter(first));
        };
        let Classes { digit, space, word } = self.classes();
        Ok(match sign {
            'd' => Member::Class(digit.to_owned()),
            'D' => Member::Class(format!("[^{digit}]")),
            's' => Member::Class(space.to_owned()),
            'S' => Member::Class(format!("[^{space}]")),
            'w' => Member::Class(word.to_owned()),
            'W' => Member::Class(format!("[^{word}]")),
            'b' => Member::Letter('\x08'),
            _ => Member::Letter(self.escaped_letter(sign, at)?),
        })
    }

    fn open_group(&mut self, at: usize) -> Result<()> {
        let start = self.text.len();
        let flags_outside = self.flags;
        let groups_before_look_outside = self.groups_before_look;
        let mut kind = Kind::Usual;
        if !self.take("?") {
            self.groups.push(None);
            kind = Kind::Group(self.groups.len());
            self.text.push_str(if self.is_rough { "(?:" } else { "(" });
        } else if self.take("P<") {
            let place = self.at;
            let name = self.take_name(">", "group name")?;
            self.check_name(name, place)?;
            self.groups.push(None);
            let number = self.groups.len();
            kind = Kind::Group(number);
            if let Some((_, first)) = self.names.iter().find(|(known, _)| *known == name) {
                let (name, group) = (repr(name), number);
                let text = format!(
                    "redefinition of group name {name} as group {group}; was group {first}"
                );
                return Err(self.error(&text, place));
            }
            self.names.push((name, number));
            // Only the patterns of Hermes read a group by its name. `fancy-regex` does not take each name of Python.
            if self.is_rough {
                self.text.push_str("(?:");
            } else if name.is_ascii() {
                write!(self.text, "(?P<{name}>").ok();
            } else {
                self.text.push('(');
            }
        } else if self.take("P=") {
            let place = self.at;
            let name = self.take_name(")", "group name")?;
            self.check_name(name, place)?;
            let number = self.number_of_name(name, place)?;
            return self.add_back_reference(number, place);
        } else if self.take("#") {
            self.take_until(")", "comment", at)?;
            return Ok(());
        } else if self.take("(") {
            let place = self.at;
            let name = self.take_name(")", "group name")?;
            let number = if name.bytes().all(|sign| sign.is_ascii_digit()) {
                let number = name
                    .parse()
                    .map_err(|_| self.error(&format!("invalid group reference {name}"), place))?;
                if number == 0 {
                    return Err(self.error("bad group number", place));
                }
                self.later_groups.push((number, place));
                number
            } else {
                self.check_name(name, place)?;
                self.number_of_name(name, place)?
            };
            self.check_group_in_look(number)?;
            kind = Kind::Choice;
            if self.is_rough {
                self.text.push_str("(?:");
            } else {
                write!(self.text, "(?({number})").ok();
            }
        } else if self.take(":") {
            self.text.push_str("(?:");
        } else if self.take(">") {
            self.text
                .push_str(if self.is_rough { "(?:" } else { "(?>" });
        } else if let Some(look) = ["=", "!", "<=", "<!"]
            .into_iter()
            .find(|look| self.take(look))
        {
            if look.starts_with('<') {
                kind = Kind::LookBack;
                self.groups_before_look.get_or_insert(self.groups.len());
            } else {
                kind = Kind::LookAhead;
            }
            write!(self.text, "(?{look}").ok();
        } else {
            if self.take_flags()? {
                return Ok(());
            }
            let case = if self.flags.ignore_case {
                "(?i:"
            } else {
                "(?-i:"
            };
            self.text.push_str(case);
        }
        self.open.push(Open {
            at,
            start,
            kind,
            flags_outside,
            width_outside: std::mem::take(&mut self.width),
            groups_before_look_outside,
        });
        self.last = Last::Nothing;
        Ok(())
    }

    /// The name of `what` before `end`.
    fn take_name(&mut self, end: &str, what: &str) -> Result<&'p str> {
        let start = self.at;
        if self.rest().is_empty() || self.rest().starts_with(end) {
            return Err(self.error(&format!("missing {what}"), start));
        }
        self.take_until(end, "name", start)
    }

    fn check_name(&self, name: &str, at: usize) -> Result<()> {
        let is_start = |sign: char| sign == '_' || unicode_ident::is_xid_start(sign);
        if name.starts_with(is_start) && name.chars().all(unicode_ident::is_xid_continue) {
            return Ok(());
        }
        Err(self.error(&format!("bad character in group name {}", repr(name)), at))
    }

    /// The number of the group with this name, which is at `at` in the pattern.
    fn number_of_name(&self, name: &str, at: usize) -> Result<usize> {
        let named = self.names.iter().find(|(known, _)| *known == name);
        named
            .map(|(_, number)| *number)
            .ok_or_else(|| self.error(&format!("unknown group name {}", repr(name)), at))
    }

    /// The number of a group that is there already.
    fn number_of(&self, digits: &str, at: usize) -> Result<usize> {
        let number = digits.parse().ok();
        number
            .filter(|number| (1..=self.groups.len()).contains(number))
            .ok_or_else(|| self.error(&format!("invalid group reference {digits}"), at))
    }

    /// The flags of `(?i-s:`, which count for the group that starts here, or the ones of `(?i)`, which count for the
    /// whole pattern. Then the result is true.
    fn take_flags(&mut self) -> Result<bool> {
        let start = self.at;
        let mut last = self.token()?;
        if !last.starts_with(|sign| sign == '-' || is_flag(sign)) {
            // Python names two signs of these.
            if matches!(last, "<" | "P") {
                last = self.token()?;
            }
            if last.is_empty() {
                return Err(self.error("unexpected end of pattern", self.at));
            }
            let extension = &self.pattern[start..self.at];
            return Err(self.error(&format!("unknown extension ?{extension}"), start - 1));
        }
        self.at = start;
        let (on, end) = self.take_letters_of_flags(true)?;
        if end == ')' {
            if !matches!(&*self.text, "" | IGNORES_CASE) || !self.open.is_empty() {
                let text = "global flags not at the start of the expression";
                return Err(self.error(text, start - 2));
            }
            on.chars().for_each(|flag| self.set_flag(flag, true));
            self.flags_of_all.push_str(on);
            if self.flags.ignore_case {
                IGNORES_CASE.clone_into(&mut self.text);
            }
            return Ok(true);
        }
        let mut off = "";
        if end == '-' {
            if !self.rest().starts_with(is_flag) {
                let is_unknown = self.rest().starts_with(is_letter);
                let text = if is_unknown {
                    "unknown flag"
                } else {
                    "missing flag"
                };
                return Err(self.error(text, self.at));
            }
            (off, _) = self.take_letters_of_flags(false)?;
        }
        if on.contains(|flag| off.contains(flag)) {
            let text = "bad inline flags: flag turned on and off";
            return Err(self.error(text, self.at - 1));
        }
        on.chars().for_each(|flag| self.set_flag(flag, true));
        off.chars().for_each(|flag| self.set_flag(flag, false));
        Ok(false)
    }

    /// Python does this at the end of the pattern, or at a `)` without a group.
    fn check_flags_of_all(&self) -> Result<()> {
        if self.flags_of_all.contains('a') && self.flags_of_all.contains('u') {
            let text = "ASCII and UNICODE flags are incompatible";
            return Err(PatternError::Other(text));
        }
        Ok(())
    }

    /// The letters of flags to turn on or off, and the sign after them.
    fn take_letters_of_flags(&mut self, is_on: bool) -> Result<(&'p str, char)> {
        let (ends, missing) = if is_on {
            ("-:)", "missing -, : or )")
        } else {
            (":", "missing :")
        };
        let start = self.at;
        loop {
            let at = self.at;
            let sign = self.next();
            let before = &self.pattern[start..at];
            let (text, at) = match sign {
                Some(end) if ends.contains(end) => return Ok((before, end)),
                Some('a' | 'u' | 'L') if !is_on => (
                    "bad inline flags: cannot turn off flags 'a', 'u' and 'L'",
                    self.at,
                ),
                Some('L') => (
                    "bad inline flags: cannot use 'L' flag with a str pattern",
                    self.at,
                ),
                Some(flag)
                    if flag == 'a' && before.contains('u')
                        || flag == 'u' && before.contains('a') =>
                {
                    (
                        "bad inline flags: flags 'a', 'u' and 'L' are incompatible",
                        self.at,
                    )
                }
                Some(flag) if is_flag(flag) => continue,
                Some(sign) if is_letter(sign) => ("unknown flag", at),
                _ => (missing, at),
            };
            return Err(self.error(text, at));
        }
    }

    fn set_flag(&mut self, flag: char, value: bool) {
        match flag {
            'i' => self.flags.ignore_case = value,
            'm' => self.flags.multi_line = value,
            's' => self.flags.dot_all = value,
            'x' => self.flags.verbose = value,
            'a' => self.flags.ascii = value,
            'u' => self.flags.ascii = false,
            _ => {}
        }
    }

    fn close_group(&mut self, at: usize) -> Result<()> {
        let Some(open) = self.open.pop() else {
            self.check_flags_of_all()?;
            return Err(self.error("unbalanced parenthesis", at));
        };
        let mut width = self.width.whole();
        let has_one_branch = self.width.branches.is_none();
        self.flags = open.flags_outside;
        self.width = open.width_outside;
        self.groups_before_look = open.groups_before_look_outside;
        match open.kind {
            Kind::Usual => {}
            Kind::Group(number) => self.groups[number - 1] = Some(width),
            Kind::LookAhead | Kind::LookBack => {
                self.has_uneven_look |= open.kind == Kind::LookBack && width.0 != width.1;
                width = Width::default();
                if self.is_rough {
                    self.text.truncate(open.start);
                    self.text.push_str("(?:");
                }
            }
            // Without the second part, it can also take nothing.
            Kind::Choice => {
                if has_one_branch {
                    width.0 = 0;
                }
                if self.is_rough {
                    self.text.push('|');
                }
            }
        }
        self.text.push(')');
        self.last = Last::Item(open.start);
        self.width.add(width);
        Ok(())
    }
}

/// One part of a class such as `[a-z\d]`.
enum Member {
    Letter(char),
    Class(String),
}

/// The flags of `re`. `u` is the opposite of `a`, and `L` is only for bytes.
fn is_flag(sign: char) -> bool {
    matches!(sign, 'i' | 'm' | 's' | 'x' | 'a' | 'u' | 'L')
}

fn push_letter(text: &mut String, letter: char) {
    if letter.is_ascii_alphanumeric() || !letter.is_ascii() {
        text.push(letter);
    } else {
        write!(text, r"\x{{{:x}}}", u32::from(letter)).ok();
    }
}

/// Adds the letters of ASCII from `first` to `last` in the other case.
fn push_other_case(text: &mut String, first: char, last: char) {
    for (a, z) in [('a', 'z'), ('A', 'Z')] {
        let (first, last) = (first.max(a), last.min(z));
        if first <= last {
            let other = |letter: char| {
                if letter.is_ascii_lowercase() {
                    letter.to_ascii_uppercase()
                } else {
                    letter.to_ascii_lowercase()
                }
            };
            text.extend([other(first), '-', other(last)]);
        }
    }
}
