//! The place of an old conversation among the chats of the gateway.

use serde_json::{Value, json};

use super::{
    KEPT,
    chats::{ROUTE, chat_in},
};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    access::ask::Done,
    busy::made,
    python::str_of,
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{Tuple, is_true},
    },
    turn::tools::{attributes, inside},
};

const LIVE: &str = "gateway.session_detached:detached_live";
const ENTRY: &str = "gateway.session_detached:detached_entry";
const OWNER: &str = "gateway.session_detached:_route_authority";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(LIVE, |call, route: String| async {
        let owner = Live::argument(call, "authority");
        let Some(chat) = chat_in(&route).filter(|chat| !chat.is_empty()) else {
            return Ok(None);
        };
        let Some(live) = owner.make("sessions.get", [chat]).await? else {
            return Ok(None);
        };
        if live.field::<Value>("route").await? != route.as_str() {
            return Ok(None);
        }
        let place = made(
            "gateway.session_contract:SessionRef",
            &(inside(&owner, "profile_id"), chat),
        );
        Ok(Some(Tuple {
            items: (place, live),
        }))
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_detached:detached_live_source",
        |call, key: String| async {
            if chat_in(&key).is_none_or(str::is_empty) {
                return Ok(None);
            }
            let run = Live::argument(call, "runner");
            let args = (&run, inside(&run, "session_store"), &key);
            let Some(owner) = run.made_by(OWNER, args).await? else {
                return Ok(None);
            };
            match source_of(&owner, &key).await? {
                Some(source) => Ok(source),
                None => Ok(None),
            }
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_detached:route_entry",
        |call, route: Value| async {
            let owner = Live::argument(call, "authority");
            let store = owner.part("runner.session_store").await?;
            let entry = store.make("lookup_by_session_key", [&route]).await?;
            if entry.is_some() {
                return Ok(entry);
            }
            let Some(route) = route.as_str() else {
                return Ok(None);
            };
            match source_of(&owner, route).await? {
                Some(source) => owner.made_by(ENTRY, (&store, source)).await,
                None => Ok(None),
            }
        }
    )
    .keeps(KEPT),
    flow!(ENTRY, |call| async {
        entry_of(
            &Live::argument(call, "store"),
            &Live::argument(call, "source"),
        )
        .await
    })
    .keeps(KEPT),
];

/// The source of the conversation that lives with this key.
async fn source_of<'a>(owner: &Live<'a>, key: &str) -> Done<Option<Option<Live<'a>>>> {
    let Some(found) = owner.made_by(LIVE, (owner, key)).await? else {
        return Ok(None);
    };
    let live = found.part_of("__getitem__", [1]).await?;
    live.child("source").await.map(Some)
}

/// An entry that the gateway does not save, because the chat has only one.
async fn entry_of<'a>(store: &Live<'a>, source: &Live<'a>) -> Done<Live<'a>> {
    let key: Value = store.function(ROUTE, [source]).await?;
    let key = str_of(&key);
    let chat = chat_in(&key).unwrap_or("None");
    let mut start = Value::Null;
    let mut tip = Value::Null;
    if let Some(saved) = store.make("_persistence_for_key", [&key]).await? {
        if let Some(row) = saved.make("sessions.get", [chat]).await? {
            [start] = attributes(&row, ["started_at"]).await?;
        }
        tip = saved.call("lineage.tip", [chat]).await?;
    }
    if !is_true(&tip) {
        tip = chat.into();
    }
    // No chat names this conversation, so the store finds its database through the key.
    let class = store.other("builtins:dict");
    let hints = store
        .part_of("_lazy", ("_session_owner_hints", class))
        .await?;
    hints.put("", &tip, &key).await?;
    hints.put("", chat, &key).await?;
    let now = store.other("datetime:datetime.now").part_of("", ()).await?;
    // It must not look like a new conversation.
    let start = if is_true(&start) {
        made("datetime:datetime.fromtimestamp", &[start])
    } else {
        let second =
            json!({(NEW.as_str()): "datetime:timedelta", "args": [], "named": {"seconds": 1}});
        made("operator:sub", &(&now, second))
    };
    let named = json!({
        "session_key": key,
        "session_id": tip,
        "created_at": start,
        "updated_at": now,
        "origin": source,
        "platform": inside(source, "platform"),
        "chat_type": inside(source, "chat_type"),
    });
    let new = store.other("gateway.session:SessionEntry");
    new.part_of_named("", (), named).await
}
