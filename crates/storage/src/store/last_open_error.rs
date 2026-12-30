//! Why `state.db` did not open. A program that goes on without it can tell the user the reason later.

use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::StoreError;

/// The last reason in this program. Another open that works does not end it.
static LAST: Mutex<Option<String>> = Mutex::new(None);

fn last() -> MutexGuard<'static, Option<String>> {
    LAST.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn set(reason: String) {
    *last() = Some(reason);
}

pub(super) fn note(error: &StoreError) {
    set(format!("{}: {error}", error.name_in_python()));
}

/// See [`Store::last_open_error`](super::Store::last_open_error).
pub(super) fn get() -> Option<String> {
    last().clone()
}

#[cfg(test)]
mod tests {
    use std::{
        fs::{self, Permissions},
        os::unix::fs::PermissionsExt,
    };

    use crate::{Notices, Store, StoreOptions, testing::is_alone};

    /// `set_last_init_error` in `storage_user_copy.py` of Hermes gets the class of the exception, and Python has a class
    /// of its own for these errors of the system. Hermes gave these answers.
    #[test]
    fn the_reason_has_the_class_of_the_error_of_the_system() {
        if !is_alone(
            "store::last_open_error::tests::the_reason_has_the_class_of_the_error_of_the_system",
        ) {
            return;
        }
        let home = tempfile::tempdir().unwrap();
        let root = home.path().canonicalize().unwrap();
        fs::write(root.join("file"), "x").unwrap();
        let locked = root.join("ro");
        fs::create_dir(&locked).unwrap();
        fs::set_permissions(&locked, Permissions::from_mode(0o500)).unwrap();
        for (path, class, text, place) in [
            (
                "file/state.db",
                "FileExistsError",
                "[Errno 17] File exists",
                "file",
            ),
            (
                "file/sub/state.db",
                "NotADirectoryError",
                "[Errno 20] Not a directory",
                "file/sub",
            ),
            (
                "ro/sub/state.db",
                "PermissionError",
                "[Errno 13] Permission denied",
                "ro/sub",
            ),
        ] {
            if class == "PermissionError" && rustix::process::geteuid().is_root() {
                continue;
            }
            Store::open(&root.join(path), StoreOptions::default()).unwrap_err();
            let reason = format!("{class}: {text}: '{}'", root.join(place).display());
            assert_eq!(Store::last_open_error().as_ref(), Some(&reason));
            assert_eq!(
                Notices::new("default", &root, "~/.hermes").store_unavailable(None, true),
                format!(
                    "ferrmes can't open its session history right now: the session database could not be opened. Sessions \
                     will not be saved until this is fixed. Run `ferrmes doctor --fix` to diagnose and repair.\nDetails: \
                     {reason}"
                )
            );
        }
    }
}
