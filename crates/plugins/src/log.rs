use std::{
    ffi::OsStr,
    io::{self, Write},
    os::unix::ffi::OsStrExt,
};

use ferrmes_types::{CodePoint, Wtf8, Wtf8Buf};

use crate::LOG;

/// The loggers of Hermes for the lines that Rust writes. `tracing` wants the name of each one while the program is built.
#[derive(Clone, Copy)]
pub(crate) enum Logger {
    Plugins,
    Overrides,
}

pub(crate) fn warn(parts: &[&Wtf8]) {
    warn_as(Logger::Plugins, parts);
}

/// Writes a warning that can have a text of a plugin or a path. The log file of Hermes is strict UTF-8: a line with half of
/// a surrogate pair is not in it, and `logging` prints an error to stderr.
pub(crate) fn warn_as(logger: Logger, parts: &[&Wtf8]) {
    let line: Wtf8Buf = parts.iter().collect();
    if let Ok(line) = line.as_str() {
        match logger {
            Logger::Plugins => tracing::warn!(target: LOG, "{line}"),
            Logger::Overrides => tracing::warn!(target: "hermes_cli.plugins_overrides", "{line}"),
        }
    } else {
        // `logging` ignores a stderr that fails, and `eprintln!` would stop the search for plugins.
        drop(writeln!(
            io::stderr(),
            "--- Logging error ---\nUnicodeEncodeError: surrogates not allowed\nMessage: {line:?}"
        ));
    }
}

/// The text that Python has for a path: `\udcNN` for a byte `NN` that is no part of a character.
pub(crate) fn path_text(path: impl AsRef<OsStr>) -> Wtf8Buf {
    let mut text = Wtf8Buf::new();
    for part in path.as_ref().as_bytes().utf8_chunks() {
        text.push_str(part.valid());
        for byte in part.invalid() {
            text.push(CodePoint::from(0xDC00 + u16::from(*byte)));
        }
    }
    text
}
