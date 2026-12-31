//! Intent: ferrmes-euo.3, "`read_file`, `write_file`, `patch` and `search_files` answer as in Hermes v1.0.8". The cases are
//! in `hermes/*.json`, mostly from the tests of Hermes. `test-kit/file_tools_oracle.py` ran them in Hermes, wrote its
//! answers and its files into them, and explains their fields.

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test stops at the first fault, and so do the functions that it uses"
)]

mod world;

use std::{collections::BTreeSet, fs, path::Path, process::Command};

use ferrmes_tools::json_fmt::json_to_value;
use ferrmes_types::Json;
use futures_util::{StreamExt, stream};
use pretty_assertions::assert_eq;
use rustix::fs::{FlockOperation, fcntl_lock};
use serde_json::{Value, json};

use world::{World, short, text};

/// An argument of a case can have half of a surrogate pair, which only a [`Json`] can hold.
fn data(path: &str) -> Json {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    Json::parse(&fs::read_to_string(path).unwrap()).unwrap()
}

fn cases(path: &str) -> Vec<Json> {
    data(path).get("cases").unwrap().to_items().unwrap()
}

/// Runs the cases of one file. The differences of all of them come together.
async fn check(file: &str) {
    let only = std::env::var("FERRMES_CASE").unwrap_or_default();
    let cases: Vec<_> = cases(&format!("tests/hermes/{file}"))
        .into_iter()
        .map(|case| (json_to_value(&case.get("name").unwrap()), case))
        .filter(|(name, _)| text(name).contains(&only))
        .collect();
    let ran = cases.len();
    let faults: Vec<_> = stream::iter(&cases)
        .map(async |(name, case)| (text(name), differences(case).await))
        .buffered(8)
        .filter_map(async |(name, faults)| {
            (!faults.is_empty()).then(|| format!("{name}\n{}", faults.join("\n")))
        })
        .collect()
        .await;
    assert!(ran > 0, "no case has {only:?} in its name");
    assert!(
        faults.is_empty(),
        "{} of {ran} cases differ from Hermes\n\n{}",
        faults.len(),
        faults.join("\n\n")
    );
}

mod brand_oracle {
    include!("../../../tests/common/mod.rs");
}

/// What Hermes does in another way.
async fn differences(case: &Json) -> Vec<String> {
    let steps = case.get("steps").unwrap().to_items().unwrap();
    let case = json_to_value(case);
    let world = World::new(&case);
    let is_by_chance = case["any_order"].as_bool().unwrap_or_default();
    let mut faults = Vec::new();
    let mut answers = case["expected"]["answers"].as_array().unwrap().iter();
    for step in &steps {
        let answer = if let Some(tool) = step.get("describe") {
            world.describe(text(&json_to_value(&tool)))
        } else if step.get("attach").is_some() {
            world.attach(step).await
        } else if let Some(answer) = world.step(step).await {
            answer.map_or_else(|raised| json!({ "raised": raised }), |text| short(&text))
        } else {
            continue;
        };
        let expected = brand_oracle::apply_json(answers.next().unwrap().clone());
        let is_same = if is_by_chance {
            in_order(&answer) == in_order(&expected)
        } else {
            answer == expected
        };
        if !is_same {
            faults.push(format!(
                "{}\n  Hermes: {}\n ferrmes: {}",
                step.as_str(),
                shown(&expected),
                shown(&answer)
            ));
        }
    }
    let expected = case["expected"]["files"].as_object().unwrap();
    let changed = world.changed_files();
    let paths: BTreeSet<_> = expected.keys().chain(changed.keys()).collect();
    for path in paths {
        let [expected, changed] = [expected, &changed].map(|files| files.get(path));
        if expected != changed {
            faults.push(format!(
                "the file {path}\n  Hermes: {expected:?}\n ferrmes: {changed:?}"
            ));
        }
    }
    faults
}

fn shown(answer: &Value) -> String {
    answer
        .as_str()
        .map_or_else(|| answer.to_string(), str::to_owned)
}

/// An answer with its lists, lines and paths in a fixed order.
fn in_order(answer: &Value) -> Value {
    fn sorted(text: &str, end: &str) -> String {
        let mut parts: Vec<_> = text.split(end).collect();
        parts.sort_unstable();
        parts.join(end)
    }
    fn sort(value: &mut Value) {
        match value {
            Value::String(text) => {
                // A warning has paths in one line: "restricted permissions: b, a. Results may be incomplete"
                let words = text.replace(". ", ", ").replace(": ", ", ");
                *text = if text.contains('\n') {
                    sorted(text, "\n")
                } else {
                    sorted(&words, ", ")
                };
            }
            Value::Array(items) => {
                items.iter_mut().for_each(sort);
                items.sort_by_key(ToString::to_string);
            }
            Value::Object(items) => items.values_mut().for_each(sort),
            _ => {}
        }
    }
    let Some(mut parsed) = answer
        .as_str()
        .and_then(|text| serde_json::from_str(text).ok())
    else {
        return answer.clone();
    };
    sort(&mut parsed);
    parsed
}

#[tokio::test(flavor = "multi_thread")]
async fn writes_that_hermes_refuses() {
    check("guards.json").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn what_a_model_reads_about_the_tools() {
    check("describe.json").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn reads() {
    check("read.json").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn documents() {
    check("documents.json").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn writes() {
    check("write.json").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn patches() {
    check("patch.json").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn searches() {
    check("search.json").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn files_that_changed_after_a_read() {
    check("staleness.json").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn syntax_after_a_write() {
    check("lint.json").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn folder_of_the_chat_and_homes() {
    check("cwd.json").await;
}

/// Intent: `@file` and `@folder` in a message work as in Hermes v1.0.8 (ferrmes-e9y.15). Most cases are from
/// `tests/agent/test_context_references.py` of Hermes.
#[tokio::test]
async fn references_in_a_message() {
    check("references.json").await;
}

/// Intent: the goal of ferrmes-euo.3 names the recorded chats `files_write_read_patch`, `files_search` and `files_errors`
/// of `test-kit/sessions/golden`. `test-kit/sessions/sessions.py` has their first files.
#[tokio::test(flavor = "multi_thread")]
async fn recorded_chats() {
    let chats = [
        (
            "files_write_read_patch",
            4,
            json!({ "old.txt": "one\ntwo\nthree\n" }),
        ),
        (
            "files_search",
            2,
            json!({
                "sub/b.py": "import os\nneedle = 1\nx = 'needle'\n",
                "a.txt": "nothing\n",
                "c.md": "nothing\n",
            }),
        ),
        ("files_errors", 3, json!({ "a.txt": "same\nsame\n" })),
    ];
    for (name, calls, files) in chats {
        let chat = json_to_value(&data(&format!(
            "../../test-kit/sessions/golden/{name}.json"
        )));
        let world = World::new(&json!({ "files": files }));
        let messages = chat["llm_requests"].as_array().unwrap().last().unwrap()["messages"]
            .as_array()
            .unwrap();
        let mut ran = 0;
        for call in messages
            .iter()
            .flat_map(|message| message["tool_calls"].as_array().into_iter().flatten())
        {
            let function = &call["function"];
            let arguments: Value = serde_json::from_str(text(&function["arguments"])).unwrap();
            let answer = world
                .step(&json!({ "tool": function["name"], "args": arguments }).into())
                .await
                .unwrap()
                .unwrap();
            let expected = messages
                .iter()
                .find(|message| message["tool_call_id"] == call["id"])
                .unwrap();
            assert_eq!(
                answer.replace("$T/work", "<work>"),
                text(&expected["content"]),
                "{name}: {function}"
            );
            ran += 1;
        }
        assert_eq!(ran, calls, "the calls of {name}");
        for (path, content) in chat["work_files"].as_object().unwrap() {
            let found = fs::read_to_string(world.work().join(path)).unwrap();
            assert_eq!(found, text(content), "{name}: {path}");
        }
    }
}

/// Intent: `test_full_read_of_open_sqlite_database_keeps_process_posix_locks` of Hermes. SQLite uses these locks, and a
/// process loses them when it closes the file that it only read.
#[tokio::test(flavor = "multi_thread")]
async fn a_read_keeps_the_locks_of_an_open_database() {
    let case = cases("tests/hermes/documents.json")
        .iter()
        .map(json_to_value)
        .find(|case| case["name"] == "a database")
        .unwrap();
    let world = World::new(&case);
    let database = world.work().join("app.db");
    let open = fs::File::options()
        .read(true)
        .write(true)
        .open(&database)
        .unwrap();
    let can_another_process_lock = || {
        Command::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("../python-sys/python.sh"))
            .args(["-I", "-c"])
            .arg(
                "import fcntl, sys\n\
                 try: fcntl.lockf(open(sys.argv[1], 'r+b'), fcntl.LOCK_EX | fcntl.LOCK_NB)\n\
                 except BlockingIOError: print('locked')\n\
                 else: print('free')",
            )
            .arg(&database)
            .output()
            .unwrap()
            .stdout
    };
    assert_eq!(can_another_process_lock(), b"free\n");
    fcntl_lock(&open, FlockOperation::NonBlockingLockExclusive).unwrap();
    let answer = world
        .step(&json!({ "tool": "read_file", "args": { "path": "app.db" } }).into())
        .await
        .unwrap()
        .unwrap();
    assert!(answer.contains("CREATE TABLE items"), "{answer}");
    assert_eq!(can_another_process_lock(), b"locked\n");
}
