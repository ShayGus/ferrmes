//! Runs small pieces of Python with the functions of this package, and compares each result with the one of Python 3.14.
//! `test-kit/stdlib.py crates/background/tests/python` makes the results.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::too_many_lines,
    reason = "this runs the pieces of the test, and a piece with other parts of Python must stop it"
)]

#[path = "../../../stdlib/tests/python/compare.rs"]
mod compare;
#[expect(
    dead_code,
    reason = "`tests/hermes` of ferrmes-stdlib uses the other functions"
)]
#[path = "../../../stdlib/tests/python/run.rs"]
mod run;

use std::path::Path;

use ferrmes_objects::{Names, World};

fn world(names: impl Iterator<Item = Names>) -> World {
    let rules = ferrmes_background::cron::RULES.iter().copied().flatten();
    World::with_rules(names, rules, ferrmes_stdlib::environ::get)
}

/// The names of this package.
fn names() -> impl Iterator<Item = Names> {
    ferrmes_background::NAMES
        .iter()
        .copied()
        .flatten()
        .copied()
        .chain([compare::fixed::NAMES])
}

#[tokio::test(flavor = "multi_thread")]
async fn each_result_is_the_one_of_python() {
    compare::compare(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/python")).await;
}
