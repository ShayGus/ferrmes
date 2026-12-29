//! The folder in which ferrmes runs, and the separate Python in it. Intent: ferrmes-1ca.2, "The Python that ferrmes
//! ships": a normal Python command that can import the library, with the places of the container image of Hermes.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use ferrmes_plugin_library::{ProgramFolder, REQUIREMENTS};
use ferrmes_program_folder::{MakeError, Programs, make};
use rustix::process::Signal;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::kit::{Gateway, Model, program, soon};

fn programs() -> Programs<'static> {
    Programs {
        ferrmes: env!("CARGO_BIN_EXE_ferrmes").as_ref(),
        python: env!("CARGO_BIN_EXE_ferrmes-python").as_ref(),
    }
}

/// The folder of the other tests at another place, as after a move. Its files are links, so no test may write to one.
fn moved() -> (TempDir, ProgramFolder) {
    let place = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let folder = program().ancestors().nth(3).unwrap();
    let moved = place.path().join("moved");
    let copied = Command::new("cp")
        .args(["--archive", "--link"])
        .args([folder, &moved])
        .status()
        .unwrap();
    assert!(copied.success());
    (place, ProgramFolder::new(moved))
}

/// A process of its own, as a plugin starts it with `sys.executable`. It has nothing from the person who runs the tests.
fn python(folder: &ProgramFolder, home: Option<&Path>) -> Command {
    let mut command = Command::new(folder.python());
    command.env_clear();
    if let Some(home) = home {
        command.env("HERMES_HOME", home);
    }
    command
}

fn answer(output: &Output) -> Value {
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stderr, b"", "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn a_separate_python_has_the_library_and_the_sqlite_of_ferrmes_after_a_move() {
    let (_place, folder) = moved();
    let code = r#"
import json, platform, sys
import hermes_cli.plugins, _sqlite3, sqlite3
maps = open("/proc/self/maps").read()
print(json.dumps({
    "executable": sys.executable,
    "prefix": sys.prefix,
    "library": hermes_cli.plugins.__file__,
    "python": platform.python_version(),
    "sqlite": sqlite3.sqlite_version,
    "sqlite_file": getattr(_sqlite3, "__file__", None),
    "another_sqlite": "libsqlite3" in maps,
}))
"#;
    let found = answer(&python(&folder, None).args(["-c", code]).output().unwrap());
    let hermes: Value = serde_json::from_str(include_str!(
        "../../crates/plugins/tests/hermes/runtime.json"
    ))
    .unwrap();
    let expected = json!({
        "executable": folder.python(),
        "prefix": folder.root().join(".venv"),
        "library": folder.library().join("hermes_cli/plugins.py"),
        "python": hermes["python"],
        "sqlite": rusqlite::version(),
        "sqlite_file": null,
        "another_sqlite": false,
    });
    assert_eq!(found, expected);

    // The commands of the packages find the Python beside them.
    let script = folder.programs().join("distro");
    let output = Command::new(script).arg("--json").env_clear().output();
    assert!(answer(&output.unwrap()).is_object());
}

/// The notes of ferrmes-1ca.2 name packages that were missing: a plugin can import each package that Hermes installs.
#[test]
fn a_separate_python_has_each_package_of_hermes_in_its_version() {
    let code = r"
import json, sys
from importlib.metadata import PackageNotFoundError, version
from packaging.requirements import Requirement
missing, count = [], 0
for line in sys.argv[1].splitlines():
    wanted = Requirement(line)
    if wanted.marker is None or wanted.marker.evaluate():
        count += 1
        try:
            found = version(wanted.name)
        except PackageNotFoundError:
            found = None
        if found is None or found not in wanted.specifier:
            missing.append([line, found])
print(json.dumps([count > 0, missing]))
";
    let folder = ProgramFolder::new(program().ancestors().nth(3).unwrap().to_owned());
    let output = python(&folder, None)
        .args(["-c", code, REQUIREMENTS])
        .output()
        .unwrap();
    assert_eq!(answer(&output), json!([true, []]));
}

/// Ferrmes-1ca.2, "The link between Rust and Python": in a separate process, the live parts of the library work with the
/// files of the profile, and they ask the running gateway through its control socket.
#[tokio::test]
async fn a_separate_python_reads_the_profile_and_asks_the_gateway() {
    let model = Model::start([]).await;
    let mut gateway = Gateway::start(&model).await;
    let code = r#"
import json
from gateway.control_socket import identify_gateway
from hermes_constants import get_config_path, get_hermes_home
from hermes_yaml import safe_load
home = get_hermes_home()
config = safe_load(get_config_path().read_bytes())
print(json.dumps([str(home), config["model"]["default"], identify_gateway(home)["pid"]]))
"#;
    let folder = ProgramFolder::new(program().ancestors().nth(3).unwrap().to_owned());
    let mut ask = python(&folder, Some(gateway.home()));
    ask.args(["-c", code]);
    let output = soon(tokio::process::Command::from(ask).output()).await;
    let expected = json!([gateway.home(), "small", gateway.process.id()]);
    assert_eq!(answer(&output.unwrap()), expected);
    gateway.send_signal(Signal::TERM);
    gateway.wait().await;
}

/// The notes of ferrmes-1ca.2 ask what happens to the library of an older ferrmes.
#[test]
fn a_new_ferrmes_replaces_the_library_of_the_older_one() {
    let (_place, folder) = moved();
    let older = folder.libraries().join("older");
    fs::rename(folder.library(), &older).unwrap();
    make(folder.root(), programs()).unwrap();
    assert!(!older.exists());
    let code = "import hermes_cli.plugins as plugins, json; print(json.dumps(plugins.__file__))";
    let output = python(&folder, None).args(["-c", code]).output().unwrap();
    let expected: PathBuf = folder.library().join("hermes_cli/plugins.py");
    assert_eq!(answer(&output), json!(expected));
}

#[test]
fn a_folder_with_other_files_stays_as_it_is() {
    let place = tempfile::tempdir().unwrap();
    fs::write(place.path().join("a.txt"), "a").unwrap();
    let made = make(place.path(), programs());
    assert!(matches!(made, Err(MakeError::HasOtherFiles(_))), "{made:?}");
    let names: Vec<_> = fs::read_dir(place.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, ["a.txt"]);
}
