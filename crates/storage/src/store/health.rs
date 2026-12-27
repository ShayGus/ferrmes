//! Which files this program found damaged.
//!
//! Damage does not go away. So the program does not forget it until it ends, and all stores of the same file know it.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
};

use tracing::error;

use crate::{
    StoreError,
    error::{SqliteProblem, sqlite_message, sqlite_problem},
    files::{live::LiveConnection, resolved},
    hermes_format::show_path,
};

/// Each damaged file, and the first error about it.
static DAMAGED: LazyLock<Mutex<HashMap<PathBuf, String>>> = LazyLock::new(Mutex::default);

fn damaged() -> MutexGuard<'static, HashMap<PathBuf, String>> {
    DAMAGED.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn known_damage(path: &Path) -> Option<String> {
    damaged().get(&resolved(path)).cloned()
}

pub(super) fn mark_damaged(path: &Path, reason: &str) {
    let mut damaged = damaged();
    let key = resolved(path);
    if damaged.contains_key(&key) {
        return;
    }
    damaged.insert(key, reason.to_owned());
    let path = show_path(path);
    error!(
        target: "hermes_state_health",
        "state.db at {path} is structurally corrupt ({reason}); session storage is reported as corrupt until Hermes \
         restarts on a recovered or restored file. Stop Hermes, then run `hermes sessions recover --source {path} \
         --inspect-only` or restore a snapshot.",
    );
}

/// Keeps the error of a read, if it is about damage. A reader is often the only one that sees it. The next open can
/// repair a damaged list of tables, so that one does not count.
pub(super) fn note(path: &Path, error: &StoreError) {
    if let StoreError::Sqlite(error) = error
        && sqlite_problem(error) == SqliteProblem::Damaged
    {
        mark_damaged(path, &sqlite_message(error));
    }
}

/// The result of the bounded, read-only readiness probe. No error exposes a
/// path, SQL text or database contents to a health endpoint.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StorageProbe {
    Ready,
    NotInitialized,
    Corrupt,
    DatabaseError,
    OperationalError,
}

impl super::Store {
    /// Read the schema without creating, migrating or repairing the file.
    /// This also checks previously observed damage below the schema. As for
    /// all store reads, call on a blocking thread.
    #[must_use]
    pub fn probe(path: &Path) -> StorageProbe {
        if !path.exists() {
            return StorageProbe::NotInitialized;
        }
        if known_damage(path).is_some() {
            return StorageProbe::Corrupt;
        }
        if let Err(error) = read_schema(path) {
            let schema_error = matches!(
                sqlite_problem(&error),
                SqliteProblem::DamagedSchema | SqliteProblem::DamagedIndex
            );
            note(path, &StoreError::Sqlite(error));
            if known_damage(path).is_some() {
                return StorageProbe::Corrupt;
            }
            if schema_error {
                return StorageProbe::DatabaseError;
            }
            return StorageProbe::OperationalError;
        }
        StorageProbe::Ready
    }
}

fn read_schema(path: &Path) -> rusqlite::Result<()> {
    let connection = LiveConnection::read_only(path)?;
    connection.busy_timeout(std::time::Duration::from_secs(1))?;
    connection.pragma_update(None, "query_only", true)?;
    let mut statement = connection.prepare("SELECT name FROM sqlite_master LIMIT 1")?;
    statement.exists([])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{super::Store, StorageProbe};
    use crate::files::live::{self, LiveConnection};
    use std::{fs, path::Path};

    #[test]
    fn probing_does_not_create_or_migrate_a_store() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        assert_eq!(Store::probe(&path), StorageProbe::NotInitialized);
        assert!(!path.exists());
        fs::write(&path, b"").unwrap();
        assert_eq!(Store::probe(&path), StorageProbe::Ready);
        assert_eq!(fs::metadata(&path).unwrap().len(), 0);
        let connection = LiveConnection::read_only(&path).unwrap();
        assert!(live::has_connection(&path));
        assert!(connection.execute_batch("CREATE TABLE test (n)").is_err());
        drop(connection);
        assert!(!live::has_connection(&path));
        assert_eq!(fs::metadata(&path).unwrap().len(), 0);
    }

    #[test]
    fn readiness_leaves_legacy_databases_unchanged() {
        // Hermes v1.0.8 probe_state_db returned ("ok", None) for each file,
        // with the same bytes and no new files in its directory.
        let scripts = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/hermes/old_files");
        for schema in ["first", "version_10", "version_12", "text_ids"] {
            let home = tempfile::tempdir().unwrap();
            let path = home.path().join("state.db");
            let sql = fs::read_to_string(scripts.join(format!("{schema}.sql"))).unwrap();
            rusqlite::Connection::open(&path)
                .unwrap()
                .execute_batch(&sql)
                .unwrap();
            let before = fs::read(&path).unwrap();
            assert_eq!(Store::probe(&path), StorageProbe::Ready, "{schema}");
            assert_eq!(fs::read(&path).unwrap(), before, "{schema}");
            assert_eq!(fs::read_dir(home.path()).unwrap().count(), 1, "{schema}");
            assert!(!live::has_connection(&path), "{schema}");
        }
    }

    #[test]
    fn a_probe_latches_damage_but_distinguishes_io_errors() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("state.db");
        fs::create_dir(&path).unwrap();
        assert_eq!(Store::probe(&path), StorageProbe::OperationalError);
        fs::remove_dir(&path).unwrap();
        fs::write(&path, [b'?'; 1024]).unwrap();
        assert_eq!(Store::probe(&path), StorageProbe::Corrupt);
        fs::remove_file(&path).unwrap();
        assert_eq!(Store::probe(&path), StorageProbe::NotInitialized);
        LiveConnection::open(&path)
            .unwrap()
            .execute_batch("CREATE TABLE example(v)")
            .unwrap();
        assert_eq!(Store::probe(&path), StorageProbe::Corrupt);
        assert!(!live::has_connection(&path));
    }
}
