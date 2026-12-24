//! The search patterns of Hermes, with the meaning that they have in Python.
//!
//! The text of a pattern stays as in Hermes. Python and Rust differ in some signs: `\s` has four more letters in
//! Python, `\w` has no combining marks there, `$` also fits before a line break at the end, and `[` in a set is a
//! plain letter. [`Pattern`] writes these signs in the form of Rust. All places in a text are bytes.

use std::{borrow::Cow, iter, ops::Range, sync::OnceLock};

use fancy_regex::{Regex, RegexBuilder};

/// A fit of a pattern with its groups.
pub type Captures<'t> = fancy_regex::Captures<'t, str>;

/// The most steps for one search. Python has no limit, and the patterns of Hermes stay far below this one.
const MOST_STEPS: usize = 50_000_000;

pub struct Pattern {
    source: Cow<'static, str>,
    flags: &'static str,
    anywhere: OnceLock<Regex>,
    at_start: OnceLock<Regex>,
    whole: OnceLock<Regex>,
}

impl Pattern {
    /// `flags` are the letters of Python: `i`, `m` and `s`.
    pub const fn new(source: &'static str, flags: &'static str) -> Self {
        Self::with(Cow::Borrowed(source), flags)
    }

    /// A pattern that Hermes puts together from parts.
    pub const fn built(source: String, flags: &'static str) -> Self {
        Self::with(Cow::Owned(source), flags)
    }

    const fn with(source: Cow<'static, str>, flags: &'static str) -> Self {
        Self {
            source,
            flags,
            anywhere: OnceLock::new(),
            at_start: OnceLock::new(),
            whole: OnceLock::new(),
        }
    }

    fn compile(&self, before: &str, after: &str) -> Regex {
        let flags = if self.flags.is_empty() {
            String::new()
        } else {
            format!("(?{})", self.flags)
        };
        let mut pattern = in_rust(&self.source, self.flags.contains('m'), false);
        if self.flags.contains('i') {
            pattern = with_turkish_i(&pattern);
        }
        let regex = RegexBuilder::new(&format!("{flags}{before}(?:{pattern}){after}"))
            .backtrack_limit(MOST_STEPS)
            .build();
        #[expect(
            clippy::panic,
            reason = "the patterns are a part of the program, and a test makes each one"
        )]
        match regex {
            Ok(regex) => regex,
            Err(error) => panic!("the pattern {} is wrong: {error}", self.source),
        }
    }

    fn anywhere(&self) -> &Regex {
        self.anywhere.get_or_init(|| self.compile("", ""))
    }

    /// The place of the first fit at or after `from`. Letters before `from` still count for a look behind.
    pub fn find_from(&self, text: &str, from: usize) -> Option<Range<usize>> {
        let found = self.anywhere().find_from_pos(text, from).ok()??;
        Some(found.range())
    }

    pub fn find(&self, text: &str) -> Option<Range<usize>> {
        self.find_from(text, 0)
    }

    pub fn is_in(&self, text: &str) -> bool {
        self.find(text).is_some()
    }

    /// `pattern.search(text, from)`.
    pub fn first_from<'t>(&self, text: &'t str, from: usize) -> Option<Captures<'t>> {
        self.anywhere().captures_from_pos(text, from).ok().flatten()
    }

    /// `pattern.match(text, at)`: the pattern begins exactly there.
    pub fn fits_at<'t>(&self, text: &'t str, at: usize) -> Option<Captures<'t>> {
        self.at_start
            .get_or_init(|| self.compile(r"\G", ""))
            .captures_from_pos(text, at)
            .ok()
            .flatten()
    }

    /// `pattern.fullmatch(text)`.
    pub fn fits<'t>(&self, text: &'t str) -> Option<Captures<'t>> {
        self.whole
            .get_or_init(|| self.compile(r"\A", r"\z"))
            .captures(text)
            .ok()
            .flatten()
    }

    /// `pattern.finditer(text)`.
    pub fn all<'t>(&self, text: &'t str) -> impl Iterator<Item = Captures<'t>> {
        self.anywhere().captures_iter(text).map_while(Result::ok)
    }

    /// `pattern.finditer(text, from)`. Letters before `from` still count for a look behind.
    pub fn all_from<'t>(&self, text: &'t str, from: usize) -> impl Iterator<Item = Captures<'t>> {
        let mut at = Some(from);
        iter::from_fn(move || {
            let found = self.anywhere().captures_from_pos(text, at?).ok()??;
            let place = place(&found);
            // After an empty fit, the search goes on behind the next letter.
            let next = || {
                let letter = text[place.end..].chars().next()?;
                Some(place.end + letter.len_utf8())
            };
            at = if place.is_empty() {
                next()
            } else {
                Some(place.end)
            };
            Some(found)
        })
    }

    /// `pattern.sub(new, text)`, where `new` gives the new text of each fit.
    pub fn replace<'t>(
        &self,
        text: &'t str,
        mut new: impl FnMut(&Captures<'t>) -> String,
    ) -> String {
        let (mut result, mut done) = (String::with_capacity(text.len()), 0);
        for found in self.all(text) {
            let place = place(&found);
            result += &text[done..place.start];
            result += &new(&found);
            done = place.end;
        }
        result + &text[done..]
    }

    /// `pattern.sub("", text)`.
    pub fn remove(&self, text: &str) -> String {
        self.replace(text, |_| String::new())
    }
}

/// The place of the whole fit.
pub fn place(found: &Captures<'_>) -> Range<usize> {
    found.get(0).map_or(0..0, |whole| whole.range())
}

/// The text of a group, or `None` when the group is not in the fit.
pub fn group<'t>(found: &Captures<'t>, number: usize) -> Option<&'t str> {
    found.get(number).map(|group| group.as_str())
}

/// `re.escape(text)`.
pub fn escape(text: &str) -> String {
    fancy_regex::escape(text).into_owned()
}

/// A pattern of Python in the form of Rust. `has_lines` is the flag `MULTILINE`, `is_ascii` is the flag `ASCII`.
pub fn in_rust(source: &str, has_lines: bool, is_ascii: bool) -> String {
    let (space, word, digit) = if is_ascii {
        (r" \t\n\r\x0b\x0c", "a-zA-Z0-9_", "0-9")
    } else {
        (r"\s\x1c-\x1f", r"\p{L}\p{N}_", r"\d")
    };
    let mut result = String::with_capacity(source.len() + 16);
    let mut letters = source.chars().peekable();
    let mut is_set = false;
    while let Some(letter) = letters.next() {
        match letter {
            '\\' => match letters.next() {
                Some('Z') => result += r"\z",
                Some('s') if is_set => result += space,
                Some('s') => result.extend(["[", space, "]"]),
                Some('S') => result.extend(["[^", space, "]"]),
                Some('w') if is_set => result += word,
                Some('w') => result.extend(["[", word, "]"]),
                Some('W') => result.extend(["[^", word, "]"]),
                Some('d') if is_set => result += digit,
                Some('d') => result.extend(["[", digit, "]"]),
                Some('D') => result.extend(["[^", digit, "]"]),
                Some('b') if is_ascii && !is_set => result += r"(?-u:\b)",
                Some('u') if is_half(letters.clone()) => {
                    // A text in Rust never has half of a pair of surrogates, so no letter fits. A range of them is one.
                    let skipped = if is_half_end(letters.clone().skip(4)) {
                        11
                    } else {
                        4
                    };
                    letters.nth(skipped - 1);
                    result += r"\P{any}";
                }
                Some(first @ '0'..='7') => {
                    // The number of a letter, or outside of a set also the one of a group.
                    let mut number = first.to_string();
                    while number.len() < 3
                        && let Some(digit) = letters.next_if(|digit| matches!(digit, '0'..='7'))
                    {
                        number.push(digit);
                    }
                    let code = u32::from_str_radix(&number, 8).unwrap_or_default();
                    if is_set || first == '0' || number.len() == 3 {
                        result += &format!(r"\x{{{code:x}}}");
                    } else {
                        result.extend(["\\", &number]);
                    }
                }
                Some(next) => result.extend(['\\', next]),
                None => result += r"\\",
            },
            '[' if !is_set => {
                is_set = true;
                result.push('[');
                if letters.next_if_eq(&'^').is_some() {
                    result.push('^');
                }
                // A `]` at the start is a letter of the set.
                if letters.next_if_eq(&']').is_some() {
                    result += r"\]";
                }
            }
            ']' if is_set => {
                is_set = false;
                result.push(']');
            }
            '[' | '&' | '~' if is_set => result.extend(['\\', letter]),
            '$' if !is_set && !has_lines => result += r"(?=\n?\z)",
            _ => result.push(letter),
        }
    }
    result
}

/// Whether the next four letters are the number of half of a pair, such as `d800`.
fn is_half(letters: impl Iterator<Item = char>) -> bool {
    let number: String = letters.take(4).collect();
    u32::from_str_radix(&number, 16).is_ok_and(|number| (0xd800..=0xdfff).contains(&number))
}

/// The same for the rest of a range, such as `-\udfff`.
fn is_half_end(mut letters: impl Iterator<Item = char>) -> bool {
    letters.by_ref().take(3).eq(r"-\u".chars()) && is_half(letters)
}

/// In a search without upper and lower case, Python takes `İ` and `ı` for an `i` too, and Rust does not.
fn with_turkish_i(pattern: &str) -> String {
    const MORE: &str = "İı";
    let is_i = |letter: char| letter.eq_ignore_ascii_case(&'i');
    let mut result = String::with_capacity(pattern.len() + 16);
    let mut letters = pattern.chars().peekable();
    let mut is_set = false;
    while let Some(letter) = letters.next() {
        result.push(letter);
        match letter {
            '\\' => result.extend(letters.next()),
            '[' if !is_set => is_set = true,
            ']' if is_set => is_set = false,
            // The name of a group and the flags of a group are no letters of the text.
            '(' if !is_set && letters.next_if_eq(&'?').is_some() => {
                result.push('?');
                if letters.next_if_eq(&'P').is_some() {
                    result.push('P');
                    let mut is_name = true;
                    while let Some(letter) = letters.next_if(|_| is_name) {
                        is_name = !matches!(letter, '>' | ')');
                        result.push(letter);
                    }
                } else {
                    while let Some(flag) = letters.next_if(char::is_ascii_alphabetic) {
                        result.push(flag);
                    }
                }
            }
            _ if is_set => {
                let mut last = letter;
                if letters.next_if_eq(&'-').is_some() {
                    result.push('-');
                    if let Some(end) = letters.next_if(|&end| end != ']') {
                        result.push(end);
                        last = end;
                        if end == '\\' {
                            result.extend(letters.next());
                        }
                    }
                }
                if ['i', 'I'].iter().any(|i| (letter..=last).contains(i)) {
                    result += MORE;
                }
            }
            _ if is_i(letter) => {
                result.pop();
                result.extend(["[i", MORE, "]"]);
            }
            _ => {}
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_of_a_pair_fits_no_letter() {
        let finds = |pattern: &'static str, text: &str| Pattern::new(pattern, "").find(text);
        assert_eq!(finds(r"[\ud800-\udfff]", "a😀"), None);
        assert_eq!(finds(r"[\ud800-\udfffb]", "ab"), Some(1..2));
        assert_eq!(finds(r"[^\ud800-\udfff]", "a"), Some(0..1));
        assert_eq!(finds(r"a|\ud800", "ba"), Some(1..2));
        assert_eq!(finds(r"\u0061", "ba"), Some(1..2));
    }

    #[test]
    fn a_search_without_case_takes_the_turkish_letters_too() {
        let finds = |pattern: &'static str, text: &str| Pattern::new(pattern, "i").find(text);
        assert_eq!(finds("cookie", "COOKİE"), Some(0..7));
        assert_eq!(finds("[a-z]+", "xıy"), Some(0..4));
        assert_eq!(finds("[^h-j]", "İ"), None);
        assert_eq!(finds("(?P<id>i)(?P=id)", "ıı"), Some(0..4));
        assert_eq!(finds("[_-]i", "-I"), Some(0..2));
    }

    /// The results come from `re` of Python with the same patterns.
    #[test]
    fn a_pattern_has_the_meaning_of_python() {
        let finds = |pattern: &'static str, text: &str| Pattern::new(pattern, "").find(text);
        assert_eq!(finds(r"a\sb", "a\u{1c}b"), Some(0..3));
        assert_eq!(finds(r"[^\S\n]+", "a \u{1d}\n"), Some(1..3));
        assert_eq!(finds(r"\w+", "e\u{301}"), Some(0..1));
        assert_eq!(finds(r"[\041-\071\073-\176]*:", " a;b: c"), Some(3..5));
        assert_eq!(finds(r"(a)\1\101", "aaA"), Some(0..3));
        assert_eq!(finds(r"a$", "a\n"), Some(0..1));
        assert_eq!(finds(r"a$", "a\n\n"), None);
        assert_eq!(finds(r"a\Z", "a\n"), None);
        assert_eq!(finds(r"[[a&]+", "x[a&"), Some(1..4));
        assert_eq!(finds(r"(?<![a-z])b", "ab b"), Some(3..4));
        assert_eq!(Pattern::new("^b", "m").find("a\nb"), Some(2..3));
    }

    #[test]
    fn a_pattern_can_begin_at_a_place_or_take_all_of_the_text() {
        let pattern = Pattern::new(r"(?<=a)b|bc", "");
        assert!(pattern.fits_at("ab", 1).is_some());
        assert!(pattern.fits_at("abc", 0).is_none());
        assert!(pattern.fits("bc").is_some());
        assert!(pattern.fits("bcd").is_none());
        assert_eq!(pattern.replace("ab bc", |_| "-".to_owned()), "a- -");
    }
}
