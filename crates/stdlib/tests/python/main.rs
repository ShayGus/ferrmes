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

use std::sync::LazyLock;

use ferrmes_objects::{CONTEXT_NAMES, Names, Native, World};

static WORLD: LazyLock<World> = LazyLock::new(|| {
    let world = World::new(names());
    world.set_root(HERMES);
    world
});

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

#[tokio::test(flavor = "multi_thread")]
async fn each_result_is_the_one_of_python() {
    compare::compare().await;
}
