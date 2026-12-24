//! The comparison of the pieces with the results of Python. The tests of other packages use it too.

#[path = "fixed.rs"]
pub(crate) mod fixed;

use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use ferrmes_objects::Context;
use serde::Deserialize;
use serde_json::Value;
use tokio::time::timeout;

#[derive(Deserialize)]
struct Piece {
    file: String,
    #[serde(rename = "piece")]
    text: String,
    result: Option<String>,
    tree: Vec<Value>,
}

/// `test-kit/stdlib.py` has the same folder. It is new for each piece.
const HOME: &str = "/tmp/somebody";
const LONGEST: Duration = Duration::from_secs(20);

/// Runs all pieces of the folder, or the ones of the file in `STDLIB_CASES`. `STDLIB_FOLDER` has other pieces, such as the ones of
/// `test-kit/record_store.py`.
pub(crate) async fn compare(own: &Path) {
    let bad = differences(own, false).await;
    assert!(bad.is_empty(), "{bad}");
}

/// The same as a text with all differences. `stays` is for a store with a Python program, which does not see that this
/// process goes to another folder.
pub(crate) async fn differences(own: &Path, stays: bool) -> String {
    let folder = std::env::var("STDLIB_FOLDER").map(PathBuf::from);
    let folder = folder.unwrap_or_else(|_| own.to_owned());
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
        ("HOME", HOME),
        ("LANG", "C.UTF-8"),
        ("PATH", "/usr/bin:/bin"),
        ("TZ", "UTC"),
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
        if !stays {
            std::env::set_current_dir(&place).unwrap();
        }
        fs::remove_dir_all(HOME).ok();
        fixed::end();
        // As in Python, the next piece does not see the context variables of this one.
        let work = Context::copy().scope(super::run::run(&piece.tree, &place));
        let result = timeout(LONGEST, work).await;
        let result = result.unwrap_or_else(|_| Some("it did not end".to_owned()));
        let result = result.map(|text| text.replace(&place, "$T"));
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
    if bad.is_empty() {
        return String::new();
    }
    format!(
        "{} of {count} results differ:\n{}",
        bad.len(),
        bad.join("\n")
    )
}
