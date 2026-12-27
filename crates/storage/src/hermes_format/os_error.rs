use std::{fmt::Write as _, io, path::Path};

use super::{path::path_text, repr::str_repr};

/// The text that Python has for an error of the system. `names` are the files that the call got.
#[must_use]
pub fn os_error(error: &io::Error, names: &[&Path]) -> String {
    let text = error.to_string();
    let Some(number) = error.raw_os_error() else {
        return text;
    };
    let reason = text
        .strip_suffix(&format!(" (os error {number})"))
        .unwrap_or(&text);
    let mut text = format!("[Errno {number}] {reason}");
    for (place, name) in names.iter().enumerate() {
        let before = if place == 0 { ":" } else { " ->" };
        let name = str_repr(&path_text(name));
        let written = write!(text, "{before} {name}");
        debug_assert!(written.is_ok(), "a String takes each text");
    }
    text
}

/// [`os_error`] for `map_err`.
pub(crate) fn os_error_with<'a>(names: &'a [&'a Path]) -> impl Fn(io::Error) -> String + 'a {
    move |error| os_error(&error, names)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The texts come from Python 3.14.
    #[test]
    fn an_error_of_the_system_has_the_text_of_python() {
        let error = io::Error::from_raw_os_error(2);
        let (one, two) = (Path::new("/a"), Path::new("/b's"));
        for (names, text) in [
            (vec![], "[Errno 2] No such file or directory"),
            (vec![one], "[Errno 2] No such file or directory: '/a'"),
            (
                vec![one, two],
                r#"[Errno 2] No such file or directory: '/a' -> "/b's""#,
            ),
        ] {
            assert_eq!(os_error(&error, &names), text);
        }
        assert_eq!(os_error(&io::Error::other("short"), &[one]), "short");
    }
}
