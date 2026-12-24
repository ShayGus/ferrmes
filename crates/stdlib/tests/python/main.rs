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

use ferrmes_base::rules::Rule;
use ferrmes_objects::{CONTEXT_NAMES, Names, World};

const HERMES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../test-kit/hermes");

/// The helpers of Hermes that the storage calls.
static RULES: &[&&[&[Rule]]] = &[
    &ferrmes_conversation::RULES,
    &ferrmes_helpers::helpers::RULES,
    &ferrmes_helpers::secrets::RULES,
    &ferrmes_helpers::settings::RULES,
];

fn names() -> impl Iterator<Item = Names> {
    let library = ferrmes_stdlib::NAMES.iter().copied();
    [CONTEXT_NAMES]
        .into_iter()
        .chain(library)
        .chain(ferrmes_storage::names())
        .chain([run::fixed::NAMES])
}

fn world() -> World {
    let rules = RULES.iter().copied().flat_map(|part| part.iter());
    let rules = rules.copied().flatten();
    let world = World::with_rules(names(), rules, ferrmes_stdlib::environ::get);
    world.set_root(HERMES);
    world
}

/// Runs all pieces.
#[tokio::test(flavor = "multi_thread")]
async fn each_result_is_the_one_of_python() {
    run::compare(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/python")).await;
}
