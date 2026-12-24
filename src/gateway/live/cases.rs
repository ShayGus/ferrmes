//! Runs small pieces of Python with the store of the gateway, and compares each result with the one of Hermes.
//!
//! `test-kit/record_cases.py` finds the pieces in the tests of Hermes, and `test-kit/stdlib.py` asks Python for the
//! results.

#[path = "../../../crates/stdlib/tests/python/compare.rs"]
#[expect(
    dead_code,
    reason = "the store of the gateway has the real time, and other packages use the fixed one"
)]
#[expect(
    clippy::unwrap_used,
    reason = "this runs the pieces of the test, and a piece that does not work must stop it"
)]
mod compare;
#[path = "../../../crates/stdlib/tests/python/compare.rs"]
#[expect(
    clippy::unwrap_used,
    dead_code,
    reason = "this runs the pieces of the test, and another test uses the other functions"
)]
mod compare;
#[path = "../../../crates/stdlib/tests/python/run.rs"]
#[expect(
    dead_code,
    dead_code,
    reason = "`tests/hermes` of ferrmes-stdlib uses the other functions"
)]
#[expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::too_many_lines,
    reason = "this runs the pieces of the test, and a piece with other parts of Python must stop it"
)]
mod run;

use std::path::Path;

use ferrmes_objects::{Names, World};
use tokio::runtime::Runtime;

use super::Val;

/// The store of the gateway has all names itself.
fn world(_: impl Iterator<Item = Names>) -> World {
    super::world()
}

fn names() -> impl Iterator<Item = Names> {
    super::names()
}

/// `test-kit/stdlib.py src/gateway/live` makes the results first. The pieces change the folder and the environment of the
/// process, so no other test can run beside this one.
#[test]
#[ignore = "it needs the results of an installed Hermes, and a process of its own"]
fn each_result_is_the_one_of_hermes() {
    let results = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/gateway/live");
    let work = async move {
        compare::compare(&results).await;
        Ok(Val::None)
    };
    super::world()
        .block_on(&Runtime::new().unwrap(), work)
        .unwrap();
}
