//! The environment variables that the libraries of Python read.

use std::{env, sync::OnceLock};

type Read = fn(&str) -> Option<String>;

static READ: OnceLock<Read> = OnceLock::new();

/// A safe Rust program cannot change its own environment. A gateway keeps `os.environ` in a table instead, and gives
/// the function that reads it. The first one counts.
pub fn read_with(read: Read) {
    // A second store in the same program has the same table.
    READ.get_or_init(|| read);
}

pub(crate) fn var(name: &str) -> Option<String> {
    match READ.get() {
        Some(read) => read(name),
        None => env::var(name).ok(),
    }
}
