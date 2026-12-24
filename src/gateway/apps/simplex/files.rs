//! The files that people send in `SimpleX`. Its program loads each file, and this takes some time. So the message waits
//! for its file.

use std::time::Duration;

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{
    inbound::try_to_receive,
    words::{Done, ending_of, key_of, mime_for, number_in},
};
use crate::gateway::{
    commands::{function, loose::Float, step::Step},
    python::{is_true, repr, str_of, strip},
    rules::{
        Rule,
        live::Live,
        values::{Tuple, members},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.simplex.adapter:_file_needs_deferral",
        |call| {
            let (file, path): (Value, Option<String>) =
                (call.get("file_info")?, call.get("file_path")?);
            let is_done: bool = call.get("from_completion")?;
            Step::Ok(!is_done && must_wait(&file, path.as_deref().unwrap_or_default()).await)
        }
    ),
    function!(
        "plugins.platforms.simplex.adapter:SimplexAdapter._may_receive_file",
        |call| {
            let item: Value = call.get("chat_item")?;
            may_load(&Live::argument(&call, "self"), &item).await
        }
    ),
    function!(
        "plugins.platforms.simplex.adapter:SimplexAdapter._request_file",
        |call| {
            let (item, number): (Value, Value) = (call.get("chat_item")?, call.get("file_id")?);
            load(&Live::argument(&call, "self"), &item, &number).await
        }
    ),
    function!(
        "plugins.platforms.simplex.adapter:SimplexAdapter._on_rcv_file_descr_ready",
        |call| {
            let event: Value = call.get("resp")?;
            offered(&Live::argument(&call, "self"), &event).await
        }
    ),
    function!(
        "plugins.platforms.simplex.adapter:SimplexAdapter._mark_file_delivered",
        |call| {
            let key: String = call.get("file_key")?;
            delivered(&Live::argument(&call, "self"), &key).await
        }
    ),
    function!(
        "plugins.platforms.simplex.adapter:SimplexAdapter._defer_file_item",
        |call| {
            let (key, item): (String, Value) = (call.get("key")?, call.get("chat_item")?);
            let number: Value = call.get("file_id")?;
            wait_for(&Live::argument(&call, "self"), &key, &item, &number).await
        }
    ),
    function!(
        "plugins.platforms.simplex.adapter:SimplexAdapter._expire_pending_file",
        |call| {
            let (key, number): (String, Value) = (call.get("key")?, call.get("file_id")?);
            give_up(&Live::argument(&call, "self"), &key, &number).await
        }
    ),
    function!(
        "plugins.platforms.simplex.adapter:SimplexAdapter._pop_pending_transfer",
        |call| {
            let (item, number): (Value, Value) = (call.get("event_item")?, call.get("file_id")?);
            let me = Live::argument(&call, "self");
            async {
                let (key, item) = waiting(&me, &item, &number).await?.unzip();
                Step::Ok(json!({"$tuple": [key, item]}))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.simplex.adapter:SimplexAdapter._on_rcv_file_complete",
        |call| {
            let event: Value = call.get("resp")?;
            complete(&Live::argument(&call, "self"), &event).await
        }
    ),
    function!(
        "plugins.platforms.simplex.adapter:SimplexAdapter._root_daemon_path",
        |call| {
            let path: String = call.get("file_path")?;
            full_path(&Live::argument(&call, "self"), &path).await
        }
    ),
    function!(
        "plugins.platforms.simplex.adapter:SimplexAdapter._resolve_chat_attachment",
        |call| {
            let (item, file): (Value, Value) = (call.get("chat_item")?, call.get("file_info")?);
            let me = Live::argument(&call, "self");
            async {
                let found = file_of(&me, &item, &file).await?;
                Step::Ok(found.map(|found| {
                    let (path, mime, name) = found.map_or_default(|file| {
                        let name = Some(file.name).filter(|name| !name.is_empty());
                        (Some(file.path), Some(file.mime), name)
                    });
                    let list = |thing: Option<String>| Vec::from_iter(thing);
                    json!({"$tuple": [list(path), list(mime), list(name)]})
                }))
            }
            .await
        }
    ),
];

/// A mark in a message: its file is complete.
const IS_COMPLETE: &str = "_hermes_file_complete";
/// A mark in a message: its file did not come in time.
const WITHOUT_FILE: &str = "_hermes_deliver_without_file";
/// A mark in a message: the agent has its text already.
pub(super) const ONLY_FILE: &str = "_hermes_attachment_only";

/// Whether the program still loads a file. The path can be there before the bytes.
async fn must_wait(file: &Value, path: &str) -> bool {
    let state = file["fileStatus"]["type"].as_str().unwrap_or_default();
    match state {
        "rcvCancelled" | "rcvAborted" => return false,
        "rcvInvitation" | "rcvAccepted" | "rcvProgress" => return true,
        _ if path.is_empty() => return true,
        "" | "rcvComplete" => return false,
        _ if !path.starts_with('/') => return false,
        _ => {}
    }
    match tokio::fs::metadata(path).await {
        Ok(file) => !file.is_file() || file.len() == 0,
        Err(_) => true,
    }
}

/// Whether the bot takes messages from this group.
pub(super) async fn takes_group(me: &Live<'_>, group: &str) -> Step<bool> {
    let known: Value = me.field("group_allow_from").await?;
    let mut known = members(&known).into_iter().flatten();
    Ok(known.any(|known| known == "*" || known == group))
}

/// Whether the program may load a file. A stranger must not fill the disk, so only a known person can send one.
async fn may_load(me: &Live<'_>, item: &Value) -> Step<bool> {
    let place = &item["chatInfo"];
    let (person, kind, chat) = match place["type"].as_str() {
        Some("direct") => {
            let person = number_in(&place["contact"], "contactId");
            (person.clone(), "dm", person)
        }
        Some("group") => {
            let group = number_in(&place["groupInfo"], "groupId");
            if !takes_group(me, &group).await? {
                return Ok(false);
            }
            let member = &item["chatItem"]["chatDir"]["groupMember"];
            (
                number_in(member, "memberId"),
                "group",
                format!("group:{group}"),
            )
        }
        _ => return Ok(false),
    };
    let known: Value = me
        .call("_is_sender_authorized", (person, kind, chat))
        .await?;
    Ok(known == true)
}

/// Whether one of the dictionaries of the bot has this key.
async fn has(me: &Live<'_>, kept: &str, key: &str) -> Step<bool> {
    me.call(&format!("{kept}.__contains__"), [key]).await
}

/// Keeps a key, and forgets the oldest ones. `most` is the field with the most keys.
async fn remember(me: &Live<'_>, kept: &str, most: &str, key: &str) -> Step<()> {
    me.put(kept, key, Value::Null).await?;
    let most: usize = me.field(most).await?;
    while me.part(kept).await?.length().await? > most {
        me.call_named::<IgnoredAny>(&format!("{kept}.popitem"), (), json!({"last": false}))
            .await?;
    }
    Ok(())
}

/// Asks the program once for a file.
async fn load(me: &Live<'_>, item: &Value, number: &Value) -> Step<()> {
    let key = key_of(item, number);
    if has(me, "_requested_files", &key).await? {
        return Ok(());
    }
    let command = format!("/freceive {}", str_of(number));
    let is_sent: Value = me.call("_send_fire_and_forget", [command]).await?;
    if !is_true(&is_sent) {
        // A later event asks again.
        return Ok(());
    }
    remember(me, "_requested_files", "_max_requested_files", &key).await
}

/// `SimpleX` has a file for the bot. The message comes later.
pub(super) async fn offered(me: &Live<'_>, event: &Value) -> Step<()> {
    let number = &event["rcvFileTransfer"]["fileId"];
    if number.is_null() {
        return Ok(());
    }
    let item = &event["chatItem"];
    if !may_load(me, item).await? {
        tracing::debug!(
            "SimpleX: not receiving fileId={} from an unauthorized sender",
            str_of(number)
        );
        return Ok(());
    }
    tracing::debug!(
        "SimpleX: rcvFileDescrReady for fileId={} — sending /freceive",
        str_of(number)
    );
    load(me, item, number).await
}

/// Remembers that the agent has a file. `false` means that it has the file already.
async fn delivered(me: &Live<'_>, key: &str) -> Step<bool> {
    if has(me, "_delivered_file_ids", key).await? {
        return Ok(false);
    }
    remember(me, "_delivered_file_ids", "_max_delivered_files", key).await?;
    Ok(true)
}

/// Stops the task that waits for a file.
async fn stop_waiting(me: &Live<'_>, key: &str) -> Step<()> {
    let task = me.later("_pending_file_timeouts.pop", (key, Value::Null));
    if let Some(task) = task.await? {
        task.call::<IgnoredAny>("cancel", ()).await?;
    }
    Ok(())
}

/// Keeps a message until its file is complete, or until the time is over.
async fn wait_for(me: &Live<'_>, key: &str, item: &Value, number: &Value) -> Step<()> {
    tracing::info!(
        "SimpleX: file {} not yet received, accepting transfer",
        str_of(number)
    );
    if !has(me, "_pending_file_transfers", key).await? {
        let most: usize = me.field("_max_pending_files").await?;
        while me.part("_pending_file_transfers").await?.length().await? >= most {
            let oldest: Tuple<(String, IgnoredAny)> = me
                .call_named(
                    "_pending_file_transfers.popitem",
                    (),
                    json!({"last": false}),
                )
                .await?;
            stop_waiting(me, &oldest.items.0).await?;
        }
    }
    me.put("_pending_file_transfers", key, item).await?;
    load(me, item, number).await?;
    stop_waiting(me, key).await?;
    let work = me.later("_expire_pending_file", (key, number)).await?;
    let task = me
        .other(&format!("{}asyncio.create_task", super::HERE))
        .later("", [work])
        .await?;
    me.put("_pending_file_timeouts", key, task).await
}

/// The time for a file is over. The agent gets the text without the file.
async fn give_up(me: &Live<'_>, key: &str, number: &Value) -> Step<()> {
    let time: Float = me.field("_file_wait_seconds").await?;
    tokio::time::sleep(Duration::try_from_secs_f64(time.0).unwrap_or(Duration::MAX)).await;
    // This is the task itself, so nothing may wait for it.
    drop(
        me.later("_pending_file_timeouts.pop", (key, Value::Null))
            .await?,
    );
    let mut item: Value = me
        .call("_pending_file_transfers.pop", (key, Value::Null))
        .await?;
    if item.is_null() {
        return Ok(());
    }
    let text = &item["chatItem"]["content"]["msgContent"]["text"];
    if strip(text.as_str().unwrap_or_default()).is_empty() {
        tracing::warn!(
            "SimpleX: fileId={} never completed and carried no text; dropping",
            str_of(number)
        );
        return Ok(());
    }
    tracing::warn!(
        "SimpleX: fileId={} never completed; delivering text without attachment",
        str_of(number)
    );
    remember(me, "_timed_out_file_ids", "_max_timed_out_files", key).await?;
    item[WITHOUT_FILE] = true.into();
    try_to_receive(me, &item, "SimpleX: error delivering deferred file message").await
}

/// Takes the message that waits for a file. Some versions of the program do not name the chat. Then the number of the
/// file finds it.
async fn waiting(me: &Live<'_>, item: &Value, number: &Value) -> Step<Option<(String, Value)>> {
    let named = key_of(item, number);
    let key = if item["chatInfo"].is_object() && !named.starts_with(':') {
        has(me, "_pending_file_transfers", &named)
            .await?
            .then_some(named)
    } else {
        let end = format!(":{}", str_of(number));
        let known = me.given("self._pending_file_transfers");
        let known: Vec<String> = me.function("builtins:list", [known]).await?;
        known.into_iter().find(|key| key.ends_with(&end))
    };
    let Some(key) = key else { return Ok(None) };
    stop_waiting(me, &key).await?;
    let item: Value = me
        .call("_pending_file_transfers.pop", (&key, Value::Null))
        .await?;
    Ok(Some((key, item)))
}

/// A file is complete. The event has the whole message, and it can come before the event of the message itself.
pub(super) async fn complete(me: &Live<'_>, event: &Value) -> Step<()> {
    let done = Done::new(event);
    let Some(path) = done.path.filter(|_| !done.number.is_null()) else {
        return Ok(());
    };
    let own = &event["chatItem"];
    let waiting = waiting(me, own, &done.number).await?;
    let (key, mut item) = match waiting {
        Some((key, item)) if !item.is_null() => (key, item),
        _ if own["chatItem"].is_object() => (key_of(own, &done.number), own.clone()),
        _ => {
            tracing::debug!(
                "SimpleX: rcvFileComplete for fileId={} with no deferred item",
                str_of(&done.number)
            );
            return Ok(());
        }
    };
    if has(me, "_delivered_file_ids", &key).await? {
        return Ok(());
    }
    let file = &mut item["chatItem"]["file"];
    if !file.is_object() {
        *file = json!({});
    }
    file["fileSource"] = json!({"filePath": path});
    item[IS_COMPLETE] = true.into();
    if has(me, "_timed_out_file_ids", &key).await? {
        me.call::<IgnoredAny>("_timed_out_file_ids.pop", (&key, Value::Null))
            .await?;
        item[ONLY_FILE] = true.into();
    }
    tracing::info!(
        "SimpleX: file {} received, delivering",
        str_of(&done.number)
    );
    try_to_receive(me, &item, "SimpleX: error processing deferred file message").await
}

/// The program gives a path in its own folder. The program can run on Windows, so a path of Windows also counts as a
/// full one.
async fn full_path(me: &Live<'_>, path: &str) -> Step<String> {
    let start: Vec<_> = path.chars().take(3).collect();
    let is_line = |letter: Option<&char>| matches!(letter, Some('/' | '\\'));
    let is_full = path.is_empty()
        || path.starts_with('/')
        || (is_line(start.first()) && is_line(start.get(1)))
        || (start.get(1) == Some(&':') && is_line(start.get(2)));
    if is_full {
        return Ok(path.to_owned());
    }
    let folder: String = me.field("files_folder").await?;
    if !folder.is_empty() {
        let line = if folder.ends_with('/') { "" } else { "/" };
        return Ok(format!("{folder}{line}{path}"));
    }
    if !me.field::<bool>("_warned_relative_files").await? {
        me.set("_warned_relative_files", true).await?;
        tracing::warn!(
            "SimpleX: received a relative file path {} but platforms.simplex.extra.files_folder is unset; point it at \
             the daemon's --files-folder or the file cannot be opened",
            repr(&path.into())
        );
    }
    Ok(path.to_owned())
}

/// A file of a message that the agent can open.
pub(super) struct File {
    pub(super) path: String,
    pub(super) mime: String,
    pub(super) name: String,
}

/// Finds the file of a message. The outer `None` means that the message must not go on: it waits for its file, or the
/// agent has it already.
pub(super) async fn file_of(
    me: &Live<'_>,
    item: &Value,
    file: &Value,
) -> Step<Option<Option<File>>> {
    if !file.is_object() {
        return Ok(Some(None));
    }
    let path = &file["fileSource"]["filePath"];
    let path = if is_true(path) {
        str_of(path)
    } else {
        String::new()
    };
    let number = &file["fileId"];
    let key = (!number.is_null()).then(|| key_of(item, number));
    if let Some(key) = &key
        && has(me, "_delivered_file_ids", key).await?
    {
        return Ok(None);
    }
    if is_true(&item[WITHOUT_FILE]) {
        return Ok(Some(None));
    }
    if !is_true(&item[IS_COMPLETE]) && must_wait(file, &path).await {
        if let Some(key) = &key
            && may_load(me, item).await?
        {
            wait_for(me, key, item, number).await?;
            return Ok(None);
        }
        return Ok(Some(None));
    }
    if path.is_empty() {
        return Ok(Some(None));
    }
    if let Some(key) = &key {
        delivered(me, key).await?;
    }
    let name = &file["fileName"];
    let name = if is_true(name) {
        str_of(name)
    } else {
        String::new()
    };
    let mime = mime_for(&ending_of(&path, &name));
    let path = full_path(me, &path).await?;
    Ok(Some(Some(File { path, mime, name })))
}
