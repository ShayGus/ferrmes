//! The rules of the library. The Python scripts in this folder look at the modules, so the tests need `uv`, which gets
//! Python and its packages.

#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "a test stops at the first fault, and so do the functions that it uses"
)]

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    process::Command,
};

use ferrmes_plugin_library::{PROJECT, REQUIREMENTS, unpack};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tempfile::TempDir;

const FOLDER: &str = env!("CARGO_MANIFEST_DIR");
/// The Python that gave the saved answers of Hermes. Another one has other texts and names of its own.
const PYTHON: &str = "3.14.9";
/// The functions of Hermes that write `auth.json`, `gateway.pid` and `gateway_state.json`.
const WRITERS: [(&str, &str); 7] = [
    ("gateway.status", "_unlink_quietly"),
    ("gateway.status", "_write_json_excl"),
    ("gateway.status", "_write_json_file"),
    ("gateway.status", "remove_pid_file"),
    ("gateway.status", "write_pid_file"),
    ("gateway.status", "write_runtime_status"),
    ("hermes_cli.auth", "_save_auth_store"),
];

/// Runs a script of this folder in a Python process of its own, with the library that the program holds. This Python has
/// the packages of `requirements.txt`, no Hermes and no ferrmes.
fn run(script: &str, argument: &str) {
    let place = TempDir::new().unwrap();
    let requirements = place.path().join("requirements.txt");
    fs::write(&requirements, REQUIREMENTS).unwrap();
    let output = Command::new("uv")
        .args([
            "run",
            "--quiet",
            "--no-project",
            "--no-config",
            "--python",
            PYTHON,
            "--with-requirements",
        ])
        .arg(&requirements)
        .arg("python")
        .arg(Path::new(FOLDER).join("tests").join(script))
        .arg(argument)
        .current_dir(place.path())
        .env("PYTHONPATH", unpack(place.path()).unwrap())
        .env("HERMES_HOME", place.path().join("home"))
        .env("PYTHONDONTWRITEBYTECODE", "1")
        // With it, Python leaves out each `assert`.
        .env_remove("PYTHONOPTIMIZE")
        // The saved answers have sets in the order of this number.
        .env("PYTHONHASHSEED", "0")
        .output()
        .unwrap_or_else(|error| {
            panic!("this test needs uv, see https://docs.astral.sh/uv: {error}")
        });
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// The files below a folder with the checksum of each one.
fn checksums(folder: &Path) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(next) = folders.pop() {
        for entry in fs::read_dir(next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let name = path.strip_prefix(folder).unwrap().to_str().unwrap();
                let checksum =
                    base16ct::lower::encode_string(&Sha256::digest(fs::read(&path).unwrap()));
                found.insert(name.replace('\\', "/"), checksum);
            }
        }
    }
    found
}

#[test]
fn nobody_changed_a_copied_file_by_hand() {
    let place = TempDir::new().unwrap();
    let found = checksums(&unpack(place.path()).unwrap());
    let written_by_the_script =
        fs::read_to_string(Path::new(FOLDER).join("library.sha256")).unwrap();
    let expected: BTreeMap<_, _> = written_by_the_script
        .lines()
        .map(|line| line.split_once("  ").unwrap())
        .map(|(checksum, name)| (name.to_owned(), checksum.to_owned()))
        .collect();
    let different: Vec<_> = found
        .iter()
        .filter(|(name, checksum)| expected.get(*name) != Some(*checksum))
        .map(|(name, _)| name)
        .chain(expected.keys().filter(|name| !found.contains_key(*name)))
        .collect();
    assert!(
        different.is_empty(),
        "copy_library.py did not make these files: {different:?}"
    );
}

/// The program folder gets its packages from `requirements.txt`, and the packages of a plugin are solved against
/// `uv.lock`. With two lists, a plugin gets a version that the program folder does not have.
#[test]
fn the_requirements_and_the_project_have_the_same_packages() {
    let (_, lock) = PROJECT
        .into_iter()
        .find(|(name, _)| *name == "uv.lock")
        .unwrap();
    let locked: BTreeSet<String> = lock
        .split("[[package]]\n")
        .skip(1)
        .filter_map(|package| {
            let value = |key| package.lines().find_map(|line| line.strip_prefix(key));
            let name = value("name = ").unwrap().trim_matches('"');
            let source = value("source = ").unwrap();
            if source.contains("virtual") {
                return None;
            }
            // A lock separates the commit from the address with `#`, and a requirement with `@`.
            Some(match source.strip_prefix("{ git = \"") {
                Some(git) => {
                    let (address, commit) = git.trim_end_matches("\" }").split_once('#').unwrap();
                    let address = address.split('?').next().unwrap();
                    format!("{name} @ git+{address}@{commit}")
                }
                None => format!("{name}=={}", value("version = ").unwrap().trim_matches('"')),
            })
        })
        .collect();
    let required: BTreeSet<String> = REQUIREMENTS
        .lines()
        .map(|line| line.split(" ; ").next().unwrap().to_owned())
        .collect();
    assert_eq!(required, locked);
}

#[test]
fn unpacking_again_uses_the_same_folder() {
    let place = TempDir::new().unwrap();
    let first = unpack(place.path()).unwrap();
    fs::write(first.join("made_by_python.pyc"), "").unwrap();
    assert_eq!(unpack(place.path()).unwrap(), first);
    assert!(first.join("made_by_python.pyc").exists());
    assert_eq!(fs::read_dir(place.path()).unwrap().count(), 1);
}

#[test]
fn python_imports_each_module_of_hermes() {
    run("names.py", "imports");
}

#[test]
fn a_missing_name_gives_an_error_with_its_full_name() {
    run("names.py", "missing");
}

#[test]
fn a_package_has_the_modules_that_it_has_in_hermes() {
    run("names.py", "submodules");
}

#[test]
fn the_file_of_a_package_does_its_work_at_the_import() {
    run("effects.py", "import");
}

#[test]
fn an_old_file_goes_away_in_a_process_of_its_own() {
    run("effects.py", "scratch");
}

#[test]
fn an_empty_home_is_no_home() {
    run("effects.py", "home");
}

#[test]
fn a_missing_program_gives_an_error_with_its_full_name() {
    run("names.py", "programs");
}

#[test]
fn the_list_and_the_library_have_the_same_names() {
    run("names.py", "fit");
}

/// A bridge of Hermes that was left behind ends. The bridge of ferrmes is the gateway itself, so it stays.
#[cfg(target_os = "linux")]
#[test]
fn a_plugin_that_ends_an_old_bridge_does_not_end_the_gateway() {
    run("bridge.py", "");
}

#[test]
fn a_class_calls_the_functions_that_a_plugin_replaces() {
    run(
        "subclass.py",
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/hermes/subclass.json"),
    );
}

#[test]
fn copied_code_answers_as_hermes() {
    run(
        "cases.py",
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/hermes/answers.json"),
    );
}

/// `cases.py` also stops when a call writes one of the three files.
#[test]
fn the_code_that_writes_the_files_of_rust_is_missing() {
    let list = fs::read_to_string(Path::new(FOLDER).join("library/names.json")).unwrap();
    let list: Value = serde_json::from_str(&list).unwrap();
    for (module, name) in WRITERS {
        let missing = list["modules"][module]["missing"].as_str().unwrap();
        assert!(
            missing.split(' ').any(|other| other == name),
            "{module}:{name} is not missing"
        );
    }
}
