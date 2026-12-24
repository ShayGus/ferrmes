//! Reads a mail: `email.message_from_bytes`. The parser of Python takes each text, also a broken one, so this one does
//! the same steps in the same order (`email/feedparser.py`).

use std::{collections::VecDeque, sync::Arc};

use crate::message::{Message, Payload, Value};

/// Mails in mails in mails. At about this depth Python stops with an error.
const DEEPEST: usize = 900;

/// The parts of the mail are too deep in each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooDeep;

/// `email.message_from_bytes(text)`.
pub fn message(text: &[u8]) -> Result<Arc<Message>, TooDeep> {
    Parser::new(text).run(false)
}

/// `BytesHeaderParser().parsebytes(text)`: only the headers. The rest is one text.
pub fn headers(text: &[u8]) -> Result<Arc<Message>, TooDeep> {
    Parser::new(text).run(true)
}

/// Where a part ends.
enum End {
    /// An empty line.
    Blank,
    /// The line between two parts, after the `--`.
    Boundary(Vec<u8>),
}

impl End {
    fn is_at(&self, line: &[u8]) -> bool {
        match self {
            Self::Blank => matches!(line.first(), Some(b'\r' | b'\n')),
            Self::Boundary(boundary) => closing(line, boundary).is_some(),
        }
    }
}

/// Whether a line is the boundary: then whether it is the last one.
fn closing(line: &[u8], boundary: &[u8]) -> Option<bool> {
    let rest = line.strip_prefix(b"--")?.strip_prefix(boundary)?;
    let is_blank = |rest: &[u8]| {
        let rest = without_end(rest).iter();
        rest.clone().all(|byte| matches!(byte, b' ' | b'\t'))
    };
    if rest.strip_prefix(b"--").is_some_and(is_blank) {
        Some(true)
    } else {
        is_blank(rest).then_some(false)
    }
}

/// The line without its end.
fn without_end(line: &[u8]) -> &[u8] {
    match line {
        [line @ .., b'\r', b'\n'] | [line @ .., b'\r' | b'\n'] => line,
        _ => line,
    }
}

/// The lines of the mail with their ends: `\r\n`, `\r` or `\n`.
fn lines(mut text: &[u8]) -> VecDeque<&[u8]> {
    let mut lines = VecDeque::new();
    while !text.is_empty() {
        let end = text.iter().position(|byte| matches!(byte, b'\r' | b'\n'));
        let end = end.map_or(text.len(), |end| {
            end + if text[end..].starts_with(b"\r\n") {
                2
            } else {
                1
            }
        });
        let (line, rest) = text.split_at(end);
        lines.push_back(line);
        text = rest;
    }
    lines
}

/// Whether the line can be in the headers: `From `, a name with a colon, or more of the line before.
fn is_header(line: &[u8]) -> bool {
    let name = line
        .iter()
        .take_while(|byte| matches!(byte, 33..=57 | 59..=126));
    line.starts_with(b"From ")
        || line.get(name.count()) == Some(&b':')
        || matches!(line.first(), Some(b' ' | b'\t'))
}

struct Parser<'a> {
    lines: VecDeque<&'a [u8]>,
    ends: Vec<End>,
    /// All mails, each with the numbers of its parts.
    all: Vec<(Message, Vec<usize>)>,
    /// The numbers of the open mails.
    open: Vec<usize>,
    /// The newest mail, or the one whose part ended last.
    last: usize,
}

impl<'a> Parser<'a> {
    fn new(text: &'a [u8]) -> Self {
        Self {
            lines: lines(text),
            ends: Vec::new(),
            all: Vec::new(),
            open: Vec::new(),
            last: 0,
        }
    }

    fn run(mut self, only_headers: bool) -> Result<Arc<Message>, TooDeep> {
        if only_headers {
            self.start();
            self.read_headers();
            let rest = self.rest();
            self.current().payload = Payload::Text(rest);
        } else {
            self.read()?;
        }
        // A part comes after the mail that it is in.
        let mut ready: Vec<Option<Arc<Message>>> = vec![None; self.all.len()];
        for (index, (mut message, parts)) in self.all.into_iter().enumerate().rev() {
            if !parts.is_empty() {
                let parts = parts.iter().filter_map(|part| ready[*part].take());
                message.payload = Payload::Parts(parts.collect());
            }
            ready[index] = Some(Arc::new(message));
        }
        Ok(ready.swap_remove(0).unwrap_or_default())
    }

    /// The next line. Nothing at the end of the mail, or where the part ends.
    fn line(&mut self) -> &'a [u8] {
        let Some(line) = self.lines.pop_front() else {
            return b"";
        };
        if self.ends.iter().any(|end| end.is_at(line)) {
            self.lines.push_front(line);
            return b"";
        }
        line
    }

    fn rest(&mut self) -> Vec<u8> {
        let mut rest = Vec::new();
        loop {
            let line = self.line();
            if line.is_empty() {
                return rest;
            }
            rest.extend(line);
        }
    }

    fn current(&mut self) -> &mut Message {
        let current = self.open.last().copied().unwrap_or_default();
        &mut self.all[current].0
    }

    fn start(&mut self) {
        let number = self.all.len();
        let is_in_digest =
            !self.open.is_empty() && self.current().content_type() == "multipart/digest";
        if let Some(outer) = self.open.last() {
            self.all[*outer].1.push(number);
        }
        let message = Message {
            is_in_digest,
            ..Message::default()
        };
        self.all.push((message, Vec::new()));
        self.open.push(number);
        self.last = number;
    }

    fn read_headers(&mut self) {
        let mut headers = Vec::new();
        loop {
            let line = self.line();
            if line.is_empty() {
                break;
            }
            if !is_header(line) {
                if !End::Blank.is_at(line) {
                    self.lines.push_front(line);
                }
                break;
            }
            headers.push(line);
        }
        let mut header: Option<(&[u8], Vec<u8>)> = None;
        for (index, line) in headers.iter().copied().enumerate() {
            if matches!(line[0], b' ' | b'\t') {
                if let Some((_, value)) = &mut header {
                    value.extend(line);
                }
                continue;
            }
            self.finish_header(header.take());
            if line.starts_with(b"From ") {
                if index > 0 && index == headers.len() - 1 {
                    self.lines.push_front(line);
                    return;
                }
                continue;
            }
            let colon = line
                .iter()
                .position(|byte| *byte == b':')
                .unwrap_or_default();
            if colon > 0 {
                header = Some((&line[..colon], line[colon + 1..].to_owned()));
            }
        }
        self.finish_header(header);
    }

    fn finish_header(&mut self, header: Option<(&[u8], Vec<u8>)>) {
        let Some((name, value)) = header else {
            return;
        };
        let start = value.iter().position(|byte| !b" \t\r\n".contains(byte));
        let value = &value[start.unwrap_or(value.len())..];
        let end = value.iter().rposition(|byte| !b"\r\n".contains(byte));
        let value = value[..end.map_or(0, |end| end + 1)].to_owned();
        let value = match String::from_utf8(value) {
            Ok(text) if text.is_ascii() => Value::Text(text),
            Ok(text) => Value::Raw(text.into_bytes()),
            Err(error) => Value::Raw(error.into_bytes()),
        };
        let name = String::from_utf8_lossy(name).into_owned();
        self.current().headers.push((name, value));
    }

    /// One mail or one part, with all that is in it. It stays open for the caller.
    fn read(&mut self) -> Result<(), TooDeep> {
        if self.open.len() >= DEEPEST {
            return Err(TooDeep);
        }
        self.start();
        self.read_headers();
        let kind = self.current().content_type();
        if kind == "message/delivery-status" {
            return self.read_status();
        }
        if kind.starts_with("message/") {
            self.read()?;
            self.open.pop();
            return Ok(());
        }
        if kind.starts_with("multipart/")
            && let Some(boundary) = self.current().boundary()
        {
            // Python compares letters with bytes that are no ASCII. These are never equal, like these ends of a line.
            let boundary = Some(boundary).filter(|boundary| boundary.is_ascii());
            return self.read_parts(boundary.as_ref().map_or(b"\n\n", String::as_bytes));
        }
        let rest = self.rest();
        self.current().payload = Payload::Text(rest);
        Ok(())
    }

    /// The report of a mail server. Its parts are headers with empty lines between them.
    fn read_status(&mut self) -> Result<(), TooDeep> {
        loop {
            self.ends.push(End::Blank);
            self.read()?;
            self.open.pop();
            self.ends.pop();
            // The empty line, and the first line of the next part.
            self.line();
            let line = self.line();
            if line.is_empty() {
                return Ok(());
            }
            self.lines.push_front(line);
        }
    }

    fn read_parts(&mut self, boundary: &[u8]) -> Result<(), TooDeep> {
        // The text before the first part. Nothing once this part has started.
        let mut preamble = Some(Vec::new());
        let is_closed = loop {
            let line = self.line();
            let is_last = closing(line, boundary);
            if line.is_empty() || is_last == Some(true) {
                break is_last.is_some();
            }
            if is_last.is_none() {
                if let Some(preamble) = &mut preamble {
                    preamble.extend(line);
                }
                continue;
            }
            if let Some(preamble) = preamble.take()
                && !preamble.is_empty()
            {
                self.current().preamble = Some(without_end(&preamble).to_owned());
            }
            // Several such lines without a text between them count as one.
            loop {
                let line = self.line();
                if closing(line, boundary).is_none() {
                    self.lines.push_front(line);
                    break;
                }
            }
            self.ends.push(End::Boundary(boundary.to_owned()));
            self.read()?;
            self.end_part();
            self.ends.pop();
            self.open.pop();
            self.last = self.open.last().copied().unwrap_or_default();
        };
        if let Some(preamble) = preamble {
            // The mail has no part. Python drops what comes after its end.
            self.rest();
            let message = self.current();
            message.payload = Payload::Text(preamble);
            message.epilogue = Some(Vec::new());
        } else if is_closed {
            let rest = self.rest();
            self.current().epilogue = Some(rest);
        }
        Ok(())
    }

    /// The end of the line before a boundary belongs to the boundary.
    fn end_part(&mut self) {
        let (last, _) = &mut self.all[self.last];
        if last.main_type() == "multipart" {
            if let Some(epilogue) = last.epilogue.take()
                && !epilogue.is_empty()
            {
                last.epilogue = Some(without_end(&epilogue).to_owned());
            }
        } else if let Payload::Text(text) = &mut last.payload {
            text.truncate(without_end(text).len());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use super::{TooDeep, headers, message};
    use crate::message::{Content, Payload, Value};

    const MAIL: &str = "Subject: =?utf-8?q?caf=C3=A9?=\r\n\tfor two\r\nContent-Type: multipart/mixed; \
                        boundary=\"x y\"\r\n\r\nbefore\r\n--x y\r\nContent-Type: text/plain; charset=utf-8\r\n\
                        Content-Transfer-Encoding: base64\r\n\r\naMOp\r\n--x y\r\n\
                        Content-Disposition: attachment; filename*0*=utf-8''caf%C3; filename*1*=%A9.txt\r\n\r\n\
                        two\r\nlines\r\n\r\n--x y--\r\nafter\r\n";

    #[test]
    fn a_mail_has_its_parts() {
        let mail = message(MAIL.as_bytes()).unwrap_or_default();
        assert_eq!(mail.content_type(), "multipart/mixed");
        assert_eq!(mail.boundary().as_deref(), Some("x y"));
        let subject = Value::Text("=?utf-8?q?caf=C3=A9?=\r\n\tfor two".to_owned());
        assert_eq!(mail.get("subject"), Some(&subject));
        assert_eq!(mail.preamble.as_deref(), Some(&b"before"[..]));
        assert_eq!(mail.epilogue.as_deref(), Some(&b"after\r\n"[..]));
        let all = mail.walk();
        let [_, text, file] = &all[..] else {
            panic!("there are {} parts", all.len());
        };
        assert_eq!(text.bytes().as_deref(), Some("hé".as_bytes()));
        assert_eq!(text.content_charset().as_deref(), Some("utf-8"));
        assert_eq!(file.bytes().as_deref(), Some(&b"two\r\nlines\r\n"[..]));
        assert_eq!(file.file_name().as_deref(), Some("café.txt"));
    }

    #[test]
    fn the_headers_alone_have_the_rest_as_text() {
        let mail = headers(MAIL.as_bytes()).unwrap_or_default();
        assert_eq!(mail.headers.len(), 2);
        assert!(matches!(&mail.payload, Payload::Text(rest) if rest.starts_with(b"before")));
    }

    #[test]
    fn a_header_with_other_bytes_has_signs_for_them() {
        let mail = message(b"Subject: caf\xc3\xa9\n\nh\xe9").unwrap_or_default();
        let subject = mail.get("Subject").map(|value| value.text().into_owned());
        assert_eq!(subject.as_deref(), Some("caf\u{fffd}\u{fffd}"));
        assert_eq!(mail.content(), Content::Text("h\u{fffd}".to_owned()));
    }

    /// A thread of the gateway has 2 MB for its calls, like the one of a test.
    #[test]
    fn a_mail_that_is_too_deep_is_an_error() {
        let deep = |depth: usize| {
            let mut text = String::new();
            for level in 0..depth {
                let head = "Content-Type: multipart/mixed; boundary=";
                write!(text, "{head}b{level}.\n\n--b{level}.\n").ok();
            }
            message(text.as_bytes()).map(|mail| mail.walk().len())
        };
        assert_eq!(deep(800), Ok(801));
        assert_eq!(deep(5000), Err(TooDeep));
    }
}
