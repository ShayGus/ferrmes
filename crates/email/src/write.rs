//! Writes a mail for a server: `email.generator.BytesGenerator` with the rules `compat32` and `\r\n` lines, and the parts
//! of `email.mime` and `email.utils` that make a new mail.

use std::{io, sync::LazyLock};

use base64::{Engine, prelude::BASE64_STANDARD};
use chrono::{DateTime, Local};
use ferrmes_base::python::{is_space, quoted, quoted_bytes};
use regex::Regex;
use rustix::rand::{GetRandomFlags, getrandom};

use crate::{
    coding::to_lines,
    message::{Message, Payload, Value},
    text::lines,
};

/// The longest line of a header, if a line can end before.
const WIDTH: usize = 78;
const LINE_END: &str = "\r\n";

/// Why a mail cannot be written.
#[derive(Debug, thiserror::Error)]
pub enum WriteError {
    /// `email.errors.HeaderParseError`: a line of the value looks like a header.
    #[error("header value appears to contain an embedded header: {0}")]
    Embedded(String),
    /// `email.errors.HeaderWriteError`
    #[error("folded header contains newline: {0}")]
    BareLine(String),
    /// The system gives no random number for the boundary.
    #[error(transparent)]
    Random(#[from] io::Error),
}

impl WriteError {
    /// The class in Python.
    pub fn class(&self) -> &'static str {
        match self {
            Self::Embedded(_) => "email.errors:HeaderParseError",
            Self::BareLine(_) => "email.errors:HeaderWriteError",
            Self::Random(_) => "builtins:OSError",
        }
    }
}

/// `MIMEMultipart()`.
pub fn multipart() -> Message {
    let mut message = single("multipart/mixed");
    message.payload = Payload::Parts(Vec::new());
    message
}

/// `MIMEBase(..)`: a part with this type and no content.
pub fn single(kind: &str) -> Message {
    let mut message = Message::default();
    message.add("Content-Type", kind);
    message.add("MIME-Version", "1.0");
    message
}

/// `MIMEText(text, kind, "utf-8")`.
pub fn text(text: &str, kind: &str) -> Message {
    let mut message = single(&format!("text/{kind}; charset=\"utf-8\""));
    message.payload = Payload::Text(text.as_bytes().to_owned());
    encode_base64(&mut message);
    message
}

/// `encoders.encode_base64(message)`.
pub fn encode_base64(message: &mut Message) {
    if let Some(bytes) = message.bytes() {
        message.payload = Payload::Text(to_lines(&bytes).into_bytes());
        message.add("Content-Transfer-Encoding", "base64");
    }
}

/// `formatdate(localtime=True)`.
pub fn date(time: DateTime<Local>) -> String {
    time.format("%a, %d %b %Y %H:%M:%S %z").to_string()
}

/// The bytes of the mail for a server.
pub fn bytes(message: &Message) -> Result<Vec<u8>, WriteError> {
    let mut message = message.clone();
    let mut content = Vec::new();
    match &message.payload {
        Payload::None => {}
        Payload::Text(text) => write_lines(&mut content, &with_hidden_from(text)),
        Payload::Parts(parts) => {
            let parts = parts.iter().map(|part| bytes(part));
            let parts = parts.collect::<Result<Vec<_>, _>>()?;
            let boundary = match message.boundary().filter(|boundary| !boundary.is_empty()) {
                Some(boundary) => boundary,
                None => new_boundary(&parts.join(LINE_END.as_bytes()))?,
            };
            if let Some(preamble) = &message.preamble {
                write_lines(&mut content, &with_hidden_from(preamble));
                content.extend(LINE_END.bytes());
            }
            content.extend(format!("--{boundary}{LINE_END}").bytes());
            let between = format!("{LINE_END}--{boundary}{LINE_END}");
            content.extend(parts.join(between.as_bytes()));
            content.extend(format!("{LINE_END}--{boundary}--{LINE_END}").bytes());
            if let Some(epilogue) = &message.epilogue {
                write_lines(&mut content, &with_hidden_from(epilogue));
            }
            message.set_boundary(&boundary);
        }
    }
    let mut written = Vec::new();
    for (name, value) in &message.headers {
        written.extend(header(name, value)?);
    }
    written.extend(LINE_END.bytes());
    written.extend(content);
    Ok(written)
}

/// `^From ` at the start of a line would start a new mail in a mailbox file.
fn with_hidden_from(text: &[u8]) -> Vec<u8> {
    let lines = text.split(|byte| *byte == b'\n');
    let lines: Vec<_> = lines
        .map(|line| {
            let mark: &[u8] = if line.starts_with(b"From ") {
                b">"
            } else {
                b""
            };
            [mark, line].concat()
        })
        .collect();
    lines.join(&b'\n')
}

/// The text with the line ends of a mail.
fn write_lines(to: &mut Vec<u8>, text: &[u8]) {
    let mut rest = text;
    while let Some(end) = rest.iter().position(|byte| matches!(byte, b'\r' | b'\n')) {
        to.extend(&rest[..end]);
        to.extend(LINE_END.bytes());
        let after = &rest[end..];
        rest = after.strip_prefix(b"\r\n").unwrap_or(&after[1..]);
    }
    to.extend(rest);
}

/// A line between the parts that is in none of them.
fn new_boundary(parts: &[u8]) -> io::Result<String> {
    let mut random = [0; 8];
    getrandom(&mut random, GetRandomFlags::empty())?;
    let first = format!(
        "{}{:019}==",
        "=".repeat(15),
        u64::from_ne_bytes(random) >> 1
    );
    let is_there = |boundary: &str| {
        parts.split(|byte| *byte == b'\n').any(|line| {
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            let rest = line
                .strip_prefix(b"--")
                .and_then(|line| line.strip_prefix(boundary.as_bytes()));
            matches!(rest, Some(b"" | b"--"))
        })
    };
    let others = (0_u64..).map(|number| format!("{first}.{number}"));
    let mut all = std::iter::once(first.clone()).chain(others);
    Ok(all.find(|boundary| !is_there(boundary)).unwrap_or(first))
}

#[expect(
    clippy::expect_used,
    reason = "the text is a constant, so a mistake in it breaks each test"
)]
static EMBEDDED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\n[^ \t]+:").expect("a pattern of this program is right"));

/// One header with its name and its line end.
fn header(name: &str, value: &Value) -> Result<Vec<u8>, WriteError> {
    let mut line = format!("{name}: ").into_bytes();
    match value {
        Value::Raw(bytes) => line.extend(bytes),
        Value::Text(text) => {
            let folded = Folder::fold(name, text);
            if EMBEDDED.is_match(&folded) {
                return Err(WriteError::Embedded(quoted(&folded)));
            }
            line.extend(folded.bytes());
        }
    }
    let shown = [&line, LINE_END.as_bytes()].concat();
    let has_bare_line = line.iter().enumerate().any(|(index, byte)| {
        let next = line.get(index + 1);
        match byte {
            b'\r' => next.is_some_and(|next| !b" \n\t".contains(next)),
            b'\n' => next.is_some_and(|next| !b" \t".contains(next)),
            _ => false,
        }
    });
    if has_bare_line {
        return Err(WriteError::BareLine(quoted_bytes(&shown)));
    }
    Ok(shown)
}

/// White space and the word after it.
type Chunk = (String, String);

/// Cuts the value of a header into lines: `_ValueFormatter` of `email/header.py`.
struct Folder {
    lines: Vec<String>,
    /// The open line. The name of the header takes a part of the first one.
    open: Vec<Chunk>,
    name: usize,
}

impl Folder {
    fn fold(name: &str, value: &str) -> String {
        let mut folder = Self {
            lines: Vec::new(),
            open: Vec::new(),
            name: name.chars().count() + 2,
        };
        let is_plain = value.is_ascii();
        let all = lines(value);
        let count = all.len();
        for (index, line) in all.into_iter().enumerate() {
            if index > 0 {
                folder.end_line();
            }
            if is_plain {
                folder.feed(line);
            } else if index == 0 {
                folder.feed_coded("", line);
            } else {
                let text = line.trim_start_matches(is_space);
                folder.feed_coded(" ", &format!(" {text}"));
            }
        }
        if count > 1 {
            folder.end_line();
        }
        folder.open.push((" ".to_owned(), String::new()));
        folder.end_line();
        folder.lines.join(LINE_END)
    }

    /// `len(line)`, in letters.
    fn length(&self) -> usize {
        let chunk = |(space, word): &Chunk| space.chars().count() + word.chars().count();
        self.name + self.open.iter().map(chunk).sum::<usize>()
    }

    fn open_text(&self) -> String {
        let chunks = self.open.iter();
        chunks.flat_map(|(space, word)| [&**space, word]).collect()
    }

    fn end_line(&mut self) {
        match self.open.last() {
            Some((space, word)) if space == " " && word.is_empty() => {
                self.open.pop();
            }
            _ => {}
        }
        if self.length() > 0 {
            let line = self.open_text();
            let is_blank = self.name == 0 && line.chars().all(is_space);
            match self.lines.last_mut() {
                Some(last) if is_blank => last.push_str(&line),
                _ => self.lines.push(line),
            }
        }
        self.open.clear();
        self.name = 0;
    }

    /// Plain text. It can end a line at a space.
    fn feed(&mut self, text: &str) {
        let is_gap = |letter: char| matches!(letter, ' ' | '\t');
        let mut rest = text;
        while !rest.is_empty() {
            let (space, after) =
                rest.split_at(rest.find(|letter| !is_gap(letter)).unwrap_or(rest.len()));
            let (word, after) = after.split_at(after.find(is_gap).unwrap_or(after.len()));
            self.push(space, word);
            rest = after;
        }
    }

    /// Text in another charset, as words like `=?utf-8?q?..?=`.
    fn feed_coded(&mut self, space: &str, text: &str) {
        let first = WIDTH.saturating_sub(self.length());
        let mut words = Coding::shorter(text).words(text, first).into_iter();
        if let Some(Some(first)) = words.next() {
            self.push(space, &first);
        }
        let mut words: Vec<_> = words.flatten().collect();
        let Some(last) = words.pop() else {
            return;
        };
        self.end_line();
        self.open.push((" ".to_owned(), last));
        self.lines
            .extend(words.iter().map(|word| format!(" {word}")));
    }

    fn push(&mut self, space: &str, word: &str) {
        self.open.push((space.to_owned(), word.to_owned()));
        if self.length() <= WIDTH {
            return;
        }
        // The best place to end the line is after a `;`, then after a `,`, then at white space.
        let end = [';', ',', ' ', '\t'].into_iter().find_map(|sign| {
            (1..self.open.len()).rev().find(|index| {
                let is_space = is_space(sign) && self.open[*index].0.starts_with(sign);
                is_space || self.open[index - 1].1.ends_with(sign)
            })
        });
        let Some(end) = end else {
            let last = self.open.pop();
            let (mut space, word) = last.unwrap_or_default();
            if self.name > 0 {
                self.end_line();
                if space.is_empty() {
                    " ".clone_into(&mut space);
                }
            }
            self.open.push((space, word));
            return;
        };
        let rest = self.open.split_off(end);
        self.lines.push(self.open_text());
        self.open = rest;
        self.name = 0;
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Coding {
    Base64,
    Quoted,
}

impl Coding {
    fn shorter(text: &str) -> Self {
        let base64 = text.len().div_ceil(3) * 4;
        if base64 < text.bytes().map(quoted_length).sum() {
            Self::Base64
        } else {
            Self::Quoted
        }
    }

    /// The text as words. The first one has less space, and it is nothing if no letter fits there.
    fn words(self, text: &str, first: usize) -> Vec<Option<String>> {
        // `=?utf-8?q?` and `?=`
        const FRAME: usize = 12;
        let mut words = Vec::new();
        let mut limit = first.checked_sub(FRAME);
        let (mut word, mut quoted) = (String::new(), 0);
        for letter in text.chars() {
            let more: usize = letter
                .encode_utf8(&mut [0; 4])
                .bytes()
                .map(quoted_length)
                .sum();
            let length = match self {
                Self::Base64 => (word.len() + letter.len_utf8()).div_ceil(3) * 4,
                Self::Quoted => quoted + more,
            };
            if limit.is_none_or(|limit| length > limit) {
                let is_nothing = words.is_empty() && word.is_empty();
                words.push((!is_nothing).then(|| self.word(&word)));
                word.clear();
                quoted = 0;
                // Each next line starts with a space.
                limit = Some(WIDTH - 1 - FRAME);
            }
            word.push(letter);
            quoted += more;
        }
        words.push(Some(self.word(&word)));
        words
    }

    fn word(self, text: &str) -> String {
        match self {
            _ if text.is_empty() => String::new(),
            Self::Base64 => format!("=?utf-8?b?{}?=", BASE64_STANDARD.encode(text)),
            Self::Quoted => {
                let letters = text.bytes().map(|byte| match byte {
                    b' ' => "_".to_owned(),
                    _ if quoted_length(byte) == 1 => char::from(byte).to_string(),
                    _ => format!("={byte:02X}"),
                });
                format!("=?utf-8?q?{}?=", letters.collect::<String>())
            }
        }
    }
}

/// How many letters a byte needs in a word with `q`.
fn quoted_length(byte: u8) -> usize {
    let is_plain = byte.is_ascii_alphanumeric() || b"-!*+/ ".contains(&byte);
    if is_plain { 1 } else { 3 }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::{WriteError, bytes, encode_base64, multipart, single, text};
    use crate::{message::Payload, parse};

    /// The lines are those of `BytesGenerator`.
    #[test]
    fn a_long_header_has_several_lines() {
        for (value, folded) in [
            ("", ""),
            (
                "one two three four five six seven eight nine ten eleven, twelve thirteen",
                "one two three four five six seven eight nine ten eleven,\r\n twelve thirteen",
            ),
            (
                "Grüße aus der schönen Stadt mit einem sehr langen Betreff",
                "=?utf-8?q?Gr=C3=BC=C3=9Fe_aus_der_sch=C3=B6nen_Stadt_mit_einem_sehr?=\r\n =?utf-8?q?_langen_Betreff?=",
            ),
        ] {
            let mut mail = text("", "plain");
            mail.headers.clear();
            mail.add("Subject", value);
            let written = bytes(&mail).unwrap_or_default();
            let written = String::from_utf8(written).unwrap_or_default();
            assert_eq!(written, format!("Subject: {folded}\r\n\r\n"));
        }
    }

    #[test]
    fn a_value_cannot_add_a_header() {
        let mut mail = multipart();
        mail.add("Subject", "hi\nBcc: other@example.org");
        assert!(matches!(bytes(&mail), Err(WriteError::Embedded(_))));
    }

    #[test]
    fn a_new_mail_can_be_read_again() {
        let mut mail = multipart();
        mail.add("Subject", "Hello");
        mail.attach(Arc::new(text("héllo\n", "plain"))).ok();
        let mut file = single("application/octet-stream");
        file.payload = Payload::Text(vec![0, 255, 13, 10]);
        encode_base64(&mut file);
        file.add("Content-Disposition", "attachment; filename=a.bin");
        mail.attach(Arc::new(file)).ok();
        let written = bytes(&mail).unwrap_or_default();
        let mail = parse::message(&written).unwrap_or_default();
        let all = mail.walk();
        let contents: Vec<_> = all.iter().map(|part| part.bytes()).collect();
        let hello = "héllo\n".as_bytes().to_owned();
        assert_eq!(contents, [None, Some(hello), Some(vec![0, 255, 13, 10])]);
        assert_eq!(all[2].file_name().as_deref(), Some("a.bin"));
    }
}
