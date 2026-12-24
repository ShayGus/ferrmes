//! The saved messages of a chat, and the entry that says which conversation a chat has now.

use serde_json::{Value, json};

use super::{super::tools::storage, identity::parts_of, identity::principal};
use crate::gateway::{
    access::ask::Done,
    busy::made,
    delivery::objects::fields_of,
    python::str_of,
    rules::{
        live::Live,
        values::{is_true, is_word},
    },
};

/// `str(event.get(key) or "")`.
pub(super) async fn text(event: &Live<'_>, key: &str) -> Done<String> {
    let value: Value = event.call("get", [key]).await?;
    Ok(Some(value).filter(is_true).as_ref().map_or_default(str_of))
}

/// The authority that serves the chats of this gateway now.
pub(in crate::gateway::automation) async fn active<'a>(run: &Live<'a>) -> Done<Option<Live<'a>>> {
    let find = "gateway.session_authorities:active_authority";
    run.made_by(find, [run]).await
}

/// The entry of a chat, or of a conversation that its chat left.
pub(in crate::gateway::automation) async fn entry_of<'a>(
    owner: &Live<'a>,
    route: &str,
) -> Done<Option<Live<'a>>> {
    let find = "gateway.session_detached:route_entry";
    owner.made_by(find, (owner, route)).await
}

/// The conversation that holds the queue of an entry. When a conversation becomes shorter, its text goes to a new one,
/// but the queue stays.
pub(in crate::gateway::automation) async fn route_owner(
    owner: &Live<'_>,
    entry: &Live<'_>,
) -> Done<Value> {
    if let Some(origin) = entry.child("origin").await?
        && is_word(&origin.field("platform").await?, "local")
    {
        return origin.field("chat_id").await;
    }
    let chat: Value = entry.field("session_id").await?;
    owner.call("logical_owner", [chat]).await
}

/// The rows of a chat that still wait or run, or all of them.
pub(in crate::gateway::automation) async fn rows_of<'a>(
    owner: &Live<'a>,
    chat: &Value,
    is_all: bool,
) -> Done<Live<'a>> {
    let mut named = json!({"session_id": chat});
    if is_all {
        named["pending_only"] = false.into();
    }
    let store = storage(owner).await?;
    store.part_of_named("admissions.list", (), named).await
}

/// The same in another thread, because it reads the database.
pub(in crate::gateway::automation) async fn rows_off_loop<'a>(
    owner: &Live<'a>,
    chat: &Value,
) -> Done<Live<'a>> {
    let list = storage(owner).await?.part("admissions.list").await?;
    let named = json!({"session_id": chat});
    owner
        .other("asyncio:to_thread")
        .part_of_named("", [list], named)
        .await
}

/// One part of the content of each row, with one look at Python.
pub(super) async fn contents(rows: &Live<'_>, key: Option<&str>) -> Done<Vec<Value>> {
    let read = made("operator:attrgetter", &["payload"]);
    let mut all = made("builtins:map", &(read, rows));
    if let Some(key) = key {
        let get = made("operator:methodcaller", &("get", key));
        all = made("builtins:map", &(get, all));
    }
    rows.function("builtins:list", [all]).await
}

/// What a row says about itself.
pub(super) struct Row {
    pub(super) status: Value,
    pub(super) principal: Value,
    pub(super) request: Value,
}

/// These parts of all rows, with one look at Python.
pub(super) async fn heads(rows: &Live<'_>) -> Done<Vec<Row>> {
    let names = ["status", "principal_id", "request_id"];
    let all: Vec<(Value, Value, Value)> = fields_of(rows, &names).await?;
    let row = |(status, principal, request)| Row {
        status,
        principal,
        request,
    };
    Ok(all.into_iter().map(row).collect())
}

impl Row {
    pub(super) fn is_queued(&self) -> bool {
        is_word(&self.status, "queued")
    }

    /// Whether the row waits and says that this program still runs. A message of a person whose id only looks the same
    /// does not count, and neither does a wake of `/heartbeat`.
    pub(super) fn is_tick(&self, program: &Value, route: &Value) -> bool {
        self.is_queued() && self.principal == principal(route) && {
            let parts = parts_of(&self.request).unwrap_or_default();
            matches!(parts.as_slice(), [kind, own, _] if kind == "heartbeat" && own == program)
        }
    }
}
