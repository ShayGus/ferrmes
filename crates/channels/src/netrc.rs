use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use tracing::warn;
use uv_netrc::{Authenticator, Error, Netrc};

use crate::python;

/// The file `.netrc` with the logins of the owner. `aiohttp` finds the login for a proxy there.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct NetrcFile {
    path: PathBuf,
    /// If `NETRC` has the name of the file. Then the file must be there.
    is_named: bool,
}

/// What the file said when somebody read it.
#[derive(Default)]
pub(crate) struct Logins {
    hosts: HashMap<String, Authenticator>,
    /// The text for the log if nobody can read the file.
    mistake: Option<String>,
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

    pub(crate) fn read(&self) -> Logins {
        match Netrc::from_file(&self.path) {
            Ok(netrc) => Logins {
                hosts: netrc.hosts,
                mistake: None,
            },
            Err(error) => Logins {
                hosts: HashMap::new(),
                mistake: self.describe(&error),
            },
        }
    }

    fn describe(&self, error: &Error) -> Option<String> {
        match error {
            Error::Parsing { parser, filename } => {
                // The words and the line are the ones of Python, but in another order.
                let text = parser.to_string();
                let text = text.strip_prefix("parsing error: ").unwrap_or(&text);
                let (words, line) = text.rsplit_once(" (line ")?;
                Some(format!(
                    "Could not parse .netrc file: {words} ({filename}, line {line}"
                ))
            }
            Error::Io(error) if self.is_named || self.path.is_file() => {
                let path = python::str_repr(&self.path.to_string_lossy());
                let reason = match error.raw_os_error() {
                    Some(number) => format!("{}: {path}", python::os_error(number)),
                    None => error.to_string(),
                };
                Some(format!("Could not read .netrc file: {reason}"))
            }
            Error::Io(_) => None,
        }
    }
}

impl Logins {
    /// The user and the password for a host. The entry `default` is for each host without an entry.
    pub(crate) fn of(&self, host: &str) -> Option<(&str, &str)> {
        let entry = self.hosts.get(host).or_else(|| self.hosts.get("default"))?;
        let user = if entry.login.is_empty() {
            &entry.account
        } else {
            &entry.login
        };
        Some((user, &entry.password))
    }

    pub(crate) fn log_mistake(&self) {
        if let Some(mistake) = &self.mistake {
            warn!(target: "aiohttp.client", "{mistake}");
        }
    }
}
