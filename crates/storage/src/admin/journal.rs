//! Changes the journal of a file that nobody uses.

use std::{
    fmt,
    fs::File,
    io::{self, Read},
};

use crate::{
    error::is_operational,
    error::sqlite_message,
    files::live::{LiveConnection, try_with_closed_file},
    hermes_format::{os_error, path_text, show_path},
    holders::{describe, foreign_holders},
    journal,
};

use super::StoreAdmin;

/// The two journals that Hermes uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Journal {
    Delete,
    WriteAheadLog,
}

impl fmt::Display for Journal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Delete => "delete",
            Self::WriteAheadLog => "wal",
        })
    }
}

/// What the first bytes of the file say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Header {
    NoDatabase,
    Mode(Journal),
    Unknown(u8, u8),
}

impl fmt::Display for Header {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoDatabase => f.write_str("not-a-database"),
            Self::Mode(mode) => mode.fmt(f),
            Self::Unknown(write, read) => write!(f, "unknown({write}/{read})"),
        }
    }
}

impl Header {
    fn of(bytes: &[u8]) -> Self {
        const LENGTH: usize = 20;
        if bytes.len() < LENGTH || !bytes.starts_with(b"SQLite format 3\0") {
            return Self::NoDatabase;
        }
        match (bytes[18], bytes[19]) {
            (1, 1) => Self::Mode(Journal::Delete),
            (2, 2) => Self::Mode(Journal::WriteAheadLog),
            (write, read) => Self::Unknown(write, read),
        }
    }
}

/// Why the file did not get the other journal. The texts are for the person.
#[derive(Debug, thiserror::Error)]
pub enum JournalError {
    #[error("{0}")]
    Refused(String),
    /// Hermes has no answer for this, and stops.
    #[error("{0}")]
    Unexpected(String),
}

impl StoreAdmin {
    /// Gives the file another journal, and returns the one that it had. `ignores_failed_search` goes on when nobody can
    /// say which programs use the file. A program that is known to use it always stops the change.
    ///
    /// # Errors
    ///
    /// The file is as it was, or the text says what it is now.
    pub fn set_journal(
        &self,
        target: Journal,
        ignores_failed_search: bool,
    ) -> Result<Journal, JournalError> {
        let shown = show_path(&self.path);
        if !self.path.exists() {
            return Err(JournalError::Refused(format!(
                "No database at {shown} (nothing to convert)."
            )));
        }
        let header = self
            .read_header()
            .map_err(|error| JournalError::Refused(format!("Cannot read {shown}: {error}")))?;
        let refuse = |reason: &str| {
            Err(JournalError::Refused(format!(
                "Refusing to change the journal mode of {shown}: {reason}"
            )))
        };
        let present = match header {
            Header::Mode(mode) if mode == target => return Ok(mode),
            Header::Mode(mode) => mode,
            Header::NoDatabase | Header::Unknown(..) => {
                return refuse(&format!(
                    "its file header reads {header}, so it is not a ferrmes SQLite store this command can convert (pass \
                     --db PATH to point at one)."
                ));
            }
        };
        if target == Journal::WriteAheadLog && journal::is_shared_with_host(&self.path) {
            return refuse(
                "WAL shared memory silently corrupts on cross-VM filesystems (virtiofs/9p — Docker Desktop, OrbStack, \
                 Lima bind mounts). Keep this store on journal_mode=delete or move it to a native filesystem.",
            );
        }
        let mut holders = foreign_holders(&self.path, self.options.home.as_deref());
        if ignores_failed_search {
            holders.retain(|holder| holder.pid.is_some());
        }
        if !holders.is_empty() {
            let mut lines = vec![format!(
                "Refusing to change the journal mode of {shown}: other processes hold it open (a live switch would \
                 destroy their uncheckpointed commits). Stop them and re-run:"
            )];
            lines.extend(holders.iter().map(|holder| {
                let pid = holder.pid.map_or(-1, i64::from);
                let program = holder.pid.map_or_else(|| "scan".to_owned(), describe);
                let file = path_text(&holder.file);
                format!("    pid {pid} — {program}: {}", file.to_string_lossy())
            }));
            return Err(JournalError::Refused(lines.join("\n")));
        }
        self.switch(target)?;
        let after = self.read_header().map_err(|error| {
            JournalError::Refused(format!("Cannot re-read {shown} after the switch: {error}"))
        })?;
        if after == Header::Mode(target) {
            Ok(present)
        } else {
            Err(JournalError::Refused(format!(
                "SQLite reported journal_mode={target} but the file header reads {after}; not converted."
            )))
        }
    }

    fn read_header(&self) -> Result<Header, String> {
        let read = try_with_closed_file(&self.path, || {
            let mut start = Vec::new();
            File::open(&self.path)?.take(20).read_to_end(&mut start)?;
            Ok(start)
        });
        read.unwrap_or_else(|| Err(io::Error::other("this program has the file open")))
            .map(|start| Header::of(&start))
            .map_err(|error| os_error(&error, &[&self.path]))
    }

    /// Without a wait: a program that came after the search stops the change, and loses nothing.
    fn switch(&self, target: Journal) -> Result<(), JournalError> {
        let open = || {
            let conn = LiveConnection::open(&self.path)?;
            conn.busy_timeout(std::time::Duration::ZERO)?;
            Ok(conn)
        };
        let conn = open().map_err(|error: rusqlite::Error| {
            JournalError::Refused(format!(
                "Cannot open {}: {}",
                show_path(&self.path),
                sqlite_message(&error)
            ))
        })?;
        let name = target.to_string().to_uppercase();
        conn.query_row(&format!("PRAGMA journal_mode={name}"), [], |_| Ok(()))
            .map_err(|error| {
                let reason = sqlite_message(&error);
                if is_operational(&error) {
                    JournalError::Refused(format!(
                        "journal_mode={name} refused: {reason} (another opener appeared; nothing was changed)"
                    ))
                } else {
                    JournalError::Unexpected(reason)
                }
            })
    }
}
