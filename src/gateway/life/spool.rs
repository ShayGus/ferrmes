//! Saves the messages that no answer took yet, so that a stop does not lose them. It is `gateway/shutdown_flush.py` of
//! Hermes.
//!
//! Each message is one small file in the folder `pending_messages`. The next start writes them into the store in their
//! old order. The files stay as Python objects here, because the store gets each message as it was.

use std::{
    fs::{self, File, Permissions},
    io,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

use serde_json::{Value, json};

use super::{
    homes::{AnyPath, as_path},
    objects::{method, pairs, things, whole},
};
use crate::gateway::{
    commands::step::{Step, except, is_a, log_error},
    python::{is_true, parse, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Dict, HermesPath, Set, Truth, Tuple, to_text},
    },
};

const MODULE: &str = "gateway.shutdown_flush";
const FOLDER: &str = "gateway.shutdown_flush:_get_flush_dir";
const WRITE: &str = "gateway.shutdown_flush:_write_payload";
const NOW: &str = "gateway.shutdown_flush:time.time";
const IS_SAFE: &str = "gateway.shutdown_flush:_json_safe";
const REJECTED: &str = "gateway.shutdown_flush:is_row_rejection";
const ASIDE: &str = "gateway.shutdown_flush:_quarantine_spool_file";
const REMOVE: &str = "gateway.shutdown_flush:_remove_replayed";
/// The files that this program wrote into the store and could not delete.
const WRITTEN: &str = "gateway.shutdown_flush:_REPLAYED_UNREMOVABLE";
const RESOLVE: &str = "gateway.shutdown_flush:recover_gateway_pending.<locals>.resolve";
const ONE: &str = "gateway.shutdown_flush:recover_pending_spool.<locals>.one";
const KEY_OF: &str = "gateway.shutdown_flush:recover_gateway_pending.<locals>.source_key";
/// A message that the gateway took out of its memory while it ran. The file has all of it.
const DROPPED: &str = "transcript_cap_drop";
/// The memory of an agent. Only a person can use it.
const HISTORY: &str = "shutdown-with-unpersisted-agent-history";
/// The errors of one message that nobody can save.
const OF_THE_ROW: [&str; 4] = [
    "builtins:TypeError",
    "builtins:ValueError",
    "builtins:AttributeError",
    "builtins:OverflowError",
];

pub(super) const RULES: &[Rule] = &[
    flow!(FOLDER, |call| async {
        let near = Live::name(call, "hermes_constants:get_hermes_home");
        let home: HermesPath = near.call("", ()).await?;
        let folder = as_path(home.path.join("pending_messages"));
        let check = "hermes_constants:assert_named_profile_home_live";
        near.function::<Value>(check, [&folder]).await?;
        near.other("gateway.shutdown_flush:make_user_dir")
            .call_named::<Value>(
                "",
                [&folder],
                json!({"parents": true, "exist_ok": true, "mode": 0o700}),
            )
            .await?;
        fs::set_permissions(&folder.path, Permissions::from_mode(0o700))
            .map_err(|error| HermesError::os(&error))?;
        Ok::<_, HermesError>(folder)
    }),
    flow!(WRITE, |call, flush_dir: HermesPath| async {
        let payload = Live::argument(call, "payload");
        let name = payload.made_by("gateway.shutdown_flush:uuid.uuid4", ()).await?;
        let name = match name {
            Some(name) => name.field::<String>("hex").await?,
            None => String::new(),
        };
        let folder = flush_dir.path;
        let file = as_path(folder.join(format!("pending-{name}.json")));
        let how = json!({"mode": 0o600, "default": payload.other("builtins:str")});
        payload
            .other("utils:atomic_json_write")
            .call_named::<Value>("", (&file, &payload), how)
            .await?;
        // The name of the file must be on the disk too. The file stays when that fails.
        if let Err(error) = File::open(&folder).and_then(|folder| folder.sync_all()) {
            let error = HermesError::os(&error).text();
            tracing::debug!("Failed to fsync pending-message directory: {error}");
        }
        Ok::<_, HermesError>(file)
    })
    .keeps(&["payload"]),
    flow!(
        "gateway.shutdown_flush:_flush_value",
        |call, flush_dir: HermesPath, kind: String, session_key: Value, extra: Dict| async {
            let near = Live::argument(call, "value");
            let about = Value::Object(extra.0);
            save(&near, &flush_dir, &kind, &session_key, &near, about).await
        }
    )
    .keeps(&["value"]),
    flow!("gateway.shutdown_flush:_source_dict", |call| async {
        source_of(&Live::argument(call, "value")).await
    })
    .keeps(&["value"]),
    flow!(
        "gateway.shutdown_flush:flush_pending_to_file",
        |call, reason: Value| async {
            let pending = Live::argument(call, "pending");
            let all = pairs(&pending).await?;
            if all.is_empty() {
                return Ok(0);
            }
            let folder: HermesPath = pending.function(FOLDER, ()).await?;
            let now = second(&pending).await?;
            let mut count = 0;
            for (key, value) in all {
                let Some(value) = value else {
                    continue;
                };
                let about = json!({"reason": reason, "ts": now});
                let is_saved = save(&pending, &folder, "pending", &key, &value, about).await?;
                count += u64::from(is_saved);
            }
            if count > 0 {
                tracing::info!(
                    "Flushed {count} pending message(s) to {} (reason={})",
                    folder.path.display(),
                    str_of(&reason)
                );
            }
            Ok::<_, HermesError>(count)
        }
    )
    .keeps(&["pending"]),
    flow!(
        "gateway.shutdown_flush:flush_overflow_to_file",
        |call, reason: Value| async {
            let waiting = Live::argument(call, "overflow_by_session");
            let all = pairs(&waiting).await?;
            if all.is_empty() {
                return Ok(0);
            }
            let folder: HermesPath = waiting.function(FOLDER, ()).await?;
            let now = second(&waiting).await?;
            let mut count = 0;
            for (key, events) in all {
                let Some(events) = events.filter(|_| is_true(&key)) else {
                    continue;
                };
                for index in 0..events.length().await? {
                    let Some(value) = events.item(index).await? else {
                        continue;
                    };
                    let about = json!({"reason": reason, "ts": now, "seq": index});
                    let is_saved = save(&waiting, &folder, "overflow", &key, &value, about).await?;
                    count += u64::from(is_saved);
                }
            }
            if count > 0 {
                tracing::info!(
                    "Flushed {count} queued overflow message(s) to {} (reason={})",
                    folder.path.display(),
                    str_of(&reason)
                );
            }
            Ok::<_, HermesError>(count)
        }
    )
    .keeps(&["overflow_by_session"]),
    flow!(
        "gateway.shutdown_flush:spool_dropped_transcript_message",
        |call, session_id: Value| async {
            let message = Live::argument(call, "message");
            let work = async {
                let folder: HermesPath = message.function(FOLDER, ()).await?;
                let count = message.other("gateway.shutdown_flush:_TRANSCRIPT_SPOOL_SEQ");
                let count: Value = message.function("builtins:next", [count]).await?;
                let payload = json!({
                    "session_key": session_id, "reason": DROPPED, "ts": second(&message).await?, "seq": count,
                    "data": {"session_id": session_id, "message": message},
                });
                message.function::<HermesPath>(WRITE, (folder, payload)).await
            };
            match except(work.await)? {
                Ok(file) => Ok(Some(file)),
                Err(error) => {
                    let id = str_of(&session_id);
                    let error = error.text();
                    tracing::debug!(
                        "Failed to spool cap-dropped transcript message for {id}: {error}"
                    );
                    Ok::<_, HermesError>(None)
                }
            }
        }
    )
    .keeps(&["message"]),
    flow!(
        "gateway.shutdown_flush:drain_transcript_spool",
        |call, session_id: Value, db_known_failing: Truth| async {
            let replay = Live::argument(call, "replay");
            let items = write_dropped(&replay, &session_id, db_known_failing.0).await?;
            Ok::<_, HermesError>(Tuple { items })
        }
    ),
    flow!(IS_SAFE, |call| async {
        let value = Live::argument(call, "value");
        is_safe(&value).await
    })
    .keeps(&["value"]),
    flow!("gateway.shutdown_flush:_serialise_value", |call| async {
        content(&Live::argument(call, "value")).await
    })
    .keeps(&["value"]),
    flow!("gateway.shutdown_flush:_sort_number", |call| async {
        sort_number(&Live::argument(call, "value")).await
    })
    .keeps(&["value"]),
    flow!(
        "gateway.shutdown_flush:_spool_sort_key",
        |call, name: Value| async {
            let (time, number) = place(&Live::argument(call, "payload")).await?;
            Ok::<_, HermesError>(Tuple {
                items: (time, number, name),
            })
        }
    )
    .keeps(&["payload"]),
    flow!(REJECTED, |call| async {
        let given = Live::argument(call, "exc");
        let mut error = given;
        if error
            .is_one_of(&["gateway.shutdown_flush:PersistenceError"])
            .await?
            && let Some(cause) = error.child("__cause__").await?
            && cause.is_one_of(&["sqlite3:Error"]).await?
        {
            error = cause;
        }
        if error.is_one_of(&["sqlite3:Error"]).await? {
            let is_about_values = error
                .is_one_of(&["sqlite3:InterfaceError", "sqlite3:ProgrammingError"])
                .await?;
            let text: String = error.function("builtins:str", [&error]).await?;
            // SQLite says it with these words when a value has a type that it does not know.
            return Ok(is_about_values && text.to_lowercase().contains("binding parameter"));
        }
        error.is_one_of(&OF_THE_ROW).await
    })
    .keeps(&["exc"]),
    flow!(REMOVE, |call, path: HermesPath, session_id: Value| async {
        match fs::remove_file(&path.path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                let written = Live::name(call, WRITTEN);
                written.call::<Value>("add", [&path]).await?;
                let (id, file) = (str_of(&session_id), path.path.display());
                let error = HermesError::os(&error).with("filename", file.to_string()).text();
                tracing::error!(
                    "Spooled transcript row for {id} was written, but {file} could not be deleted ({error}); delete \
                     it by hand, or the next start writes that row again"
                );
            }
            _ => {}
        }
        Ok::<_, HermesError>(())
    })
    .alone(),
    flow!(ASIDE, |call, path: HermesPath, session_id: Value| async {
        let error = Live::argument(call, "exc");
        let error: String = error.function("builtins:str", [&error]).await?;
        let suffix: String = Live::name(call, "gateway.shutdown_flush:QUARANTINE_SUFFIX")
            .field("")
            .await?;
        let (id, file) = (str_of(&session_id), path.path.display());
        let target = PathBuf::from(format!("{file}{suffix}"));
        if let Err(moved) = fs::rename(&path.path, &target) {
            let moved = HermesError::os(&moved).text();
            tracing::error!(
                "Spooled transcript row for {id} in {file} was rejected by the database ({error}) and could not be \
                 quarantined: {moved}"
            );
            return Ok(());
        }
        let target = target.display();
        tracing::warn!(
            "Spooled transcript row for {id} was rejected by the database ({error}); moved it to {target} for manual \
             recovery and continuing with the session's later rows"
        );
        Ok::<_, HermesError>(())
    })
    .keeps(&["exc"])
    .alone(),
    flow!("gateway.shutdown_flush:_order_flush_files", |call| async {
        let paths = Live::argument(call, "paths");
        let paths: Vec<HermesPath> = paths.function("builtins:list", [&paths]).await?;
        let paths = paths.into_iter().map(|path| path.path).collect();
        let paths = in_order(&Live::name(call, MODULE), paths).await?;
        Ok::<_, HermesError>(paths.into_iter().map(as_path).collect::<Vec<_>>())
    }),
    flow!(
        "gateway.shutdown_flush:_resolve_payload_session",
        |call, session_key: Value| async {
            let find = Live::argument(call, "session_resolver");
            let (key_of, payload) = (Live::optional(call, "source_key"), find.given("payload"));
            owner_of(&find, key_of.as_ref(), &payload, &session_key).await
        }
    )
    .keeps(&["payload"]),
    flow!(
        "gateway.shutdown_flush:recover_pending_to_db",
        |call| async {
            let recover = Live::name(call, "gateway.shutdown_flush:recover_pending_spool");
            let how = json!({
                "session_resolver": Live::optional(call, "session_resolver"),
                "source_key": Live::optional(call, "source_key"),
            });
            let store = [Live::optional(call, "persistence")];
            let done: Tuple<(Value, Value)> = recover.call_named("", store, how).await?;
            Ok::<_, HermesError>(done.items.0)
        }
    ),
    flow!(
        "gateway.shutdown_flush:recover_pending_spool",
        |call| async {
            let near = Live::name(call, MODULE);
            let folder: HermesPath = near.function(FOLDER, ()).await?;
            let files = in_order(&near, files(&folder.path, "")).await?;
            if files.is_empty() {
                let items: Vec<Value> = Vec::new();
                let none = Set {
                    items,
                    is_frozen: false,
                };
                return Ok(Tuple { items: (0, none) });
            }
            let given = Live::optional(call, "persistence");
            let is_own = given.is_none();
            let store = if let Some(store) = given {
                store
            } else {
                let scope = near.made_by("persistence_assembly:profile_scope", ()).await?;
                near.other("persistence_assembly:open_persistence")
                    .part_of_named("", [scope], json!({"eager": true}))
                    .await?
            };
            let find = Live::optional(call, "session_resolver");
            let key_of = Live::optional(call, "source_key");
            let done = recover(&store, files, find, key_of).await;
            if is_own {
                // A store that does not close must not hide the result.
                except(store.call::<Value>("close", ()).await)?.unwrap_or_default();
            }
            Ok::<_, HermesError>(Tuple { items: done? })
        }
    ),
    flow!(
        "gateway.shutdown_flush:_recover_one_payload",
        |call, path: HermesPath| async {
            let store = Live::argument(call, "persistence");
            write_one(&store, &path).await
        }
    )
    .keeps(&["payload", "blocked_sessions"]),
    flow!(
        "gateway.shutdown_flush:recover_gateway_pending",
        |call| async { recover_all(&Live::argument(call, "runner")).await }
    ),
    // Python lets go of the content of a file when this function ends. All files together can be large.
    inner!(ONE, |call, file: HermesPath| async {
        let store = Live::argument(call, "persistence");
        recover_one(&store, &file).await
    }),
    inner!(RESOLVE, |call, session_key: Value, not_after: Value| async {
        let store = Live::argument(call, "store");
        let found = store
            .make_named(
                "resolve_session_id_for_key",
                [&session_key],
                json!({"not_after": not_after}),
            )
            .await?;
        let Some(found) = found else {
            return Ok(None);
        };
        if !found.is_true().await? {
            return Ok(None);
        }
        let id: Value = found.value(0).await?;
        // The store that has the key, because each profile has its own.
        let owner = store.make("_persistence_for_key", [session_key]).await?;
        Ok::<_, HermesError>(Some(Tuple { items: (id, owner) }))
    }),
    inner!(KEY_OF, |call, source: Value| async {
        let store = Live::argument(call, "store");
        let from = store.other("gateway.session:SessionSource");
        let source = from.make("from_dict", [source]).await?;
        store.call::<Value>("_generate_session_key", [source]).await
    }),
    flow!(
        "gateway.shutdown_flush:flush_agent_history_to_file",
        |call, session_id: Value| async {
            let history = Live::argument(call, "history");
            if !history.is_true().await? {
                return Ok(());
            }
            let id = str_of(&session_id);
            match except(save_history(&history, &session_id).await)? {
                Ok(count) => tracing::warn!(
                    "Preserved {count} in-memory message(s) for session {id} (possible FTS corruption — recover after \
                     repairing state.db)"
                ),
                Err(error) => {
                    let error = error.text();
                    tracing::warn!(
                        "Agent-history shutdown preservation failed for session {id}: {error}"
                    );
                }
            }
            Ok::<_, HermesError>(())
        }
    )
    .keeps(&["history"]),
];

async fn second(near: &Live<'_>) -> Step<i64> {
    let now: f64 = near.function(NOW, ()).await?;
    Ok(whole(now))
}

async fn is_safe(value: &Live<'_>) -> Step<bool> {
    match value.function::<Value>("json:dumps", [value]).await {
        Ok(_) => Ok(true),
        Err(error)
            if is_a(
                value,
                &error,
                &["builtins:TypeError", "builtins:ValueError"],
            )
            .await? =>
        {
            Ok(false)
        }
        Err(error) => Err(error),
    }
}

/// The chat of a message as a dictionary. The key of the chat can change until the next start, the chat does not.
async fn source_of<'a>(value: &Live<'a>) -> Step<Option<Live<'a>>> {
    let Some(source) = value.child("source").await? else {
        return Ok(None);
    };
    let Some(read) = method(&source, "to_dict").await? else {
        return Ok(None);
    };
    let Some(about) = read.make("", ()).await? else {
        return Ok(None);
    };
    let is_known = about.is_one_of(&["builtins:dict"]).await? && is_safe(&about).await?;
    Ok(is_known.then_some(about))
}

/// What the file gets for a message: a dictionary that JSON can hold.
async fn content<'a>(value: &Live<'a>) -> Step<Live<'a>> {
    let new = value.other("builtins:dict");
    if value.function("builtins:hasattr", (value, "text")).await? {
        let text = value.child("text").await?;
        let all = new.part_of("", [json!({"text": text})]).await?;
        for name in [
            "session_id",
            "platform",
            "sender_id",
            "sender_name",
            "reply_to",
            "media",
            "raw_event",
        ] {
            let Some(part) = value.child(name).await? else {
                continue;
            };
            if is_safe(&part).await? {
                all.put("", name, part).await?;
            } else {
                let text: String = value.function("builtins:str", [part]).await?;
                all.put("", name, text).await?;
            }
        }
        return Ok(all);
    }
    if value.is_one_of(&["builtins:dict"]).await? && is_safe(value).await? {
        return value.part("").await;
    }
    let text: String = value.function("builtins:str", [value]).await?;
    new.part_of("", [json!({"text": text})]).await
}

/// Writes one message. Returns whether the file is there.
async fn save(
    near: &Live<'_>,
    folder: &HermesPath,
    kind: &str,
    key: &Value,
    value: &Live<'_>,
    about: Value,
) -> Step<bool> {
    let work = async {
        let content = near
            .made_by("gateway.shutdown_flush:_serialise_value", [value])
            .await?;
        let Some(content) = content else {
            return Ok(false);
        };
        let source = near
            .made_by("gateway.shutdown_flush:_source_dict", [value])
            .await?;
        let mut payload = json!({"session_key": key});
        if let (Some(payload), Value::Object(mut about)) = (payload.as_object_mut(), about) {
            payload.append(&mut about);
            if let Some(source) = source {
                payload.insert("source".to_owned(), json!(source));
            }
            payload.insert("data".to_owned(), json!(content));
        }
        near.function::<Value>(WRITE, (folder, payload)).await?;
        Ok(true)
    };
    match except(work.await)? {
        Ok(is_saved) => Ok(is_saved),
        Err(error) => {
            let (key, error) = (str_of(key), error.text());
            tracing::debug!("Failed to flush {kind} message for {key}: {error}");
            Ok(false)
        }
    }
}

/// The files of messages in the folder, in no order.
fn files(folder: &Path, start: &str) -> Vec<PathBuf> {
    let Ok(all) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let is_one = |path: &PathBuf| {
        let name = path.file_name().and_then(|name| name.to_str());
        name.is_some_and(|name| name.starts_with(start))
            && path.extension().is_some_and(|end| end == "json")
    };
    all.filter_map(|file| Some(file.ok()?.path()))
        .filter(is_one)
        .collect()
}

/// `json.loads` for the text of a file. The result stays in Python.
async fn load<'a>(near: &Live<'a>, file: &Path) -> Step<Option<Live<'a>>> {
    let text = fs::read(file).map_err(|error| HermesError::os(&error))?;
    let text = String::from_utf8(text)
        .map_err(|error| HermesError::new("builtins:ValueError", error.to_string()))?;
    let text = text.trim_start_matches('\u{feff}');
    near.made_by("json:loads", [text]).await
}

/// A number of a file for the order. A broken one counts as zero.
async fn sort_number(value: &Live<'_>) -> Step<f64> {
    if value.is_one_of(&["builtins:bool"]).await?
        || !value.is_one_of(&["builtins:int", "builtins:float"]).await?
    {
        return Ok(0.0);
    }
    match value.function::<Value>("builtins:float", [value]).await {
        Ok(number) => Ok(number.as_f64().unwrap_or_default()),
        Err(error) if error.is("builtins:OverflowError") => Ok(0.0),
        Err(error) => Err(error),
    }
}

/// The time and the number of a message. The first message of a chat has no number and goes before the others.
async fn place(payload: &Live<'_>) -> Step<(f64, f64)> {
    let time = match payload.make("get", ["ts"]).await? {
        Some(time) => sort_number(&time).await?,
        None => 0.0,
    };
    let number = match payload.make("get", (json!("seq"), json!(-1))).await? {
        Some(number) => sort_number(&number).await?,
        None => 0.0,
    };
    Ok((time, number))
}

fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// Puts the files in the order of their messages. A file that cannot be read goes to the end.
async fn in_order(near: &Live<'_>, paths: Vec<PathBuf>) -> Step<Vec<PathBuf>> {
    let mut entries = Vec::new();
    for path in paths {
        let text = fs::read_to_string(&path).unwrap_or_default();
        if let Ok(Value::Object(payload)) = parse(&text) {
            let number = |name: &str| payload.get(name).and_then(Value::as_f64);
            let count = if payload.contains_key("seq") {
                number("seq").unwrap_or_default()
            } else {
                -1.0
            };
            let place = (number("ts").unwrap_or_default(), count);
            entries.push((Some(place), name_of(&path), path));
            continue;
        }
        let read = match load(near, &path).await {
            Ok(payload) => payload,
            Err(error) => {
                let known = [
                    "builtins:OSError",
                    "builtins:ValueError",
                    "builtins:RecursionError",
                ];
                if !is_a(near, &error, &known).await? {
                    return Err(error);
                }
                None
            }
        };
        let place = match read {
            Some(payload) if payload.is_one_of(&["builtins:dict"]).await? => {
                Some(place(&payload).await?)
            }
            _ => None,
        };
        entries.push((place, name_of(&path), path));
    }
    entries.sort_by(|(left, a, _), (right, b, _)| {
        let key = |place: &Option<(f64, f64)>| (place.is_none(), place.unwrap_or_default());
        let (left, right) = (key(left), key(right));
        left.partial_cmp(&right)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.cmp(b))
    });
    Ok(entries.into_iter().map(|(_, _, path)| path).collect())
}

async fn written(near: &Live<'_>) -> Step<Vec<HermesPath>> {
    let written: Set<HermesPath> = near.other(WRITTEN).field("").await?;
    Ok(written.items)
}

/// Writes the messages of one chat that the gateway took out of its memory. Returns how many it wrote, and how many
/// stay.
async fn write_dropped(replay: &Live<'_>, id: &Value, fails: bool) -> Step<(usize, usize)> {
    let files = match except(replay.function::<HermesPath>(FOLDER, ()).await)? {
        Ok(folder) => files(&folder.path, "pending-"),
        Err(error) => {
            tracing::debug!("Cannot scan transcript spool: {}", error.text());
            return Ok((0, 0));
        }
    };
    if files.is_empty() {
        return Ok((0, 0));
    }
    let written = written(replay).await?;
    let mut entries = Vec::new();
    for path in files {
        if written.iter().any(|known| known.path == path) {
            continue;
        }
        let Some(payload) = except(load(replay, &path).await)?.ok().flatten() else {
            continue;
        };
        if !payload.is_one_of(&["builtins:dict"]).await?
            || payload.call::<Value>("get", ["reason"]).await? != DROPPED
            || payload.call::<Value>("get", ["session_key"]).await? != *id
        {
            continue;
        }
        let message = match payload.make("get", ["data"]).await? {
            Some(data) if data.is_true().await? => data.make("get", ["message"]).await?,
            _ => None,
        };
        let is_known = match &message {
            Some(message) => message.is_one_of(&["builtins:dict"]).await?,
            None => false,
        };
        if !is_known {
            tracing::warn!(
                "Removing structurally invalid transcript spool file {}",
                path.display()
            );
            remove(&path)?;
            continue;
        }
        let (time, number) = place(&payload).await?;
        entries.push(((time, number, name_of(&path)), path, message));
    }
    entries.sort_by(|(left, ..), (right, ..)| {
        left.partial_cmp(right).unwrap_or(std::cmp::Ordering::Equal)
    });
    let (all, mut count, mut left) = (entries.len(), 0, 0);
    let name = str_of(id);
    for (index, (_, path, message)) in entries.into_iter().enumerate() {
        let file = as_path(path);
        if let Err(error) = except(replay.call::<Value>("", [message]).await)? {
            if is_true(&replay.function(REJECTED, [&error]).await?) {
                // No new try can write this one. It must not hold the others back.
                replay.function::<Value>(ASIDE, (&file, id, &error)).await?;
                continue;
            }
            let text = format!(
                "Replay of spooled transcript message {} for {name} failed; keeping spool file for retry: {}",
                file.path.display(),
                error.text()
            );
            if fails {
                tracing::debug!("{text}");
            } else {
                tracing::warn!("{text}");
            }
            left = all - index;
            break;
        }
        replay.function::<Value>(REMOVE, (&file, id)).await?;
        count += 1;
    }
    if count > 0 {
        tracing::info!(
            "Replayed {count} spooled transcript message(s) for {name} after DB recovery"
        );
    }
    Ok((count, left))
}

fn remove(path: &Path) -> Step<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(HermesError::os(&error)),
        _ => Ok(()),
    }
}

/// The chat of a message and the store that has it. A lookup that fails is no answer, so the file stays.
async fn owner_of<'a>(
    find: &Live<'a>,
    key_of: Option<&Live<'a>>,
    payload: &Live<'a>,
    key: &Value,
) -> Step<Option<Live<'a>>> {
    let mut keys = vec![key.clone()];
    let source = payload.make("get", ["source"]).await?;
    if let (Some(key_of), Some(source)) = (key_of, source)
        && source.is_one_of(&["builtins:dict"]).await?
    {
        match except(key_of.call("", [source]).await)? {
            Ok(key) => keys.push(key),
            Err(error) => {
                let (key, error) = (str_of(key), error.text());
                tracing::debug!("Could not derive the store key for {key}: {error}");
            }
        }
    }
    keys.dedup();
    let time = payload.make("get", ["ts"]).await?;
    for key in keys {
        if key.as_str().is_none_or(str::is_empty) {
            continue;
        }
        let found = find
            .make_named("", [&key], json!({"not_after": time}))
            .await;
        let found = match except(found)? {
            Ok(found) => found,
            Err(error) => {
                let (key, error) = (str_of(&key), error.text());
                tracing::debug!("Session key->id resolution failed for {key}: {error}");
                return Ok(None);
            }
        };
        let Some(found) = found else {
            continue;
        };
        if !found.is_true().await? {
            continue;
        }
        let has_store = found.item(1).await?.is_some();
        return Ok(has_store.then_some(found));
    }
    Ok(None)
}

type Recovered = (u64, Set<Value>);

/// Writes the messages of all files into the store. Returns how many it wrote, and the chats that wait for a next try.
async fn recover(
    store: &Live<'_>,
    files: Vec<PathBuf>,
    find: Option<Live<'_>>,
    key_of: Option<Live<'_>>,
) -> Step<Recovered> {
    // The order belongs to one chat, so a broken chat holds only its own files back.
    let blocked = store.other("builtins:dict").part_of("", ()).await?;
    let known = json!({
        "persistence": store, "session_resolver": find, "source_key": key_of, "blocked_sessions": blocked,
    });
    let one = store.callback(ONE, known, &["file"]).await?;
    let one = one.unwrap_or_else(|| store.other(ONE));
    let mut count = 0;
    for path in files {
        if written(store).await?.iter().any(|known| known.path == path) {
            continue;
        }
        let file = as_path(path);
        match except(one.call("", [&file]).await)? {
            Ok(is_written) => count += u64::from(is_true(&is_written)),
            // One bad file must not stop the others, now and at each later start.
            Err(error) => {
                let (file, error) = (file.path.display(), error.text());
                tracing::warn!("Failed to recover pending message from {file}: {error}");
            }
        }
    }
    if count > 0 {
        tracing::info!("Recovered {count} pending message(s) from shutdown flush");
    }
    let mut items = Vec::new();
    let mut texts = Vec::new();
    let mut all = 0;
    for (id, waiting) in pairs(&blocked).await? {
        let waiting: u64 = match waiting {
            Some(waiting) => waiting.field("").await?,
            None => 0,
        };
        all += waiting;
        texts.push(format!("{} ({waiting})", str_of(&id)));
        items.push(id);
    }
    if !items.is_empty() {
        let texts = texts.join(", ");
        tracing::info!(
            "Held back {all} spooled transcript file(s) for the next start after a failed replay: {texts}"
        );
    }
    let blocked = Set {
        items,
        is_frozen: false,
    };
    Ok((count, blocked))
}

/// Writes the message of one file and deletes the file.
async fn recover_one(store: &Live<'_>, file: &HermesPath) -> Step<bool> {
    let Some(payload) = load(store, &file.path).await? else {
        let text = "'NoneType' object has no attribute 'get'";
        return Err(HermesError::new("builtins:AttributeError", text));
    };
    if payload.call::<Value>("get", ["reason"]).await? == HISTORY {
        return Ok(false);
    }
    let given = |name: &str| store.given(name);
    let how = json!({
        "session_resolver": given("session_resolver"), "source_key": given("source_key"),
        "blocked_sessions": given("blocked_sessions"),
    });
    let is_written: Value = store
        .other("gateway.shutdown_flush:_recover_one_payload")
        .call_named("", (store, file, &payload), how)
        .await?;
    if !is_true(&is_written) {
        return Ok(false);
    }
    let id: Value = payload.call("get", ("session_key", "")).await?;
    store.function::<Value>(REMOVE, (file, id)).await?;
    Ok(true)
}

/// Writes the message of one file. Returns whether it did; if not, the file stays or is put aside.
async fn write_one(store: &Live<'_>, file: &HermesPath) -> Step<bool> {
    let payload = store.given("payload");
    let new = store.other("persistence.conversation.messages:NewMessage");
    let path = file.path.display();
    if payload.call::<Value>("get", ["reason"]).await? == DROPPED {
        return write_whole(store, file, &payload, &new).await;
    }
    let key: Value = payload.call("get", ("session_key", "")).await?;
    let data = payload.make("get", (json!("data"), json!({}))).await?;
    let Some(data) = data else {
        let text = "'NoneType' object has no attribute 'get'";
        return Err(HermesError::new("builtins:AttributeError", text));
    };
    let text: Value = data.call("get", ("text", "")).await?;
    if !is_true(&text) || !is_true(&key) {
        tracing::warn!(
            "Cannot recover structurally invalid pending message from {path}; the flush file has been preserved"
        );
        return Ok(false);
    }
    let mut id: Value = data.call("get", ("session_id", "")).await?;
    let mut target = store.part("").await?;
    let find = store.given("session_resolver").child("").await?;
    if let Some(find) = find.filter(|_| !is_true(&id)) {
        let key_of = store.given("source_key").child("").await?;
        let owner = store
            .made_by(
                "gateway.shutdown_flush:_resolve_payload_session",
                (find, key_of, &payload, &key),
            )
            .await?;
        if let Some(owner) = owner {
            id = owner.value(0).await?;
            target = owner.item(1).await?.unwrap_or(target);
        }
    }
    if !is_true(&id) {
        let key = str_of(&key);
        tracing::warn!(
            "Cannot recover pending message for {key}: no session_id in flush file and session_key-to-id resolution \
             failed. The message text is preserved in {path}"
        );
        return Ok(false);
    }
    let time: Value = payload
        .call("get", (json!("ts"), json!(second(store).await?)))
        .await?;
    let row = json!({"role": "user", "content": text, "timestamp": time});
    let row = new.part_of_named("", (), row).await?;
    target.call::<Value>("messages.append", (id, row)).await?;
    Ok(true)
}

/// Writes a message that the gateway took out of its memory. A chat with an older one that failed waits.
async fn write_whole(
    store: &Live<'_>,
    file: &HermesPath,
    payload: &Live<'_>,
    new: &Live<'_>,
) -> Step<bool> {
    let blocked = store.given("blocked_sessions");
    let invalid = || {
        let path = file.path.display();
        tracing::warn!(
            "Cannot recover structurally invalid transcript spool file {path}; preserved for manual inspection"
        );
        Ok(false)
    };
    let data = match payload.make("get", ["data"]).await? {
        Some(data) if data.is_true().await? => data,
        _ => return invalid(),
    };
    let id: Value = data.call("get", ("session_id", "")).await?;
    let message = data.make("get", ["message"]).await?;
    let Some(message) = message.filter(|_| is_true(&id)) else {
        return invalid();
    };
    if !message.is_one_of(&["builtins:dict"]).await? {
        return invalid();
    }
    if blocked.call("__contains__", [&id]).await? {
        // This message would get a place before the older one, and the chat would be wrong for ever.
        let count: u64 = blocked.call("get", [&id]).await?;
        blocked
            .call::<Value>("__setitem__", (&id, count + 1))
            .await?;
        return Ok(false);
    }
    let write = async {
        let time = payload.make("get", ["ts"]).await?;
        let fields = store
            .other("gateway.session_transcript:transcript_append_kwargs")
            .part_of_named("", (&id, &message), json!({"fallback_ts": time}))
            .await?;
        fields.call::<Value>("__delitem__", ["session_id"]).await?;
        let mut named = json!({});
        for (name, value) in pairs(&fields).await? {
            if let Some(name) = to_text(&name) {
                named[name] = json!(value);
            }
        }
        let row = new.part_of_named("", (), named).await?;
        store.call::<Value>("messages.append", (&id, row)).await
    };
    let Err(error) = except(write.await)? else {
        return Ok(true);
    };
    if is_true(&store.function(REJECTED, [&error]).await?) {
        store.function::<Value>(ASIDE, (file, &id, &error)).await?;
        return Ok(false);
    }
    blocked.call::<Value>("__setitem__", (id, 1)).await?;
    Err(error)
}

/// Writes the messages of the main profile and of each other profile, each into its own store.
async fn recover_all(runner: &Live<'_>) -> Step<u64> {
    let store = runner.part("session_store").await?;
    let find = json!({"store": store, "not_after": null});
    let find = runner.callback(RESOLVE, find, &["session_key"]).await?;
    let key_of = json!({"store": store});
    let key_of = runner.callback(KEY_OF, key_of, &["source"]).await?;
    let how = json!({"session_resolver": find, "source_key": key_of});
    let recover = runner.other("gateway.shutdown_flush:recover_pending_spool");
    let done: Tuple<(u64, Value)> = recover.call_named("", (), how.clone()).await?;
    let (mut count, waiting) = done.items;
    store
        .call::<Value>("mark_spooled_drop_sessions", [waiting])
        .await?;
    let has_more: Option<Value> = runner.known_field("config.multiplex_profiles").await?;
    if !has_more.as_ref().is_some_and(is_true) {
        return Ok(count);
    }
    let launch: HermesPath = runner
        .function("hermes_constants:get_hermes_home", ())
        .await?;
    let real = |path: &Path| fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let settings = runner.child("config").await?;
    let homes = runner
        .other("gateway.run:_multiplex_profile_homes")
        .part_of("", [settings])
        .await?;
    for profile in things(&homes).await? {
        let name: Value = profile.value(0).await?;
        let AnyPath(home) = profile.value(1).await?;
        if real(&home) == real(&launch.path) || !home.join("pending_messages").is_dir() {
            continue;
        }
        let old = runner
            .other("hermes_constants:set_hermes_home_override")
            .make("", [home.display().to_string()])
            .await?;
        let done = recover
            .call_named::<Tuple<(u64, Value)>>("", (), how.clone())
            .await;
        runner
            .function::<Value>("hermes_constants:reset_hermes_home_override", [old])
            .await?;
        match except(done)? {
            Ok(done) => {
                count += done.items.0;
                store
                    .call::<Value>("mark_spooled_drop_sessions", [done.items.1])
                    .await?;
            }
            Err(error) => {
                let name = str_of(&name);
                let text = format!("Pending-message recovery failed for profile {name}");
                log_error(runner, MODULE, "warning", &text, &error).await?;
            }
        }
    }
    Ok(count)
}

/// Saves the memory of an agent when its store is broken.
async fn save_history(history: &Live<'_>, id: &Value) -> Step<usize> {
    let folder: HermesPath = history.function(FOLDER, ()).await?;
    let mut messages = Vec::new();
    for message in things(history).await? {
        let is_plain = message
            .is_one_of(&[
                "builtins:dict",
                "builtins:list",
                "builtins:str",
                "builtins:int",
                "builtins:float",
            ])
            .await?;
        if is_plain {
            messages.push(json!(message));
        } else if let Ok(text) = except(history.function("builtins:str", [message]).await)? {
            messages.push(text);
        }
    }
    let count = messages.len();
    let payload = json!({
        "reason": HISTORY, "issue": "#72680", "session_id": id, "count": count, "messages": messages,
    });
    history.function::<Value>(WRITE, (folder, payload)).await?;
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_file_of_a_message_counts() -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        for name in ["pending-a.json", "b.json", "pending-c.json.bad"] {
            fs::write(folder.path().join(name), "{}")?;
        }
        let names = |start| {
            let mut names: Vec<_> = files(folder.path(), start)
                .iter()
                .map(|path| name_of(path))
                .collect();
            names.sort();
            names
        };
        assert_eq!(names(""), ["b.json", "pending-a.json"]);
        assert_eq!(names("pending-"), ["pending-a.json"]);
        Ok(())
    }
}
