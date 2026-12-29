//! Python-compatible `fnmatch.fnmatchcase`, `shlex` tokenization, and `shlex.quote`/`shlex.join`.
//!
//! Matches Python 3.14 standard library behavior used by Hermes Agent v1.0.8 (`approval/`).

/// Match `name` against shell-style wildcard `pattern` (case-sensitive), matching Python's
/// `fnmatch.fnmatchcase(name, pattern)`.
///
/// Supports `*`, `?`, and `[seq]` / `[!seq]` character classes (with literal `/` matched by `*`).
#[must_use]
pub fn fnmatchcase(name: &str, pattern: &str) -> bool {
    let n: Vec<char> = name.chars().collect();
    let p: Vec<char> = pattern.chars().collect();
    fnmatch_slice(&n, &p)
}

fn fnmatch_slice(name: &[char], pat: &[char]) -> bool {
    let mut ni = 0usize;
    let mut pi = 0usize;
    let mut star_pat: Option<usize> = None;
    let mut star_name = 0usize;

    while ni < name.len() {
        if pi < pat.len() {
            match pat[pi] {
                '*' => {
                    while pi < pat.len() && pat[pi] == '*' {
                        pi += 1;
                    }
                    star_pat = Some(pi);
                    star_name = ni;
                    continue;
                }
                '?' => {
                    ni += 1;
                    pi += 1;
                    continue;
                }
                '[' => {
                    if let Some((matched, next_pi)) = match_char_class(name[ni], pat, pi) {
                        if matched {
                            ni += 1;
                            pi = next_pi;
                            continue;
                        }
                    } else if name[ni] == '[' {
                        ni += 1;
                        pi += 1;
                        continue;
                    }
                }
                ch if ch == name[ni] => {
                    ni += 1;
                    pi += 1;
                    continue;
                }
                _ => {}
            }
        }
        if let Some(sp) = star_pat {
            star_name += 1;
            ni = star_name;
            pi = sp;
        } else {
            return false;
        }
    }

    while pi < pat.len() && pat[pi] == '*' {
        pi += 1;
    }
    pi == pat.len()
}

/// Match Python `fnmatch` `[...]` class starting at `pat[start] == '['`.
/// Returns `None` if there is no closing `]` (Python treats an unclosed `[` as literal `[`).
fn match_char_class(ch: char, pat: &[char], start: usize) -> Option<(bool, usize)> {
    let mut j = start + 1;
    if j < pat.len() && pat[j] == '!' {
        j += 1;
    }
    if j < pat.len() && pat[j] == ']' {
        j += 1;
    }
    while j < pat.len() && pat[j] != ']' {
        j += 1;
    }
    if j >= pat.len() {
        return None;
    }
    let mut i = start + 1;
    let negate = i < j && pat[i] == '!';
    if negate {
        i += 1;
    }
    let mut matched = false;
    while i < j {
        if i + 2 < j && pat[i + 1] == '-' {
            let lo = pat[i];
            let hi = pat[i + 2];
            if lo <= ch && ch <= hi {
                matched = true;
            }
            i += 3;
        } else {
            if pat[i] == ch {
                matched = true;
            }
            i += 1;
        }
    }
    let ok = if negate { !matched } else { matched };
    Some((ok, j + 1))
}

/// Where `shlex` is between two signs.
#[derive(Clone, Copy)]
enum LexerState {
    Space,
    Word,
    Punctuation,
    Quote(char),
    /// After a backslash. The sign is the quote around it, if there is one.
    Escape(Option<char>),
    End,
}

/// `shlex.shlex(text, posix=True)` of Python 3.14 with `whitespace_split`.
struct Lexer<'a> {
    rest: std::str::Chars<'a>,
    /// The sign that ended the last word and starts the next one.
    pushed: Option<char>,
    state: LexerState,
    punctuation: &'a str,
    comment: Option<char>,
}

/// A quote that never ends, or a backslash at the end.
struct Unclosed;

impl Lexer<'_> {
    fn skip_line(&mut self) {
        self.rest.find(|&ch| ch == '\n');
    }

    fn token(&mut self) -> Result<Option<String>, Unclosed> {
        let is_space = |ch| matches!(ch, ' ' | '\t' | '\r' | '\n');
        let mut token = String::new();
        let mut quoted = false;
        loop {
            let next = self.pushed.take().or_else(|| self.rest.next());
            match (self.state, next) {
                (LexerState::End, _) => return Ok(None),
                (LexerState::Quote(_) | LexerState::Escape(_), None) => return Err(Unclosed),
                (_, None) => {
                    self.state = LexerState::End;
                    break;
                }
                (LexerState::Space, Some(ch)) if is_space(ch) => {}
                (LexerState::Space, Some(ch)) if self.comment == Some(ch) => self.skip_line(),
                (LexerState::Space, Some('\\')) => self.state = LexerState::Escape(None),
                (LexerState::Space, Some(ch @ ('\'' | '"'))) => self.state = LexerState::Quote(ch),
                (LexerState::Space, Some(ch)) => {
                    token.push(ch);
                    self.state = if self.punctuation.contains(ch) {
                        LexerState::Punctuation
                    } else {
                        LexerState::Word
                    };
                }
                (LexerState::Quote(quote), Some(ch)) => {
                    quoted = true;
                    if ch == quote {
                        self.state = LexerState::Word;
                    } else if ch == '\\' && quote == '"' {
                        self.state = LexerState::Escape(Some(quote));
                    } else {
                        token.push(ch);
                    }
                }
                (LexerState::Escape(quote), Some(ch)) => {
                    if quote.is_some_and(|quote| ch != '\\' && ch != quote) {
                        token.push('\\');
                    }
                    token.push(ch);
                    self.state = quote.map_or(LexerState::Word, LexerState::Quote);
                }
                (LexerState::Word | LexerState::Punctuation, Some(ch))
                    if is_space(ch) || self.comment == Some(ch) =>
                {
                    if !is_space(ch) {
                        self.skip_line();
                    }
                    self.state = LexerState::Space;
                    if quoted || !token.is_empty() {
                        break;
                    }
                }
                (LexerState::Punctuation, Some(ch)) if self.punctuation.contains(ch) => {
                    token.push(ch);
                }
                (LexerState::Word, Some(ch @ ('\'' | '"'))) => self.state = LexerState::Quote(ch),
                (LexerState::Word, Some('\\')) => self.state = LexerState::Escape(None),
                (LexerState::Word, Some(ch)) if !self.punctuation.contains(ch) => token.push(ch),
                (LexerState::Word | LexerState::Punctuation, Some(ch)) => {
                    self.pushed = Some(ch);
                    self.state = LexerState::Space;
                    if quoted || !token.is_empty() {
                        break;
                    }
                }
            }
        }
        Ok(Some(token).filter(|token| quoted || !token.is_empty()))
    }
}

/// POSIX shell tokenizer matching Python `shlex.shlex(text, posix=True, punctuation_chars=...)`
/// with `whitespace_split = True` and an optional comment character.
///
/// Returns `None` where Python raises `ValueError`.
#[must_use]
pub fn shlex_split(
    input: &str,
    punctuation_chars: &str,
    comment_char: Option<char>,
) -> Option<Vec<String>> {
    let mut lexer = Lexer {
        rest: input.chars(),
        pushed: None,
        state: LexerState::Space,
        punctuation: punctuation_chars,
        comment: comment_char,
    };
    std::iter::from_fn(|| lexer.token().transpose())
        .collect::<Result<_, _>>()
        .ok()
}

/// `shlex.split(s)` of Python: a `#` starts no comment.
#[must_use]
pub fn shlex_split_posix(input: &str) -> Option<Vec<String>> {
    shlex_split(input, "", None)
}

/// Shell-quote one argument matching Python `shlex.quote(s)`.
#[must_use]
pub fn shlex_quote(s: &str) -> String {
    if s.is_empty() {
        return "''".to_owned();
    }
    if s.bytes().all(|b| {
        b.is_ascii_alphanumeric()
            || matches!(
                b,
                b'_' | b'@' | b'%' | b'+' | b'=' | b':' | b',' | b'.' | b'/' | b'-'
            )
    }) {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    for ch in s.chars() {
        if ch == '\'' {
            out.push_str("'\"'\"'");
        } else {
            out.push(ch);
        }
    }
    out.push('\'');
    out
}

/// Shell-join arguments matching Python `shlex.join(split_command)`.
#[must_use]
pub fn shlex_join<S: AsRef<str>>(args: &[S]) -> String {
    args.iter()
        .map(|a| shlex_quote(a.as_ref()))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fnmatchcase_matches_python_rules() {
        assert!(fnmatchcase("git push --force origin", "git push --force*"));
        assert!(!fnmatchcase("GIT push", "git *"));
        assert!(fnmatchcase("a/b/c", "a*c"));
        assert!(fnmatchcase("-v", "-?"));
        assert!(fnmatchcase("-v", "-[v]"));
        assert!(!fnmatchcase("-v", "-[!v]"));
        assert!(fnmatchcase("[abc", "[abc"));
        assert!(fnmatchcase("]", "[]a]"));
    }

    #[test]
    fn shlex_handles_quotes_escapes_and_punctuation() {
        assert_eq!(
            shlex_split("echo 'a b' \"c\\\"d\" >out", "<>", None),
            Some(vec![
                "echo".to_owned(),
                "a b".to_owned(),
                "c\"d".to_owned(),
                ">".to_owned(),
                "out".to_owned(),
            ])
        );
        assert_eq!(shlex_split("echo 'unterminated", "", Some('#')), None);
        assert_eq!(shlex_split("echo trailing\\", "", Some('#')), None);
        assert_eq!(
            shlex_split_posix("echo a # comment\nb"),
            Some(
                ["echo", "a", "#", "comment", "b"]
                    .map(str::to_owned)
                    .to_vec()
            )
        );
    }
}
