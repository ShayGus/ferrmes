//! Runs small pieces of Python with the functions of this package, and compares each result with the one of Python 3.14.
//! `test-kit/stdlib.py` makes the results.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::too_many_lines,
    reason = "this runs the pieces of the test, and a piece with other parts of Python must stop it"
)]

mod compare;
#[expect(dead_code, reason = "`tests/hermes` uses the other functions")]
mod run;

use std::path::Path;

use ferrmes_base::rules::Rule;
use ferrmes_objects::{Names, World};

/// The helpers of Hermes that the storage calls.
static RULES: &[&&[&[Rule]]] = &[
    &ferrmes_access::access::RULES,
    &ferrmes_background::cron::RULES,
    &ferrmes_conversation::RULES,
    &ferrmes_helpers::helpers::RULES,
    &ferrmes_helpers::redact::RULES,
    &ferrmes_helpers::secrets::RULES,
    &ferrmes_helpers::settings::RULES,
    &ferrmes_helpers::start::RULES,
];

fn world(names: impl Iterator<Item = Names>) -> World {
    let rules = RULES.iter().copied().flat_map(|part| part.iter());
    let rules = rules.copied().flatten();
    World::with_rules(names, rules, ferrmes_stdlib::environ::get)
}

/// The names of the packages above this one, and a clock that stands still.
fn names() -> impl Iterator<Item = Names> {
    ferrmes_storage::names()
        .chain(ferrmes_boards::NAMES.into_iter().flatten().copied())
        .chain(ferrmes_background::NAMES.iter().copied().flatten().copied())
        .chain(ferrmes_shared::names())
        .chain(ferrmes_talk::NAMES.iter().copied())
        .chain([compare::fixed::NAMES])
}

#[tokio::test(flavor = "multi_thread")]
async fn each_result_is_the_one_of_python() {
    ferrmes_conversation::NEW_UID.get_or_init(|| compare::fixed::uuid);
    compare::compare(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/python")).await;
}
