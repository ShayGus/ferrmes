//! Runs small pieces of Python with the helpers in Rust, and compares each result with the one of Hermes in Python 3.14.
//! `test-kit/stdlib.py` makes the results.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::too_many_lines,
    reason = "this runs the pieces of the test, and a piece with other parts of Python must stop it"
)]

#[path = "../../../stdlib/tests/python/compare.rs"]
mod compare;
#[path = "../../../stdlib/tests/python/run.rs"]
mod run;

use std::sync::LazyLock;

use ferrmes_base::rules::Rule;
use ferrmes_objects::{CONTEXT_NAMES, Names, World};
use ferrmes_stdlib::environ;

static WORLD: LazyLock<World> = LazyLock::new(|| {
    let world = World::with_rules(names(), rules(), environ::get);
    world.set_root(HERMES);
    world
});

const HERMES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../test-kit/hermes");

fn names() -> impl Iterator<Item = Names> {
    [CONTEXT_NAMES]
        .into_iter()
        .chain(ferrmes_stdlib::NAMES.iter().copied())
        .chain(ferrmes_shared::names())
}

fn rules() -> impl Iterator<Item = &'static Rule> {
    let all: [&[&[Rule]]; 6] = [
        ferrmes_access::access::RULES,
        ferrmes_helpers::helpers::RULES,
        ferrmes_helpers::redact::RULES,
        ferrmes_helpers::secrets::RULES,
        ferrmes_helpers::settings::RULES,
        ferrmes_helpers::start::RULES,
    ];
    all.into_iter().flatten().copied().flatten()
}

#[tokio::test(flavor = "multi_thread")]
async fn each_result_is_the_one_of_python() {
    compare::compare().await;
}
