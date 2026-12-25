use std::{
    io,
    path::{Path, PathBuf},
};

use uv_netrc::{Error, Netrc};

use crate::python;

/// The file `.netrc` with the logins of the owner. `aiohttp` finds the login for a proxy there.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct NetrcFile {
    path: PathBuf,
    /// If `NETRC` has the name of the file. Then the file must be there.
    is_named: bool,
}

pub(crate) struct Login {
    pub(crate) user: String,
    pub(crate) password: String,
}

impl NetrcFile {
    pub(crate) fn named(name: &str) -> Self {
        Self {
            path: name.into(),
            is_named: !name.is_empty(),
        }
    }

    pub(crate) fn of_home(home: &str) -> Self {
        Self {
            path: Path::new(home).join(".netrc"),
            is_named: false,
        }
    }

    /// The login for a host. The entry `default` is for each host without an entry.
    pub(crate) fn login(&self, host: &str) -> Option<Login> {
        let mut hosts = Netrc::from_file(&self.path).ok()?.hosts;
        let entry = hosts.remove(host).or_else(|| hosts.remove("default"))?;
        Some(Login {
            user: if entry.login.is_empty() {
                entry.account
            } else {
                entry.login
            },
            password: entry.password,
        })
    }

    /// The text for the log if nobody can read the file.
    pub(crate) fn mistake(&self) -> Option<String> {
        match Netrc::from_file(&self.path).err()? {
            Error::Parsing { parser, filename } => {
                // The words and the line are the ones of Python, but in another order.
                let text = parser.to_string();
                let text = text.strip_prefix("parsing error: ").unwrap_or(&text);
                let (words, line) = text.rsplit_once(" (line ")?;
                Some(format!(
                    "Could not parse .netrc file: {words} ({filename}, line {line}"
                ))
            }
            Error::Io(error) if self.is_named || self.path.is_file() => Some(format!(
                "Could not read .netrc file: {}",
                self.describe(&error)
            )),
            Error::Io(_) => None,
        }
    }

    fn describe(&self, error: &io::Error) -> String {
        let path = python::str_repr(&self.path.to_string_lossy());
        match error.raw_os_error() {
            Some(number) => format!("{}: {path}", python::os_error(number)),
            None => error.to_string(),
        }
    }
}
