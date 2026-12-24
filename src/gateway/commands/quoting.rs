//! The words of a command, as the module `shlex` of Python reads and writes them.

/// Why a command cannot be split. The texts are those of Python, because the person sees them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub(super) enum Problem {
    #[error("No closing quotation")]
    OpenQuote,
    #[error("No escaped character")]
    NothingAfterEscape,
}

pub(super) fn split(text: &str) -> Result<Vec<String>, Problem> {
    let mut words = Vec::new();
    // `Some` also for an empty word in quotes.
    let mut word: Option<String> = None;
    let mut letters = text.chars();
    while let Some(letter) = letters.next() {
        match letter {
            ' ' | '\t' | '\r' | '\n' => words.extend(word.take()),
            '\\' => {
                let next = letters.next().ok_or(Problem::NothingAfterEscape)?;
                word.get_or_insert_default().push(next);
            }
            '\'' | '"' => {
                let word = word.get_or_insert_default();
                loop {
                    match letters.next().ok_or(Problem::OpenQuote)? {
                        end if end == letter => break,
                        '\\' if letter == '"' => {
                            let next = letters.next().ok_or(Problem::NothingAfterEscape)?;
                            if !matches!(next, '\\' | '"') {
                                word.push('\\');
                            }
                            word.push(next);
                        }
                        inside => word.push(inside),
                    }
                }
            }
            letter => word.get_or_insert_default().push(letter),
        }
    }
    words.extend(word);
    Ok(words)
}

/// The word for a shell, as `shlex.quote` writes it.
pub(in crate::gateway) fn quote(word: &str) -> String {
    let is_plain = |sign: char| sign.is_ascii_alphanumeric() || "_@%+=:,./-".contains(sign);
    if !word.is_empty() && word.chars().all(is_plain) {
        return word.to_owned();
    }
    format!("'{}'", word.replace('\'', "'\"'\"'"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The results come from `shlex.split` of Python 3.14.
    #[test]
    fn words_are_split_as_in_python() {
        for (text, words) in [
            ("", vec![]),
            ("  a  b\tc\n", vec!["a", "b", "c"]),
            ("'a b' \"c \\\" d\" e\\ f", vec!["a b", "c \" d", "e f"]),
            ("x'' '' \"\"", vec!["x", "", ""]),
            ("\"a\\nb\\\\\" '\\n'", vec!["a\\nb\\", "\\n"]),
            ("a#b #c", vec!["a#b", "#c"]),
        ] {
            assert_eq!(split(text).unwrap(), words, "{text:?}");
        }
        assert_eq!(split("don't"), Err(Problem::OpenQuote));
        assert_eq!(split("\"a\\"), Err(Problem::NothingAfterEscape));
        assert_eq!(split("a\\"), Err(Problem::NothingAfterEscape));
    }

    #[test]
    fn a_word_is_written_as_in_python() {
        for (word, quoted) in [
            ("a/b-c.d", "a/b-c.d"),
            ("", "''"),
            ("a b", "'a b'"),
            ("don't", "'don'\"'\"'t'"),
            ("é", "'é'"),
        ] {
            assert_eq!(quote(word), quoted);
        }
    }
}
