//! Compares the search for other programs with the saved answers of Hermes on Linux and macOS.

use std::{
    fs,
    io::{BufRead, BufReader, Read},
    os::unix::fs::symlink,
    path::Path,
    process::{Command, Stdio},
};

use serde_json::{Value, json};

use crate::testing::answers_of_hermes;

use super::{Holder, commands::has_other_home, foreign};

#[test]
fn the_search_finds_the_same_programs_as_hermes() {
    let cases: Vec<Value> =
        serde_json::from_str(include_str!("../../tests/hermes/holder_cases.json")).unwrap();
    let answers = answers_of_hermes(
        "holder",
        include_str!("../../tests/hermes/holder_answers.json"),
        cases.iter().map(|case| text(&case["name"])),
    );
    let mut compared = 0;
    for (case, answer) in cases.iter().zip(answers) {
        // `null` is for a case of another system. Two other tests have the locks and the parents.
        if answer.is_null() || case.get("holds").or(case.get("arguments")).is_none() {
            continue;
        }
        let mut faults = Vec::new();
        let found = if case.get("holds").is_some() {
            programs(case, &mut faults)
        } else {
            let arguments: Vec<String> = serde_json::from_value(case["arguments"].clone()).unwrap();
            has_other_home(&arguments, Path::new(text(&case["asks"])), None).into()
        };
        let mut answer = answer;
        if let Some(deleted) = answer.get_mut("deleted") {
            // The store only asks if there is such a program.
            *deleted = (!deleted.as_array().unwrap().is_empty()).into();
        }
        assert_eq!(found, answer, "{}: {faults:?}", case["name"]);
        compared += 1;
    }
    assert_ne!(compared, 0);
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap()
}

/// The folders are those of `holder_case` in `store_oracle.py`. A search that failed says so in `faults`.
fn programs(case: &Value, faults: &mut Vec<Holder>) -> Value {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().canonicalize().unwrap();
    let outer = root.join("outer");
    let inner = outer.join("inner");
    fs::create_dir_all(&inner).unwrap();
    symlink(&inner, root.join("link")).unwrap();
    for home in [&root, &outer, &inner] {
        for name in ["state.db", "state.db-wal", "state.db-shm", "other"] {
            fs::write(home.join(name), name).unwrap();
        }
    }
    symlink("state.db", inner.join("link.db")).unwrap();

    let held = root.join(text(&case["holds"]));
    if held.ends_with("alias") {
        // macOS can show either name of such a file, so other cases have none.
        fs::hard_link(inner.join("state.db"), &held).unwrap();
    }
    let mut program = Command::new("/bin/sh")
        .args(["-c", r#"exec 3< "$1"; echo open; read line"#, "sh"])
        .arg(&held)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut output = BufReader::new(program.stdout.take().unwrap());
    let mut line = String::new();
    output.read_line(&mut line).unwrap();
    assert_eq!(line, "open\n");
    match case["then"].as_str() {
        None => {}
        Some("rename") => fs::rename(&held, held.with_file_name("moved")).unwrap(),
        Some(then) => {
            fs::remove_file(&held).unwrap();
            if then == "replace" {
                fs::write(&held, "new").unwrap();
            }
        }
    }

    let database = root.join(text(&case["asks"]));
    let foreign: Vec<String> = foreign::foreign_holders(&database, None)
        .into_iter()
        .inspect(|holder| {
            if holder.pid.is_none() {
                faults.push(holder.clone());
            }
        })
        .filter(|holder| holder.pid == Some(program.id()))
        .map(|holder| {
            let file = holder.file.into_string().unwrap();
            file.replace(root.to_str().unwrap(), "ROOT")
        })
        .collect();
    let has_deleted = foreign::uses_deleted_log(&database);
    drop(program.stdin.take());
    output.read_to_string(&mut line).unwrap();
    program.wait().unwrap();
    json!({"foreign": foreign, "deleted": has_deleted})
}
