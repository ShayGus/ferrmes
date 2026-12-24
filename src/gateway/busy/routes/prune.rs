//! The routes of ended conversations, after a crash. Such a chat gets its newer conversation, or it starts a new one.

use serde::{Serialize, Serializer};
use serde_json::{Value, json};

use super::{is_child, store_of};
use crate::gateway::{
    busy::Step,
    commands::step::except,
    python::{is_true, quoted, repr},
    rules::{Rule, live::Live, macros::flow, values::Tuple},
};

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._prune_stale_entries_dict",
        |call| async { prune(&Live::argument(call, "self")).await }
    )
    .keeps(&["entries", "held", "defer_reopens"]),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._prune_stale_sessions_locked",
        |call| async {
            let this = Live::argument(call, "self");
            let known = (
                this.part("_entries").await?,
                this.part("_unparsed_routes").await?,
            );
            let done: Tuple<(Vec<String>, usize)> =
                this.call("_prune_stale_entries_dict", known).await?;
            if !done.items.0.is_empty() || done.items.1 > 0 {
                this.call::<Value>("_save", ()).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._stale_entry_verdict",
        |call, key: String| async { verdict(&Live::argument(call, "self"), &key).await }
    )
    .keeps(&["defer_reopens"]),
];

/// What happens to the route of an ended conversation.
enum Verdict<'a> {
    Keep,
    Drop,
    /// The chat goes on in this one.
    New(Live<'a>),
}

impl Serialize for Verdict<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Keep => serializer.serialize_none(),
            Self::Drop => serializer.serialize_str("prune"),
            Self::New(entry) => entry.serialize(serializer),
        }
    }
}

async fn prune(this: &Live<'_>) -> Step<Tuple<(Vec<String>, usize)>> {
    let (entries, held) = (this.given("entries"), this.given("held"));
    let mut stale = Vec::new();
    let mut count = 0;
    let keys: Vec<String> = this.function("builtins:list", [&entries]).await?;
    let work = async {
        for key in keys {
            // The database of the profile of this chat knows it, and no other one.
            let Some(store) = store_of(this, &key).await? else {
                continue;
            };
            let entry = entries.part_of("__getitem__", [&key]).await?;
            let id: Value = entry.field("session_id").await?;
            let Some(row) = store.make("sessions.get", [id]).await? else {
                continue;
            };
            if row.child("end_reason").await?.is_none() {
                continue;
            }
            let named = json!({"defer_reopens": this.given_or_none("defer_reopens")});
            let Some(verdict) = this
                .make_named("_stale_entry_verdict", (&key, entry, row), named)
                .await?
            else {
                continue;
            };
            if verdict.is_one_of(&["builtins:str"]).await? {
                stale.push(key);
            } else {
                entries.put("", key, verdict).await?;
                count += 1;
            }
        }
        Ok(())
    };
    if let Err(error) = except(work.await)? {
        let error = error.text();
        tracing::warn!("gateway.session: stale-entry pruning skipped due to DB error: {error}");
        return Ok(Tuple {
            items: (Vec::new(), 0),
        });
    }
    for key in &stale {
        entries.make("pop", (key, Value::Null)).await?;
        held.call::<Value>("pop", (key, Value::Null)).await?;
    }
    Ok(Tuple {
        items: (stale, count),
    })
}

/// The queue knows the conversation of a chat of a terminal, and its next turn opens the row again.
async fn by_queue<'a>(
    this: &Live<'a>,
    key: &str,
    id: &str,
    reason: &str,
) -> Step<Option<Verdict<'a>>> {
    let entry = this.given("entry");
    let target: Option<String> = this.call("_local_receipt_target", [&entry]).await?;
    let Some(target) = target else {
        return Ok(None);
    };
    if target == id {
        return Ok(Some(Verdict::Keep));
    }
    let new = this.other("copy:copy").part_of("", [&entry]).await?;
    new.set("session_id", &target).await?;
    let name = quoted(key);
    tracing::warn!(
        "gateway.session: repointing stale sessions.json entry {name} from ended {id} (end_reason={reason}) to its \
         local receipt target {target}"
    );
    Ok(Some(Verdict::New(new)))
}

async fn verdict<'a>(this: &Live<'a>, key: &str) -> Step<Verdict<'a>> {
    let (entry, row) = (this.given("entry"), this.given("row"));
    let (id, reason): (String, Value) = (
        entry.field("session_id").await?,
        row.field("end_reason").await?,
    );
    let (name, reason) = (quoted(key), repr(&reason));
    if let Some(verdict) = by_queue(this, key, &id, &reason).await? {
        return Ok(verdict);
    }
    let origin = entry.child("origin").await?;
    if origin.is_some()
        && is_child(&row).await?
        && !is_true(&this.call("_route_reset_reason", [&entry]).await?)
        && let Some(owner) = this
            .call::<Option<String>>("_poisoned_route_owner", (key, &id))
            .await?
    {
        if let Some(later) = this.given_or_none("defer_reopens") {
            let known = Tuple {
                items: (key, &owner),
            };
            later.call::<()>("append", [known]).await?;
        } else {
            let store = this.part_of("_persistence_for_key", [key]).await?;
            store.call::<Value>("sessions.reopen", [&owner]).await?;
        }
        let new = this.part_of("_owner_route_entry", (&entry, &owner)).await?;
        tracing::warn!(
            "gateway.session: route {name} was taken over by delegate session {id}; handed back to its chat session \
             {owner}"
        );
        return Ok(Verdict::New(new));
    }
    let found = match &origin {
        Some(origin) => {
            let now = this
                .other("gateway.session_lifecycle:_now")
                .part_of("", ())
                .await?;
            let named = json!({
                "session_key": key, "source": origin, "now": now, "raise_on_lookup_error": true,
            });
            match except(this.make_named("_recover_session_from_db", (), named).await)? {
                Ok(found) => found,
                Err(error) => {
                    // Nobody knows yet. The route is the only way back to the conversation.
                    let error = error.text();
                    tracing::debug!(
                        "gateway.session: recovery lookup failed for stale sessions.json entry {name} -> {id}: {error}"
                    );
                    return Ok(Verdict::Keep);
                }
            }
        }
        None => None,
    };
    let Some(found) = found else {
        tracing::warn!(
            "gateway.session: pruning stale sessions.json entry {name} -> {id} (end_reason={reason}); left by a \
             crashed gateway"
        );
        return Ok(Verdict::Drop);
    };
    let new: String = found.field("session_id").await?;
    if new == id {
        // The same conversation is open again. The old route has the model and the marks of the chat.
        tracing::info!(
            "gateway.session: reopened ended session {id} for sessions.json entry {name} (end_reason={reason}); \
             keeping route"
        );
        return Ok(Verdict::Keep);
    }
    tracing::warn!(
        "gateway.session: repointing stale sessions.json entry {name} from ended {id} (end_reason={reason}) to \
         recovered {new}"
    );
    if entry.is_on("prompt_pin").await? {
        let named = json!({"session_key": key});
        let tip: Value = this
            .call_named("_compression_tip_for_session_id", [&id], named)
            .await?;
        if tip == json!(new) {
            // The short form of the conversation goes on with the same words at its start.
            found
                .set("prompt_pin", entry.child("prompt_pin").await?)
                .await?;
        }
    }
    Ok(Verdict::New(found))
}
