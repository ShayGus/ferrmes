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
/// Python takes each of these for each other one when the case does not count. Rust knows only the first two.
const FORMS_OF_I: [char; 4] = ['i', 'I', '\u{130}', '\u{131}'];

/// How a pattern searches.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each one is a flag of Python"
)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct Flags {
    /// `re.IGNORECASE`
    pub(crate) ignore_case: bool,
    /// `re.MULTILINE`
    pub(crate) multi_line: bool,
    /// `re.DOTALL`
    pub(crate) dot_all: bool,
    /// `re.ASCII`
    ascii: bool,
    /// `re.VERBOSE`
    verbose: bool,
}

impl Flags {
    pub(crate) const NONE: Self = Self {
        ignore_case: false,
        multi_line: false,
        dot_all: false,
        ascii: false,
        verbose: false,
    };
    pub(crate) const IGNORE_CASE: Self = Self {
        ignore_case: true,
        ..Self::NONE
    };
    pub(crate) const MULTI_LINE: Self = Self {
        multi_line: true,
        ..Self::NONE
    };
    pub(crate) const IGNORE_CASE_MULTI_LINE: Self = Self {
        ignore_case: true,
        ..Self::MULTI_LINE
    };
}

/// Why a pattern cannot be used. The author of a plugin reads it in the log, so the texts are the ones of Python.
#[derive(Debug, thiserror::Error)]
pub(crate) enum PatternError {
    #[error("{0}")]
    Syntax(String),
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
        text: String::with_capacity(pattern.len() * 2),
        last: Last::Nothing,
        open: Vec::new(),
        names: Vec::new(),
        groups: 0,
    };
    translator.take_flags_of_all();
    if translator.flags.ignore_case {
        translator.text.push_str("(?i)");
    }
    while let Some(sign) = translator.next() {
        translator.add(sign)?;
    }
    if let Some(open) = translator.open.last() {
        return Err(translator.error("missing ), unterminated subpattern", open.at));
    }
    Ok(translator.text)
}

struct Translator<'p> {
    pattern: &'p str,
    /// The place of the next sign in `pattern`.
    at: usize,
    flags: Flags,
    is_rough: bool,
    text: String,
    last: Last,
    open: Vec<Open>,
    names: Vec<(&'p str, usize)>,
    groups: usize,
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
}

#[derive(Clone, Copy)]
enum Kind {
    Usual,
    /// It only looks at the text before or after it.
    Look,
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

    /// Takes the text before `end`, and `end` itself. `what` is for the person if there is no `end`.
    fn take_until(&mut self, end: char, what: &str, start: usize) -> Result<&'p str> {
        let Some((text, _)) = self.rest().split_once(end) else {
            return Err(self.error(&format!("missing {end}, unterminated {what}"), start));
        };
        self.at += text.len() + end.len_utf8();
        Ok(text)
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
            '|' => self.add_place("|"),
            '^' => self.add_place(line_start),
            '$' => self.add_place(line_end),
            '.' => self.add_item(any),
            '*' | '+' | '?' => self.repeat(sign.encode_utf8(&mut [0; 4]), at)?,
            '{' => match self.take_count()? {
                Some(count) => self.repeat(&count, at)?,
                None => self.add_letter(sign),
            },
            _ => self.add_letter(sign),
        }
        Ok(())
    }

    fn add_item(&mut self, item: &str) {
        self.last = Last::Item(self.text.len());
        self.text.push_str(item);
    }

    fn add_place(&mut self, place: &str) {
        self.last = Last::Nothing;
        self.text.push_str(place);
    }

    fn add_letter(&mut self, letter: char) {
        self.last = Last::Item(self.text.len());
        if self.has_forms_of_i() && FORMS_OF_I.contains(&letter) {
            self.text.push('[');
            self.text.extend(FORMS_OF_I);
            self.text.push(']');
        } else {
            push_letter(&mut self.text, letter);
        }
    }

    fn has_forms_of_i(&self) -> bool {
        self.flags.ignore_case && !self.flags.ascii
    }

    fn classes(&self) -> Classes {
        if self.flags.ascii {
            ASCII_CLASSES
        } else {
            CLASSES
        }
    }

    fn repeat(&mut self, count: &str, at: usize) -> Result<()> {
        let start = match self.last {
            Last::Item(start) => start,
            Last::Nothing => return Err(self.error("nothing to repeat", at)),
            Last::Repetition => return Err(self.error("multiple repeat", at)),
        };
        self.text.push_str(count);
        if self.take("?") {
            self.text.push('?');
        } else if self.take("+") && !self.is_rough {
            // In `fancy-regex`, `{3}+` is not one that gives nothing back.
            self.text.insert_str(start, "(?>");
            self.text.push(')');
        }
        self.last = Last::Repetition;
        Ok(())
    }

    /// The rest of `{2,5}`. Without a number it is no count, but the sign itself.
    fn take_count(&mut self) -> Result<Option<String>> {
        let Some((count, _)) = self.rest().split_once('}') else {
            return Ok(None);
        };
        let (least, most) = count.split_once(',').unwrap_or((count, count));
        let is_number = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
        if count.is_empty() || !is_number(least) || !is_number(most) {
            return Ok(None);
        }
        let least = if least.is_empty() { "0" } else { least };
        let number = |text: &str| text.parse::<u32>().ok();
        if number(most).is_some_and(|most| number(least) > Some(most)) {
            return Err(self.error("min repeat greater than max repeat", self.at));
        }
        self.at += count.len() + 1;
        let most = if self.is_rough { "" } else { most };
        Ok(Some(format!("{{{least},{most}}}")))
    }

    fn add_escape(&mut self, at: usize) -> Result<()> {
        let sign = self.after_backslash(at)?;
        let Classes { digit, space, word } = self.classes();
        match sign {
            'd' => self.add_item(&format!("[{digit}]")),
            'D' => self.add_item(&format!("[^{digit}]")),
            's' => self.add_item(&format!("[{space}]")),
            'S' => self.add_item(&format!("[^{space}]")),
            'w' => self.add_item(&format!("[{word}]")),
            'W' => self.add_item(&format!("[^{word}]")),
            'b' | 'B' if self.is_rough => self.add_place(""),
            'b' => self.add_place(&format!(
                "(?:(?<=[{word}])(?![{word}])|(?<![{word}])(?=[{word}]))"
            )),
            'B' => self.add_place(&format!(
                "(?:(?<=[{word}])(?=[{word}])|(?<![{word}])(?![{word}]))"
            )),
            'A' => self.add_place(r"\A"),
            'Z' | 'z' => self.add_place(r"\z"),
            '1'..='9' => {
                if self.rest().starts_with(|next: char| next.is_ascii_digit()) {
                    self.at += 1;
                }
                let number = self.number_of(&self.pattern[at + 1..self.at], at + 1)?;
                self.add_back_reference(number);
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

    fn add_back_reference(&mut self, number: usize) {
        if self.is_rough {
            self.add_item("(?s:.*)");
        } else {
            self.add_item(&format!(r"(?:\{number})"));
        }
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
            '0' => return Ok('\0'),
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

    fn add_class(&mut self, at: usize) -> Result<()> {
        const NO_END: &str = "unterminated character set";
        let mut class = String::from(if self.take("^") { "[^" } else { "[" });
        let mut takes_i = false;
        let mut is_first = true;
        loop {
            let start = self.at;
            let sign = self.next().ok_or_else(|| self.error(NO_END, at))?;
            if sign == ']' && !is_first {
                break;
            }
            is_first = false;
            let first = self.member(sign, start)?;
            // A `-` in front of the end is only a sign.
            let is_range = !self.rest().starts_with("-]") && self.take("-");
            let last = if is_range {
                let start = self.at;
                let sign = self.next().ok_or_else(|| self.error(NO_END, at))?;
                self.member(sign, start)?
            } else {
                first.clone()
            };
            match (&first, &last) {
                (Member::Letter(first), Member::Letter(last)) if first <= last => {
                    takes_i |= FORMS_OF_I.iter().any(|form| (first..=last).contains(&form));
                    push_letter(&mut class, *first);
                    if is_range {
                        class.push('-');
                        push_letter(&mut class, *last);
                    }
                }
                (Member::Class(members), _) if !is_range => class.push_str(members),
                _ => {
                    let range = &self.pattern[start..self.at];
                    return Err(self.error(&format!("bad character range {range}"), start));
                }
            }
        }
        if takes_i && self.has_forms_of_i() {
            class.extend(FORMS_OF_I);
        }
        class.push(']');
        self.add_item(&class);
        Ok(())
    }

    /// The part of a class that starts at `at` with `sign`.
    fn member(&mut self, sign: char, at: usize) -> Result<Member> {
        if sign != '\\' {
            return Ok(Member::Letter(sign));
        }
        let Classes { digit, space, word } = self.classes();
        Ok(match self.after_backslash(at)? {
            'd' => Member::Class(digit.to_owned()),
            'D' => Member::Class(format!("[^{digit}]")),
            's' => Member::Class(space.to_owned()),
            'S' => Member::Class(format!("[^{space}]")),
            'w' => Member::Class(word.to_owned()),
            'W' => Member::Class(format!("[^{word}]")),
            'b' => Member::Letter('\x08'),
            sign => Member::Letter(self.escaped_letter(sign, at)?),
        })
    }

    fn open_group(&mut self, at: usize) -> Result<()> {
        let start = self.text.len();
        let flags_outside = self.flags;
        let mut kind = Kind::Usual;
        if !self.take("?") {
            self.groups += 1;
            self.text.push_str(if self.is_rough { "(?:" } else { "(" });
        } else if self.take("P<") {
            let place = self.at;
            let name = self.take_name('>')?;
            self.groups += 1;
            if let Some((_, first)) = self.names.iter().find(|(known, _)| *known == name) {
                let (name, group) = (repr(name), self.groups);
                let text = format!(
                    "redefinition of group name {name} as group {group}; was group {first}"
                );
                return Err(self.error(&text, place));
            }
            self.names.push((name, self.groups));
            if self.is_rough {
                self.text.push_str("(?:");
            } else {
                write!(self.text, "(?P<{name}>").ok();
            }
        } else if self.take("P=") {
            let place = self.at;
            let name = self.take_name(')')?;
            let number = self.number_of(name, place)?;
            self.add_back_reference(number);
            return Ok(());
        } else if self.take("#") {
            self.take_until(')', "comment", at)?;
            return Ok(());
        } else if self.take("(") {
            let place = self.at;
            let name = self.take_name(')')?;
            let number = self.number_of(name, place)?;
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
            kind = Kind::Look;
            write!(self.text, "(?{look}").ok();
        } else {
            self.take_flags()?;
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
        });
        self.last = Last::Nothing;
        Ok(())
    }

    fn take_name(&mut self, end: char) -> Result<&'p str> {
        let start = self.at;
        if self.rest().is_empty() || self.rest().starts_with(end) {
            return Err(self.error("missing group name", start));
        }
        self.take_until(end, "name", start)
    }

    /// The number of the group with a name or a number, which is at `at` in the pattern.
    fn number_of(&self, name: &str, at: usize) -> Result<usize> {
        if let Some((_, number)) = self.names.iter().find(|(known, _)| *known == name) {
            return Ok(*number);
        }
        match name.parse() {
            Ok(number) if (1..=self.groups).contains(&number) => Ok(number),
            Ok(_) => Err(self.error(&format!("invalid group reference {name}"), at)),
            Err(_) => {
                let name = repr(name);
                Err(self.error(&format!("unknown group name {name}"), at))
            }
        }
    }

    /// The flags of `(?i)` at the start, which count for the whole pattern.
    fn take_flags_of_all(&mut self) {
        while let Some(rest) = self.rest().strip_prefix("(?")
            && let Some((flags, _)) = rest.split_once(')')
            && !flags.is_empty()
            && flags.chars().all(|flag| is_flag(flag) && flag != 'L')
        {
            flags.chars().for_each(|flag| self.set_flag(flag, true));
            self.at += flags.len() + 3;
        }
    }

    /// The flags of `(?i-s:`. They count for the group that starts here.
    fn take_flags(&mut self) -> Result<()> {
        let start = self.at;
        match self.next() {
            None => return Err(self.error("unexpected end of pattern", self.at)),
            Some(sign) if sign == '-' || is_flag(sign) => self.at = start,
            Some(sign) => {
                // Python names two signs of these.
                if matches!(sign, '<' | 'P') {
                    self.next();
                }
                let extension = &self.pattern[start..self.at];
                return Err(self.error(&format!("unknown extension ?{extension}"), start - 1));
            }
        }
        let (on, end) = self.take_letters_of_flags(&['-', ':', ')'], "missing -, : or )")?;
        let after = |flag: char| on.find(flag).map(|at| start + at + 1);
        if let Some(at) = after('L') {
            let text = "bad inline flags: cannot use 'L' flag with a str pattern";
            return Err(self.error(text, at));
        }
        if let (Some(ascii), Some(unicode)) = (after('a'), after('u')) {
            let text = "bad inline flags: flags 'a', 'u' and 'L' are incompatible";
            return Err(self.error(text, ascii.max(unicode)));
        }
        if end == ')' {
            let text = "global flags not at the start of the expression";
            return Err(self.error(text, start - 2));
        }
        let mut off = "";
        if end == '-' {
            let start = self.at;
            if !self.rest().starts_with(is_flag) {
                self.take_letters_of_flags(&[], "missing flag")?;
            }
            (off, _) = self.take_letters_of_flags(&[':'], "missing :")?;
            if let Some(at) = off.find(['a', 'u', 'L']) {
                let text = "bad inline flags: cannot turn off flags 'a', 'u' and 'L'";
                return Err(self.error(text, start + at + 1));
            }
        }
        if on.contains(|flag| off.contains(flag)) {
            let text = "bad inline flags: flag turned on and off";
            return Err(self.error(text, self.at - 1));
        }
        on.chars().for_each(|flag| self.set_flag(flag, true));
        off.chars().for_each(|flag| self.set_flag(flag, false));
        Ok(())
    }

    /// The letters of flags before one of the `ends`, and this end. `missing` is for the person if there is none.
    fn take_letters_of_flags(&mut self, ends: &[char], missing: &str) -> Result<(&'p str, char)> {
        let start = self.at;
        loop {
            let at = self.at;
            match self.next() {
                Some(end) if ends.contains(&end) => return Ok((&self.pattern[start..at], end)),
                Some(flag) if is_flag(flag) => {}
                Some(sign) if is_letter(sign) => return Err(self.error("unknown flag", at)),
                _ => return Err(self.error(missing, at)),
            }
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
            return Err(self.error("unbalanced parenthesis", at));
        };
        self.flags = open.flags_outside;
        match open.kind {
            Kind::Look if self.is_rough => {
                self.text.truncate(open.start);
                self.text.push_str("(?:");
            }
            // Without the second part, it can also take nothing.
            Kind::Choice if self.is_rough => self.text.push('|'),
            _ => {}
        }
        self.text.push(')');
        self.last = Last::Item(open.start);
        Ok(())
    }
}

/// One part of a class such as `[a-z\d]`.
#[derive(Clone)]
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
