//! Runs small pieces of Python with the helpers in Rust, and compares each result with the one of Hermes in Python 3.14.
//! `test-kit/stdlib.py crates/shared/tests/python` makes the results.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::too_many_lines,
    reason = "this runs the pieces of the test, and a piece with other parts of Python must stop it"
)]

<<<<<<< HEAD
#[path = "../../../stdlib/tests/python/compare.rs"]
mod compare;
#[expect(
    dead_code,
    reason = "`tests/hermes` of ferrmes-stdlib uses the other functions"
)]
=======
>>>>>>> origin/claude/project-thread-9aotop
#[path = "../../../stdlib/tests/python/run.rs"]
mod run;

use std::path::Path;

use ferrmes_base::rules::Rule;
use ferrmes_objects::{Names, World};
use ferrmes_stdlib::environ;

<<<<<<< HEAD
fn world(names: impl Iterator<Item = Names>) -> World {
=======
const HERMES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../test-kit/hermes");

fn world() -> World {
    let world = World::with_rules(names(), rules(), environ::get);
    world.set_root(HERMES);
    world
}

fn names() -> impl Iterator<Item = Names> {
    [CONTEXT_NAMES]
        .into_iter()
        .chain(ferrmes_stdlib::NAMES.iter().copied())
        .chain(ferrmes_shared::names())
        .chain([run::fixed::NAMES])
}

fn rules() -> impl Iterator<Item = &'static Rule> {
>>>>>>> origin/claude/project-thread-9aotop
    let all: [&[&[Rule]]; 6] = [
        ferrmes_access::access::RULES,
        ferrmes_helpers::helpers::RULES,
        ferrmes_helpers::redact::RULES,
        ferrmes_helpers::secrets::RULES,
        ferrmes_helpers::settings::RULES,
        ferrmes_helpers::start::RULES,
    ];
    let rules = all.into_iter().flatten().copied().flatten();
    World::with_rules(names, rules, environ::get)
}

/// The names of this package, and a clock that stands still.
fn names() -> impl Iterator<Item = Names> {
    ferrmes_shared::names().chain([compare::fixed::NAMES])
}

/// Runs all pieces.
#[tokio::test(flavor = "multi_thread")]
async fn each_result_is_the_one_of_python() {
<<<<<<< HEAD
    compare::compare(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/python")).await;
=======
    run::compare(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/python")).await;
>>>>>>> origin/claude/project-thread-9aotop
}
