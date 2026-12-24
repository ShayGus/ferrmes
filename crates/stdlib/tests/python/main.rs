//! Runs small pieces of Python with the functions of this package, and compares each result with the one of Python 3.14.
//! `test-kit/stdlib.py` makes the results.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::too_many_lines,
    reason = "this runs the pieces of the test, and a piece with other parts of Python must stop it"
)]

mod compare;
mod run;

use ferrmes_objects::{Names, World};

fn world(names: impl Iterator<Item = Names>) -> World {
    World::new(names)
}

/// The names of the packages above this one.
fn names() -> impl Iterator<Item = Names> {
    ferrmes_storage::NAMES.iter().copied()
}
