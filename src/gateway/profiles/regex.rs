//! The regular expressions that people write into their settings, for the `re` module of Python.

use fancy_regex::Regex;

/// Whether the pattern is somewhere in the text, as `re.search`.
///
/// `None` means that this pattern is wrong, or that Rust does not know a part of it.
pub(super) fn search(pattern: &str, text: &str) -> Option<bool> {
    Regex::new(&translate(pattern)?).ok()?.is_match(text).ok()
}

/// The same pattern in the syntax of `fancy_regex`.
fn translate(pattern: &str) -> Option<String> {
    let mut to = String::with_capacity(pattern.len());
    let mut rest = pattern.chars().peekable();
    // In a class such as `[a-z]`: how many signs it has so far.
    let mut class: Option<usize> = None;
    // With this flag, `$` is the end of each line, as in Rust.
    let has_lines = pattern.starts_with("(?m)");
    if !has_lines && has_flag(pattern, 'm') {
        return None;
    }
    while let Some(letter) = rest.next() {
        match (letter, &mut class) {
            ('\\', _) => {
                let next = rest.next()?;
                match next {
                    'Z' if class.is_none() => to.push_str("\\z"),
                    // Python does not have these, but Rust does.
                    'z' | 'h' | 'H' | 'R' | 'K' | 'G' | 'X' | 'p' | 'P' | 'e' | 'k' | 'g' => {
                        return None;
                    }
                    _ => to.extend(['\\', next]),
                }
                if let Some(count) = &mut class {
                    *count += 1;
                }
            }
            (']', Some(count)) if *count > 0 => {
                to.push(']');
                class = None;
            }
            ('^', Some(0)) if to.ends_with('[') => to.push('^'),
            (letter, Some(count)) => {
                // Rust has classes in classes, and signs for the parts that two classes share.
                if matches!(letter, '[' | ']' | '&' | '~') {
                    to.push('\\');
                }
                to.push(letter);
                *count += 1;
            }
            ('[', None) => {
                to.push('[');
                class = Some(0);
            }
            // The end of the text, or the place before a last line break.
            ('$', None) if !has_lines => to.push_str("(?=\\n?\\z)"),
            ('(', None) => {
                to.push('(');
                if rest.next_if_eq(&'?').is_some() {
                    to.push('?');
                    if rest.next_if_eq(&'P').is_some() {
                        match rest.next()? {
                            '<' => to.push_str("P<"),
                            '=' => {
                                to.truncate(to.len() - 2);
                                let name: String =
                                    rest.by_ref().take_while(|letter| *letter != ')').collect();
                                to.extend(["\\k<", &name, ">"]);
                            }
                            _ => return None,
                        }
                    }
                }
            }
            (letter, None) => to.push(letter),
        }
    }
    Some(to)
}

/// Whether a group such as `(?im)` or `(?m:…)` has this flag.
fn has_flag(pattern: &str, flag: char) -> bool {
    pattern.split("(?").skip(1).any(|group| {
        group
            .chars()
            .take_while(char::is_ascii_lowercase)
            .any(|letter| letter == flag)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The results come from `re.search` with the same values.
    #[test]
    fn patterns_mean_the_same_as_in_python() {
        for (pattern, text, is_found) in [
            ("^main$", "main\n", true),
            (r"^main\Z", "main\n", false),
            ("a$", "a\nb", false),
            ("(?m)a$", "a\nb", true),
            ("(?i)FIX", "a fix", true),
            (r"(?P<x>a)-(?P=x)", "a-a", true),
            (r"(a)-\1", "a-b", false),
            ("(?<!no )bug", "no bug", false),
            ("[[a]", "[", true),
            ("[]a]", "]", true),
            ("[^]a]b", "]b", false),
            ("[a&&b]", "&", true),
            ("[~~]", "~", true),
            (r"\bfix\b", "a fix!", true),
            ("a{,2}b{", "aab{", true),
            (r"\d+", "٣", true),
            ("(?:a|b)+?c", "abc", true),
            (r"[\]\\]", "\\", true),
        ] {
            assert_eq!(search(pattern, text), Some(is_found), "{pattern}");
        }
    }

    #[test]
    fn a_pattern_that_is_not_known_is_never_guessed() {
        for pattern in ["(", "a**", r"\p{L}", r"a\z", "(?a)a", "x(?m:a$)", "a\\"] {
            assert_eq!(search(pattern, "a"), None, "{pattern}");
        }
    }
}
