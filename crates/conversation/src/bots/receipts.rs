//! What became of the messages that a bot sent to other bots of this computer: `bots.delivery_status`.
//!
//! The other bots keep the files about them. Nothing here writes, stops or repeats a message.

use std::{
    collections::HashMap,
    fs, io, mem,
    os::unix::fs::MetadataExt as _,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex, PoisonError},
};

use serde_json::{Map, Value, json};

use crate::{
    python::{NoValue, first_letters, is_true, parse, str_of, words},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        macros::{inner, plain},
        values::{AnyPath, HermesPath, Items, Plain, PlainRef, Tuple},
    },
    step::Step,
};

macro_rules! status {
    ($name:literal) => {
        concat!("bots.delivery_status:", $name)
    };
}

type Receipt = Map<String, Value>;
type States = (Option<String>, Option<String>);

/// How long a failure stays in the list.
const DAY: f64 = 24.0 * 3600.0;

pub const RULES: &[Rule] = &[
    plain!(
        status!("delivery_state"),
        &[],
        |call,
         receipt_status: String,
         admission_status: Option<String>,
         waiting_on: Option<String>| {
            state(
                &receipt_status,
                admission_status.as_deref(),
                waiting_on.as_deref(),
            )
        }
    ),
    Rule::plain(status!("_preview"), &[], |call| {
        let message: Value = call.get("message")?;
        Answer::of(&preview(message.as_str().unwrap_or_default()))
    }),
    inner!(status!("_read_receipt"), |call, path: AnyPath| async {
        read(&near(call), &path.0).await.map(|read| read.map(Plain))
    }),
    inner!(
        status!("stored_admission_status"),
        |call, home: AnyPath, admission_id: Value| async {
            stored(&near(call), &home.0, &admission_id).await
        }
    ),
    inner!(
        status!("stored_live_state"),
        |call, home: AnyPath, record: Plain| async {
            let id = ["retry_admission_id", "admission_id"].map(|name| &record.0[name]);
            let id = id.into_iter().find(|id| is_true(id));
            let find = status!("stored_admission_status");
            let id = id.cloned().unwrap_or_else(|| "".into());
            let status: Option<String> = near(call)
                .function(find, (HermesPath { path: home.0 }, id))
                .await?;
            Ok(Tuple {
                items: (status, Value::Null),
            })
        }
    ),
    inner!(
        status!("list_sender_deliveries"),
        |call, root: AnyPath, sender: String| async {
            let near = near(call);
            let now: Option<f64> = call.get("now").flatten();
            let now = match now {
                Some(now) => now,
                None => near.function(status!("time.time"), ()).await?,
            };
            let bots: Option<Items<Items<Value>>> = call.get("profiles").flatten();
            let bots = match bots {
                Some(bots) => bots,
                None => {
                    let find = "bots.roster_probe:_roster";
                    near.function(find, [HermesPath { path: root.0 }]).await?
                }
            };
            let bots = bots.0.into_iter().map(|bot| bot_of(bot.0));
            let bots: Option<Vec<_>> = bots.collect();
            let bots = bots.ok_or_else(|| {
                HermesError::new("builtins:ValueError", "a profile has a name and a folder")
            })?;
            list(&near, &bots, &sender, now).await
        }
    ),
];

fn near(call: &Call) -> Live<'_> {
    Live::name(call, status!("log"))
}

fn bot_of(row: Vec<Value>) -> Option<(String, PathBuf)> {
    let [name, home] = <[Value; 2]>::try_from(row).ok()?;
    let home: AnyPath = serde_json::from_value(home).ok()?;
    Some((serde_json::from_value(name).ok()?, home.0))
}

fn is_open(status: &str) -> bool {
    matches!(status, "queued" | "claimed" | "canonical")
}

fn is_failed(status: &str) -> bool {
    matches!(status, "failed" | "cancelled" | "ambiguous")
}

/// The word for one message in the list, or `None` when the other bot is done with it.
fn state(status: &str, admission: Option<&str>, prompt: Option<&str>) -> Option<&'static str> {
    if is_failed(status) {
        return Some("failed");
    }
    if !is_open(status) {
        return None;
    }
    Some(match admission {
        Some("unknown") => "failed",
        // The question belongs to the turn that runs. A message behind it only waits.
        Some("started") if prompt.is_some_and(|prompt| !prompt.is_empty()) => "waiting_on_you",
        Some("started") => "working",
        Some("terminal") => "claimed",
        Some("queued") => "queued",
        _ if status == "claimed" => "claimed",
        _ => "queued",
    })
}

/// Why it failed. When nobody knows whether the bot got it, the list says so.
fn reason(record: &Value, status: &str, admission: Option<&str>) -> String {
    if status == "ambiguous" || admission == Some("unknown") {
        return "unknown_outcome".into();
    }
    let reason = Some(&record["reason"]).filter(|reason| is_true(reason));
    reason.map_or_else(
        || {
            let own = if status == "cancelled" {
                "cancelled"
            } else {
                "unknown"
            };
            own.to_owned()
        },
        str_of,
    )
}

/// The first words that the sender wrote, without the line that says who it is.
fn preview(message: &str) -> String {
    let text = match message.split_once("): ") {
        Some((head, text)) if head.starts_with("Message from ") => text,
        _ => message,
    };
    let text = words(text).collect::<Vec<_>>().join(" ");
    let short = first_letters(&text, 140);
    if short.len() == text.len() {
        return text;
    }
    format!("{}…", first_letters(&text, 139))
}

/// One file, or `None` when it is gone or is no such file. Another error goes to the caller: without the file the list
/// would lose a message that still waits.
async fn read(near: &Live<'_>, file: &Path) -> Step<Option<Value>> {
    let text = match fs::read(file) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(HermesError::os(&error).with("filename", json!(file))),
    };
    let text = str::from_utf8(&text).unwrap_or_default();
    match parse(text.trim_start_matches('\u{feff}')) {
        Ok(record @ Value::Object(_)) => Ok(Some(record)),
        Ok(_) => Ok(None),
        Err(NoValue::Broken | NoValue::OnlyPython) => {
            let text = "bot_delivery_status: skipping malformed receipt %s";
            let file = HermesPath { path: file.into() };
            near.call::<Value>("debug", (text, file)).await?;
            Ok(None)
        }
    }
}

/// The status of the message in the database of the other bot, or `None` when it is not there.
async fn stored(near: &Live<'_>, home: &Path, id: &Value) -> Step<Option<String>> {
    if !is_true(id) {
        return Ok(None);
    }
    let home = HermesPath { path: home.into() };
    let library = |name: &str| near.other(&format!("persistence_assembly:{name}"));
    let scope = library("profile_scope")
        .part_of_named("", (), json!({"home": home}))
        .await?;
    if !library("store_exists").call::<bool>("", [scope]).await? {
        return Ok(None);
    }
    let scope = library("open_persistence_reader")
        .open("", [home], json!({}))
        .await?;
    let store = scope.object()?;
    let find = async {
        let named = json!({"admission_id": id});
        match store.make_named("admissions.get", (), named).await? {
            Some(row) => row.field("status").await,
            None => Ok(None),
        }
    };
    let found = find.await;
    scope.leave(found).await
}

/// What tells whether a file is still the same: each write makes a new file.
type Mark = (u64, i64, i64, u64);

type Known = HashMap<PathBuf, (Mark, Arc<Value>)>;

/// The files of each folder, so that the next look reads only the new ones.
static KNOWN: LazyLock<Mutex<HashMap<PathBuf, Known>>> = LazyLock::new(Mutex::default);

/// Each file about a message in a home, and when it changed.
async fn receipts(near: &Live<'_>, home: &Path) -> Step<Vec<(PathBuf, Arc<Value>, f64)>> {
    let root = home.join("runtime").join("bot_live_delivery");
    let known = || KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut before = known().get_mut(&root).map(mem::take).unwrap_or_default();
    let (mut now, mut all) = (Known::new(), Vec::new());
    let Ok(files) = fs::read_dir(&root) else {
        return Ok(all);
    };
    for file in files.flatten().map(|file| file.path()) {
        if !file.to_string_lossy().ends_with(".json") {
            continue;
        }
        let Ok(state) = file.metadata() else {
            continue;
        };
        let mark = (state.ino(), state.mtime(), state.mtime_nsec(), state.size());
        let record = match before.remove(&file) {
            Some((known, record)) if known == mark => record,
            _ => {
                let path = HermesPath { path: file.clone() };
                let read = near.function::<Option<Plain>>(status!("_read_receipt"), [path]);
                let Some(Plain(record)) = read.await? else {
                    continue;
                };
                let status = record["status"].as_str().unwrap_or_default();
                if is_open(status) || is_failed(status) {
                    Arc::new(record)
                } else {
                    // Nobody asks for the rest of it again.
                    Arc::new(json!({"status": record["status"]}))
                }
            }
        };
        let time = state.mtime() as f64 + state.mtime_nsec() as f64 * 1e-9;
        all.push((file.clone(), Arc::clone(&record), time));
        now.insert(file, (mark, record));
    }
    known().insert(root, now);
    Ok(all)
}

/// The messages of a bot that are not at their end, the newest first.
async fn list(
    near: &Live<'_>,
    bots: &[(String, PathBuf)],
    sender: &str,
    now: f64,
) -> Step<Vec<Receipt>> {
    let names: Vec<_> = bots.iter().map(|(name, _)| name).collect();
    let author = format!("bot:{sender}");
    let mut rows = Vec::new();
    for (name, home) in bots.iter().filter(|(name, _)| name != sender) {
        let handle: String = near
            .function("bots.roster_probe:_handle", (name, &names))
            .await?;
        for (file, record, since) in receipts(near, home).await? {
            let status = record["status"].as_str().unwrap_or_default();
            if record["author"]["id"] != author || !(is_open(status) || is_failed(status)) {
                continue;
            }
            let (admission, prompt): States = if is_failed(status) {
                if now - since > DAY {
                    continue;
                }
                (None, None)
            } else {
                let home = HermesPath { path: home.clone() };
                let args = (name, home, PlainRef(&record));
                let ask = near.given("live_state");
                let both: Tuple<States> = ask.call("", args).await?;
                both.items
            };
            let Some(state) = state(status, admission.as_deref(), prompt.as_deref()) else {
                continue;
            };
            let message = record["message"].as_str().unwrap_or_default();
            let mut row = Receipt::from_iter([
                (
                    "delivery_id".into(),
                    file.file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into(),
                ),
                ("target".into(), name.as_str().into()),
                ("target_handle".into(), handle.as_str().into()),
                ("state".into(), state.into()),
                ("since".into(), since.into()),
                ("preview".into(), preview(message).into()),
            ]);
            if state == "waiting_on_you" {
                row.insert("waiting_on".into(), json!(prompt));
            }
            if state == "failed" {
                let reason = reason(&record, status, admission.as_deref());
                row.insert("reason".into(), reason.into());
                if is_true(&record["error"]) {
                    let error = str_of(&record["error"]);
                    row.insert("error".into(), first_letters(&error, 500).into());
                }
            }
            rows.push((since, row));
        }
    }
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    Ok(rows.into_iter().map(|(_, row)| row).collect())
}
