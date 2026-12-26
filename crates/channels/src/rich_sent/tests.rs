use std::os::unix::fs::MetadataExt as _;

use serde::Deserialize;
use serde_json::{Value, json};

use super::*;
use crate::testing::read_json;

#[derive(Deserialize)]
struct Inputs {
    index: Vec<Operation>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Operation {
    LongText(String, String, String, String, usize),
    Text(String, String, String, String),
    Media(String, String, String, Vec<(String, String)>),
    Read(String, String, String),
}

fn expected() -> Value {
    read_json::<Value>("support_answers.json")["index"].take()
}

fn store(home: &Path) -> SentIndex {
    let mut index = SentIndex::new(home);
    index.now = || 1_700_000_000;
    index
}

#[tokio::test]
async fn linked_index_creates_the_target_and_keeps_quoted_text_and_media() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let index = store(home);
    fs::create_dir(home.join("state")).unwrap();
    fs::create_dir(home.join("shared")).unwrap();
    let target = home.join("shared/index.json");
    std::os::unix::fs::symlink("../shared/index.json", &index.path).unwrap();
    let media = home.join("picture");
    fs::write(&media, b"").unwrap();
    let saved = index.record("42", "1", "quoted").await;
    let mode = |path: &Path| path.metadata().unwrap().mode() & 0o777;
    let ordinary = mode(&target) == mode(&media);
    fs::set_permissions(&target, Permissions::from_mode(0o640)).unwrap();
    index
        .record_media("42", "1", &[Attachment::new(media, "image/png")])
        .await;
    let reopened = store(home);
    let files: Vec<_> = reopened
        .lookup_media("42", "1")
        .await
        .into_iter()
        .map(|file| {
            json!([
                file.path.file_name().unwrap().to_str().unwrap(),
                file.media_type
            ])
        })
        .collect();
    assert_eq!(
        json!({
            "saved":saved, "ordinary":ordinary, "linked":index.path.is_symlink(),
            "mode":mode(&target), "text":reopened.lookup("42", "1").await, "files":files
        }),
        read_json::<Value>("support_answers.json")["linked"]["index"]
    );
}

#[tokio::test]
async fn quoted_text_and_media_survive_edits_and_restarts() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    fs::write(home.join("existing"), b"").unwrap();
    let expected = expected();
    let mut output = Vec::new();
    for operation in read_json::<Inputs>("support_cases.json").index {
        let index = store(home);
        let outcome = match operation {
            Operation::LongText(op, chat, id, text, count) => {
                assert_eq!(op, "text");
                json!(index.record(&chat, &id, &text.repeat(count)).await)
            }
            Operation::Text(op, chat, id, text) => {
                assert_eq!(op, "text");
                let creating = !index.path.exists();
                let ok = index.record(&chat, &id, &text).await;
                if creating {
                    let mode = |path: &Path| fs::metadata(path).unwrap().mode() & 0o777;
                    assert_eq!(
                        fs::read_to_string(&index.path).unwrap(),
                        expected["first"][0]
                    );
                    // A new index takes the same permissions as a fresh ordinary file under the current umask.
                    assert_eq!(mode(&index.path), mode(&home.join("existing")));
                }
                json!(ok)
            }
            Operation::Media(op, chat, id, pairs) => {
                assert_eq!(op, "media");
                let files = pairs
                    .into_iter()
                    .map(|(name, mime)| Attachment::new(home.join(name), mime))
                    .collect::<Vec<_>>();
                index.record_media(&chat, &id, &files).await;
                Value::Null
            }
            Operation::Read(op, chat, id) => match op.as_str() {
                "lookup" => json!(index.lookup(&chat, &id).await),
                "length" => json!(index.lookup(&chat, &id).await.unwrap().chars().count()),
                "files" => Value::Array(
                    index
                        .lookup_media(&chat, &id)
                        .await
                        .into_iter()
                        .map(|file| {
                            json!([
                                file.path.file_name().unwrap().to_str().unwrap(),
                                file.media_type
                            ])
                        })
                        .collect(),
                ),
                _ => panic!("unknown operation {op}"),
            },
        };
        output.push(outcome);
    }
    assert_eq!(json!(output), expected["output"]);
}

#[tokio::test]
async fn old_entries_and_unusable_files_follow_the_profile_store() {
    let home = tempfile::tempdir().unwrap();
    let index = store(home.path());
    let path = &index.path;
    let expected = expected();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        path,
        "\u{feff}{\"x:y\": {\"tag\": true, \"t\": \"old\", \"ts\": 12}}",
    )
    .unwrap();
    fs::set_permissions(path, Permissions::from_mode(0o640)).unwrap();
    assert!(index.record("x", "y", "new").await);
    assert_eq!(
        json!([
            fs::read_to_string(path).unwrap(),
            fs::metadata(path).unwrap().mode() & 0o777
        ]),
        expected["bom"]
    );
    fs::write(path, "invalid json").unwrap();
    assert!(index.record("x", "y", "fixed").await);
    assert_eq!(fs::read_to_string(path).unwrap(), expected["repaired"]);

    let initial = (0..1_000)
        .map(|i| (format!("c:{i}"), json!({"ts":i/2})))
        .collect::<serde_json::Map<_, _>>();
    fs::write(path, serde_json::to_vec(&initial).unwrap()).unwrap();
    assert!(index.record("c", "new", "last").await);
    let data = read(path);
    let keys = data.keys().map(String::as_str).collect::<Vec<_>>();
    assert_eq!(
        json!([keys.len(), keys.first(), keys.last()]),
        expected["eviction"]
    );
    fs::remove_file(path).unwrap();
    fs::create_dir(path).unwrap();
    assert_eq!(index.record("x", "y", "bad").await, expected["unwritable"]);
}

#[tokio::test]
async fn concurrent_writers_and_paths_that_are_not_utf8() {
    let home = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let index = store(home.path());
    let second = store(home.path());
    let path = home.path().join(OsString::from_vec(b"photo-\xff".to_vec()));
    fs::write(&path, b"").unwrap();
    let files = vec![Attachment::new(path, "image/jpeg")];
    let ((), ok) = tokio::join!(
        index.record_media("a", "x", &files),
        second.record("a", "x", "שלום")
    );
    assert!(ok);
    assert_eq!(index.lookup_media("a", "x").await, files);
    assert_eq!(index.lookup("a", "x").await.as_deref(), Some("שלום"));
    assert!(store(other.path()).lookup("a", "x").await.is_none());
    assert!(fs::read_to_string(&index.path).unwrap().contains("\\udcff"));
}

#[tokio::test]
async fn hermes_replacement_keeps_runtime_ownership_and_mode() {
    let home = tempfile::tempdir().unwrap();
    let index = store(home.path());
    assert!(index.record("42", "1", "original").await);
    fs::set_permissions(&index.path, Permissions::from_mode(0o600)).unwrap();
    if rustix::process::geteuid().is_root() {
        std::os::unix::fs::chown(&index.path, Some(65534), Some(65534)).unwrap();
    }
    let before = fs::metadata(&index.path).unwrap();
    assert!(index.record("42", "1", "updated").await);
    let after = fs::metadata(&index.path).unwrap();
    assert_eq!(
        (after.uid(), after.gid(), after.mode() & 0o777),
        (before.uid(), before.gid(), 0o600)
    );
    assert_eq!(index.lookup("42", "1").await.as_deref(), Some("updated"));
}
