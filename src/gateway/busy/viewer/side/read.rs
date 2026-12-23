//! Questions that change nothing.

use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
};

use serde_json::{Value, json};
use tokio::task;

use super::{check, in_thread, is_local, later_call, opened, own, stored_id, while_open};
use crate::gateway::{
    busy::{Step, partial, values},
    commands::step::{is_a, refusal},
    rules::{
        Call, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Plain, Set, is_word},
    },
};

const PROJECT: &str = "gateway.session_ancillary:read.<locals>.project";
const RUN: &str = "gateway.session_ancillary:read.<locals>.project.<locals>.run";
/// The most bytes of the text of a helper agent.
const TAIL: u64 = 16384;

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!("gateway.session_ancillary:handlers", |call| async {
        let connection = Live::argument(call, "connection");
        let mut table = json!({});
        for (name, function, named) in handlers() {
            let known = (own(&connection, function), &connection);
            table[name] = json!(partial(&connection, known, named).await?);
        }
        connection.other("builtins:dict").part_of("", [table]).await
    }),
    flow!("gateway.session_ancillary:approvals", |call, params: Plain, ack: bool| async {
        let id: &[&str] = if ack { &["request_id"] } else { &[] };
        check(&params.0, &[&["session_id", "profile"], id].concat(), id)?;
        let chat = opened(&Live::argument(call, "connection"), "session:read").await?;
        let pending = async {
            let mut found = Vec::new();
            for pair in chat.live.part_of("controls.pending.values", ()).await?.items().await? {
                let question = pair.part_of("__getitem__", [1]).await?;
                if is_word(&question.call("__getitem__", ["kind"]).await?, "approval") {
                    found.push((pair.make("__getitem__", [0]).await?, question));
                }
            }
            Ok(found)
        };
        let pending = chat.live.hold("event_stream.lock", pending).await?;
        if ack {
            for (route, question) in pending {
                if question.call::<Value>("__getitem__", ["prompt_id"]).await? == params.0["request_id"] {
                    let tell = "approval.gate:ack_gateway_approval";
                    let done: Value = chat.owner.function(tell, (route, &params.0["request_id"])).await?;
                    return Ok(json!({"acknowledged": done}));
                }
            }
            return Ok(json!({"acknowledged": false}));
        }
        let mut list = Vec::new();
        for (_, question) in pending {
            let (id, command, text): (Value, Value, Value) =
                values(&question, &["prompt_id", "command", "description"]).await?;
            let choices = question.part_of("__getitem__", ["choices"]).await?;
            let choices: Vec<Value> = question.function("builtins:list", [choices]).await?;
            let is_long = choices.iter().any(|choice| choice == "always");
            list.push(json!({
                "request_id": id, "command": command, "description": text, "choices": choices,
                "allow_permanent": is_long,
            }));
        }
        Ok(json!({"approvals": list}))
    }),
    flow!("gateway.session_ancillary:read", |call, params: Plain, kind: String| async {
        let id: &[&str] = if kind == "tail" { &["subagent_id"] } else { &[] };
        check(&params.0, &[&["session_id", "profile"], id].concat(), id)?;
        let connection = Live::argument(call, "connection");
        let chat = opened(&connection, "session:read").await?;
        let known = json!({
            "authority": chat.owner, "live": chat.live, "ref": chat.near, "params": connection.given("params"),
            "kind": kind,
        });
        in_thread(&connection, PROJECT, known).await
    }),
    inner!(PROJECT, |call, kind: String| async {
        let owner = Live::argument(call, "authority");
        let (live, near) = (owner.given("live"), owner.given("ref"));
        if kind == "control" {
            // Only saved state, so no lock.
            let known = json_args(&[&owner, &near, &owner.given("params")], &["control"]);
            let project = later_call(&owner, "_project", known).await?;
            let named = json!({"lock": false});
            let read = own(&owner, "locked_projection");
            return read.make_named("", (&owner, live, near, project), named).await;
        }
        let known = json!({
            "authority": owner, "live": live, "ref": near, "params": owner.given("params"), "kind": kind,
        });
        let run = owner.callback(RUN, known, &[]).await?;
        own(&owner, "_while_live").make("", (&owner, live, near, run)).await
    }),
    inner!(RUN, |call, params: Plain, kind: String| async { project(call, &params.0, &kind).await }),
    flow!("gateway.session_ancillary:_while_live", |call| async {
        let owner = Live::argument(call, "authority");
        let work = async { owner.given("fn").later("", ()).await };
        while_open(&owner, &owner.given("ref"), &owner.given("live"), work).await
    }),
    flow!("gateway.session_ancillary:locked_projection", |call, lock: bool| async {
        let owner = Live::argument(call, "authority");
        let live = Live::argument(call, "live");
        let work = async {
            let known = (&owner, &live, owner.given("ref"), owner.given("project"));
            own(&owner, "_while_live").later("", known).await
        };
        if lock { live.hold("event_stream.lock", work).await } else { work.await }
    }),
    flow!("gateway.session_ancillary:_project_tail_path", |call| async {
        let owner = Live::argument(call, "authority");
        let near = owner.given("ref");
        require_route(&owner, &near, Live::optional(call, "target")).await?;
        let found = own(&owner, "_owner_objects").part_of("", (&owner, near)).await?;
        let records = found.item(1).await?;
        own(&owner, "_subagent_tail_path").make("", (records, owner.given("subagent_id"))).await
    }),
    flow!("gateway.session_ancillary:_project", |call, kind: String| async {
        let owner = Live::argument(call, "authority");
        let near = owner.given("ref");
        if kind == "control" {
            let state = own(&owner, "control_snapshot").make("", (&owner, near)).await?;
            return Ok(json!({"control": state}));
        }
        require_route(&owner, &near, Live::optional(call, "target")).await?;
        let is_list = kind == "subagents";
        let named = json!({"include_fallback_evicted": is_list, "stored": Live::optional(call, "stored")});
        let found = own(&owner, "_owner_objects");
        let found = found.part_of_named("", (&owner, &near), named).await?;
        let (agent, records) = (found.item(0).await?, found.part_of("__getitem__", [1]).await?);
        if is_list {
            let mut rows: Vec<Value> = Vec::new();
            for record in records.items().await? {
                rows.push(own(&owner, "subagent_row").call("", [record]).await?);
            }
            return Ok(json!({"subagents": rows, "delegations": []}));
        }
        if kind == "tail" {
            let id = owner.given("params").part_of("__getitem__", ["subagent_id"]).await?;
            return own(&owner, "subagent_tail").call("", (records, id)).await;
        }
        let known = (&owner, near, agent, records, owner.given("lineage"));
        let rows = own(&owner, "process_snapshot").make("", known).await?;
        Ok(json!({"processes": rows}))
    })
    .keeps(&["lineage", "stored"]),
    flow!("gateway.session_ancillary:physical_target", |call| async {
        let owner = Live::argument(call, "authority");
        let near = Live::argument(call, "ref");
        let chat: Value = near.field("session_id").await?;
        let live = owner.part_of("sessions.__getitem__", [&chat]).await?;
        if !is_local(&live).await? {
            return Ok(chat);
        }
        let store = owner.other("gateway.session_persistence:authority_persistence");
        let store = store.part_of("", [&owner]).await?;
        store.part_of("bindings.receipt", [chat]).await?.field("current_target").await
    }),
    flow!("gateway.session_ancillary:control_snapshot", |call| async { snapshot(call).await }),
    flow!("gateway.session_ancillary:_subagent_tail_path", |call, subagent_id: Value| async {
        for record in Live::argument(call, "records").items().await? {
            if record.call::<Value>("get", ["subagent_id"]).await? == subagent_id {
                return match record.make("get", ["agent"]).await? {
                    Some(agent) => agent.child("_live_transcript_path").await,
                    None => Ok(None),
                };
            }
        }
        Ok(None)
    })
    .keeps(&["records"]),
    flow!("gateway.session_ancillary:_read_tail_file", |call, subagent_id: Value| async {
        let path = match Live::optional(call, "path") {
            Some(path) => path.function::<String>("builtins:str", [&path]).await?,
            None => String::new(),
        };
        let read = task::spawn_blocking(move || tail_of(&path)).await;
        Ok(match read.ok().flatten() {
            Some((text, is_cut)) => {
                json!({"subagent_id": subagent_id, "available": true, "text": text, "truncated": is_cut})
            }
            None => json!({"subagent_id": subagent_id, "available": false, "text": "", "truncated": false}),
        })
    }),
    flow!("gateway.session_ancillary:subagent_tail", |call| async {
        let records = Live::argument(call, "records");
        let id = records.given("subagent_id");
        let path = own(&records, "_subagent_tail_path").make("", (&records, &id)).await?;
        own(&records, "_read_tail_file").call::<Value>("", (id, path)).await
    })
    .keeps(&["records"]),
];

/// The names that a client can call, the function for each, and what is fixed in it.
fn handlers() -> [(&'static str, &'static str, Value); 14] {
    [
        ("session.control.read", "read", json!({"kind": "control"})),
        ("process.list", "read", json!({"kind": "processes"})),
        ("subagent.list", "read", json!({"kind": "subagents"})),
        ("subagent.tail", "read", json!({"kind": "tail"})),
        ("approval.pending", "approvals", json!({})),
        ("approval.received", "approvals", json!({"ack": true})),
        ("process.stop", "stop_processes", json!({})),
        ("process.kill", "kill_process", json!({})),
        ("reload.mcp", "reload_mcp", json!({})),
        ("file.attach", "attach_file", json!({})),
        ("tools.show", "show_tools", json!({})),
        ("skills.reload", "reload_skills", json!({})),
        ("subagent.steer", "subagent_control", json!({"steer": true})),
        (
            "subagent.interrupt",
            "subagent_control",
            json!({"steer": false}),
        ),
    ]
}

fn json_args(objects: &[&Live<'_>], texts: &[&str]) -> Vec<Value> {
    objects
        .iter()
        .map(|object| json!(object))
        .chain(texts.iter().map(|text| json!(text)))
        .collect()
}

/// Refuses when another conversation has the chat now.
pub(super) async fn require_route(
    owner: &Live<'_>,
    near: &Live<'_>,
    target: Option<impl serde::Serialize>,
) -> Step<()> {
    let named = json!({"target": target.map(|target| json!(target))});
    own(owner, "_require_current_route")
        .call_named::<Value>("", (owner, near), named)
        .await
        .map(drop)
}

/// The things of a chat that are only in memory.
async fn project<'a>(call: &'a Call, params: &Value, kind: &str) -> Step<Option<Live<'a>>> {
    let owner = Live::argument(call, "authority");
    let (live, near) = (owner.given("live"), owner.given("ref"));
    // The database comes before the lock, because each part of an answer needs the lock too.
    let target = stored_id(&owner, &near).await?;
    let locked = async |project: Live<'_>| {
        own(&owner, "locked_projection")
            .make("", (&owner, &live, &near, project))
            .await
    };
    if kind == "tail" {
        let id = &params["subagent_id"];
        let known = vec![json!(owner), json!(near), id.clone(), target];
        let path = locked(later_call(&owner, "_project_tail_path", known).await?).await?;
        return own(&owner, "_read_tail_file").make("", (id, path)).await;
    }
    let empty = json!(Set {
        items: Vec::<Value>::new(),
        is_frozen: true
    });
    let lineage = if kind == "processes" {
        json!(
            own(&owner, "_process_lineage")
                .part_of("", (&owner, &near, &live))
                .await?
        )
    } else {
        empty
    };
    let stored = if kind == "subagents" {
        let known = (owner.child("persistence").await?, &target);
        Some(
            own(&owner, "_compression_lineage")
                .part_of("", known)
                .await?,
        )
    } else {
        None
    };
    let known = vec![
        json!(owner),
        json!(near),
        json!(owner.given("params")),
        json!(kind),
        lineage,
        json!(stored),
        target,
    ];
    locked(later_call(&owner, "_project", known).await?).await
}

/// The last part of a file.
fn tail_of(path: &str) -> Option<(String, bool)> {
    if path.is_empty() {
        return None;
    }
    let mut file = File::open(path).ok()?;
    let size = file.seek(SeekFrom::End(0)).ok()?;
    file.seek(SeekFrom::Start(size.saturating_sub(TAIL))).ok()?;
    let mut bytes = Vec::new();
    file.take(TAIL).read_to_end(&mut bytes).ok()?;
    // `errors="ignore"` leaves out what is no letter, and `from_utf8_lossy` would write a sign for it.
    let text = bytes.utf8_chunks().map(|chunk| chunk.valid()).collect();
    Some((text, size > TAIL))
}

/// The goal, the loop and the heartbeat of a chat, as the database has them.
async fn snapshot(call: &Call) -> Step<Value> {
    let owner = Live::argument(call, "authority");
    let near = Live::argument(call, "ref");
    let store = owner.other("gateway.session_persistence:authority_persistence");
    let store = store.part_of("", [&owner]).await?;
    let target: String = store
        .call("lineage.tip", [stored_id(&owner, &near).await?])
        .await?;
    let mut states = Vec::new();
    for (kind, class) in [
        ("goal", "hermes_cli.goals:GoalState"),
        ("loop", "hermes_cli.loops:LoopState"),
        ("heartbeat", "hermes_cli.heartbeat:HeartbeatState"),
    ] {
        let text: Value = store
            .call("state_meta.get", [format!("{kind}:{target}")])
            .await?;
        if text.as_str().is_none_or(str::is_empty) {
            states.push(None);
            continue;
        }
        let state = owner.other(class).make("from_json", [text]).await;
        let wrong = [
            "builtins:ValueError",
            "builtins:TypeError",
            "builtins:AttributeError",
        ];
        states.push(match state {
            Err(error) if is_a(&owner, &error, &wrong).await? => {
                return Err(refusal("storage_unavailable").because(&error));
            }
            state => state?,
        });
    }
    let show = |name: &str| owner.other(&format!("tui_gateway.methods_session_control:{name}"));
    let [goal, repeat, beat] = states.as_slice() else {
        return Err(refusal("storage_unavailable"));
    };
    let goal: Value = show("_safe_goal_snapshot").call("", [goal]).await?;
    let is_active =
        goal["status"] == "active" && !crate::gateway::python::is_true(&goal["wait_barrier"]);
    let waits = match repeat {
        Some(repeat) if is_active => is_word(&repeat.field("status").await?, "active"),
        _ => false,
    };
    let named = json!({"deferred_by_goal": waits});
    let repeat_now: Value = show("_safe_loop_snapshot")
        .call_named("", [repeat], named)
        .await?;
    let beat_now: Value = show("_safe_heartbeat_snapshot").call("", [beat]).await?;
    let revision: Value = show("_snapshot_revision")
        .call("", (&goal, &repeat_now, &beat_now))
        .await?;
    let time: Value = show("_snapshot_updated_at").call("", &states).await?;
    Ok(json!({
        "goal": goal, "loop": repeat_now, "heartbeat": beat_now, "revision": revision, "updated_at": time,
    }))
}
