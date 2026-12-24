//! Runs small pieces of Python with the functions of this package, and compares each result with the one of Python 3.14.
//! `test-kit/stdlib.py` makes the results.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::too_many_lines,
    reason = "this runs the pieces of the test, and a piece with other parts of Python must stop it"
)]

mod run;

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

use ferrmes_base::rules::Rule;
use ferrmes_objects::{CONTEXT_NAMES, Names, World};
use regex::Regex;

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
    let all: [&[&[Rule]]; 9] = [
        ferrmes_access::access::RULES,
        ferrmes_background::cron::RULES,
        ferrmes_conversation::RULES,
        ferrmes_helpers::helpers::RULES,
        ferrmes_helpers::redact::RULES,
        ferrmes_helpers::secrets::RULES,
        ferrmes_helpers::settings::RULES,
        ferrmes_helpers::start::RULES,
        ferrmes_life::life::RULES,
    ];
    all.into_iter().flatten().copied().flatten()
}

fn world() -> World {
    let world = World::with_rules(names(), rules(), ferrmes_stdlib::environ::get);
    world.set_root(HERMES);
    world
}

/// The storage has all functions of Hermes, and all names in it are known.
#[tokio::test]
async fn the_storage_is_complete() {
    let (world, mut missing) = (world(), Vec::new());
    let folders = ["authority", "base", "chats", "rooms"];
    let pattern = Regex::new(r#""([A-Za-z_][\w.]*:[A-Za-z_][\w.]*)""#).unwrap();
    let mut names = BTreeSet::new();
    for folder in folders {
        let mut open = vec![PathBuf::from(format!(
            "{}/../storage-{folder}/src",
            env!("CARGO_MANIFEST_DIR")
        ))];
        while let Some(path) = open.pop() {
            if path.is_dir() {
                open.extend(
                    fs::read_dir(path)
                        .unwrap()
                        .map(|entry| entry.unwrap().path()),
                );
                continue;
            }
            let text = fs::read_to_string(path).unwrap();
            names.extend(
                pattern
                    .captures_iter(&text)
                    .map(|found| found[1].to_owned()),
            );
        }
    }
    for name in &names {
        if let Err(error) = world.look_up(name).await {
            missing.push(format!("{name}: {error}"));
        }
    }
    for name in world.missing("") {
        if name.starts_with("persistence.") || names.contains(name) {
            missing.push(format!("{name}: no work"));
        }
    }
    assert!(
        missing.is_empty(),
        "{} missing\n{}",
        missing.len(),
        missing.join("\n")
    );
}

/// Runs all pieces.
#[tokio::test(flavor = "multi_thread")]
async fn each_result_is_the_one_of_python() {
    ferrmes_conversation::NEW_UID.get_or_init(|| run::fixed::uuid);
    run::compare(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/python")).await;
}
