//! Words in another charset in a header (RFC 2047): `=?utf-8?q?caf=C3=A9?=`.

use std::sync::LazyLock;

use ferrmes_base::python::is_space;
use regex::Regex;

use crate::{
    coding::{Broken, from_base64, from_quoted_word, raw_unicode},
    text::lines,
};

/// A part of a header with the name of its charset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    /// The whole header. It has no such words.
    Text(String),
    Bytes(Vec<u8>, Option<String>),
}

#[expect(
    clippy::expect_used,
    reason = "the text is a constant, so a mistake in it breaks each test"
)]
static WORD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"=\?([^?]*?)\?([qQbB])\?(.*?)\?=").expect("a pattern of this program is right")
});

struct Word {
    text: String,
    /// The charset, and whether it is Base64.
    coding: Option<(String, bool)>,
}

/// `email.header.decode_header`. An error is Base64 that has no bytes.
pub fn decode(header: &str) -> Result<Vec<Part>, Broken> {
    if !WORD.is_match(header) {
        return Ok(vec![Part::Text(header.to_owned())]);
    }
    let words = split(header);
    let is_coded = |index: usize| words[index].coding.is_some();
    // White space between two such words does not count.
    let is_gap = |index: usize| {
        let text = &words[index].text;
        (1..words.len() - 1).contains(&index)
            && is_coded(index - 1)
            && is_coded(index + 1)
            && !text.is_empty()
            && text.chars().all(is_space)
    };
    let mut parts: Vec<(Vec<u8>, Option<String>)> = Vec::new();
    for (_, word) in words
        .iter()
        .enumerate()
        .filter(|(index, _)| !is_gap(*index))
    {
        let (bytes, charset) = match &word.coding {
            None => (raw_unicode(&word.text), None),
            Some((charset, true)) => (from_base64_word(&word.text)?, Some(charset)),
            Some((charset, false)) => (raw_unicode(&from_quoted_word(&word.text)), Some(charset)),
        };
        match parts.last_mut() {
            Some((last, of)) if of.as_ref() == charset => {
                if charset.is_none() {
                    last.push(b' ');
                }
                last.extend(bytes);
            }
            _ => parts.push((bytes, charset.cloned())),
        }
    }
    let part = |(bytes, charset)| Part::Bytes(bytes, charset);
    Ok(parts.into_iter().map(part).collect())
}

fn from_base64_word(text: &str) -> Result<Vec<u8>, Broken> {
    let mut bytes = raw_unicode(text);
    let pads = (4 - text.chars().count() % 4) % 4;
    bytes.extend(&b"==="[..pads]);
    from_base64(&bytes)
}

fn split(header: &str) -> Vec<Word> {
    let mut words = Vec::new();
    let push_plain = |words: &mut Vec<Word>, text: &str| {
        if !text.is_empty() {
            let text = text.to_owned();
            words.push(Word { text, coding: None });
        }
    };
    for line in lines(header) {
        let line = line.trim_start_matches(is_space);
        let mut place = 0;
        for found in WORD.captures_iter(line) {
            let whole = found.get_match();
            let (_, [charset, coding, text]) = found.extract();
            push_plain(&mut words, &line[place..whole.start()]);
            place = whole.end();
            let coding = Some((charset.to_lowercase(), coding.eq_ignore_ascii_case("b")));
            let text = text.to_owned();
            words.push(Word { text, coding });
        }
        push_plain(&mut words, &line[place..]);
    }
    words
}

#[cfg(test)]
mod tests {
    use super::{Broken, Part, decode};

    fn bytes(text: &str, charset: Option<&str>) -> Part {
        Part::Bytes(text.as_bytes().to_owned(), charset.map(str::to_owned))
    }

    #[test]
    fn words_are_found_in_a_header() {
        let plain = decode("Hello");
        assert_eq!(plain, Ok(vec![Part::Text("Hello".to_owned())]));
        let two = decode("Re: =?UTF-8?q?caf=C3=A9?= =?utf-8?B?IQ?=\r\n you");
        let two_parts = [
            bytes("Re: ", None),
            bytes("café!", Some("utf-8")),
            bytes("you", None),
        ];
        assert_eq!(two.as_deref(), Ok(&two_parts[..]));
        assert_eq!(decode("=?utf-8?b?YWJjY?="), Err(Broken::OneMore(5)));
    }
}
