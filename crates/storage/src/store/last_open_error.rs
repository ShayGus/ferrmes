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
