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
    error::{is_file_damage, is_schema_damage, sqlite_message},
    files::resolved,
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
    let path = path.display();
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
        && is_file_damage(error)
        && !is_schema_damage(error)
    {
        mark_damaged(path, &sqlite_message(error));
    }
}
