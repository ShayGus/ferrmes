//! The background programs of a chat: the list, and the end of one or of all.

use std::collections::HashSet;

use serde_json::{Value, json};

use super::{
    Opened, chat_of, check, in_thread, is_open, loaded, opened, own, read::require_route,
    roster::lineage, stored_id, while_open,
};
use crate::gateway::{
    busy::{Step, fields, made},
    commands::step::refusal,
    python::first_letters,
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
        values::{Plain, Set, Tuple, is_true, is_word},
    },
};

const REGISTRY: &str = "terminal_backends.process_registry";
const LOOKUP: &str = "gateway.session_ancillary:_owned_targets.<locals>.lookup";
const TARGETS: &str = "gateway.session_ancillary:_owned_targets.<locals>.targets";
const KILL: &str = "gateway.session_ancillary:stop_processes.<locals>.kill";
/// The last letters of the output of a program, as many as the terminal shows.
const TAIL: i64 = 32768;

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!("gateway.session_ancillary:_owned_targets", |call| async {
        let connection = Live::argument(call, "connection");
        let chat = opened(&connection, "session:control").await?;
        targets(&connection, &chat, json!({"select": connection.given("select")})).await
    }),
    inner!(LOOKUP, |call| async {
        let owner = Live::argument(call, "authority");
        let (live, near) = (owner.given("live"), owner.given("ref"));
        let work = async {
            // The database comes before the lock.
            let lineage = own(&owner, "_process_lineage").part_of("", (&owner, &near, &live)).await?;
            let known = json!({
                "authority": owner, "ref": near, "wanted": owner.given("wanted"), "lineage": lineage,
                "target": stored_id(&owner, &near).await?,
            });
            let find = owner.callback(TARGETS, known, &[]).await?;
            own(&owner, "locked_projection").make("", (&owner, &live, &near, find)).await
        };
        while_open(&owner, &near, &live, work).await
    })
    .keeps(&["wanted"]),
    inner!(TARGETS, |call, target: Value| async {
        let owner = Live::argument(call, "authority");
        let near = owner.given("ref");
        require_route(&owner, &near, Some(target)).await?;
        let found = own(&owner, "_owner_objects").part_of("", (&owner, &near)).await?;
        let Some(module) = loaded(&owner, REGISTRY).await? else {
            return Ok(Tuple { items: (None, Vec::new()) });
        };
        let registry = module.part("process_registry").await?;
        let known = (&owner, near, found.item(0).await?, found.item(1).await?, owner.given("lineage"));
        let place = own(&owner, "_ownership").part_of("", known).await?;
        let place = Place { keys: place.value(0).await?, owners: place.value(1).await? };
        let wanted = owner.given("wanted");
        let work = async {
            let mut ids = Vec::new();
            for program in place.programs(&registry).await? {
                if is_wanted(&wanted, &program).await? {
                    ids.push(program.field::<Value>("id").await?);
                }
            }
            Ok(ids)
        };
        let ids = registry.hold("_lock", work).await?;
        Ok(Tuple { items: (Some(registry.clone()), ids) })
    })
    .keeps(&["wanted", "lineage"]),
    flow!("gateway.session_ancillary:kill_process", |call, params: Plain| async {
        let connection = Live::argument(call, "connection");
        chat_of(&connection.given("ref")).await?;
        check(&params.0, &["session_id", "process_id", "profile"], &["process_id"])?;
        let chat = opened(&connection, "session:control").await?;
        let found = targets(&connection, &chat, json!({"id": params.0["process_id"]})).await?;
        let ids: Vec<Value> = found.value(1).await?;
        let (Some(registry), Some(id)) = (found.item(0).await?, ids.into_iter().next()) else {
            // Not "not found": a window reads that as a chat that is gone.
            return Err(refusal("process_not_found"));
        };
        let known = (registry.part("kill_process").await?, id);
        own(&connection, "asyncio.to_thread").make("", known).await
    }),
    flow!("gateway.session_ancillary:stop_processes", |call, params: Plain| async {
        check(&params.0, &["session_id", "profile"], &[])?;
        let connection = Live::argument(call, "connection");
        let chat = opened(&connection, "session:control").await?;
        let found = targets(&connection, &chat, json!("running")).await?;
        let ids: Vec<Value> = found.value(1).await?;
        let mut count = json!(0);
        if !ids.is_empty() {
            let known = json!({"registry": found.item(0).await?, "targets": ids});
            if let Some(done) = in_thread(&connection, KILL, known).await? {
                count = done.field("").await?;
            }
        }
        let known = (own(&connection, "_interrupt_delegations"), chat.owner, chat.near);
        let helpers: Value = own(&connection, "asyncio.to_thread").call("", known).await?;
        Ok(json!({"killed": count, "delegations": helpers}))
    }),
    inner!(KILL, |call, targets: Vec<Value>| async {
        let registry = Live::argument(call, "registry");
        let mut count = 0;
        for id in targets {
            let named = json!({"source": "process.stop", "consume_output": false});
            let done: Value = registry.call_named("kill_process", [id], named).await?;
            let status = &done["status"];
            let is_gone = is_word(status, "killed") || is_word(status, "already_exited");
            count += i32::from(is_gone && done.get("scope_stop_failed").is_none());
        }
        Ok(count)
    }),
    flow!("gateway.session_ancillary:_interrupt_delegations", |call| async {
        let owner = Live::argument(call, "authority");
        let near = Live::argument(call, "ref");
        let Some(module) = loaded(&owner, "agent.subagents.background").await? else {
            return Ok(json!(0));
        };
        let live = owner.part_of("sessions.__getitem__", [chat_of(&near).await?]).await?;
        let named = json!({
            "session_key": live.field::<Value>("route").await?, "reason": "/stop",
            "parent_session_id": stored_id(&owner, &near).await?,
        });
        module.call_named("interrupt_for_session", (), named).await
    }),
    flow!("gateway.session_ancillary:_process_lineage", |call| async {
        let owner = Live::argument(call, "authority");
        let (near, live) = (Live::argument(call, "ref"), Live::argument(call, "live"));
        let target = while_open(&owner, &near, &live, stored_id(&owner, &near)).await?;
        let store = owner.other("gateway.session_persistence:authority_persistence");
        let store = store.make("", [&owner]).await?;
        let items = lineage(&owner, store, &target).await?.into_iter().collect::<Vec<_>>();
        Ok(Set { items, is_frozen: true })
    }),
    flow!("gateway.session_ancillary:_ownership", |call| async {
        let owner = Live::argument(call, "authority");
        let near = Live::argument(call, "ref");
        let live = owner.part_of("sessions.__getitem__", [near.field::<Value>("session_id").await?]).await?;
        let lineage = Live::argument(call, "lineage");
        let lineage: Vec<Value> = lineage.function("builtins:list", [&lineage]).await?;
        let mut owners: HashSet<Value> = lineage.iter().cloned().collect();
        let mut keys = owners.clone();
        keys.insert(live.field("route").await?);
        if let Some(agent) = Live::optional(call, "agent") {
            owners.extend(agent.known_field::<Value>("session_id").await?);
        }
        for record in Live::argument(call, "records").items().await? {
            owners.insert(record.call("get", ["subagent_id"]).await?);
        }
        owners.retain(|owner| !owner.is_null() && owner != "");
        let set = |names: HashSet<Value>| Set { items: names.into_iter().collect::<Vec<_>>(), is_frozen: false };
        Ok(Tuple { items: (set(keys), set(owners)) })
    })
    .keeps(&["records", "lineage"]),
    flow!("gateway.session_ancillary:_owned_locked", |call, keys: Set<Value>, owners: Set<Value>| async {
        Place { keys, owners }.programs(&Live::argument(call, "registry")).await
    }),
    flow!("gateway.session_ancillary:process_snapshot", |call| async {
        let owner = Live::argument(call, "authority");
        let Some(module) = loaded(&owner, REGISTRY).await? else {
            return Ok(Vec::new());
        };
        let given = |name: &str| owner.given(name);
        let known = (&owner, given("ref"), Live::optional(call, "agent"), given("records"), given("lineage"));
        let place = own(&owner, "_ownership").part_of("", known).await?;
        let place = Place { keys: place.value(0).await?, owners: place.value(1).await? };
        let registry = module.part("process_registry").await?;
        let work = async {
            let mut rows = Vec::new();
            for program in place.programs(&registry).await? {
                rows.push(row(&program).await?);
            }
            Ok(rows)
        };
        registry.hold("_lock", work).await
    })
    .keeps(&["records", "lineage"]),
];

/// The names under which the programs of a chat run.
struct Place {
    keys: Set<Value>,
    owners: Set<Value>,
}

impl Place {
    /// The programs of the chat. The caller holds the lock.
    async fn programs<'a>(&self, registry: &Live<'a>) -> Step<Vec<Live<'a>>> {
        let mut found = Vec::new();
        for table in ["_running", "_finished"] {
            for program in registry
                .part_of(&format!("{table}.values"), ())
                .await?
                .items()
                .await?
            {
                let names = ["session_key", "owner_task_id", "task_id"];
                let (key, owner, task): (Value, Value, Value) = fields(&program, &names).await?;
                let owner = if is_true(&owner) { owner } else { task };
                if self.keys.items.contains(&key) && self.owners.items.contains(&owner) {
                    found.push(program);
                }
            }
        }
        Ok(found)
    }
}

/// The programs of a chat that a request is about. The answer has the list of all programs, and the numbers of these.
async fn targets<'a>(connection: &Live<'a>, chat: &Opened<'a>, wanted: Value) -> Step<Live<'a>> {
    let known = json!({
        "authority": chat.owner, "live": chat.live, "ref": chat.near, "wanted": wanted,
    });
    let found = in_thread(connection, LOOKUP, known).await?;
    if !is_open(&chat.owner, &chat.near, &chat.live).await? && found.is_none() {
        return Err(refusal("not_found"));
    }
    found.ok_or_else(|| refusal("not_found"))
}

async fn is_wanted(wanted: &Live<'_>, program: &Live<'_>) -> Step<bool> {
    if wanted.is_one_of(&["builtins:str"]).await? {
        let (is_over, waits): (Value, Value) =
            fields(program, &["exited", "_scope_stop_pending"]).await?;
        return Ok(!is_true(&is_over) || is_true(&waits));
    }
    if let Some(select) = wanted.make("get", ["select"]).await? {
        return select.says("", [program]).await;
    }
    Ok(wanted.call::<Value>("get", ["id"]).await? == program.field::<Value>("id").await?)
}

/// One line of the list of programs.
async fn row(program: &Live<'_>) -> Step<Value> {
    let names = [
        "id",
        "command",
        "exited",
        "exit_code",
        "started_at",
        "exited_at",
        "completion_reason",
    ];
    let [id, command, is_over, code, start, end, reason]: [Value; 7] =
        fields(program, &names).await?;
    let is_over = is_true(&is_over);
    let tail = made("builtins:slice", &(-TAIL, Value::Null));
    let tail: String = program.call("output_buffer.__getitem__", [tail]).await?;
    Ok(json!({
        "session_id": id, "command": first_letters(command.as_str().unwrap_or_default(), 200),
        "status": if is_over { "exited" } else { "running" }, "exit_code": code, "started_epoch": start,
        "exited_at": Some(end).filter(is_true), "completion_reason": is_over.then_some(reason),
        "output_tail": tail,
    }))
}
