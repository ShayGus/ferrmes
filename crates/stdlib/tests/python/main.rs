//! Runs small pieces of Python with the functions of this package, and compares each result with the one of Python 3.14.
//! `test-kit/stdlib.py` makes the results.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::too_many_lines,
    reason = "this runs the pieces of the test, and a piece with other parts of Python must stop it"
)]

mod run;

use std::path::Path;

use ferrmes_objects::{CONTEXT_NAMES, Names, Native, World};

const HERMES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../test-kit/hermes");

/// A helper of Hermes that is in a package above this one.
const HELPERS: Names = &[(
    "hermes_cli._startup_fast:project_root_str",
    Native::Function(|_, _| Box::pin(async { Ok(HERMES.into()) })),
)];

fn names() -> impl Iterator<Item = Names> {
    let own = [CONTEXT_NAMES, HELPERS].into_iter();
    let library = ferrmes_stdlib::NAMES.iter().copied();
    own.chain(library)
        .chain(ferrmes_storage::NAMES.iter().copied())
}

fn world() -> World {
    let world = World::new(names());
    world.set_root(HERMES);
    world
}

/// Runs all pieces, or the ones of the file in `STDLIB_CASES`.
#[tokio::test(flavor = "multi_thread")]
async fn each_result_is_the_one_of_python() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/python/results.json");
    let bad = run::compare(&here, false).await;
    assert!(bad.is_empty(), "{bad}");
}
