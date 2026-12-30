//! Dependency admission uses the same declarations, prompts and durable state as Hermes.

#![expect(
    clippy::unwrap_used,
    reason = "the test stops at the failing interface"
)]

use std::{fs, path::Path, process::Command};

use ferrmes_plugin_library::{REQUIREMENTS, unpack};
use serde_json::{Value, json};
use tempfile::TempDir;

fn run(script: &Path, argument: &str) -> Value {
    let scratch = TempDir::new().unwrap();
    let requirements = scratch.path().join("requirements.txt");
    fs::write(&requirements, REQUIREMENTS).unwrap();
    let uv_value = |args: &[&str]| {
        let output = Command::new("uv").args(args).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout)
            .unwrap()
            .trim_end()
            .to_owned()
    };
    let python = uv_value(&["python", "find", "--offline", "--no-project", "3.14.9"]);
    let cache = uv_value(&["cache", "dir"]);
    let output = Command::new("uv")
        .args([
            "run",
            "--quiet",
            "--no-project",
            "--no-config",
            "--python",
            &python,
            "--with-requirements",
        ])
        .arg(requirements)
        .args(["python", "-B"])
        .arg(script)
        .arg(argument)
        .current_dir(scratch.path())
        .env("HOME", scratch.path())
        .env("UV_CACHE_DIR", cache)
        .env("HERMES_HOME", scratch.path().join("home"))
        .env("PYTHONPATH", unpack(scratch.path()).unwrap())
        .env_remove("HERMES_INSTALL_STATE_DIR")
        .env_remove("PYTHONOPTIMIZE")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let answer = serde_json::from_slice(&output.stdout).unwrap();
    eprintln!("{}", serde_json::to_string_pretty(&answer).unwrap());
    answer
}

#[test]
fn dependency_declarations_and_consent_match_hermes() {
    let script =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test-kit/plugin_dependencies_oracle.py");
    let actual = run(&script, "--ferrmes");
    let expected: Value = serde_json::from_str(include_str!("hermes/dependencies.json")).unwrap();
    pretty_assertions::assert_eq!(actual, expected);
}

#[test]
fn admits_one_offline_union_and_restarts_on_the_selected_generation() {
    let script =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/hermes/dependency_environment.py");
    let actual = run(&script, ".");
    let expected: Value =
        serde_json::from_str(include_str!("hermes/dependency_generation.json")).unwrap();
    pretty_assertions::assert_eq!(actual, expected);
}

mod brand_oracle {
    include!("../../../tests/common/mod.rs");
}

/// The answers for one group of `hermes/dependency_cases.py`, and those of Hermes. A group has its own test, so that the
/// groups run at the same time.
fn cases(group: &str) -> (Value, Value) {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/hermes/dependency_cases.py");
    let mut saved = include_str!("hermes/dependency_cases.json").to_owned();
    for (hermes, ferrmes) in ADVICE {
        assert!(saved.contains(hermes), "Hermes does not say {hermes}");
        saved = saved.replace(hermes, ferrmes);
    }
    let mut saved: Value = serde_json::from_str(&saved).unwrap();
    let expected = if group == "installation" {
        brand_oracle::apply_json(saved[group].take())
    } else {
        saved[group].take()
    };
    (run(&script, group), expected)
}

/// What Hermes tells its user to do with `hermes pm`, and what a user of ferrmes can do: ferrmes does not have that
/// command. The longer texts come first.
const ADVICE: [(&str, &str); 6] = [
    (
        "continuing on the last committed dependency environment (run `hermes pm repair` to resolve)",
        "continuing on the last committed dependency environment (move this file away to resolve it)",
    ),
    (
        "; run `hermes pm repair`",
        "; to start without the packages of the plugins, move the folder HOME/installs/HASH away",
    ),
    ("retry, or run `hermes pm doctor`", "retry"),
    (
        "enable security.allow_lazy_installs or run `hermes pm install`",
        "enable security.allow_lazy_installs",
    ),
    (
        "retry in a moment, or run `hermes pm install` to install explicitly",
        "retry in a moment",
    ),
    (
        "run `hermes pm doctor --repair`, then retry",
        "delete that cache, then retry",
    ),
];

#[test]
fn gets_the_tools_as_hermes_does() {
    let (actual, expected) = cases("tools");
    pretty_assertions::assert_eq!(actual, expected);
}

#[test]
fn recovers_from_a_failed_solution_as_hermes_does() {
    let (actual, expected) = cases("resolver");
    pretty_assertions::assert_eq!(actual, expected);
}

#[test]
fn admits_and_refuses_plugins_as_hermes_does() {
    let (actual, expected) = cases("admission");
    pretty_assertions::assert_eq!(actual, expected);
}

#[test]
fn publishes_a_plugin_whole_or_not_at_all() {
    let (mut actual, expected) = cases("publication");
    // Hermes builds an environment with only its own packages here. The program folder has those already.
    let own = actual
        .as_object_mut()
        .unwrap()
        .remove("own_no_packages_left");
    assert_eq!(own, Some(json!({"enabled": ["example"]})));
    pretty_assertions::assert_eq!(actual, expected);
}

#[test]
fn counts_the_plugins_of_all_homes_as_hermes_does() {
    let (actual, expected) = cases("members");
    pretty_assertions::assert_eq!(actual, expected);
}

#[test]
fn installs_a_plugin_with_its_packages_as_hermes_does() {
    let (actual, expected) = cases("installation");
    pretty_assertions::assert_eq!(actual, expected);
}

/// A lost environment comes back, and the text of each other failure says how to go on without `hermes pm repair`. Each
/// start reads only the files of its own installation.
#[test]
fn starts_with_what_an_installation_left_as_hermes_does() {
    let (actual, expected) = cases("start");
    pretty_assertions::assert_eq!(actual, expected);
}
