use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

use ferrmes_types::{CodePoint, Wtf8, Wtf8Buf};
use pyo3::prelude::*;

use crate::{python::PluginError, value::PythonText};

/// The logger of Hermes for the lines of the loader.
pub(crate) const LOADER: &str = "hermes_cli.plugins";
/// The one for the plugins that take the place of a built-in plugin.
pub(crate) const OVERRIDES: &str = "hermes_cli.plugins_overrides";
/// The one of the program `hermes`.
pub(crate) const PROGRAM: &str = "hermes_cli.main";

pub(crate) const DEBUG: u8 = 10;
const INFO: u8 = 20;
pub(crate) const WARNING: u8 = 30;

pub(crate) fn debug(parts: &[&Wtf8]) -> Result<(), PluginError> {
    write(LOADER, DEBUG, parts)
}

pub(crate) fn info(parts: &[&Wtf8]) -> Result<(), PluginError> {
    write(LOADER, INFO, parts)
}

pub(crate) fn warn(parts: &[&Wtf8]) -> Result<(), PluginError> {
    write(LOADER, WARNING, parts)
}

/// Writes a line with `logging` of Python and not with `tracing`, because a plugin can change the level of a logger of Hermes
/// or add a handler or a filter to it. A text of a plugin or a path can have half of a surrogate pair, and Python says what it
/// says in Hermes about such a line.
///
/// # Errors
///
/// Returns the error of a filter that a plugin gave to the logger. The search for plugins ends with it, as in Hermes.
pub(crate) fn write(logger: &str, level: u8, parts: &[&Wtf8]) -> Result<(), PluginError> {
    let text = PythonText(parts.iter().collect());
    Python::attach(|python| {
        let logger = python
            .import("logging")?
            .call_method1("getLogger", (logger,))?;
        logger.call_method1("log", (level, "%s", &text))?;
        Ok(())
    })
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
