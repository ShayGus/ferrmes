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
    &ferrmes_conversation::RULES,
    &ferrmes_helpers::helpers::RULES,
    &ferrmes_helpers::secrets::RULES,
    &ferrmes_helpers::settings::RULES,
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
        .chain([compare::fixed::NAMES])
}

#[tokio::test(flavor = "multi_thread")]
async fn each_result_is_the_one_of_python() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/python");
    let bad = compare::compare(&here, false).await;
    assert!(bad.is_empty(), "{bad}");
}
