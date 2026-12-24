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

use std::{path::Path, sync::Arc};

use ferrmes_agent::{Agent, launch};
use ferrmes_objects::World;
use tokio::runtime::Runtime;

use super::names;

const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/test-kit");

/// The store with the Python program behind it. As in a real gateway, Python answers for the helpers that Rust does not
/// have.
fn world() -> World {
    let world = super::world();
    world.set_root(&format!("{KIT}/hermes"));
    world.connect(Arc::new(Agent::new(|| {
        let hermes = Path::new(KIT).join("venv/bin/hermes");
        Ok(launch::run_script(
            &format!("{KIT}/venv/bin/python"),
            &hermes,
        ))
    })));
    world
}

/// `test-kit/stdlib.py src/gateway/live` makes the results first. The pieces change the folder and the environment of the
/// process, so no other test can run beside this one.
#[test]
#[ignore = "it needs the results of an installed Hermes, and a process of its own"]
fn each_result_is_the_one_of_hermes() {
    let results = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/gateway/live/results.json");
    let work = async move { Ok(run::compare(&results, true).await.into()) };
    let runtime = Runtime::new().unwrap();
    let bad = run::WORLD.block_on(&runtime, work).unwrap();
    runtime.shutdown_background();
    assert!(!bad.is_true(), "{}", bad.to_text());
}
