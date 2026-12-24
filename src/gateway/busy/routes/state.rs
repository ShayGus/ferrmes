//! The numbers of the writes. Each write of a route gets the next number, so an older write never goes over a newer one.

use std::collections::HashSet;

use serde_json::{Value, json};

use super::Rows;
use crate::gateway::{
    busy::{Step, made},
    delivery::objects::fields_of,
    rules::{
        Answer, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Items, Tuple},
    },
};

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_routing_state:RoutingIndexState.awaits_db_reconcile",
        |call| async {
            let this = Live::argument(call, "self");
            Ok(!this.is_on("routing_db_loaded").await?
                && this.child("routing_fallback_baseline").await?.is_some())
        }
    ),
    flow!(
        "gateway.session_routing_state:RoutingIndexState.route_keys_for_sessions_locked",
        |call| async {
            let this = Live::argument(call, "self");
            let ids = this
                .made_by("builtins:list", [this.given("session_ids")])
                .await?;
            let ids: HashSet<String> = match ids {
                Some(ids) => ids.field("").await?,
                None => HashSet::new(),
            };
            keys_of(&this, &ids).await
        }
    ),
    flow!(
        "gateway.session_routing_state:RoutingIndexState.drop_routes_locked",
        |call| async {
            let this = Live::argument(call, "self");
            let keys: Vec<Value> = this.function("builtins:list", [this.given("keys")]).await?;
            for key in keys {
                for index in [
                    "entries",
                    "unparsed_routes",
                    "key_revisions",
                    "key_persistence_fences",
                ] {
                    this.make(&format!("{index}.pop"), (&key, Value::Null))
                        .await?;
                }
            }
            Ok(())
        }
    ),
    Rule::plain(
        "gateway.session_routing_state:RoutingIndexState.next_generation_locked",
        &["routing_generation"],
        |call| {
            let next = call.need::<i64>("routing_generation")? + 1;
            Some(Answer::from(json!(next)).changes("self.routing_generation", next))
        },
    ),
    flow!(
        "gateway.session_routing_state:RoutingIndexState.next_full_snapshot_generation_locked",
        |call| async {
            let this = Live::argument(call, "self");
            let next: i64 = this.call("next_generation_locked", ()).await?;
            this.set("last_full_snapshot_generation", next).await?;
            Ok(next)
        }
    ),
    flow!(
        "gateway.session_routing_state:RoutingIndexState.bump_key_revision_locked",
        |call, session_key: String| async {
            next_number(&Live::argument(call, "self"), &session_key).await
        }
    ),
    flow!(
        "gateway.session_routing_state:RoutingIndexState.fence_route_locked",
        |call, session_key: String, entry_json: String| async {
            let this = Live::argument(call, "self");
            let number = next_number(&this, &session_key).await?;
            let known: super::NumberedRows = this.field("key_persistence_fences").await?;
            let last: i64 = this.field("persisted_routing_generation").await?;
            for (key, row) in known.0 {
                if row.items.0 <= last {
                    this.make("key_persistence_fences.pop", (key, Value::Null))
                        .await?;
                }
            }
            let row = Tuple {
                items: (number, entry_json),
            };
            this.put("key_persistence_fences", session_key, row).await?;
            Ok(number)
        }
    ),
    flow!(
        "gateway.session_routing_state:RoutingIndexState.key_write_lock",
        |call, session_key: Value| async {
            let this = Live::argument(call, "self");
            let locks = this.part("entry_write_stripes").await?;
            let count = locks.length().await?;
            // The number must be the same as in the functions that are still Python.
            let index = made(
                "operator:mod",
                &(made("builtins:hash", &[session_key]), count),
            );
            locks.later("__getitem__", [index]).await
        }
    ),
    Rule::plain(
        "gateway.session_routing_state:RoutingIndexState.mark_db_sync",
        &[":time.monotonic()", ":ROUTING_DB_RETRY_INTERVAL_S"],
        |call| {
            let failed: bool = call.get("failed")?;
            let answer = Answer::from(Value::Null).changes("self.routing_db_sync_pending", failed);
            if !failed {
                return Some(answer);
            }
            let now: f64 = call.need(":time.monotonic()")?;
            let wait: f64 = call.need(":ROUTING_DB_RETRY_INTERVAL_S")?;
            Some(answer.changes("self.routing_db_retry_at", now + wait))
        },
    ),
    plain!(
        "gateway.session_routing_state:RoutingIndexState.db_retry_due",
        &[
            "routing_db_sync_pending",
            "routing_db_retry_at",
            ":time.monotonic()"
        ],
        |call| {
            let at: f64 = call.need("routing_db_retry_at")?;
            call.need::<bool>("routing_db_sync_pending")?
                && call.need::<f64>(":time.monotonic()")? >= at
        }
    ),
    flow!(
        "gateway.session_routing_state:RoutingIndexState.db_index_replace_allowed",
        |call, generation: i64| async {
            let this = Live::argument(call, "self");
            if this.is_on("routing_db_loaded").await? {
                return Ok(generation > this.field::<i64>("db_replace_floor").await?);
            }
            // The routes of the file alone would delete each route that only the database has.
            Ok(this.child("routing_fallback_baseline").await?.is_none())
        }
    ),
    flow!(
        "gateway.session_routing_state:SessionStoreHost._lazy",
        |call, name: String| async {
            let this = Live::argument(call, "self");
            if let Some(known) = this.child(&name).await? {
                return Ok(Some(known));
            }
            let new = this.given("factory").make("", ()).await?;
            this.set(&name, &new).await?;
            Ok(new)
        }
    ),
];

/// The next number, for a write of this chat.
async fn next_number(this: &Live<'_>, key: &str) -> Step<i64> {
    let number: i64 = this.call("next_generation_locked", ()).await?;
    this.put("key_revisions", key, number).await?;
    Ok(number)
}

/// The chats that are in one of these conversations.
async fn keys_of(this: &Live<'_>, ids: &HashSet<String>) -> Step<Vec<String>> {
    let entries = this.part_of("entries.values", ()).await?;
    let known: Items<String> = this
        .function("builtins:list", [this.part("entries").await?])
        .await?;
    let mut keys = Vec::new();
    // For one name, Python does not make a tuple.
    let rows: Vec<(String, Value)> = fields_of(&entries, &["session_id"; 2]).await?;
    for (key, (id, _)) in known.0.into_iter().zip(rows) {
        if ids.contains(&id) {
            keys.push(key);
        }
    }
    let held: Rows = this.field("unparsed_routes").await?;
    for (key, row) in held {
        if row["session_id"]
            .as_str()
            .is_some_and(|id| ids.contains(id))
            && !keys.contains(&key)
        {
            keys.push(key);
        }
    }
    Ok(keys)
}
