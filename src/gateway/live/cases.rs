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
#[path = "../../../crates/stdlib/tests/python/run.rs"]
#[expect(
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

use std::{path::Path, sync::Arc};

use ferrmes_agent::{Agent, launch};
use ferrmes_objects::{Names, World};
use ferrmes_stdlib::sys;
use tokio::runtime::Builder;

use super::Val;

const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/test-kit");

/// The store of the gateway has all names itself. The Python program is behind it, as in a real gateway: it answers for
/// the helpers that Rust does not have.
fn world(_: impl Iterator<Item = Names>) -> World {
    let world = super::store([compare::fixed::NAMES]);
    let python = format!("{KIT}/venv/bin/python");
    sys::set("executable", python.as_str().into());
    world.connect(Arc::new(Agent::new(move || {
        let hermes = Path::new(KIT).join("venv/bin/hermes");
        Ok(launch::run_script(&python, &hermes))
    })));
    world
}

fn names() -> impl Iterator<Item = Names> {
    super::names()
}

/// `test-kit/stdlib.py src/gateway/live` makes the results first. The pieces change the folder and the environment of the
/// process, so no other test can run beside this one. `FERRMES_PARTS` says which parts Rust does, see [`super::PARTS`].
#[test]
#[ignore = "it needs the results of an installed Hermes, and a process of its own"]
fn each_result_is_the_one_of_hermes() {
    super::plugin::show_log();
    let results = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/gateway/live");
    // The Python program stays in this folder, as the one of `test-kit/stdlib.py`.
    std::env::set_current_dir("/").unwrap();
    let work = async move {
        compare::compare(&results).await;
        Ok(Val::None)
    };
    // The stack of the threads is as large as in `src/main.rs`.
    let runtime = Builder::new_multi_thread()
        .enable_all()
        .thread_stack_size(64 * 1024 * 1024)
        .build()
        .unwrap();
    run::WORLD.block_on(&runtime, work).unwrap();
    runtime.shutdown_background();
}
