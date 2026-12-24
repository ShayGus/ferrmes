//! Remembers the text and the files of messages. Some apps say only the number of a message when a person answers it,
//! so the gateway looks the text up here.

use std::{
    fs,
    io::Write as _,
    path::Path,
    sync::{Mutex, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};

use serde_json::{Map, Value, json};

use super::{
    Result,
    objects::{in_thread, shown},
    values::is_true,
};
use crate::gateway::{
    files::{read_object, replace_file},
    python::{first_letters, write_json_line},
    rules::{
        Rule,
        live::Live,
        values::{Dict, Tuple, members},
    },
};

const MOST_ENTRIES: usize = 1000;
const MOST_LETTERS: usize = 2000;
const UPDATE: &str = "gateway.rich_sent_store:_update";

/// Only one write at a time: each one reads the file, changes it and writes it back.
static WRITE: Mutex<()> = Mutex::new(());

pub(super) const RULES: &[Rule] = &[
    flow!("gateway.rich_sent_store:_store_path", &[], |call| async {
        let any = Live::name(call, "builtins:str");
        let home = any.other("hermes_constants:get_hermes_home");
        let home: Value = home.call("", ()).await?;
        let home: String = any.call("", [home]).await?;
        Ok(format!(
            "{}/state/rich_sent_index.json",
            home.trim_end_matches('/')
        ))
    }),
    flow!(
        "gateway.rich_sent_store:_update",
        &[],
        |call, chat_id: Value, message_id: Value, fields: Dict| async {
            let path = "gateway.rich_sent_store:_store_path";
            let path: String = Live::argument(call, "fields").function(path, ()).await?;
            let name = name_of(&chat_id, &message_id);
            Ok(update(Path::new(&path), name, fields.0).is_ok())
        }
    ),
    flow!(
        "gateway.rich_sent_store:record",
        &[],
        |call, chat_id: Value, message_id: Value, text: Option<String>| async {
            let text = text.filter(|text| !text.is_empty());
            let Some(text) = text.filter(|_| !chat_id.is_null() && !message_id.is_null()) else {
                return Ok(Value::Bool(true));
            };
            let fields = json!({"t": first_letters(&text, MOST_LETTERS)});
            let update = Live::name(call, UPDATE);
            update.call("", (chat_id, message_id, fields)).await
        }
    ),
    flow!(
        "gateway.rich_sent_store:record_media",
        &[],
        |call, chat_id: Value, message_id: Value, media: Option<Vec<Value>>| async {
            let media = media.unwrap_or_default();
            if media.is_empty() || chat_id.is_null() || message_id.is_null() {
                return Ok(());
            }
            let pairs = media.iter().filter_map(|pair| {
                let [path, kind] = members(pair)?.as_slice() else {
                    return None;
                };
                let kind = Some(kind).filter(|kind| is_true(kind));
                let kind = kind.map_or_else(String::new, shown);
                is_true(path).then(|| json!([path_text(path), kind]))
            });
            let fields = json!({"m": pairs.collect::<Vec<_>>()});
            let update = Live::name(call, UPDATE);
            update.run("", (chat_id, message_id, fields)).await
        }
    ),
    flow!(
        "gateway.rich_sent_store:record_async",
        &[],
        |call, chat_id: Value, message_id: Value, text: Value| async {
            let args = json!([chat_id, message_id, text]);
            in_thread::<Value>(call, "gateway.rich_sent_store:record", args).await
        }
    ),
    flow!(
        "gateway.rich_sent_store:record_media_async",
        &[],
        |call, chat_id: Value, message_id: Value, media: Value| async {
            let args = json!([chat_id, message_id, media]);
            in_thread::<()>(call, "gateway.rich_sent_store:record_media", args).await
        }
    ),
    flow!(
        "gateway.rich_sent_store:_entry",
        &[],
        |call, chat_id: Value, message_id: Value| async {
            let any = Live::argument(call, "chat_id");
            entry(&any, &chat_id, &message_id).await
        }
    ),
    flow!(
        "gateway.rich_sent_store:lookup",
        &[],
        |call, chat_id: Value, message_id: Value| async {
            let any = Live::argument(call, "chat_id");
            let mut entry = entry(&any, &chat_id, &message_id).await?;
            Ok(entry.shift_remove("t").filter(is_true))
        }
    ),
    flow!(
        "gateway.rich_sent_store:record_marker",
        &[],
        |call, chat_id: Value, message_ids: Value, key: String, value: Value| async {
            let messages = members(&message_ids).into_iter().flatten();
            let messages = messages.filter(|message| !message.is_null()).map(shown);
            let mut done = Vec::new();
            for message in messages {
                if !done.contains(&message) {
                    let fields = json!({ &key: value });
                    let update = Live::name(call, UPDATE);
                    update.run("", (&chat_id, &message, fields)).await?;
                    done.push(message);
                }
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.rich_sent_store:lookup_marker",
        &[],
        |call, chat_id: Value, message_id: Value, key: String| async {
            let any = Live::argument(call, "chat_id");
            let mut entry = entry(&any, &chat_id, &message_id).await?;
            let value = entry.shift_remove(&key);
            Ok(value.filter(|value| value.is_string() && is_true(value)))
        }
    ),
    flow!(
        "gateway.rich_sent_store:lookup_media",
        &[],
        |call, chat_id: Value, message_id: Value| async {
            let any = Live::argument(call, "chat_id");
            let entry = entry(&any, &chat_id, &message_id).await?;
            let pairs = entry.get("m").and_then(Value::as_array);
            let pairs = pairs.into_iter().flatten().filter_map(|pair| {
                let [path, kind] = pair.as_array()?.as_slice() else {
                    return None;
                };
                let is_there = Path::new(path.as_str()?).is_file();
                is_there.then(|| Tuple {
                    items: (path.clone(), kind.clone()),
                })
            });
            Ok(pairs.collect::<Vec<_>>())
        }
    ),
];

fn name_of(chat: &Value, message: &Value) -> String {
    format!("{}:{}", shown(chat), shown(message))
}

/// `str(path)` of a text or a `Path`.
fn path_text(path: &Value) -> String {
    let real = path.get("$path").unwrap_or(path);
    shown(real)
}

fn update(path: &Path, name: String, fields: Map<String, Value>) -> std::io::Result<()> {
    let _only_one = WRITE.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut data = read_object(path).unwrap_or_default();
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = now.map_or(0, |time| time.as_secs());
    let mut entry = data
        .get(&name)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    entry.extend(fields);
    entry.insert("ts".to_owned(), now.into());
    data.insert(name, entry.into());
    if data.len() > MOST_ENTRIES {
        let time = |entry: &Value| entry.get("ts").and_then(Value::as_f64).unwrap_or_default();
        let mut names: Vec<_> = data
            .iter()
            .map(|(name, entry)| (time(entry), name.clone()))
            .collect();
        names.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, name) in &names[..data.len() - MOST_ENTRIES] {
            data.shift_remove(name);
        }
    }
    replace_file(path, |file| {
        write_json_line(&mut *file, &data)?;
        file.flush()
    })
}

async fn entry(any: &Live<'_>, chat: &Value, message: &Value) -> Result<Map<String, Value>> {
    if chat.is_null() || message.is_null() {
        return Ok(Map::new());
    }
    let path = "gateway.rich_sent_store:_store_path";
    let path: String = any.function(path, ()).await?;
    let mut data = read_object(Path::new(&path)).unwrap_or_default();
    let entry = data.shift_remove(&name_of(chat, message));
    Ok(match entry {
        Some(Value::Object(entry)) => entry,
        _ => Map::new(),
    })
}
