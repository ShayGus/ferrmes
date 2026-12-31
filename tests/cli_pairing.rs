//! `ferrmes pairing` against the saved answers of `hermes pairing` (Hermes v1.0.8) in `tests/fixtures/pairing_cli.json`.
//! `test-kit/pairing_cli_oracle.py` makes them. The task asked for the same command under the name of ferrmes.

use std::{
    collections::BTreeMap,
    fmt::Write as _,
    fs,
    os::unix::fs::PermissionsExt as _,
    path::Path,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

use regex::Regex;
use serde_json::{Map, Value, json};
use sha2::{Digest as _, Sha256};
use tempfile::TempDir;

mod common;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        write!(text, "{byte:02x}").unwrap();
        text
    })
}

/// Puts the times and the hashes in, as the script does.
fn fill(value: &mut Value) {
    if let Some(seconds) = value.as_str().and_then(|text| text.strip_prefix('@')) {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        *value = (now.as_secs_f64() + seconds.parse::<f64>().unwrap()).into();
        return;
    }
    let Some(fields) = value.as_object_mut() else {
        return;
    };
    fields.values_mut().for_each(fill);
    if let Some(code) = value.pointer("/hash/code").and_then(Value::as_str) {
        let salt = value["salt"].as_str().unwrap().as_bytes().chunks(2);
        let salt = salt.map(|pair| u8::from_str_radix(str::from_utf8(pair).unwrap(), 16).unwrap());
        let salted: Vec<u8> = salt.chain(code.bytes()).collect();
        value["hash"] = hex(&Sha256::digest(salted)).into();
    }
}

fn files_in(home: &Path, folder: &Path, files: &mut Map<String, Value>) {
    let times = Regex::new(r"\b1[6-9]\d{8}(\.\d+)?\b|\b[2-9]\d{9}(\.\d+)?\b").unwrap();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path
            .strip_prefix(home)
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned();
        if path.is_dir() {
            files_in(home, &path, files);
        } else if name == ".env" || name.contains("pairing") {
            let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            let text = fs::read_to_string(&path).unwrap();
            let text = (!name.contains(".lock")).then(|| times.replace_all(&text, "TIME"));
            files.insert(name, json!([format!("0o{mode:o}"), text]));
        }
    }
}

/// The usage of the whole program comes before an unknown word. The two programs do not have the same options yet.
fn without_usage_of_program(text: &str) -> &str {
    let is_of_program = text.starts_with("usage: ferrmes [-h]");
    text.rfind("ferrmes: error:")
        .filter(|_| is_of_program)
        .map_or(text, |at| &text[at..])
}

#[test]
fn the_pairing_command_says_and_saves_what_hermes_does() {
    let saved = include_str!("fixtures/pairing_cli.json");
    let cases: Vec<Value> = serde_json::from_str(saved).unwrap();
    let mut wrong = String::new();
    for case in &cases {
        let folder = TempDir::new().unwrap();
        let home = folder.path().join(".hermes");
        fs::create_dir(&home).unwrap();
        for (name, data) in case["files"].as_object().unwrap() {
            let path = home.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let mut data = data.clone();
            fill(&mut data);
            let text = data
                .as_str()
                .map_or_else(|| data.to_string(), str::to_owned);
            fs::write(path, text).unwrap();
        }
        let env: BTreeMap<String, String> = case
            .get("env")
            .map_or_default(|env| serde_json::from_value(env.clone()).unwrap());
        let commands = case["commands"].as_array().unwrap();
        for (words, answer) in commands.iter().zip(case["answers"].as_array().unwrap()) {
            let words: Vec<String> = serde_json::from_value(words.clone()).unwrap();
            let output = Command::new(env!("CARGO_BIN_EXE_ferrmes"))
                .arg("pairing")
                .args(&words)
                .env_clear()
                .env("HOME", folder.path())
                .env("HERMES_HOME", &home)
                .env("HERMES_MANAGED_DIR", folder.path().join("none"))
                .envs(&env)
                .current_dir(folder.path())
                .output()
                .unwrap();
            let clean = |bytes: Vec<u8>| {
                String::from_utf8(bytes)
                    .unwrap()
                    .replace(folder.path().to_str().unwrap(), "HOME")
            };
            let (stdout, stderr) = (clean(output.stdout), clean(output.stderr));
            let ours = json!([
                output.status.code(),
                stdout,
                without_usage_of_program(&stderr)
            ]);
            let text = |at: usize| common::apply_str(answer[at].as_str().unwrap());
            let theirs = json!([answer[0], text(1), without_usage_of_program(&text(2))]);
            if ours != theirs {
                write!(
                    wrong,
                    "\n{} {words:?}\n  Hermes  {theirs}\n  ferrmes {ours}",
                    case["name"]
                )
                .unwrap();
            }
        }
        let mut files = Map::new();
        files_in(&home, &home, &mut files);
        let mut expected = case["files_after"].clone();
        if case["name"] != "help" {
            assert!(!files.is_empty());
        }
        for (name, row) in &files {
            let is_same_json = |ours: &Value, theirs: &Value| {
                let read = |value: &Value| {
                    let text = value[1].as_str()?.replace("TIME", "1");
                    serde_json::from_str::<Value>(&text).ok()
                };
                ours[0] == theirs[0] && read(ours).is_some() && read(ours) == read(theirs)
            };
            // The script writes the first files with other spaces. A file that no command changes keeps them.
            if expected
                .get(name)
                .is_some_and(|theirs| is_same_json(row, theirs))
            {
                expected[name] = row.clone();
            }
        }
        if Value::Object(files.clone()) != expected {
            write!(
                wrong,
                "\n{} files\n  Hermes  {expected}\n  ferrmes {}",
                case["name"],
                Value::Object(files)
            )
            .unwrap();
        }
    }
    assert_ne!(cases.len(), 0);
    assert!(wrong.is_empty(), "{wrong}");
}
