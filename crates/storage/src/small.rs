//! The small databases of a home beside `state.db`, such as the one for the checks of a project.
//!
//! The steps are those of `open_db` in `sqlite_support.py` of Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    fs,
    io::{self, ErrorKind},
    os::unix::fs::PermissionsExt as _,
    path::{Path, PathBuf},
    time::Duration,
};

use rusqlite::Connection;

use crate::{
    DatabaseSettings, StoreError,
    files::{
        beside, folder_of,
        private::{make_private, restrict_all},
    },
    journal,
};

const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// Opens a small database, or makes it together with its folder. It gets the same journal as `state.db`, and `name` stands
/// for it in the log. The caller makes the tables.
///
/// # Errors
///
/// If nobody can make the folder or open the file, or if the file cannot have the journal of the settings.
pub fn open_small(
    path: &Path,
    name: &str,
    settings: &DatabaseSettings,
) -> Result<Connection, StoreError> {
    let folder = folder_of(path);
    fs::create_dir_all(folder).map_err(|source| StoreError::File {
        path: folder.to_owned(),
        source,
    })?;
    let conn = Connection::open(path)?;
    conn.busy_timeout(BUSY_TIMEOUT)?;
    journal::choose(&conn, name, &settings.now())?;
    Ok(conn)
}

/// The same for a database that nobody can open: it lives in the memory of this program.
///
/// # Errors
///
/// If the settings want a journal that only a file can have.
pub fn open_small_in_memory(
    name: &str,
    settings: &DatabaseSettings,
) -> Result<Connection, StoreError> {
    let conn = Connection::open_in_memory()?;
    journal::choose(&conn, name, &settings.now())?;
    Ok(conn)
}

/// Takes the rights of other users away from a small database and from the files beside it. A failure goes to the log,
/// and the database stays in use. Hermes: `secure_db_files` with `best_effort_log`.
pub fn make_small_private(path: &Path) {
    if let Err(problem) = restrict_all(path) {
        tracing::debug!(target: "sqlite_support", "{problem}");
    }
}

/// The file behind a link, also if nobody made it yet.
fn behind_links(path: &Path) -> PathBuf {
    /// Linux follows no more in one path.
    const MOST_LINKS: usize = 40;
    let mut path = path.to_owned();
    for _ in 0..MOST_LINKS {
        let Ok(target) = fs::read_link(&path) else {
            break;
        };
        path = path.with_file_name(target);
    }
    fs::canonicalize(&path).unwrap_or(path)
}

/// Makes a small database that only its owner can read, together with the files beside it, before something opens it.
/// Returns the file behind a link. Hermes: `_tighten_file_permissions` of its `ResponseStore`.
///
/// # Errors
///
/// If nobody can make the file, or if somebody else can still read one of the files.
pub fn make_private_first(path: &Path) -> Result<PathBuf, StoreError> {
    let path = behind_links(path);
    let problem_at = |path: &Path, source| StoreError::File {
        path: path.to_owned(),
        source,
    };
    if make_private(&path).is_err() {
        make_small_private(&path);
    }
    let journal = beside(&path, "-journal");
    if fs::symlink_metadata(&journal).is_ok_and(|journal| journal.is_file())
        && let Err(problem) = fs::set_permissions(&journal, fs::Permissions::from_mode(0o600))
    {
        tracing::debug!(
            target: "gateway.platforms.api_server",
            "Failed to restrict response store journal permissions: {problem}"
        );
    }
    for (place, suffix) in ["", "-wal", "-shm", "-journal"].into_iter().enumerate() {
        let file = beside(&path, suffix);
        let found = match fs::symlink_metadata(&file) {
            Err(problem) if place > 0 && problem.kind() == ErrorKind::NotFound => continue,
            found => found.map_err(|problem| problem_at(&file, problem))?,
        };
        if !found.is_file() || found.permissions().mode() & 0o077 != 0 {
            return Err(problem_at(
                &file,
                io::Error::from_raw_os_error(rustix::io::Errno::ACCESS.raw_os_error()),
            ));
        }
    }
    Ok(path)
}
