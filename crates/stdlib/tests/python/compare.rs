//! The comparison of the pieces with the results of Python. The tests of other packages use it too.

#[path = "fixed.rs"]
pub(crate) mod fixed;

use std::{
    fs,
    path::{Path, PathBuf},
    sync::LazyLock,
    time::Duration,
};

use regex::Regex;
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

/// The same text without what is another one in each run: the place of an object in the memory, and the order of the things
/// in a `frozenset`.
fn sorted(text: &str) -> String {
    static PLACES: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"<(?:builtins\.)?([\w.]+) object(?: [\w.<>]+)? at 0x[0-9a-f]+>").unwrap()
    });
    let text = PLACES.replace_all(text, "<$1 object>");
    let mut parts = text.split("frozenset({");
    let mut all = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let (inside, after) = part.split_once("})").unwrap_or((part, ""));
        let mut things: Vec<_> = inside.split(", ").collect();
        things.sort_unstable();
        all.extend(["frozenset({", &things.join(", "), "})", after]);
    }
    all
}

const LONGEST: Duration = Duration::from_secs(20);

/// Runs all pieces of the folder, or the ones of the file in `STDLIB_CASES`. `STDLIB_FOLDER` has other pieces, such as the ones of
/// `test-kit/record_store.py`.
pub(crate) async fn compare(own: &Path) {
    let filter = tracing_subscriber::EnvFilter::from_env("FERRMES_LOG");
    let log = tracing_subscriber::fmt().with_env_filter(filter);
    log.with_writer(std::io::stderr).init();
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
        if !stays {
            std::env::set_current_dir(&place).unwrap();
        }
        fixed::end();
        let result = timeout(LONGEST, super::run::run(&piece.tree, &place)).await;
        let result = result.unwrap_or_else(|_| Some("it did not end".to_owned()));
        let result = result.map(|text| sorted(&text.replace(&place, "$T")));
        let python = piece.result.as_deref().map(sorted);
        std::env::set_current_dir("/").unwrap();
        for (name, _) in ferrmes_stdlib::environ::all() {
            ferrmes_stdlib::environ::set(&name, None);
        }
        for (name, value) in &before {
            ferrmes_stdlib::environ::set(name, Some(value));
        }
        if result != python {
            let (file, text, right) = (&piece.file, &piece.text, python.as_deref());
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
