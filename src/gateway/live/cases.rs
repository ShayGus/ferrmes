//! Runs small pieces of Python with the store of the gateway, and compares each result with the one of Hermes.
//!
//! `test-kit/record_cases.py` finds the pieces in the tests of Hermes, and `test-kit/stdlib.py` asks Python for the
//! results.

#[path = "../../../crates/stdlib/tests/python/run.rs"]
#[expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::too_many_lines,
    reason = "this runs the pieces of the test, and a piece with other parts of Python must stop it"
)]
mod run;

use std::path::Path;

use ferrmes_objects::World;
use tokio::runtime::Runtime;

use super::{Names, Val, environ, pieces};

const HERMES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/test-kit/hermes");

fn names() -> impl Iterator<Item = Names> {
    super::names().chain([run::fixed::NAMES])
}

fn world() -> World {
    let world = World::with_rules(names(), pieces::with_helpers(), environ::get);
    world.set_root(HERMES);
    world
}

/// `test-kit/stdlib.py src/gateway/live` makes the results first. The pieces change the folder and the environment of the
/// process, so no other test can run beside this one.
#[test]
#[ignore = "it needs the results of an installed Hermes, and a process of its own"]
fn each_result_is_the_one_of_hermes() {
    let results = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/gateway/live");
    let work = async move {
        run::compare(&results).await;
        Ok(Val::None)
    };
    world().block_on(&Runtime::new().unwrap(), work).unwrap();
}
