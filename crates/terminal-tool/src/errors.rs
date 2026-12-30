//! Errors in the words of Python. The model reads them in an answer.

use std::error::Error;
use std::ffi::OsString;
use std::fmt;
use std::io;
use std::os::unix::ffi::OsStringExt as _;
use std::path::Path;

use ferrmes_types::python_text::{encode, encode_error};
use ferrmes_types::str_repr;

/// An exception that no kind of [`io::Error`] stands for.
#[derive(Debug)]
struct Exception {
    class: &'static str,
    text: String,
    /// The traceback of the exception that led to this one.
    before: Option<String>,
}

impl fmt::Display for Exception {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.text)
    }
}

impl Error for Exception {}

fn exception(class: &'static str, text: impl Into<String>) -> io::Error {
    io::Error::other(Exception {
        class,
        text: text.into(),
        before: None,
    })
}

pub(crate) fn runtime_error(text: &str) -> io::Error {
    exception("RuntimeError", text)
}

pub(crate) fn type_error(text: &str) -> io::Error {
    exception("TypeError", text)
}

pub(crate) fn value_error(text: &str) -> io::Error {
    exception("ValueError", text)
}

/// The text of a script as an argument of a program. The error is the one of Python for half of a surrogate pair: only
/// the halves that stand for a byte have a form that a program can get.
pub(crate) fn to_argument(text: &str) -> io::Result<OsString> {
    match encode_error(text) {
        Some(error) => Err(exception("UnicodeEncodeError", error)),
        None => Ok(OsString::from_vec(encode(text))),
    }
}

/// Python shows only the key.
pub(crate) fn key_error(key: &str) -> io::Error {
    exception("KeyError", str_repr(key))
}

/// The error of `value[:200]` for a `dict`.
pub(crate) fn no_slice_of_map() -> io::Error {
    exception("KeyError", "slice(None, 200, None)")
}

/// The error for a setting whose text is no whole number.
pub(crate) fn no_whole_number(text: &str, value: &str) -> io::Error {
    let first = format!(
        "invalid literal for int() with base 10: {}",
        str_repr(value)
    );
    io::Error::other(Exception {
        class: "ValueError",
        text: text.to_owned(),
        before: Some(traceback(&value_error(&first))),
    })
}

fn own(error: &io::Error) -> Option<&Exception> {
    error.get_ref()?.downcast_ref()
}

/// The traceback without the lines about Python files, because there are none.
pub(crate) fn traceback(error: &io::Error) -> String {
    let before = own(error).and_then(|error| error.before.as_deref());
    let before = before.map_or_default(|before| {
        format!("{before}\nDuring handling of the above exception, another exception occurred:\n\n")
    });
    format!(
        "{before}Traceback (most recent call last):\n{}: {error}\n",
        class_of(error)
    )
}

/// The class of the exception in Python.
pub(crate) fn class_of(error: &io::Error) -> &'static str {
    if let Some(Exception { class, .. }) = own(error) {
        return class;
    }
    match error.kind() {
        io::ErrorKind::NotFound => "FileNotFoundError",
        io::ErrorKind::PermissionDenied => "PermissionError",
        io::ErrorKind::NotADirectory => "NotADirectoryError",
        io::ErrorKind::IsADirectory => "IsADirectoryError",
        io::ErrorKind::WouldBlock => "BlockingIOError",
        io::ErrorKind::Other => "RuntimeError",
        _ => "OSError",
    }
}

/// `[Errno 7] Argument list too long: '/usr/bin/bash'`.
pub(crate) fn of_system(error: &io::Error, file: Option<&Path>) -> io::Error {
    let text = error.to_string();
    let Some(code) = error.raw_os_error() else {
        return io::Error::new(error.kind(), text);
    };
    let reason = text.split(" (os error").next().unwrap_or_default();
    let mut text = format!("[Errno {code}] {reason}");
    if let Some(file) = file {
        text.push_str(": ");
        text.push_str(&str_repr(file.to_string_lossy().as_ref()));
    }
    io::Error::new(error.kind(), text)
}

/// The error of a shell that did not start.
pub(crate) fn of_start(error: &io::Error, shell: &Path) -> io::Error {
    // The standard library refuses a zero byte before it asks the system.
    if error.kind() == io::ErrorKind::InvalidInput && error.raw_os_error().is_none() {
        return value_error("embedded null byte");
    }
    of_system(error, Some(shell))
}
