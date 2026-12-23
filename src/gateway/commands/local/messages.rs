//! The messages of a chat as a client shows them after it opens the chat.

use std::collections::HashSet;

use serde_json::{Map, Value, json};

use super::super::{
    discard::storage,
    loose::{Items, whole},
    step::{Step, new, refusal},
};
use super::restore::{RESTORE, is_of_client};
use crate::gateway::{
    python::json_dumps,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Set, Tuple},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(TARGET, |call| {
        let (authority, chat) = (
            Live::argument(&call, "authority"),
            Live::argument(&call, "ref"),
        );
        target(&authority, &chat).await
    }),
    function!(
        "gateway.session_local_recovery:stored_transcript_target",
        |call| {
            let (authority, chat) = (
                Live::argument(&call, "authority"),
                Live::argument(&call, "ref"),
            );
            stored_target(&authority, &chat, &Live::argument(&call, "live")).await
        }
    ),
    function!("gateway.session_local_recovery:_live_rows", |call| {
        let store = Live::argument(&call, "store");
        let rows = newest(&store, &call.get("target")?).await;
        rows.map(|rows| json!(rows))
    }),
    function!(SHOWN, |call| {
        let store = Live::argument(&call, "store");
        let shown = Shown::read(&store, &call.get("target")?).await;
        shown.map(|shown| shown.to_python())
    }),
    function!(
        "gateway.session_local_recovery:_merge_live_in_stored_order",
        |call| {
            let (display, live) = (call.get("display")?, call.get("live")?);
            merge(display, live).map(|rows| json!(rows))
        }
    ),
    function!("gateway.session_local_recovery:prepare_history", |call| {
        let (authority, chat) = (
            Live::argument(&call, "authority"),
            Live::argument(&call, "ref"),
        );
        let rows = read_ahead(&authority, &chat).await;
        rows.map(|items| json!(Tuple { items }))
    })
    .in_step(),
    function!(
        "gateway.session_local_recovery:omitted_history_state",
        |call| {
            let store = Live::argument(&call, "store");
            let state = without_rows(&store, &call.get("target")?).await;
            state.map(|items| json!(Tuple { items }))
        }
    ),
    function!("gateway.session_local_recovery:local_history", |call| {
        let (authority, chat) = (
            Live::argument(&call, "authority"),
            Live::argument(&call, "ref"),
        );
        let ahead = Live::optional(&call, "prepared");
        let rows = history(&authority, &chat, ahead, call.get("target")?).await;
        rows.map(|rows| json!(rows))
    }),
    function!(
        "gateway.session_local_recovery:reopen_local_session",
        |call| {
            let (authority, chat) = (
                Live::argument(&call, "authority"),
                Live::argument(&call, "ref"),
            );
            let opened = reopen(&authority, &chat).await;
            opened.map(|()| Value::Null)
        }
    ),
];

const TARGET: &str = "gateway.session_local_recovery:transcript_target";
const SHOWN: &str = "gateway.session_local_recovery:display_rows";
const REPLIES: &str = "gateway.reply_delivery:reconcile_local_replies";
/// A client gets the rows two times, and it takes at most 8 MiB at once. The rows from before a compression are only
/// there to be seen, so they fill what the newest rows leave of this. The newest rows always stay.
const LIMIT: usize = 3 * 1024 * 1024;

// ---- The place of the messages ----

/// The id of the stored chat that has the messages now. A compression, or `/new`, moves them to another one.
async fn target(authority: &Live<'_>, chat: &Live<'_>) -> Step<Value> {
    let id: Value = chat.field("session_id").await?;
    let live = authority.part_of("sessions.__getitem__", [&id]).await?;
    if is_of_client(&live).await? {
        let restore = authority.function::<Value>(RESTORE, (authority, id));
        restore.await?;
    }
    stored_target(authority, chat, &live).await
}

async fn stored_target(authority: &Live<'_>, chat: &Live<'_>, live: &Live<'_>) -> Step<Value> {
    if is_of_client(live).await? {
        return receipt_target(&storage(authority).await?, chat).await;
    }
    authority.call("physical_target", [chat]).await
}

async fn receipt_target(store: &Live<'_>, chat: &Live<'_>) -> Step<Value> {
    let id: Value = chat.field("session_id").await?;
    let receipt = store.part_of("bindings.receipt", [id]);
    receipt.await?.field("current_target").await
}

// ---- The rows ----

type Row = Map<String, Value>;

/// The id of the row in the database.
fn number(row: &Row) -> Step<i64> {
    let number = row.get("_row_id").and_then(Value::as_i64);
    number.ok_or_else(|| HermesError::new("builtins:KeyError", "_row_id"))
}

fn numbers(rows: &[Row]) -> Step<HashSet<i64>> {
    rows.iter().map(number).collect()
}

async fn rows(store: &Live<'_>, target: &Value, wanted: Value) -> Step<Vec<Row>> {
    let make = "persistence.conversation.messages:ConversationRequest";
    let args = (target, new(make, (), wanted));
    let found = store.part_of("messages.read_conversation", args).await?;
    let message = new("operator:methodcaller", ["as_openai_message"], json!({}));
    let all = new("builtins:map", (message, found), json!({}));
    store.function("builtins:list", [all]).await
}

/// The rows that the model reads.
async fn newest(store: &Live<'_>, target: &Value) -> Step<Vec<Row>> {
    rows(store, target, json!({"include_row_ids": true})).await
}

fn size(row: &Row) -> Step<usize> {
    let text = json_dumps(row);
    let text = text.map_err(|error| HermesError::new("builtins:ValueError", error.to_string()))?;
    Ok(text.len())
}

/// The rows that a client shows.
struct Shown {
    /// The rows that the model read at that time.
    live: HashSet<i64>,
    rows: Vec<Row>,
    /// Whether older rows are missing, because they are too large.
    is_cut: bool,
}

impl Shown {
    /// With them come the rows from before a compression. A very long chat shows only the newest rows.
    async fn read(store: &Live<'_>, target: &Value) -> Step<Self> {
        let newest = newest(store, target).await?;
        let live = numbers(&newest)?;
        let limit = "storage_limits:resolved_max_resume_messages";
        let limit: Value = store.function(limit, ()).await?;
        let named = json!({"max_messages": limit});
        let check = store.call_named::<Value>("messages.assert_resume_safe", [target], named);
        if let Err(error) = check.await {
            if error.is("persistence.conversation.messages:ResumeTooLarge") {
                return Ok(Self {
                    live,
                    rows: Vec::new(),
                    is_cut: false,
                });
            }
            return Err(error);
        }
        let view = "persistence.conversation.messages:TranscriptView.DISPLAY";
        let wanted = json!({
            "view": store.other(view), "include_lineage": true, "include_row_ids": true,
        });
        let (rows, is_cut) = fit(&newest, rows(store, target, wanted).await?)?;
        Ok(Self { live, rows, is_cut })
    }

    fn to_python(&self) -> Value {
        let live = Set {
            items: self.live.iter().collect(),
            is_frozen: false,
        };
        json!(Tuple {
            items: (live, &self.rows, self.is_cut)
        })
    }

    async fn of_python(ahead: &Live<'_>) -> Step<Self> {
        let Tuple {
            items: (live, rows, is_cut),
        }: Tuple<(Items<i64>, Vec<Row>, bool)> = ahead.field("").await?;
        Ok(Self {
            live: live.into_vec().into_iter().collect(),
            rows,
            is_cut,
        })
    }
}

/// All newest rows, and as many of the older ones as there is place for.
fn fit(newest: &[Row], shown: Vec<Row>) -> Step<(Vec<Row>, bool)> {
    let live = numbers(newest)?;
    let mut used = 0;
    for row in newest {
        used += size(row)?;
    }
    let (mut kept, mut is_cut) = (Vec::with_capacity(shown.len()), false);
    for row in shown.into_iter().rev() {
        if !live.contains(&number(&row)?) {
            used += size(&row)?;
            is_cut |= used > LIMIT;
            if is_cut {
                continue;
            }
        }
        kept.push(row);
    }
    kept.reverse();
    Ok((kept, is_cut))
}

/// The newest rows in the order of the database, with the older ones between them. A client takes the newest rows of
/// this list as the messages of the chat, so their order must be the one of the database.
fn merge(shown: Vec<Row>, mut newest: Vec<Row>) -> Step<Vec<Row>> {
    let live = numbers(&newest)?;
    let (mut groups, mut older) = (Vec::new(), Vec::new());
    let mut times = Map::new();
    let mut seen = HashSet::new();
    for mut row in shown {
        let id = number(&row)?;
        if live.contains(&id) {
            groups.push(std::mem::take(&mut older));
            seen.insert(id);
            // A message that a compression copied keeps the time of its first copy.
            match row.shift_remove("timestamp") {
                Some(time) => times.insert(id.to_string(), time),
                None => times.shift_remove(&id.to_string()),
            };
        } else {
            row.insert("archived".to_owned(), true.into());
            older.push(row);
        }
    }
    let mut ids = Vec::with_capacity(newest.len());
    for row in &newest {
        ids.push(number(row)?);
    }
    newest.sort_by_key(|row| row["_row_id"].as_i64());
    ids.sort_unstable();
    let mut groups = groups.into_iter();
    let mut rows = Vec::new();
    for (id, mut row) in ids.into_iter().zip(newest) {
        if seen.contains(&id) {
            rows.extend(groups.next().unwrap_or_default());
            if let Some(time) = times.get(&id.to_string()) {
                row.insert("timestamp".to_owned(), time.clone());
            }
        }
        rows.push(row);
    }
    rows.extend(older);
    Ok(rows)
}

// ---- What a client gets ----

/// Reads the rows in the threads of the store, so that the other chats go on.
async fn read_ahead<'a>(authority: &Live<'a>, chat: &Live<'a>) -> Step<(Value, Option<Live<'a>>)> {
    let target: Value = authority.function(TARGET, (authority, chat)).await?;
    let store = storage(authority).await?;
    let replies = store.call::<Value>("aio.call", (store.other(REPLIES), &store, &target));
    replies.await?;
    let rows = store.make("aio.call", (store.other(SHOWN), &store, &target));
    Ok((target.clone(), rows.await?))
}

/// The list of tasks and the number of the messages, for a client that does not want the messages.
async fn without_rows(store: &Live<'_>, target: &Value) -> Step<(Value, i64)> {
    let row = store.make("sessions.get", [target]).await?;
    // Somebody deleted the chat in the meantime.
    let row = row.ok_or_else(|| refusal("not_found"))?;
    let tasks = "tui_gateway.tool_progress:_todo_state_from_db";
    let tasks = store.function(tasks, (store, target)).await?;
    Ok((tasks, whole(&row.field("message_count").await?)))
}

/// All rows that the person saw. The mark `archived` means that the model does not read the row any more, so no
/// `/undo` can start there. `ahead` has the rows of an earlier read, which stay good while the model reads them all.
async fn history(
    authority: &Live<'_>,
    chat: &Live<'_>,
    ahead: Option<Live<'_>>,
    target: Value,
) -> Step<Vec<Row>> {
    let store = storage(authority).await?;
    let target = if target.is_null() {
        authority.function(TARGET, (authority, chat)).await?
    } else {
        target
    };
    let read = async || {
        let shown = store.other(SHOWN).part_of("", (&store, &target)).await?;
        Shown::of_python(&shown).await
    };
    let mut shown = match ahead {
        Some(ahead) if ahead.value::<Value>(0).await? == target => {
            Shown::of_python(&ahead.part_of("__getitem__", [1]).await?).await?
        }
        _ => read().await?,
    };
    let mut live = newest(&store, &target).await?;
    let ids = numbers(&live)?;
    if !shown.live.is_subset(&ids) {
        shown = read().await?;
        live = newest(&store, &target).await?;
    } else if ids.len() > shown.live.len() {
        // New rows take place too.
        let (rows, is_cut) = fit(&live, shown.rows)?;
        shown.rows = rows;
        shown.is_cut |= is_cut;
    }
    let mut rows = merge(shown.rows, live)?;
    for row in &mut rows {
        if let Some(id) = row.shift_remove("_row_id") {
            row.insert("row_id".to_owned(), id);
        }
    }
    if shown.is_cut
        && let Some(first) = rows.first_mut()
    {
        first.insert("archived_truncated".to_owned(), true.into());
    }
    Ok(rows)
}

/// The first message opens a chat again that a client ended. Without this the store gives the message a new chat, and
/// the client waits for an answer in the old one.
async fn reopen(authority: &Live<'_>, chat: &Live<'_>) -> Step<()> {
    let id: Value = chat.field("session_id").await?;
    let is_own = match authority.make("sessions.get", [id]).await? {
        Some(live) => is_of_client(&live).await?,
        None => false,
    };
    if !is_own {
        return Ok(());
    }
    let store = storage(authority).await?;
    let target = receipt_target(&store, chat).await?;
    store.function::<Value>(REPLIES, (&store, &target)).await?;
    if let Some(row) = store.make("sessions.get", [&target]).await?
        && !row.field::<Value>("end_reason").await?.is_null()
    {
        store.call::<Value>("sessions.reopen", [target]).await?;
    }
    Ok(())
}
