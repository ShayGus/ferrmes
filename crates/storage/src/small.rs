//! The small databases of a home beside `state.db`, such as the one for the checks of a project.
//!
//! The steps are those of `open_db` in `sqlite_support.py` of Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::{fs, path::Path, time::Duration};

use rusqlite::Connection;

use crate::{DatabaseSettings, StoreError, files::folder_of, journal};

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
