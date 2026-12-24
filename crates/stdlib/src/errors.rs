//! The errors of Python for a call that the system refuses.

use std::{io, path::Path as FilePath};

use ferrmes_objects::{Error, Val};
use rustix::io::Errno;

pub(crate) fn type_error(text: impl Into<Val>) -> Error {
    Error::new("builtins:TypeError", text)
}

pub(crate) fn value_error(text: impl Into<Val>) -> Error {
    Error::new("builtins:ValueError", text)
}

/// The class that Python takes for a number of the system.
fn class_of(number: i32) -> &'static str {
    match Errno::from_raw_os_error(number) {
        Errno::NOENT => "builtins:FileNotFoundError",
        Errno::ACCESS | Errno::PERM => "builtins:PermissionError",
        Errno::EXIST => "builtins:FileExistsError",
        Errno::ISDIR => "builtins:IsADirectoryError",
        Errno::NOTDIR => "builtins:NotADirectoryError",
        Errno::CHILD => "builtins:ChildProcessError",
        Errno::SRCH => "builtins:ProcessLookupError",
        Errno::PIPE | Errno::SHUTDOWN => "builtins:BrokenPipeError",
        Errno::CONNREFUSED => "builtins:ConnectionRefusedError",
        Errno::CONNRESET => "builtins:ConnectionResetError",
        Errno::CONNABORTED => "builtins:ConnectionAbortedError",
        Errno::AGAIN | Errno::ALREADY | Errno::INPROGRESS => "builtins:BlockingIOError",
        Errno::INTR => "builtins:InterruptedError",
        Errno::TIMEDOUT => "builtins:TimeoutError",
        _ => "builtins:OSError",
    }
}

/// `os.strerror(number)`.
pub(crate) fn message(number: i32) -> String {
    let text = io::Error::from_raw_os_error(number).to_string();
    let end = text.rfind(" (os error").unwrap_or(text.len());
    text[..end].to_owned()
}

/// An `OSError` with its number, and with the files that it is about.
pub(crate) fn os_error(number: i32, files: &[&FilePath]) -> Error {
    os_error_as(class_of(number), number, message(number), files)
}

/// The same with a class and a text of its own.
pub(crate) fn os_error_as(class: &str, number: i32, text: String, files: &[&FilePath]) -> Error {
    let names: Vec<Val> = files
        .iter()
        .map(|file| file.to_string_lossy().into_owned().into())
        .collect();
    let places: Vec<_> = names.iter().map(Val::repr).collect();
    let colon = if places.is_empty() { "" } else { ": " };
    let shown = format!("[Errno {number}] {text}{colon}{}", places.join(" -> "));
    let mut error = Error::with_args(class, vec![number.into(), text.as_str().into()])
        .with_text(shown)
        .with("errno", number)
        .with("strerror", text);
    for (field, name) in ["filename", "filename2"].iter().zip(names) {
        error = error.with(field, name);
    }
    error
}

/// The error of Python for one of Rust.
pub(crate) fn io_error(error: &io::Error, files: &[&FilePath]) -> Error {
    match error.raw_os_error() {
        Some(number) => os_error(number, files),
        None if error.kind() == io::ErrorKind::InvalidInput => value_error("embedded null byte"),
        None if error.kind() == io::ErrorKind::TimedOut => {
            Error::new("builtins:TimeoutError", "timed out")
        }
        None => Error::new("builtins:OSError", error.to_string()),
    }
}

/// Gives an error of Rust the class and the text of Python.
pub(crate) trait InPython<T> {
    fn at(self, file: &FilePath) -> ferrmes_objects::Result<T>;
    fn here(self) -> ferrmes_objects::Result<T>;
}

impl<T, E: Into<io::Error>> InPython<T> for Result<T, E> {
    fn at(self, file: &FilePath) -> ferrmes_objects::Result<T> {
        self.map_err(|error| io_error(&error.into(), &[file]))
    }

    fn here(self) -> ferrmes_objects::Result<T> {
        self.map_err(|error| io_error(&error.into(), &[]))
    }
}
