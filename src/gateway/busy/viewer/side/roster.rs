//! The helper agents of a chat.

use std::collections::HashSet;

use serde_json::{Map, Value, json};

use super::{loaded, own, stale, stored_id};
use crate::gateway::{
    busy::Step,
    commands::step::refusal,
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{Set, Tuple, is_true},
    },
};

const REGISTRY: &str = "agent.subagents.registry";
/// The longest way back through the parts of one conversation.
const MOST_PARTS: usize = 200;
const ROW_FIELDS: [&str; 11] = [
    "subagent_id",
    "parent_id",
    "depth",
    "goal",
    "delegation_id",
    "model",
    "started_at",
    "status",
    "tool_count",
    "last_tool",
    "accepting_steer",
];

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_ancillary:_require_current_route",
        |call| async {
            let owner = Live::argument(call, "authority");
            let near = Live::argument(call, "ref");
            let live = owner
                .part_of(
                    "sessions.__getitem__",
                    [near.field::<Value>("session_id").await?],
                )
                .await?;
            let target = match Live::optional(call, "target") {
                Some(target) => target.field("").await?,
                None => stored_id(&owner, &near).await?,
            };
            let store = owner.part("runner.session_store").await?;
            let route: Value = live.field("route").await?;
            let work = async {
                match store.make("_entries.get", [route]).await? {
                    Some(entry) if entry.field::<Value>("session_id").await? == target => Ok(()),
                    // Another conversation has this chat now, and its things are not for this client.
                    _ => Err(stale()),
                }
            };
            store.hold("_lock", work).await
        }
    ),
    flow!("gateway.session_ancillary:_owner_objects", |call| async {
        let owner = Live::argument(call, "authority");
        let near = Live::argument(call, "ref");
        let managed = owner.other("gateway.session_managed_worker:managed_policy");
        if managed.make("", (&owner, &near)).await?.is_some() {
            // The objects are in another program, so an empty list would be wrong.
            return Err(refusal("unsupported_projection"));
        }
        let agent = owner.make("agent", [&near]).await?;
        let stored = Live::optional(call, "stored");
        let with_old = call.get("include_fallback_evicted").unwrap_or(false);
        let mut named = json!({"target_sids": stored, "include_fallback_evicted": with_old});
        if with_old {
            let chat: Value = near.field("session_id").await?;
            let live = owner.part_of("sessions.__getitem__", [&chat]).await?;
            named["session_id"] = if stored.is_some() {
                chat
            } else {
                stored_id(&owner, &near).await?
            };
            named["session_db"] = json!(owner.child("persistence").await?);
            named["route"] = live.field("route").await?;
        }
        let records = own(&owner, "subagent_records")
            .part_of_named("", [&agent], named)
            .await?;
        Ok(Tuple {
            items: (agent, records),
        })
    })
    .keeps(&["stored"]),
    flow!(
        "gateway.session_ancillary:_has_fallback_evicted_ancestor",
        |call| async {
            let registry = Live::argument(call, "registry");
            let ids = Live::optional(call, "target_sids");
            let ids = match &ids {
                Some(ids) => names_in(ids).await?,
                None => HashSet::new(),
            };
            let family = Family {
                registry: registry.clone(),
                ids,
                store: Live::optional(call, "expected_db"),
                route: call.get("route").unwrap_or_default(),
            };
            family.has_old_parent(Live::optional(call, "agent")).await
        }
    )
    .keeps(&["target_sids"]),
    flow!("gateway.session_ancillary:subagent_records", |call| async {
        records(call).await
    })
    .keeps(&["target_sids"]),
    flow!("gateway.session_ancillary:_below_owned", |call| async {
        let record = Live::argument(call, "record");
        let registry = Live::argument(call, "registry");
        let above = record.given("owned");
        let above = record
            .other("builtins:list")
            .part_of("", [above])
            .await?
            .items()
            .await?;
        let store = Live::optional(call, "expected_db");
        is_below(&registry, &record, &above, store.as_ref()).await
    })
    .keeps(&["record", "owned"]),
    flow!(
        "gateway.session_ancillary:_owned_by_lineage",
        |call| async {
            let record = Live::argument(call, "record");
            let ids = match Live::optional(call, "target_sids") {
                Some(ids) => names_in(&ids).await?,
                None => HashSet::new(),
            };
            let store = Live::optional(call, "expected_db");
            is_of_conversation(&record, &ids, store.as_ref()).await
        }
    )
    .keeps(&["record", "target_sids"]),
    flow!(
        "gateway.session_ancillary:_compression_lineage",
        |call, session_id: Value| async {
            let near = Live::name(call, "persistence_assembly:Persistence");
            let ids = lineage(&near, Live::optional(call, "db"), &session_id).await?;
            Ok(Set {
                items: ids.into_iter().collect::<Vec<_>>(),
                is_frozen: true,
            })
        }
    ),
    flow!("gateway.session_ancillary:subagent_row", |call| async {
        row(&Live::argument(call, "record")).await
    })
    .keeps(&["record"]),
];

/// The texts in a `set` of Python.
async fn names_in(set: &Live<'_>) -> Step<HashSet<String>> {
    let names: Vec<Value> = set.function("builtins:list", [set]).await?;
    Ok(names
        .iter()
        .filter_map(Value::as_str)
        .map(ToOwned::to_owned)
        .collect())
}

/// The numbers of the parts of one conversation. A long conversation gets a new part with a short text of the old ones.
pub(super) async fn lineage(
    near: &Live<'_>,
    store: Option<Live<'_>>,
    id: &Value,
) -> Step<HashSet<String>> {
    if !is_true(id) {
        return Ok(HashSet::new());
    }
    let first = id.as_str().unwrap_or_default().to_owned();
    let mut ids = HashSet::from([first.clone()]);
    let Some(store) = store else {
        return Ok(ids);
    };
    let is_new = store
        .is_one_of(&["persistence_assembly:Persistence"])
        .await?;
    let (get, is_part, is_method) = if is_new {
        ("sessions.get", "lineage.is_compression_child", true)
    } else {
        let has = async |name: &str| match store.child(name).await? {
            Some(method) => near.function::<bool>("builtins:callable", [method]).await,
            None => Ok(false),
        };
        let is_old = has("_is_compression_child_row").await? && has("get_session").await?;
        ("get_session", "_is_compression_child_row", is_old)
    };
    if !is_method {
        if let Some(find) = store.child("get_compression_lineage").await?
            && near.function("builtins:callable", [&find]).await?
            && let Some(found) = find.make("", [&first]).await?
            && found
                .is_one_of(&["builtins:list", "builtins:tuple"])
                .await?
        {
            ids.extend(names_in(&found).await?);
        }
        return Ok(ids);
    }
    let mut row = store.make(get, [&first]).await?;
    while let Some(part) = row {
        if !part.is_true().await? || !store.says(is_part, [&part]).await? || ids.len() >= MOST_PARTS
        {
            break;
        }
        let before: Value = if is_new {
            part.field("parent_session_id").await?
        } else {
            part.call("__getitem__", ["parent_session_id"]).await?
        };
        let before = before.as_str().unwrap_or_default().to_owned();
        if !ids.insert(before.clone()) {
            break;
        }
        row = store.make(get, [before]).await?;
    }
    Ok(ids)
}

/// How to find the helper agents of a conversation.
struct Family<'a> {
    registry: Live<'a>,
    ids: HashSet<String>,
    store: Option<Live<'a>>,
    route: Value,
}

impl<'a> Family<'a> {
    /// Whether an agent above this one worked for the conversation before another model took its place.
    async fn has_old_parent(&self, agent: Option<Live<'a>>) -> Step<bool> {
        if self.ids.is_empty() {
            return Ok(false);
        }
        for above in self
            .registry
            .part_of("ancestors", [agent])
            .await?
            .items()
            .await?
        {
            let mark: Value = above
                .known_field("_evicted_on_fallback")
                .await?
                .unwrap_or_default();
            let is_text = mark.as_str().is_some_and(|mark| !mark.is_empty());
            if mark != true && !is_text {
                continue;
            }
            let id: Option<Value> = above.known_field("session_id").await?;
            if !id
                .as_ref()
                .and_then(Value::as_str)
                .is_some_and(|id| self.ids.contains(id))
            {
                continue;
            }
            let is_same = match (above.child("_session_db").await?, &self.store) {
                (Some(own), Some(store)) => own.same(store).await?,
                (None, None) => true,
                _ => false,
            };
            if !is_same || (!self.route.is_null() && mark != self.route) {
                continue;
            }
            if self.route.is_null() && is_text {
                let key: Value = above
                    .known_field("gateway_session_key")
                    .await?
                    .unwrap_or_default();
                if !key.is_null() && key != mark {
                    continue;
                }
            }
            return Ok(true);
        }
        Ok(false)
    }
}

/// The folder of the profile that a database belongs to.
async fn home_of(near: &Live<'_>, store: Option<&Live<'_>>) -> Step<Value> {
    near.function("persistence_assembly:store_home_key", [store])
        .await
}

async fn agent_of<'a>(record: &Live<'a>) -> Step<Option<Live<'a>>> {
    record.make("get", ["agent"]).await
}

/// Whether the agent of the record writes to the same database.
async fn has_same_home(record: &Live<'_>, store: Option<&Live<'_>>) -> Step<bool> {
    let expected = home_of(record, store).await?;
    if expected.is_null() {
        return Ok(false);
    }
    let own_store = match agent_of(record).await? {
        Some(agent) => agent.child("_session_db").await?,
        None => None,
    };
    Ok(home_of(record, own_store.as_ref()).await? == expected)
}

async fn is_below(
    registry: &Live<'_>,
    record: &Live<'_>,
    above: &[Live<'_>],
    store: Option<&Live<'_>>,
) -> Step<bool> {
    if above.is_empty() || !has_same_home(record, store).await? {
        return Ok(false);
    }
    let agent = agent_of(record).await?;
    for parent in above {
        if registry
            .says("_is_descendant_of", (&agent, agent_of(parent).await?))
            .await?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether the record names a part of the conversation as its owner.
async fn is_of_conversation(
    record: &Live<'_>,
    ids: &HashSet<String>,
    store: Option<&Live<'_>>,
) -> Step<bool> {
    let owner: Value = record.call("get", ["owner_agent_session_id"]).await?;
    if !owner.as_str().is_some_and(|owner| ids.contains(owner)) {
        return Ok(false);
    }
    has_same_home(record, store).await
}

async fn records(call: &crate::gateway::rules::Call) -> Step<Vec<Live<'_>>> {
    let near = Live::name(call, "gateway.session_ancillary:sys");
    let parent = Live::optional(call, "parent");
    let with_old = call.get("include_fallback_evicted").unwrap_or(true);
    let of_parent = async |name: &str| match &parent {
        Some(parent) => parent.child(name).await,
        None => Ok(None),
    };
    let mut id: Value = Value::Null;
    if with_old {
        id = call.get("session_id").unwrap_or_default();
        if !is_true(&id)
            && let Some(own_id) = of_parent("session_id").await?
        {
            id = own_id.field("").await?;
        }
    }
    let registry = loaded(&near, REGISTRY).await?;
    let Some(registry) = registry.filter(|_| parent.is_some() || is_true(&id)) else {
        return Ok(Vec::new());
    };
    let store = match Live::optional(call, "session_db") {
        Some(store) => Some(store),
        None => of_parent("_session_db").await?,
    };
    let mut route: Value = call.get("route").unwrap_or_default();
    if route.is_null()
        && let Some(key) = of_parent("gateway_session_key").await?
    {
        route = key.field("").await?;
    }
    let ids = if let Some(ids) = Live::optional(call, "target_sids") {
        names_in(&ids).await?
    } else {
        // A test of Hermes looks at the reads of this step.
        let read = own(&near, "_compression_lineage");
        names_in(&read.part_of("", (&store, id)).await?).await?
    };
    let family = Family {
        registry: registry.clone(),
        ids,
        store,
        route,
    };
    let work = async {
        let all = registry
            .part_of("_active_subagents.values", ())
            .await?
            .items()
            .await?;
        let (mut found, mut others) = (Vec::new(), Vec::new());
        for (place, record) in all.into_iter().enumerate() {
            let agent = agent_of(&record).await?;
            let is_child = match &parent {
                Some(parent) => registry.says("_is_descendant_of", (&agent, parent)).await?,
                None => false,
            };
            let is_own = is_child
                || family.has_old_parent(agent).await?
                || is_of_conversation(&record, &family.ids, family.store.as_ref()).await?;
            if is_own { &mut found } else { &mut others }.push((place, record));
        }
        let above: Vec<_> = found.iter().map(|(_, record)| record.clone()).collect();
        for (place, record) in others {
            if is_below(&registry, &record, &above, family.store.as_ref()).await? {
                found.push((place, record));
            }
        }
        found.sort_by_key(|(place, _)| *place);
        let mut copies = Vec::new();
        for (_, record) in found {
            copies.push(near.other("builtins:dict").part_of("", [record]).await?);
        }
        Ok(copies)
    };
    registry.hold("_active_subagents_lock", work).await
}

/// One line of the list of helper agents.
async fn row(record: &Live<'_>) -> Step<Map<String, Value>> {
    let mut row = Map::new();
    for name in ROW_FIELDS {
        row.insert(name.to_owned(), record.call("get", [name]).await?);
    }
    let child: Option<Value> = match agent_of(record).await? {
        Some(agent) => agent.known_field("session_id").await?,
        None => None,
    };
    let child = child.filter(|child| child.as_str().is_some_and(|child| !child.is_empty()));
    row.insert("child_session_id".to_owned(), child.unwrap_or_default());
    Ok(row)
}
