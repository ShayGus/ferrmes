//! Small Python compatibility helpers for settings diagnostics and text trimming.

use std::{fmt, io, path::Path, str::Utf8Error};

use ferrmes_types::str_repr;
use serde_json::Value;

/// `ch.isspace()`. Unlike Rust, Python counts the four ASCII separators as whitespace.
pub(crate) fn is_whitespace(ch: char) -> bool {
    ch.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&ch)
}

/// `text.strip()`.
pub(crate) fn strip(text: &str) -> &str {
    text.trim_matches(is_whitespace)
}

/// `text.lstrip()`.
pub(crate) fn strip_start(text: &str) -> &str {
    text.trim_start_matches(is_whitespace)
}

/// `os.strerror(number)`.
#[must_use]
pub fn os_error_text(number: i32) -> String {
    let text = io::Error::from_raw_os_error(number).to_string();
    let end = format!(" (os error {number})");
    text.strip_suffix(&end).unwrap_or(&text).to_owned()
}

/// `str(OSError(number, os.strerror(number)))`.
#[must_use]
pub fn os_error(number: i32) -> String {
    format!("[Errno {number}] {}", os_error_text(number))
}

/// The class of the error that Python raises for `error`.
#[must_use]
pub fn os_error_class(error: &io::Error) -> &'static str {
    match error.kind() {
        io::ErrorKind::PermissionDenied => "PermissionError",
        io::ErrorKind::IsADirectory => "IsADirectoryError",
        io::ErrorKind::NotADirectory => "NotADirectoryError",
        _ => "OSError",
    }
}

/// Why nobody can use a file with settings, as the error that Python raises for it.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{text}")]
pub struct SettingsError {
    /// The class of the error, such as `ParserError`.
    pub class: &'static str,
    pub text: String,
}

impl SettingsError {
    #[must_use]
    pub fn new(class: &'static str, text: impl Into<String>) -> Self {
        Self {
            class,
            text: text.into(),
        }
    }
}

/// Formats an I/O error the way Python formats `OSError(errno, strerror, filename)`.
pub struct PythonError<'a>(pub &'a io::Error, pub &'a Path);

impl fmt::Display for PythonError<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(number) = self.0.raw_os_error() {
            write!(
                f,
                "{}: {}",
                os_error(number),
                str_repr(&*self.1.to_string_lossy())
            )
        } else {
            self.0.fmt(f)
        }
    }
}

/// The text of a Python `UnicodeDecodeError`.
#[must_use]
pub fn utf8_error(bytes: &[u8], error: Utf8Error) -> String {
    let start = error.valid_up_to();
    let end = error
        .error_len()
        .map_or(bytes.len(), |length| start + length);
    let place = match &bytes[start..end] {
        [byte] => format!("byte 0x{byte:02x} in position {start}"),
        _ => format!("bytes in position {start}-{}", end - 1),
    };
    let reason = match (error.error_len(), bytes[start]) {
        (None, _) => "unexpected end of data",
        (Some(_), 0x80..0xc2 | 0xf5..) => "invalid start byte",
        (Some(_), _) => "invalid continuation byte",
    };
    format!("'utf-8' codec can't decode {place}: {reason}")
}

/// `type(value).__name__` for JSON values.
pub(crate) fn json_type(value: &Value) -> &'static str {
    match value {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(number) if number.is_f64() => "float",
        Value::Number(_) => "int",
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(_) => "dict",
    }
}
