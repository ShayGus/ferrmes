//! Which mailbox a `From` value names. `parseaddr` and `getaddresses` of the `email` package of Python 3.14, as Hermes
//! calls them, and the rules of `_extract_email_address` around them.

use std::{borrow::Cow, sync::LazyLock};

use regex::Regex;

use super::pattern;
use crate::python::strip;

/// What ends a word. In a name, a dot is a part of the word.
const ENDS: &str = "()<>@,:;.\"[] \t\r\n";
const NAME_ENDS: &str = "()<>@,:;\"[] \t\r\n";

/// A real mailbox and its name are far shorter.
const LONGEST: usize = 2048;
const MOST_COMMENTS: usize = 64;

/// A name and its address.
type Mailbox = (String, String);

/// `AddrlistClass`.
struct Parser<'f> {
    field: &'f [char],
    at: usize,
    comments: Vec<String>,
}

impl Parser<'_> {
    fn next(&self) -> Option<char> {
        self.field.get(self.at).copied()
    }

    /// Skips blanks and comments, and gives the blanks.
    fn skip(&mut self) -> String {
        let mut blanks = String::new();
        while let Some(next) = self.next() {
            match next {
                ' ' | '\t' => blanks.push(next),
                '\r' | '\n' => {}
                '(' => {
                    self.comment();
                    continue;
                }
                _ => break,
            }
            self.at += 1;
        }
        blanks
    }

    fn comment(&mut self) {
        let comment = self.delimited(")\r", true);
        self.comments.push(comment);
    }

    /// The text from the sign here to one of `ends`.
    fn delimited(&mut self, ends: &str, has_comments: bool) -> String {
        let (mut text, mut is_escaped) = (String::new(), false);
        self.at += 1;
        while let Some(next) = self.next() {
            if is_escaped {
                text.push(next);
                is_escaped = false;
            } else if ends.contains(next) {
                self.at += 1;
                break;
            } else if has_comments && next == '(' {
                text += &self.delimited(ends, true);
                continue;
            } else if next == '\\' {
                is_escaped = true;
            } else {
                text.push(next);
            }
            self.at += 1;
        }
        text
    }

    fn word(&mut self, ends: &str) -> String {
        let rest = self.field[self.at..].iter();
        let word: String = rest.take_while(|next| !ends.contains(**next)).collect();
        self.at += word.chars().count();
        word
    }

    fn all(mut self) -> Vec<Mailbox> {
        let mut all = Vec::new();
        while self.at < self.field.len() {
            let found = self.address();
            if found.is_empty() {
                all.push(Mailbox::default());
            }
            all.extend(found);
        }
        all
    }

    fn address(&mut self) -> Vec<Mailbox> {
        self.comments.clear();
        self.skip();
        let start = self.at;
        let words = self.name();
        self.skip();
        let first = |parser: &Self| {
            let word = words.first().cloned();
            word.map(|word| (parser.comments.join(" "), word))
        };
        let mut found = Vec::new();
        match self.next() {
            Some('.' | '@') => {
                self.at = start;
                let address = self.mailbox();
                found.push((self.comments.join(" "), address));
            }
            Some(':') => {
                self.at += 1;
                while self.at < self.field.len() {
                    self.skip();
                    if self.next() == Some(';') {
                        self.at += 1;
                        break;
                    }
                    found.extend(self.address());
                }
            }
            Some('<') => {
                let address = self.route();
                let mut name = words.join(" ");
                if !self.comments.is_empty() {
                    name = format!("{name} ({})", self.comments.join(" "));
                }
                found.push((name, address));
            }
            // Only `)`, `>`, `,`, `;`, `[` and `]` are left.
            Some(_) if words.is_empty() => self.at += 1,
            _ => found.extend(first(self)),
        }
        self.skip();
        if self.next() == Some(',') {
            self.at += 1;
        }
        found
    }

    /// An address in `<` and `>`.
    fn route(&mut self) -> String {
        let (mut has_route, mut address) = (false, String::new());
        self.at += 1;
        self.skip();
        while let Some(next) = self.next() {
            if has_route {
                self.domain();
                has_route = false;
            } else if matches!(next, '>' | '@' | ':') {
                self.at += 1;
                if next == '>' {
                    break;
                }
                has_route = next == '@';
            } else {
                address = self.mailbox();
                self.at += 1;
                break;
            }
            self.skip();
        }
        address
    }

    fn mailbox(&mut self) -> String {
        let mut parts: Vec<String> = Vec::new();
        let drop_blanks = |parts: &mut Vec<String>| {
            parts.pop_if(|last| strip(last).is_empty());
        };
        self.skip();
        while let Some(next) = self.next() {
            if next == '.' {
                drop_blanks(&mut parts);
                parts.push(".".to_owned());
                self.at += 1;
                self.skip();
                continue;
            }
            if next == '"' {
                let quoted = self.delimited("\"\r", false);
                let quoted = quoted.replace('\\', "\\\\").replace('"', "\\\"");
                parts.push(format!("\"{quoted}\""));
            } else if ENDS.contains(next) {
                drop_blanks(&mut parts);
                break;
            } else {
                parts.push(self.word(ENDS));
            }
            let blanks = self.skip();
            if !blanks.is_empty() {
                parts.push(blanks);
            }
        }
        if self.next() != Some('@') {
            return parts.concat();
        }
        self.at += 1;
        self.skip();
        let domain = self.domain();
        if domain.is_empty() {
            return domain;
        }
        parts.concat() + "@" + &domain
    }

    fn domain(&mut self) -> String {
        let mut domain = String::new();
        while let Some(next) = self.next() {
            match next {
                ' ' | '\t' => self.at += 1,
                '(' => self.comment(),
                '[' => {
                    domain.push('[');
                    domain += &self.delimited("]\r", false);
                    domain.push(']');
                }
                '.' => {
                    self.at += 1;
                    domain.push('.');
                }
                '@' => return String::new(),
                _ if ENDS.contains(next) => break,
                _ => domain += &self.word(ENDS),
            }
        }
        domain
    }

    /// The words before an address.
    fn name(&mut self) -> Vec<String> {
        let mut words = Vec::new();
        while let Some(next) = self.next() {
            match next {
                ' ' | '\t' | '\r' | '\n' => self.at += 1,
                '"' => words.push(self.delimited("\"\r", false)),
                '(' => self.comment(),
                _ if NAME_ENDS.contains(next) => break,
                _ => words.push(self.word(NAME_ENDS)),
            }
        }
        words
    }
}

/// The field without what stands in quotes, and without the signs that a backslash escapes (`_strip_quoted_realnames`).
fn without_quotes(field: &str) -> String {
    let (mut text, mut quoted) = (String::new(), None::<String>);
    let mut signs = field.chars();
    while let Some(sign) = signs.next() {
        match sign {
            '\\' => {
                signs.next();
            }
            '"' => quoted = quoted.is_none().then(String::new),
            _ => quoted.as_mut().unwrap_or(&mut text).push(sign),
        }
    }
    // A quote without its end is no quote.
    text + &quoted.unwrap_or_default()
}

/// `getaddresses` of one field. Nothing is in a field with a parenthesis too many.
fn mailboxes(field: &str) -> Vec<Mailbox> {
    let mut depth = 0_i32;
    for sign in without_quotes(field).chars() {
        depth += i32::from(sign == '(') - i32::from(sign == ')');
        if depth < 0 {
            break;
        }
    }
    if depth != 0 {
        return Vec::new();
    }
    let parser = Parser {
        field: &field.chars().collect::<Vec<_>>(),
        at: 0,
        comments: Vec::new(),
    };
    parser.all()
}

/// The address of an unquoted name that `parseaddr` refuses, such as `Doe, John <j@x>`. The name can hold no other
/// address and no group.
fn in_brackets(value: &str) -> Option<String> {
    static ONE: LazyLock<Regex> =
        LazyLock::new(|| pattern(r#"^([^"<>]*)<([^<>\s\x1c-\x1f]+)>[\s\x1c-\x1f]*$"#));
    static ADDRESS: LazyLock<Regex> = LazyLock::new(|| pattern("^[^@,;:]+@[^@,;:]+$"));
    static COMMENT: LazyLock<Regex> = LazyLock::new(|| pattern(r"\([^()]*\)"));
    let (_, [name, address]) = ONE.captures(value)?.extract();
    let mut name = name.to_owned();
    while let Cow::Owned(shorter) = COMMENT.replace_all(&name, " ") {
        name = shorter;
    }
    let is_plain = !name.contains([';', ':', '(', ')'])
        && (!name.contains('@') || strip(&name).to_lowercase() == address.to_lowercase());
    (is_plain && ADDRESS.is_match(address)).then(|| address.to_owned())
}

/// The mailbox that a letter comes from, and that gets the answer (`_extract_email_address`). Only ASCII letters fold.
pub fn of_sender(raw: &str) -> Option<String> {
    static FOLD: LazyLock<Regex> = LazyLock::new(|| pattern(r"\r?\n[ \t]+"));
    let value = FOLD.replace_all(raw, " ");
    if value.chars().count() > LONGEST || value.matches('(').count() > MOST_COMMENTS {
        return None;
    }
    let address = match mailboxes(&value).as_slice() {
        [(_, address)] if !address.is_empty() && !address.contains('[') => address.clone(),
        _ => in_brackets(&value)?,
    };
    let address = strip(&address).to_ascii_lowercase();
    let (local, domain) = address.split_once('@')?;
    let is_whole = !local.is_empty() && !domain.is_empty() && !domain.contains('@');
    // The answer goes to this address, so it must name the same single mailbox again.
    let again = mailboxes(&address);
    (is_whole && !address.contains('[') && again == [(String::new(), address.clone())])
        .then_some(address)
}
