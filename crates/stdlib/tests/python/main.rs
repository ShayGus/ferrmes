//! Runs small pieces of Python with the functions of this package, and compares each result with the one of Python 3.14.
//! `test-kit/stdlib.py` makes the results.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::too_many_lines,
    reason = "this runs the pieces of the test, and a piece with other parts of Python must stop it"
)]

mod fixed;
#[expect(dead_code, reason = "`tests/hermes` uses the other functions")]
mod run;

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::Deserialize;
use serde_json::Value;

const OWN: ferrmes_objects::Names = fixed::NAMES;

#[derive(Deserialize)]
struct Piece {
    file: String,
    #[serde(rename = "piece")]
    text: String,
    result: Option<String>,
    tree: Vec<Value>,
}

/// Runs all pieces, or the ones of the file in `STDLIB_CASES`. `STDLIB_FOLDER` has other pieces, such as the ones of
/// `test-kit/record_store.py`.
#[tokio::test(flavor = "multi_thread")]
async fn each_result_is_the_one_of_python() {
    let folder = std::env::var("STDLIB_FOLDER").map(PathBuf::from);
    let folder =
        folder.unwrap_or_else(|_| Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/python"));
    let here = folder.join("results.json");
    let pieces: Vec<Piece> = serde_json::from_slice(&fs::read(here).unwrap()).unwrap();
    let only = std::env::var("STDLIB_CASES")
        .ok()
        .filter(|only| !only.is_empty());
    let (mut count, mut bad) = (0, Vec::new());
    for (name, _) in ferrmes_stdlib::environ::all() {
        ferrmes_stdlib::environ::set(&name, None);
    }
    for (name, value) in [
        ("HOME", "/home/somebody"),
        ("PATH", "/usr/bin:/bin"),
        ("TZ", "UTC"),
        ("LANG", "C.UTF-8"),
    ] {
        ferrmes_stdlib::environ::set(name, Some(value));
    }
    let before = ferrmes_stdlib::environ::all();
    for piece in pieces {
        if only.as_ref().is_some_and(|only| *only != piece.file) {
            continue;
        }
        count += 1;
        if only.is_some() {
            eprintln!("{}", piece.text);
        }
        let folder = tempfile::Builder::new()
            .prefix("stdlib-")
            .tempdir()
            .unwrap();
        let place = fs::canonicalize(folder.path())
            .unwrap()
            .to_string_lossy()
            .into_owned();
        std::env::set_current_dir(&place).unwrap();
        fixed::end();
        let result = run::run(&piece.tree, &place)
            .await
            .map(|text| text.replace(&place, "$T"));
        std::env::set_current_dir("/").unwrap();
        for (name, _) in ferrmes_stdlib::environ::all() {
            ferrmes_stdlib::environ::set(&name, None);
        }
        for (name, value) in &before {
            ferrmes_stdlib::environ::set(name, Some(value));
        }
        if result != piece.result {
            let (file, text, right) = (&piece.file, &piece.text, piece.result.as_deref());
            bad.push(format!(
                "--- {file}\n{text}\nPython: {right:?}\nRust:   {:?}\n",
                result.as_deref()
            ));
        }
    }
    assert!(count > 0, "no pieces");
    assert!(
        bad.is_empty(),
        "{} of {count} results differ:\n{}",
        bad.len(),
        bad.join("\n")
    );
}
