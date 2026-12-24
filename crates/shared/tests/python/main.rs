//! Runs small pieces of Python with the helpers in Rust, and compares each result with the one of Hermes in Python 3.14.
//! `test-kit/stdlib.py crates/shared/tests/python` makes the results.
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

use ferrmes_base::rules::Rule;
use ferrmes_objects::{Names, World};
use ferrmes_stdlib::environ;

fn world(names: impl Iterator<Item = Names>) -> World {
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

#[tokio::test(flavor = "multi_thread")]
async fn each_result_is_the_one_of_python() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/python");
    let bad = compare::compare(&here, false).await;
    assert!(bad.is_empty(), "{bad}");
}
