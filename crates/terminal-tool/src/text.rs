//! Text rules of Python that the terminal tool needs: `shlex` and the parts of `str` and `re` that differ from Rust.

use std::sync::OnceLock;

use regex::Regex;

/// A pattern of Python. Its `\s` also has the four separators from U+001C.
#[derive(Debug)]
pub(crate) struct Pattern {
    text: &'static str,
    regex: OnceLock<Option<Regex>>,
}

impl Pattern {
    pub(crate) const fn new(text: &'static str) -> Self {
        Self {
            text,
            regex: OnceLock::new(),
        }
    }

    pub(crate) fn get(&self) -> Option<&Regex> {
        self.regex
            .get_or_init(|| Regex::new(&self.text.replace(r"\s", r"[\s\x1c-\x1f]")).ok())
            .as_ref()
    }

    pub(crate) fn is_match(&self, text: &str) -> bool {
        self.get().is_some_and(|regex| regex.is_match(text))
    }

    /// The text with each match replaced (`re.sub`).
    pub(crate) fn replace_all(&self, text: &str, by: &str) -> String {
        self.get().map_or_else(
            || text.to_owned(),
            |regex| regex.replace_all(text, by).into_owned(),
        )
    }
}

/// `shlex.quote`: the text as one word of a shell.
pub(crate) fn quote(text: &str) -> String {
    let is_safe = |letter: char| letter.is_ascii_alphanumeric() || "_@%+=:,./-".contains(letter);
    if text.is_empty() {
        "''".to_owned()
    } else if text.chars().all(is_safe) {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', "'\"'\"'"))
    }
}

/// `str.isspace` for one character. Python also counts the four separators from U+001C.
pub(crate) fn is_python_space(letter: char) -> bool {
    letter.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&letter)
}

/// `str.strip()`.
pub(crate) fn python_strip(text: &str) -> &str {
    text.trim_matches(is_python_space)
}

/// `text.split()`.
pub(crate) fn python_words(text: &str) -> impl Iterator<Item = &str> {
    text.split(is_python_space).filter(|word| !word.is_empty())
}

/// The words of a command line, or the reason why the line cannot be split.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SplitError {
    /// "No closing quotation" of Python.
    OpenQuote,
    /// "No escaped character" of Python.
    LoneEscape,
}

/// What `shlex.split` does with the quotes and the backslashes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Quotes {
    /// As a shell does it (`posix=True`).
    Removed,
    /// They stay in the words, so a path of Windows stays whole (`posix=False`).
    Kept,
}

/// `shlex.split(text)`.
pub(crate) fn split_words(text: &str, quotes: Quotes) -> Result<Vec<String>, SplitError> {
    match quotes {
        Quotes::Removed => split_as_shell(text),
        Quotes::Kept => split_with_quotes(text),
    }
}

/// `shlex.shlex(text, posix=True, punctuation_chars=punctuation)` with `whitespace_split=True`.
pub(crate) fn shlex_tokens(
    text: &str,
    punctuation: &str,
    comments: bool,
) -> Result<Vec<String>, SplitError> {
    let mut tokens = Vec::new();
    let mut word: Option<String> = None;
    let mut punct = String::new();
    let mut chars = text.chars().peekable();
    let flush_punct = |tokens: &mut Vec<String>, punct: &mut String| {
        if !punct.is_empty() {
            tokens.push(std::mem::take(punct));
        }
    };
    while let Some(ch) = chars.next() {
        if is_gap(ch) {
            flush_punct(&mut tokens, &mut punct);
            tokens.extend(word.take());
            continue;
        }
        if comments && ch == '#' && word.is_none() && punct.is_empty() {
            for next in chars.by_ref() {
                if next == '\n' {
                    break;
                }
            }
            continue;
        }
        if punctuation.contains(ch) {
            tokens.extend(word.take());
            punct.push(ch);
            continue;
        }
        flush_punct(&mut tokens, &mut punct);
        match ch {
            '\\' => {
                let escaped = chars.next().ok_or(SplitError::LoneEscape)?;
                word.get_or_insert_default().push(escaped);
            }
            '\'' => {
                let target = word.get_or_insert_default();
                loop {
                    match chars.next().ok_or(SplitError::OpenQuote)? {
                        '\'' => break,
                        inside => target.push(inside),
                    }
                }
            }
            '"' => {
                let target = word.get_or_insert_default();
                loop {
                    match chars.next().ok_or(SplitError::OpenQuote)? {
                        '"' => break,
                        '\\' => {
                            let escaped = chars.next().ok_or(SplitError::LoneEscape)?;
                            if !matches!(escaped, '"' | '\\') {
                                target.push('\\');
                            }
                            target.push(escaped);
                        }
                        inside => target.push(inside),
                    }
                }
            }
            plain => word.get_or_insert_default().push(plain),
        }
    }
    flush_punct(&mut tokens, &mut punct);
    tokens.extend(word);
    Ok(tokens)
}

fn is_gap(letter: char) -> bool {
    matches!(letter, ' ' | '\t' | '\r' | '\n')
}

/// A quote ends a word only when it also starts it.
fn split_with_quotes(text: &str) -> Result<Vec<String>, SplitError> {
    let mut words = Vec::new();
    let mut rest = text.trim_start_matches(is_gap);
    while let Some(first) = rest.chars().next() {
        let end = if matches!(first, '\'' | '"') {
            2 + rest[1..].find(first).ok_or(SplitError::OpenQuote)?
        } else {
            rest.find(is_gap).unwrap_or(rest.len())
        };
        words.push(rest[..end].to_owned());
        rest = rest[end..].trim_start_matches(is_gap);
    }
    Ok(words)
}

/// The `shlex` crate starts a comment at `#`, drops a backslash before a new line and knows more escapes inside double
/// quotes, so the same line would give other words.
fn split_as_shell(text: &str) -> Result<Vec<String>, SplitError> {
    let mut words = Vec::new();
    // A quoted empty text is a word too, so "no word yet" needs its own state.
    let mut word: Option<String> = None;
    let mut letters = text.chars();
    while let Some(letter) = letters.next() {
        match letter {
            gap if is_gap(gap) => words.extend(word.take()),
            '\\' => {
                let escaped = letters.next().ok_or(SplitError::LoneEscape)?;
                word.get_or_insert_default().push(escaped);
            }
            '\'' => {
                let word = word.get_or_insert_default();
                loop {
                    match letters.next().ok_or(SplitError::OpenQuote)? {
                        '\'' => break,
                        inside => word.push(inside),
                    }
                }
            }
            '"' => {
                let word = word.get_or_insert_default();
                loop {
                    match letters.next().ok_or(SplitError::OpenQuote)? {
                        '"' => break,
                        '\\' => {
                            let escaped = letters.next().ok_or(SplitError::LoneEscape)?;
                            if !matches!(escaped, '"' | '\\') {
                                word.push('\\');
                            }
                            word.push(escaped);
                        }
                        inside => word.push(inside),
                    }
                }
            }
            plain => word.get_or_insert_default().push(plain),
        }
    }
    words.extend(word);
    Ok(words)
}
