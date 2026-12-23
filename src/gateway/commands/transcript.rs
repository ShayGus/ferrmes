//! The messages of a chat in the database: write, read, take back.
//!
//! When the database cannot take a message, the message waits in memory, and with too many it waits in a file. The
//! next message of the chat brings the waiting ones along, always in their old order.

use serde_json::{Map, Value, json};

use super::{
    loose::{is_text, to_text},
    status::UNREADABLE,
    step::{Step, except, is_a},
};
use crate::gateway::rules::{
    HermesError, Rule,
    live::Live,
    values::{Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "gateway.session_transcript:transcript_append_kwargs",
        |call| {
            let any = Live::name(&call, "json:dumps");
            let (message, time) = (call.get("message")?, call.get("fallback_ts")?);
            let id: Value = call.get("session_id")?;
            let row = new_row(&any, message, time).await;
            row.map(|mut row| {
                row.insert("session_id".to_owned(), id);
                row
            })
        }
    ),
    function!(
        "gateway.session_transcript:SessionTranscriptMixin._compression_tip_for_session_id",
        |call| {
            let store = Live::argument(&call, "self");
            newest(&store, call.get("session_id")?, call.get("session_key")?).await
        }
    ),
    function!(
        "gateway.session_transcript:SessionTranscriptMixin._heal_compression_tip_locked",
        |call| {
            let entry = Live::argument(&call, "entry");
            let ids = [
                call.get("original_session_id")?,
                call.get("canonical_session_id")?,
            ];
            follow(&entry, ids).await
        }
    ),
    function!(
        "gateway.session_transcript:SessionTranscriptMixin.advance_compression_session",
        |call| {
            let store = Live::argument(&call, "self");
            let ids = [
                call.get("expected_session_id")?,
                call.get("target_session_id")?,
            ];
            let entry = advance(&store, call.get("session_key")?, ids).await;
            entry.map(|entry| json!(entry))
        }
    ),
    function!(
        "gateway.session_transcript:SessionTranscriptMixin.append_to_transcript",
        |call| {
            let store = Live::argument(&call, "self");
            let message = Live::argument(&call, "message");
            let skips = call.get("skip_db")?;
            let done = append(&store, call.get("session_id")?, message, skips).await;
            done.map(|()| Value::Null)
        }
    ),
    function!(
        "gateway.session_transcript:SessionTranscriptMixin._publish_transcript_reroute",
        |call| {
            let store = Live::argument(&call, "self");
            let ids = [call.get("session_id")?, call.get("child_id")?];
            let done = publish(&store, &ids[0], &ids[1]).await;
            done.map(|()| Value::Null)
        }
    ),
    function!(REPLAY, |call| {
        let store = Live::argument(&call, "self");
        let message = Live::argument(&call, "message");
        replay(&store, call.get("session_id")?, message).await
    }),
    function!(
        "gateway.session_transcript:SessionTranscriptMixin.mark_spooled_drop_sessions",
        |call| {
            let store = Live::argument(&call, "self");
            let chats = Live::argument(&call, "session_ids");
            let done = mark_as_filed(&store, &chats).await;
            done.map(|()| Value::Null)
        }
    ),
    function!(
        "gateway.session_transcript:SessionTranscriptMixin._append_transcript_message",
        |call| {
            let store = Live::argument(&call, "self");
            let done = write_row(&store, call.get("session_id")?, call.get("message")?).await;
            done.map(|()| Value::Null)
        }
    ),
    function!(
        "gateway.session_transcript:SessionTranscriptMixin._is_fts_corruption_error",
        |call| {
            let any = Live::argument(&call, "exc");
            is_index_broken(&any, &call.get("exc")?).await
        }
    ),
    function!(
        "gateway.session_transcript:SessionTranscriptMixin._rebuild_fts_once",
        |call| repair_index(&Live::argument(&call, "self")).await
    ),
    function!(
        "gateway.session_transcript:SessionTranscriptMixin._clear_dirty_transcript",
        |call| {
            let store = Live::argument(&call, "self");
            let done = forget_waiting(&store, &call.get("session_id")?).await;
            done.map(|()| Value::Null)
        }
    ),
    function!(
        "gateway.session_transcript:SessionTranscriptMixin.has_platform_message_id",
        |call| {
            let store = Live::argument(&call, "self");
            let ids = [call.get("session_id")?, call.get("platform_message_id")?];
            has_app_message(&store, ids).await
        }
    ),
    function!(
        "gateway.session_transcript:SessionTranscriptMixin.tool_attempt_counts",
        |call| {
            let store = Live::argument(&call, "self");
            tool_attempts(&store, call.get("session_id")?, call.get("message_uid")?).await
        }
    ),
    function!(
        "gateway.session_transcript:SessionTranscriptMixin.transcript_tail_role",
        |call| last_role(&Live::argument(&call, "self"), call.get("session_id")?).await
    ),
    function!(
        "gateway.session_transcript:SessionTranscriptMixin.rewrite_transcript",
        |call| {
            let store = Live::argument(&call, "self");
            let flags = [
                call.get("active_only")?,
                call.get("reject_active_turn_lease")?,
            ];
            let messages = Live::argument(&call, "messages");
            rewrite(&store, call.get("session_id")?, &messages, flags).await
        }
    ),
    function!(
        "gateway.session_transcript:SessionTranscriptMixin.is_published_compression_child",
        |call| {
            let store = Live::argument(&call, "self");
            let ids = [
                call.get("parent_session_id")?,
                call.get("child_session_id")?,
            ];
            is_saved_child(&store, &ids[0], &ids[1]).await
        }
    ),
    function!(
        "gateway.session_transcript:SessionTranscriptMixin.persist_rotated_compression_child",
        |call| {
            let store = Live::argument(&call, "self");
            let ids: [Value; 2] = [
                call.get("parent_session_id")?,
                call.get("child_session_id")?,
            ];
            match is_saved_child(&store, &ids[0], &ids[1]).await {
                Ok(false) => {
                    let args = (&ids[1], Live::argument(&call, "messages"));
                    store.call("rewrite_transcript", args).await
                }
                is_saved => is_saved.map(Value::from),
            }
        }
    ),
    function!(
        "gateway.session_transcript:SessionTranscriptMixin.has_input_owner",
        |call| {
            let store = Live::argument(&call, "self");
            let (id, owner) = (call.get("session_id")?, call.get("owner")?);
            has_input(&store, id, owner).await
        }
    ),
    function!(
        "gateway.session_transcript:SessionTranscriptMixin.live_input_row",
        |call| {
            let store = Live::argument(&call, "self");
            input_row(&store, call.get("session_id")?, call.get("owner")?).await
        }
    ),
    function!(
        "gateway.session_transcript:SessionTranscriptMixin.load_transcript",
        |call| {
            let store = Live::argument(&call, "self");
            load(
                &store,
                call.get("session_id")?,
                call.get("repair_alternation")?,
            )
            .await
        }
    ),
    function!(
        "gateway.session_transcript:SessionTranscriptMixin.retain_refused_turn_for_display",
        |call| {
            let store = Live::argument(&call, "self");
            let named = json!({
                "notice": call.get::<Value>("notice")?,
                "boundary_row_id": call.get::<Value>("boundary_row_id")?,
            });
            keep_refused(&store, call.get("session_id")?, named).await
        }
    ),
    function!(
        "gateway.session_transcript:SessionTranscriptMixin.rewind_session",
        |call| {
            let store = Live::argument(&call, "self");
            let is_strict = call.get("require_retryable_composite")?;
            take_back(&store, call.get("session_id")?, call.get("n")?, is_strict).await
        }
    ),
];

/// Adds a message to the chat. `skips` is true when the agent saved the message itself.
async fn append(store: &Live<'_>, id: Value, message: Live<'_>, skips: Value) -> Step<()> {
    if is_true(&skips) {
        return Ok(());
    }
    let write = Box::pin(Waiting::write(store, id, message));
    drain_lock(store).await?.hold("", write).await
}

/// The function that puts a message from a file into the database.
const REPLAY: &str =
    "gateway.session_transcript:SessionTranscriptMixin._drain_spooled_drops.<locals>.replay";

fn unreadable(id: &Value) -> HermesError {
    let id = to_text(id);
    HermesError::new(
        UNREADABLE,
        format!("transcript read failed for session {id}"),
    )
    .with("session_id", id)
}

/// The database with this chat, or `None` without one.
async fn database<'a>(store: &Live<'a>, id: &Value) -> Step<Option<Live<'a>>> {
    let database = store.make("_persistence_for_session_id", [id]).await?;
    Ok(match database {
        Some(database) if database.is_true().await? => Some(database),
        _ => None,
    })
}

/// The lock for all steps that change which messages wait.
async fn drain_lock<'a>(store: &Live<'a>) -> Step<Live<'a>> {
    let new = store.other("threading:RLock");
    store
        .part_of("_lazy", ("_transcript_drain_lock", new))
        .await
}

/// The values of a message as the database takes them. A message from a file can have any content, so each field is
/// named here.
async fn new_row(
    any: &Live<'_>,
    message: Map<String, Value>,
    time: Value,
) -> Step<Map<String, Value>> {
    // Only the model has these.
    const OF_MODEL: [&str; 5] = [
        "reasoning",
        "reasoning_content",
        "reasoning_details",
        "codex_reasoning_items",
        "codex_message_items",
    ];
    // The database takes only plain values for these.
    const PLAIN: [&str; 6] = [
        "role",
        "tool_name",
        "tool_call_id",
        "reasoning",
        "reasoning_content",
        "platform_message_id",
    ];
    let field = |name: &str| message.get(name).cloned().unwrap_or_default();
    let is_of_model = field("role") == "assistant";
    let mut row = Map::new();
    let mut set = |name: &str, value: Value| row.insert(name.to_owned(), value);
    let role = message.get("role").cloned();
    set("role", role.unwrap_or_else(|| "unknown".into()));
    for name in ["content", "tool_name", "tool_calls", "tool_call_id"] {
        set(name, field(name));
    }
    for name in OF_MODEL {
        let value = if is_of_model {
            field(name)
        } else {
            Value::Null
        };
        set(name, value);
    }
    let id = Some(field("platform_message_id")).filter(is_true);
    set(
        "platform_message_id",
        id.unwrap_or_else(|| field("message_id")),
    );
    set("observed", is_true(&field("observed")).into());
    let own_time = Some(field("timestamp")).filter(|time| !time.is_null());
    set("timestamp", own_time.unwrap_or(time));
    // The exact text that the model got.
    let exact = Some(field("api_content")).filter(is_text);
    set("api_content", exact.unwrap_or_default());
    for name in ["display_kind", "display_metadata"] {
        set(name, field(name));
    }
    for name in PLAIN {
        let value = &mut row[name];
        let is_plain = match value {
            Value::Number(number) => number.is_f64() || number.as_i64().is_some(),
            Value::Object(value) => value.contains_key("$codes") || value.contains_key("$float"),
            Value::Array(_) => false,
            _ => true,
        };
        if !is_plain {
            let named = json!({"default": any.other("builtins:str")});
            let text = any.call_named("", [&*value], named).await;
            *value = match except(text)? {
                Ok(text) => text,
                Err(_) => any.function("builtins:str", [&*value]).await?,
            };
        }
    }
    Ok(row)
}

/// The newest part of the chat. A chat that was made shorter goes on under another id.
async fn newest(store: &Live<'_>, id: Value, key: Value) -> Step<Value> {
    if !is_true(&id) {
        return Ok(id);
    }
    let database = if is_true(&key) {
        store.make("_persistence_for_key", [key]).await?
    } else {
        store.make("_persistence_for_session_id", [&id]).await?
    };
    let Some(database) = database else {
        return Ok(id);
    };
    let Ok(newest) = except(database.call::<Value>("lineage.tip", [&id]).await)? else {
        let id_text = to_text(&id);
        tracing::debug!("Compression-tip lookup failed for session {id_text}");
        return Ok(id);
    };
    Ok(Some(newest).filter(is_true).unwrap_or(id))
}

/// The id of the chat after all moves that this program knows of.
async fn moved(store: &Live<'_>, id: Value) -> Step<Value> {
    let moves = ("_transcript_reroutes", store.other("builtins:dict"));
    let moves: Map<String, Value> = store.call("_lazy", moves).await?;
    let (mut id, mut seen) = (id, Vec::new());
    while let Some(next) = id.as_str().and_then(|id| moves.get(id))
        && !seen.contains(&id)
    {
        seen.push(std::mem::replace(&mut id, next.clone()));
    }
    Ok(id)
}

/// Lets the chat go on with the newer id, when it still has the old one.
async fn follow(entry: &Live<'_>, [old, new]: [Value; 2]) -> Step<bool> {
    if !is_true(&old) || !is_true(&new) {
        return Ok(false);
    }
    let current: Value = entry.field("session_id").await?;
    if current != old || new == old {
        return Ok(false);
    }
    tracing::info!(
        "SessionStore healed compressed session mapping: {} -> {}",
        to_text(&current),
        to_text(&new)
    );
    entry.set("session_id", new).await?;
    Ok(true)
}

/// Moves the chat to its newer part. It gives nothing when the person began another chat in the meantime.
async fn advance<'a>(
    store: &Live<'a>,
    key: Value,
    [old, new]: [Value; 2],
) -> Step<Option<Live<'a>>> {
    if ![&key, &old, &new].into_iter().all(is_true) {
        return Ok(None);
    }
    store.call::<Value>("_ensure_loaded", ()).await?;
    let change = async {
        let Some(entry) = store.make("_entries.get", [&key]).await? else {
            return Ok((None, None));
        };
        if entry.field::<Value>("session_id").await? == new {
            return Ok((Some(entry), None));
        }
        if !follow(&entry, [old, new]).await? {
            return Ok((None, None));
        }
        let data = store.part_of("_routing_save_locked", [&key]).await?;
        Ok((Some(entry), Some(data)))
    };
    let (entry, data) = store.hold("_lock", change).await?;
    if let Some(data) = data {
        save_routes(store, &data).await?;
    }
    Ok(entry)
}

/// Saves which chat belongs to which place. `data` comes from `_routing_save_locked`.
async fn save_routes(store: &Live<'_>, data: &Live<'_>) -> Step<()> {
    let args = (data.item(0).await?, data.item(1).await?);
    store.call::<Value>("_persist_routing_data", args).await?;
    Ok(())
}

/// All places with the old id get the new one.
async fn publish(store: &Live<'_>, old: &Value, new: &Value) -> Step<()> {
    store.call::<Value>("_ensure_loaded", ()).await?;
    let change = async {
        let entries = store.make("_entries.items", ()).await?;
        let entries = store.other("builtins:list").part_of("", [entries]).await?;
        let mut keys = Vec::<Value>::new();
        for index in 0..entries.length().await? {
            let entry = entries.part_of("__getitem__", [index]).await?;
            let chat = entry.part_of("__getitem__", [1]).await?;
            if chat.field::<Value>("session_id").await? == *old {
                chat.set("session_id", new).await?;
                keys.push(entry.value(0).await?);
            }
        }
        store.part_of("_routing_save_locked", keys).await
    };
    let data = store.hold("_lock", change).await?;
    save_routes(store, &data).await?;
    let hints = "_session_owner_hints.pop";
    store.call::<Value>(hints, (new, Value::Null)).await?;
    Ok(())
}

/// Puts one message into a file. It gives the path, or `null` when that fails.
async fn file(store: &Live<'_>, id: &Value, message: &Live<'_>) -> Step<Value> {
    let write = "gateway.shutdown_flush:spool_dropped_transcript_message";
    let path = store.function(write, (id, message)).await;
    Ok(except(path)?.unwrap_or_default())
}

/// The next message of these chats must wait until the files are read.
async fn mark_as_filed(store: &Live<'_>, chats: &Live<'_>) -> Step<()> {
    if !chats.is_true().await? {
        return Ok(());
    }
    let mark = async { filed(store).await?.call::<Value>("update", [chats]).await };
    store.hold("_transcript_retry_lock", mark).await?;
    Ok(())
}

/// The chats that have messages in a file.
async fn filed<'a>(store: &Live<'a>) -> Step<Live<'a>> {
    let new = ("_spooled_drop_sessions", store.other("builtins:set"));
    store.part_of("_lazy", new).await
}

/// The messages of a chat that wait for the database.
struct Waiting<'a> {
    store: Live<'a>,
    /// The chat that gets the next message.
    id: Value,
    /// The chat whose list it is. After a move both are the new one.
    owner: Value,
    list: Live<'a>,
    first: Live<'a>,
}

impl<'a> Waiting<'a> {
    /// Puts the message at the end of the list, and writes as many as the database takes.
    async fn write(store: &Live<'a>, id: Value, message: Live<'a>) -> Step<()> {
        let id = moved(store, id).await?;
        let add = async {
            let copy = store.made_by("builtins:dict", [message]).await?;
            let list = store
                .part_of("_dirty_transcripts.setdefault", (&id, json!([])))
                .await?;
            list.call::<Value>("append", [copy]).await?;
            let most: usize = store.field("_MAX_PENDING_PER_SESSION").await?;
            if list.length().await? > most {
                let oldest = list.part_of("pop", [0]).await?;
                let path = file(store, &id, &oldest).await?;
                let id = to_text(&id);
                if path.is_null() {
                    tracing::warn!(
                        "Session DB transcript pending queue full for {id} (cap={most}); dropping oldest message to \
                         make room (on-disk spool unavailable)"
                    );
                } else {
                    filed(store).await?.call::<Value>("add", [&id]).await?;
                    let path: String = store.function("builtins:str", [path]).await?;
                    tracing::warn!(
                        "Session DB transcript pending queue full for {id} (cap={most}); spooled oldest message to \
                         {path} for replay after DB recovery"
                    );
                }
            }
            let first = list.part_of("__getitem__", [0]).await?;
            Ok((list, first))
        };
        let (list, first) = store.hold("_transcript_retry_lock", add).await?;
        let waiting = Self {
            store: store.clone(),
            owner: id.clone(),
            id,
            list,
            first,
        };
        waiting.drain().await
    }

    async fn drain(mut self) -> Step<()> {
        loop {
            // The messages in a file are older than the first one here. So they go first, or their order is lost.
            let filed = replay_files(&self.store, &self.id).await?;
            let is_filed = filed.is_some();
            let written = match filed {
                Some(error) => Err(error),
                None => self.write_to(&self.id).await,
            };
            let Err(mut error) = except(written)? else {
                if self.next().await? {
                    continue;
                }
                return Ok(());
            };
            let replaced = [
                "persistence.core.errors:StoreReplaced",
                "persistence.core.errors:StoreQuarantined",
            ];
            if is_a(&self.store, &error, &replaced).await? {
                return self.divert(&error).await;
            }
            let closed = "persistence.core.errors:CompressionClosed";
            if is_a(&self.store, &error, &[closed]).await? {
                let child = self.child().await?;
                if child.is_empty() {
                    self.locked(self.acknowledge()).await?;
                    tracing::error!(
                        "Session DB transcript append rejected for compression-ended {} with no unique live child; \
                         not retrying",
                        to_text(&self.id)
                    );
                    return Ok(());
                }
                match except(self.move_to(child.into()).await)? {
                    Ok(true) => continue,
                    Ok(false) => return Ok(()),
                    Err(other) => error = other,
                }
            }
            if is_index_broken(&self.store, &error).await? && repair(&self.store).await? {
                if is_filed {
                    continue;
                }
                match except(self.write_to(&self.id).await)? {
                    Ok(()) => {
                        self.locked(self.acknowledge()).await?;
                        continue;
                    }
                    Err(other) => error = other,
                }
            }
            return self.give_up(&error).await;
        }
    }

    async fn locked<T>(&self, work: impl Future<Output = Step<T>>) -> Step<T> {
        self.store.hold("_transcript_retry_lock", work).await
    }

    async fn write_to(&self, id: &Value) -> Step<()> {
        let write = "_append_transcript_message";
        self.store.call::<Value>(write, (id, &self.first)).await?;
        Ok(())
    }

    /// Takes the first message off the list, because it is saved. It gives `true` when no message waits now.
    async fn acknowledge(&self) -> Step<bool> {
        if self.list.length().await? > 0
            && let Some(first) = self.list.item(0).await?
            && first.same(&self.first).await?
        {
            self.list.call::<Value>("pop", [0]).await?;
        }
        if self.list.length().await? > 0 {
            return Ok(false);
        }
        forget(&self.store, "_dirty_transcripts", &self.owner).await?;
        forget(&self.store, "_transcript_append_failures", &self.id).await?;
        Ok(true)
    }

    /// Goes on with the message after the first one. It gives `false` at the end of the list.
    async fn next(&mut self) -> Step<bool> {
        let next = async {
            if self.acknowledge().await? {
                return Ok(None);
            }
            self.list.item(0).await
        };
        let Some(next) = self.locked(next).await? else {
            return Ok(false);
        };
        self.first = next;
        Ok(true)
    }

    /// The newer part of the chat, when it is still open.
    async fn child(&self) -> Step<String> {
        let Some(database) = self
            .store
            .make("_persistence_for_session_id", [&self.id])
            .await?
        else {
            return Ok(String::new());
        };
        let newest: Value = database.call("lineage.tip", [&self.id]).await?;
        if is_true(&newest)
            && newest != self.id
            && let Some(row) = database.make("sessions.get", [&newest]).await?
            && row.field::<Value>("ended_at").await?.is_null()
        {
            return Ok(to_text(&newest));
        }
        Ok(String::new())
    }

    /// Writes the first message to the newer part of the chat, and moves the list there. It gives `false` when no
    /// message waits then.
    async fn move_to(&mut self, child: Value) -> Step<bool> {
        let store = &self.store;
        let owner = store.call::<Value>("_owner_key_for_session_id", [&self.id]);
        let owner = owner.await?;
        if is_true(&owner) {
            // The next step has to find the database by the new id.
            let hints = "_session_owner_hints.__setitem__";
            store.call::<Value>(hints, (&child, owner)).await?;
        }
        self.write_to(&child).await?;
        let list = self.locked(self.give_list_to(&child)).await?;
        // Other messages can go to the new part only now. Before, they could come before the older ones.
        publish(store, &self.id, &child).await?;
        if list.length().await? == 0 {
            return Ok(false);
        }
        self.first = list.part_of("__getitem__", [0]).await?;
        self.list = list;
        self.owner = child.clone();
        self.id = child;
        Ok(true)
    }

    /// The new part of the chat gets the list and the number of the failures.
    async fn give_list_to(&self, child: &Value) -> Step<Live<'a>> {
        let store = &self.store;
        let mut list = self.list.clone();
        if list.length().await? > 0
            && let Some(first) = list.item(0).await?
            && first.same(&self.first).await?
        {
            list.call::<Value>("pop", [0]).await?;
        }
        let known = store.make("_dirty_transcripts.get", [child]).await?;
        let is_empty = list.length().await? == 0;
        if let Some(known) = known
            && known.length().await? > 0
        {
            if is_empty {
                list = known;
            } else {
                list.call::<Value>("extend", [known]).await?;
            }
        }
        if !is_empty {
            let set = "_dirty_transcripts.__setitem__";
            store.call::<Value>(set, (child, &list)).await?;
        }
        forget(store, "_dirty_transcripts", &self.owner).await?;
        let failures = "_transcript_append_failures";
        let pop = format!("{failures}.pop");
        let before: i64 = store.call(&pop, (&self.owner, 0)).await?;
        if before != 0 {
            let here: i64 = store.call(&format!("{failures}.get"), (child, 0)).await?;
            let set = format!("{failures}.__setitem__");
            let most = before.max(here);
            store.call::<Value>(&set, (child, most)).await?;
        }
        let set = "_transcript_reroutes.__setitem__";
        store.call::<Value>(set, (&self.id, child)).await?;
        Ok(list)
    }

    /// The database file is another one now, so no message can go there from this program. All waiting messages go to
    /// files.
    async fn divert(&self, error: &HermesError) -> Step<()> {
        let (store, id) = (&self.store, to_text(&self.id));
        tracing::error!(
            "Session DB refused further writes on this handle for {id} ({}); stopping SQLite writes and diverting \
             pending transcripts to the on-disk fallback: {}",
            error.class_name(),
            error.text()
        );
        let take = async {
            let list = store.make("_dirty_transcripts.get", [&self.owner]).await?;
            let list = (list.map_or_else(|| json!([]), |list| json!(list)),);
            let copy = store.other("builtins:list").part_of("", list).await?;
            forget(store, "_dirty_transcripts", &self.owner).await?;
            forget(store, "_transcript_append_failures", &self.id).await?;
            Ok(copy)
        };
        let left = self.locked(take).await?;
        for index in 0..left.length().await? {
            let message = left.part_of("__getitem__", [index]).await?;
            if file(store, &self.id, &message).await?.is_null() {
                tracing::warn!("pending fallback failed for replaced state.db transcript on {id}");
            }
        }
        let write = async {
            let home = store.other("hermes_constants:get_hermes_home");
            let home = home.part_of("", ()).await?;
            let folder = home.make("__truediv__", ["sessions"]).await?;
            store
                .other("session_rescue:divert_session_transcript_jsonl")
                .call_named::<Value>("", (&self.id, left), json!({"sessions_dir": folder}))
                .await
        };
        if let Err(error) = except(write.await)? {
            let error = error.text();
            tracing::warn!("JSONL divert failed for replaced state.db transcript on {id}: {error}");
        }
        Ok(())
    }

    /// The message stays in the list for the next try. After some failures the list goes to a file, so that a crash
    /// does not lose it.
    async fn give_up(&self, error: &HermesError) -> Step<()> {
        let store = &self.store;
        let count = async {
            let failures: i64 = store
                .call("_transcript_append_failures.get", (&self.id, 0))
                .await?;
            let set = "_transcript_append_failures.__setitem__";
            store.call::<Value>(set, (&self.id, failures + 1)).await?;
            Ok(failures + 1)
        };
        let failures = self.locked(count).await?;
        let most = "_TRANSCRIPT_APPEND_FAILURE_ESCALATION_THRESHOLD";
        let (id, error) = (to_text(&self.id), error.text());
        if failures >= store.field(most).await? {
            let filed = self.file_all().await?;
            let left = self.list.length().await?;
            tracing::error!(
                "Session DB transcript append failed for {id} (failure_count={failures}, pending={left}, \
                 spooled_to_disk={filed}); session is stalled and needs operator attention: {error}"
            );
        } else {
            let left = self.list.length().await?;
            tracing::warn!(
                "Session DB transcript append failed for {id} (failure_count={failures}, pending={left}); will \
                 retry: {error}"
            );
        }
        Ok(())
    }

    /// Puts the waiting messages into files, the oldest first. It stops at the first one that fails, and gives the
    /// number of the others.
    async fn file_all(&self) -> Step<usize> {
        let store = &self.store;
        let read = async {
            let list = store.make("_dirty_transcripts.get", [&self.owner]).await?;
            let Some(list) = list else {
                return Ok(None);
            };
            let copy = store.other("builtins:list").part_of("", [&list]).await?;
            Ok(Some((list, copy)))
        };
        let Some((list, copy)) = self.locked(read).await? else {
            return Ok(0);
        };
        let mut done = 0;
        while done < copy.length().await? {
            let message = copy.part_of("__getitem__", [done]).await?;
            if file(store, &self.id, &message).await?.is_null() {
                break;
            }
            done += 1;
        }
        if done > 0 {
            let remove = async {
                filed(store).await?.call::<Value>("add", [&self.id]).await?;
                let part = store.made_by("builtins:slice", [done]).await?;
                list.call::<Value>("__delitem__", [part]).await?;
                if list.length().await? == 0 {
                    forget(store, "_dirty_transcripts", &self.owner).await?;
                }
                Ok(())
            };
            self.locked(remove).await?;
        }
        Ok(done)
    }
}

/// Removes the chat from this dictionary of the store.
async fn forget(store: &Live<'_>, dictionary: &str, id: &Value) -> Step<()> {
    let pop = format!("{dictionary}.pop");
    // The value can be a list of messages, and nobody needs it here.
    store.make(&pop, (id, Value::Null)).await?;
    Ok(())
}

/// Drops the messages of this chat that wait. After a change of the chat they must not come back.
async fn forget_waiting(store: &Live<'_>, id: &Value) -> Step<()> {
    let work = async {
        forget(store, "_dirty_transcripts", id).await?;
        forget(store, "_transcript_append_failures", id).await
    };
    store.hold("_transcript_retry_lock", work).await
}

/// Puts the messages from the files of this chat into the database. It gives the error while some are still in a file.
async fn replay_files(store: &Live<'_>, id: &Value) -> Step<Option<HermesError>> {
    let Some(chats) = store.child("_spooled_drop_sessions").await? else {
        return Ok(None);
    };
    if !chats.call::<bool>("__contains__", [id]).await? {
        return Ok(None);
    }
    let failures = store.other("builtins:list").part_of("", ()).await?;
    let work = async {
        let known = json!({"self": store, "session_id": id, "failures": failures});
        let replay = store.callback(REPLAY, known, &["message"]).await?;
        let is_down = async {
            let count = "_transcript_append_failures.get";
            store.call::<Value>(count, [id]).await
        };
        let is_down = store.hold("_transcript_retry_lock", is_down).await?;
        let left = store
            .other("gateway.shutdown_flush:drain_transcript_spool")
            .part_of_named(
                "",
                (id, replay),
                json!({"db_known_failing": is_true(&is_down)}),
            )
            .await?;
        if is_true(&left.value(1).await?) {
            let count = failures.length().await?;
            return match count.checked_sub(1) {
                Some(last) => failures.value(last).await.map(Some),
                None => Ok(Some(HermesError::new(
                    "builtins:RuntimeError",
                    format!(
                        "older spooled transcript rows for {} still pending",
                        to_text(id)
                    ),
                ))),
            };
        }
        let done = async { chats.call::<Value>("discard", [id]).await };
        store.hold("_transcript_retry_lock", done).await?;
        Ok(None)
    };
    match except(work.await)? {
        Ok(error) => Ok(error),
        Err(error) => {
            let (id, error) = (to_text(id), error.text());
            tracing::warn!("Failed to drain transcript spool for {id}: {error}");
            Ok(None)
        }
    }
}

/// Writes a message from a file, and remembers the error.
async fn replay(store: &Live<'_>, id: Value, message: Live<'_>) -> Step<Value> {
    let write = "_append_transcript_message";
    let done = store.call::<Value>(write, (id, message)).await;
    if let Err(error) = &except(done.clone())? {
        let failures = store.given("failures");
        failures.call::<Value>("append", [error]).await?;
    }
    done
}

/// Writes one message.
async fn write_row(store: &Live<'_>, id: Value, message: Map<String, Value>) -> Step<()> {
    let Some(database) = store.make("_persistence_for_session_id", [&id]).await? else {
        // Another database would be the wrong place, so the message waits.
        let id = to_text(&id);
        let error = format!("no owning session store for {id}; deferring transcript write");
        return Err(HermesError::new("builtins:RuntimeError", error));
    };
    let dumps = store.other("json:dumps");
    let row = new_row(&dumps, message, Value::Null).await?;
    let new = "persistence.conversation.messages:NewMessage";
    let row = store.other(new).make_named("", (), row.into()).await?;
    database.make("messages.append", (id, row)).await?;
    Ok(())
}

/// Whether only the index of the search is broken. For all other damage a new index would make things worse.
async fn is_index_broken(any: &Live<'_>, error: &HermesError) -> Step<bool> {
    let text: String = any.function("builtins:str", [error]).await?;
    if text.to_lowercase().contains("messages_fts") {
        return Ok(true);
    }
    let class = "persistence.core.errors:SearchIndexCorrupt";
    is_a(any, error, &[class]).await
}

async fn repair(store: &Live<'_>) -> Step<bool> {
    let is_done: Value = store.call("_rebuild_fts_once", ()).await?;
    Ok(is_true(&is_done))
}

/// Builds the index of the search again. After a failure it tries again only after a while.
async fn repair_index(store: &Live<'_>) -> Step<bool> {
    let now: f64 = store.function("time:monotonic", ()).await?;
    let last: Option<f64> = store.field("_fts_rebuild_last_attempt_at").await?;
    let wait: f64 = store.field("_FTS_REBUILD_COOLDOWN_SECONDS").await?;
    if last.is_some_and(|last| now - last < wait) {
        return Ok(false);
    }
    let Some(database) = store.make("_scoped_persistence", ()).await? else {
        return Ok(false);
    };
    let has_search: Value = database.field("capabilities.full_text_search").await?;
    if !is_true(&has_search) {
        return Ok(false);
    }
    store.set("_fts_rebuild_last_attempt_at", now).await?;
    // It gives 0 while another program uses the database.
    match except(
        database
            .call::<i64>("search.rebuild_search_index", ())
            .await,
    )? {
        Ok(count) => {
            if count != 0 {
                tracing::warn!("Rebuilt {count} Session DB FTS index(es) after append corruption");
            }
            Ok(count > 0)
        }
        Err(error) => {
            tracing::warn!("Session DB FTS rebuild failed: {}", error.text());
            Ok(false)
        }
    }
}

/// Whether the message of the app with this id is saved already.
async fn has_app_message(store: &Live<'_>, [id, message]: [Value; 2]) -> Step<Value> {
    let Some(database) = database(store, &id).await? else {
        return Ok(false.into());
    };
    let find = "messages.has_platform_message_id";
    let Ok(found) = except(database.call(find, (id, message)).await)? else {
        tracing::debug!("has_platform_message_id lookup failed");
        return Ok(false.into());
    };
    Ok(found)
}

async fn tool_attempts(store: &Live<'_>, id: Value, message: Value) -> Step<Value> {
    let newest = newest(store, moved(store, id.clone()).await?, Value::Null).await?;
    let database = if is_true(&newest) {
        store.make("_persistence_for_session_id", [&newest]).await?
    } else {
        None
    };
    // "No database" is not "no attempts".
    let database = database.ok_or_else(|| unreadable(&id))?;
    let count = "messages.tool_attempt_counts";
    database.call(count, (newest, message)).await
}

/// Who wrote the last message of the chat.
async fn last_role(store: &Live<'_>, id: Value) -> Step<Value> {
    let id = newest(store, moved(store, id).await?, Value::Null).await?;
    if !is_true(&id) {
        return Ok(Value::Null);
    }
    let Some(database) = database(store, &id).await? else {
        return Ok(Value::Null);
    };
    let read = "messages.latest_conversation_role";
    let Ok(role) = except(database.call(read, [&id]).await)? else {
        tracing::debug!("transcript tail lookup failed for {}", to_text(&id));
        return Ok(Value::Null);
    };
    Ok(role)
}

/// Puts these messages in the place of the chat. Each message gets the id of its new row.
async fn rewrite(
    store: &Live<'_>,
    id: Value,
    messages: &Live<'_>,
    [keeps_old, needs_quiet]: [Value; 2],
) -> Step<bool> {
    let Some(database) = database(store, &id).await? else {
        return Ok(true);
    };
    let write = async {
        let mode = if is_true(&keeps_old) {
            "PRESERVE_EXISTING_ARCHIVE"
        } else {
            "DESTRUCTIVE"
        };
        let mode = format!("persistence.conversation.messages:ReplaceMode.{mode}");
        let work = async {
            let make = store.other("persistence.conversation.messages:NewMessage.from_live");
            let rows = store.made_by("builtins:map", (make, messages)).await?;
            let rows = store.made_by("builtins:list", [rows]).await?;
            let named = json!({"reject_active_turn_lease": needs_quiet});
            let args = (&id, rows, store.other(&mode));
            let replace = "messages.replace_transcript";
            database.part_of_named(replace, args, named).await
        };
        let replaced = match except(work.await)? {
            Ok(replaced) => replaced,
            Err(error) => {
                tracing::debug!("Failed to rewrite transcript in DB: {}", error.text());
                return Ok(false);
            }
        };
        stamp(messages, replaced.field("rows").await?).await?;
        forget_waiting(store, &id).await?;
        Ok(true)
    };
    drain_lock(store).await?.hold("", write).await
}

/// Writes the ids of the new rows onto the messages.
async fn stamp(messages: &Live<'_>, rows: Value) -> Step<()> {
    let rows = match &rows {
        Value::Array(rows) => rows,
        rows => match rows.get("$tuple") {
            Some(Value::Array(rows)) => rows,
            _ => return Ok(()),
        },
    };
    let stamps = rows.iter().map(|row| {
        let row = &row["f"];
        let mut stamp = Map::new();
        let mut set = |name: &str, value: &Value| stamp.insert(name.to_owned(), value.clone());
        set("message_uid", &row["message_uid"]);
        if is_true(&row["tool_call_uids"]) {
            set("_tool_call_uids", &row["tool_call_uids"]);
        }
        if is_true(&row["tool_call_uid"]) {
            set("_tool_call_uid", &row["tool_call_uid"]);
        }
        set("timestamp", &row["timestamp"]);
        set("_row_id", &row["id"]);
        if !row["db_row_snapshot"].is_null() {
            set("_db_row_snapshot", &row["db_row_snapshot"]);
        }
        stamp
    });
    let stamps: Vec<_> = stamps.collect();
    let update = messages.other("builtins:dict.update");
    let update = messages.made_by("builtins:map", (update, messages, stamps));
    messages
        .function::<Value>("builtins:list", [update.await?])
        .await?;
    Ok(())
}

/// Whether the new part of a chat is complete in the database. Then it must not be written again, because it can have
/// messages that nobody has in memory.
async fn is_saved_child(store: &Live<'_>, parent: &Value, child: &Value) -> Step<bool> {
    if !is_true(parent) || !is_true(child) {
        return Ok(false);
    }
    // Only the old part has a known place yet.
    let find = "_persistence_for_session_id";
    let Some(database) = store.make(find, [parent]).await? else {
        return Ok(false);
    };
    let look = async {
        let row = match database.make("sessions.get", [child]).await? {
            Some(row) if row.is_true().await? => row,
            _ => return Ok(false),
        };
        if row.field::<Value>("parent_session_id").await? != *parent {
            return Ok(false);
        }
        let is_child: Value = database.call("lineage.is_compression_child", [row]).await?;
        if !is_true(&is_child) {
            return Ok(false);
        }
        let last = "messages.active_watermark";
        let last = database.part_of(last, [child]).await?;
        Ok(!last.field::<Value>("last_active").await?.is_null())
    };
    let Ok(is_saved) = except(look.await)? else {
        let child = to_text(child);
        tracing::debug!("published-compression-child probe failed for {child}");
        return Ok(false);
    };
    Ok(is_saved)
}

/// Whether the message with this id was taken before. It can be in an older part of the chat.
async fn has_input(store: &Live<'_>, id: Value, owner: Value) -> Step<bool> {
    let found = except(find_input(store, &id, owner).await)?;
    found.map_err(|error| unreadable(&id).because(&error))
}

async fn find_input(store: &Live<'_>, id: &Value, owner: Value) -> Step<bool> {
    let mut current = moved(store, id.clone()).await?;
    let find = "_persistence_for_session_id";
    let database = store.part_of(find, [&current]).await?;
    let newest: Value = database.call("lineage.tip", [&current]).await?;
    if is_true(&newest) {
        current = newest;
    }
    let mut seen = Vec::new();
    while is_true(&current) && !seen.contains(&current) {
        let find = "messages.has_gateway_input_owner";
        let is_here: Value = database.call(find, (&current, &owner)).await?;
        if is_true(&is_here) {
            return Ok(true);
        }
        let row = match database.make("sessions.get", [&current]).await? {
            Some(row) if row.is_true().await? => row,
            _ => break,
        };
        let is_child: Value = database
            .call("lineage.is_compression_child", [&row])
            .await?;
        if !is_true(&is_child) {
            break;
        }
        let parent = row.field("parent_session_id").await?;
        seen.push(std::mem::replace(&mut current, parent));
    }
    Ok(false)
}

/// Where the message with this id is now: the chat and the row.
async fn input_row(store: &Live<'_>, id: Value, owner: Value) -> Step<Value> {
    let mut current = moved(store, id).await?;
    let Some(database) = database(store, &current).await? else {
        return Ok(Value::Null);
    };
    let newest: Value = database.call("lineage.tip", [&current]).await?;
    if is_true(&newest) {
        current = newest;
    }
    let find = "messages.gateway_input_owner_row";
    let row: Value = database.call(find, (&current, owner)).await?;
    if row.is_null() {
        return Ok(row);
    }
    Ok(json!(Tuple {
        items: (current, row)
    }))
}

/// Reads all messages of the chat. An error must not look like an empty chat.
async fn load(store: &Live<'_>, id: Value, repairs: Value) -> Step<Value> {
    let Some(database) = database(store, &id).await? else {
        return Ok(json!([]));
    };
    let old = id;
    let mut id = moved(store, old.clone()).await?;
    let database = if id == old {
        Some(database)
    } else {
        store.make("_persistence_for_session_id", [&id]).await?
    };
    let newest = async {
        match &database {
            Some(database) => database.call::<Value>("lineage.tip", [&id]).await,
            None => Ok(Value::Null),
        }
    };
    let newest = except(newest.await)?.unwrap_or_default();
    if is_true(&newest) {
        id = newest;
    }
    let read = async {
        let database = store.part_of("_persistence_for_session_id", [&id]).await?;
        let named = json!({"repair_alternation": repairs});
        let request = store
            .other("persistence.conversation.messages:ConversationRequest")
            .make_named("", (), named)
            .await?;
        let read = "messages.read_conversation";
        let rows = database.make(read, (&id, request)).await?;
        let as_message = store.made_by("operator:methodcaller", ["as_openai_message"]);
        let rows = (as_message.await?, rows);
        let rows = store.made_by("builtins:map", rows).await?;
        store.other("builtins:list").part_of("", [rows]).await
    };
    match except(read.await)? {
        Ok(messages) => Ok(json!(messages)),
        Err(error) => {
            tracing::error!(
                "Transcript read failed for session {}; refusing to treat the conversation as empty: {}",
                to_text(&id),
                error.text()
            );
            Err(unreadable(&id).because(&error))
        }
    }
}

/// Takes the last message away from the model, because the model refused it. The person still sees it with a note.
async fn keep_refused(store: &Live<'_>, id: Value, named: Value) -> Step<Value> {
    let Some(database) = database(store, &id).await? else {
        return Ok(Value::Null);
    };
    let work = async {
        let keep = "messages.retain_refused_turn_for_display";
        let kept: Value = match except(database.call_named(keep, [&id], named).await)? {
            Ok(kept) => kept,
            Err(error) => {
                let error = error.text();
                tracing::debug!("retain_refused_turn_for_display: failed: {error}");
                return Ok(Value::Null);
            }
        };
        if !is_true(&kept) {
            return Ok(Value::Null);
        }
        forget_waiting(store, &id).await?;
        Ok(json!({"retained": true}))
    };
    drain_lock(store).await?.hold("", work).await
}

/// Takes back the last messages of the person, with all answers to them. They stay in the database, but the model does
/// not get them any more.
async fn take_back(store: &Live<'_>, id: Value, count: i64, is_strict: Value) -> Step<Value> {
    let Some(database) = database(store, &id).await? else {
        return Ok(Value::Null);
    };
    let work = async {
        let named = json!({"require_retryable": is_strict, "require_composite": is_strict});
        let args = (&id, -count.max(1));
        let done = database.part_of_named("messages.rewind_user_turn", args, named);
        let done = match except(done.await)? {
            Ok(done) => done,
            Err(error) => {
                let gone = "persistence.conversation.messages:RewindTargetUnavailable";
                if is_a(store, &error, &[gone]).await? {
                    tracing::debug!("rewind_session: {}", error.text());
                    return Ok(Value::Null);
                }
                if is_a(store, &error, &["builtins:ValueError"]).await? {
                    return Err(error);
                }
                tracing::debug!("rewind_session: rewind failed: {}", error.text());
                return Ok(Value::Null);
            }
        };
        forget_waiting(store, &id).await?;
        let time: Value = done.call("live_view.get", ["timestamp"]).await?;
        let since = "agent.checkpoints.undo_hint:undo_span_start";
        let since: Value = store
            .function(since, (time, done.child("prefix").await?))
            .await?;
        Ok(json!({
            "rewound_count": done.field::<Value>("rewound_count").await?,
            "turns_undone": done.field::<Value>("turns_undone").await?,
            "target_text": done.field::<Value>("live_text").await?,
            "undo_since": since,
        }))
    };
    drain_lock(store).await?.hold("", work).await
}
