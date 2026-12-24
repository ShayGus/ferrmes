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

fn names() -> impl Iterator<Item = Names> {
    [CONTEXT_NAMES]
        .into_iter()
        .chain(ferrmes_stdlib::NAMES.iter().copied())
        .chain(ferrmes_storage::names())
        .chain(ferrmes_background::NAMES.iter().copied().flatten().copied())
        .chain(ferrmes_shared::names())
        .chain(ferrmes_talk::NAMES.iter().copied())
        .chain([run::fixed::NAMES])
}

/// The helpers of Hermes that the storage calls.
fn rules() -> impl Iterator<Item = &'static Rule> {
    let all: [&[&[Rule]]; 8] = [
        ferrmes_access::access::RULES,
        ferrmes_background::cron::RULES,
        ferrmes_conversation::RULES,
        ferrmes_helpers::helpers::RULES,
        ferrmes_helpers::redact::RULES,
        ferrmes_helpers::secrets::RULES,
        ferrmes_helpers::settings::RULES,
        ferrmes_helpers::start::RULES,
    ];
    all.into_iter().flatten().copied().flatten()
}

fn world() -> World {
    let world = World::with_rules(names(), rules(), ferrmes_stdlib::environ::get);
    world.set_root(HERMES);
    world
}

/// Runs all pieces.
#[tokio::test(flavor = "multi_thread")]
async fn each_result_is_the_one_of_python() {
    run::compare(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/python")).await;
}
