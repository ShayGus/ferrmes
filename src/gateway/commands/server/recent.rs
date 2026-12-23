//! Which chat a terminal opens when a person asks for the newest one.

use serde_json::{Value, json};
use tracing::warn;

use super::{
    super::step::{Step, except, new},
    Request,
};
use crate::gateway::rules::{
    Rule,
    live::Live,
    values::{Items, Plain, is_true},
};

pub(super) const RULES: &[Rule] = &[function!(
    "tui_gateway.methods_session:_.session.most_recent",
    |call| { recent(&Request::of(&call)?).await }
)];

/// More than one, because the newest chats can be chats that nobody opens.
const ROWS: u8 = 200;

async fn recent(request: &Request<'_>) -> Step<Value> {
    let place = request.server("_profile_db");
    let place = place
        .open("", [Plain(json!(request.params))], json!({}))
        .await?;
    let done = async {
        let store = request.server("_persistence_for");
        let store = store.open("", [place.object().ok()], json!({})).await?;
        // A terminal without a store has no newest chat.
        let found = match store.object() {
            Ok(store) => except(newest(&store).await),
            Err(_) => Ok(Ok(None)),
        };
        store.leave(found).await
    };
    let done = done.await;
    let found = place.leave(done).await?;
    let row = found.unwrap_or_else(|error| {
        warn!("session.most_recent failed: {error}");
        None
    });
    let Some(row) = row else {
        return Ok(request.ok(json!({"session_id": null})));
    };
    let or = |name: &str, other: Value| {
        let value = row.get(name).filter(|value| is_true(value));
        value.cloned().unwrap_or(other)
    };
    Ok(request.ok(json!({
        "session_id": row.get("id"), "title": or("title", "".into()), "started_at": or("started_at", 0.into()),
        "source": or("source", "".into()),
    })))
}

/// The newest chat of a person. It is `tui_gateway.methods_session:_listing_rows` of Hermes,
/// `tui_gateway.methods_session:_denied_source` of Hermes and
/// `tui_gateway.methods_session:_auto_resume_denied_source` of Hermes.
async fn newest(store: &Live<'_>) -> Step<Option<Value>> {
    let sessions = |name: &str| format!("persistence.conversation.sessions:{name}");
    let Items(hidden): Items<String> = store
        .other(&sessions("INTERNAL_LISTING_SOURCES"))
        .field("")
        .await?;
    let order = store
        .other(&sessions("SessionOrder"))
        .part("LAST_ACTIVE")
        .await?;
    let query = new(&sessions("SessionQuery"), (), json!({"order": order}));
    let window = new(&sessions("SessionWindow"), (), json!({"limit": ROWS}));
    let read = store.other("persistence_assembly:open_long_read");
    let reader = read.open("", [store], json!({})).await?;
    let rows = async {
        let list = reader.object()?;
        let named = json!({"compact_rows": true});
        let rows = list
            .part_of_named("sessions.list_sessions", (query, window), named)
            .await?;
        let row = new("operator:methodcaller", ["as_list_row"], json!({}));
        let rows = new("builtins:map", (row, rows), json!({}));
        store.function::<Vec<Value>>("builtins:list", [rows]).await
    };
    let rows = rows.await;
    let rows = reader.leave(rows).await?;
    Ok(rows.into_iter().find(|row| {
        let source = row["source"]
            .as_str()
            .unwrap_or_default()
            .trim()
            .to_lowercase();
        // A chat of an unknown kind only counts tokens.
        source != "unknown" && !hidden.contains(&source)
    }))
}
