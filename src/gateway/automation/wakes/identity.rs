//! The id of a message that the gateway itself makes. It says which part made the message, so the same message counts
//! once.

use serde_json::{Value, json};

use super::{
    super::tools::refusal,
    rows::{active, contents, entry_of, route_owner, rows_of, text},
};
use crate::gateway::{
    access::{
        ask::Done,
        dictionary::{Dictionary, field, is_dictionary},
    },
    busy::NONE,
    python::{json_dumps_compact, parse, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Tuple, is_true, is_word, members},
    },
    turn::tools::tell,
};

/// The message that goes on with a goal.
const GOAL: &str = "goal-continuation";
const OWN: &[&str] = &["runner", "event", "rows", "source"];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_automation:producer_identity",
        |call| async {
            let run = Live::argument(call, "runner");
            producer(&run, &Live::argument(call, "event")).await
        }
    )
    .keeps(OWN),
    flow!(
        "gateway.session_automation:completion_admission",
        |call, route: Value| async {
            let run = Live::argument(call, "runner");
            completion(&run, &Live::argument(call, "event"), &route).await
        }
    )
    .keeps(OWN),
    plain!(
        "gateway.session_automation:_identities",
        &[],
        |call, raws: Vec<Value>| raws.iter().filter_map(parts_of).collect::<Vec<_>>()
    ),
    plain!(
        "gateway.session_automation:_identity_origin",
        &[],
        |call, descriptor: Dictionary| origin(&descriptor)
    ),
    plain!(
        "gateway.session_automation:goal_wake_round",
        &[],
        |call, request_id: Value| Tuple {
            items: goal_round(&request_id)
        }
    ),
    flow!(
        "gateway.session_automation:queued_goal_wakes",
        |call, route: Value, round_key: Option<String>| async {
            let rows = Live::argument(call, "rows").items().await?;
            let mut found = Vec::new();
            for row in rows {
                if is_word(&row.field("status").await?, "queued")
                    && row.field::<Value>("principal_id").await? == principal(&route)
                    && goal_round(&row.field("request_id").await?) == (true, round_key.clone())
                {
                    found.push(row);
                }
            }
            Ok(json!(found))
        }
    )
    .keeps(OWN),
    flow!(
        "gateway.session_automation:restore_origin",
        |call, descriptor: Dictionary| async {
            let event = Live::argument(call, "event");
            tell(&event, "set_turn_origin", [origin(&descriptor)]).await?;
            Ok(event)
        }
    )
    .keeps(OWN),
    flow!(
        "gateway.session_automation:route_wake_identity",
        |call, producer: Value, request_id: Value| async {
            let run = Live::argument(call, "runner");
            let source = Live::argument(call, "source");
            wake(&run, &source, &producer, request_id).await
        }
    )
    .keeps(OWN),
];

/// Who the gateway says that it is, when it writes into a chat by itself.
pub(super) fn principal(route: &Value) -> String {
    format!("automation:{}", str_of(route))
}

fn to_json(value: &Value) -> Done<String> {
    json_dumps_compact(value)
        .map_err(|error| HermesError::new("builtins:TypeError", error.to_string()))
}

/// The id of a wake for a chat. Without an own id of the part that makes it, each wake is a new one.
pub(super) async fn wake(
    run: &Live<'_>,
    source: &Live<'_>,
    producer: &Value,
    request: Value,
) -> Done<String> {
    let key: Value = run.call("_session_key_for_source", [source]).await?;
    let request = if is_true(&request) {
        request
    } else {
        run.other("uuid:uuid4")
            .part_of("", NONE)
            .await?
            .field("hex")
            .await?
    };
    to_json(&json!([producer, key, request]))
}

/// The id of the result of a program or of a helper agent.
pub(super) async fn producer(run: &Live<'_>, event: &Live<'_>) -> Done<String> {
    let known = run.make("_completion_delivery_identity", [event]).await?;
    match known {
        Some(known) => encoded(&known).await,
        None => Err(refusal("invalid_params")),
    }
}

pub(super) async fn encoded(known: &Live<'_>) -> Done<String> {
    let encode = "gateway.session_automation:encode_completion_identity";
    known.function(encode, [known]).await
}

/// The parts of an id, when it is a list in JSON.
pub(super) fn parts_of(raw: &Value) -> Option<Vec<Value>> {
    match parse(raw.as_str()?) {
        Ok(Value::Array(parts)) if !parts.is_empty() => Some(parts),
        _ => None,
    }
}

/// Which part of the gateway made a saved message. The id in each row says it, also in the rows of an older version.
pub(super) fn origin(row: &Dictionary) -> Option<&'static str> {
    let parts = row.named("identity").and_then(parts_of)?;
    let [Value::String(kind), _, _] = parts.as_slice() else {
        return None;
    };
    match kind.as_str() {
        "async_delegation" => Some("delegation_result"),
        "completion" | "watch_match" | "watch_disabled" => Some("process_notification"),
        "heartbeat" if row.has("tick") => Some("process_notification"),
        "kanban-wake" => Some("kanban_wake"),
        _ => None,
    }
}

/// Whether the id is of a message that goes on with a goal, and which round of the goal it is.
pub(in crate::gateway::automation) fn goal_round(request: &Value) -> (bool, Option<String>) {
    let parts = parts_of(request).unwrap_or_default();
    match parts.as_slice() {
        [Value::String(kind), _, Value::String(round)] if kind == GOAL => {
            let round = round.split_once(':').map(|(round, _)| round.to_owned());
            (true, round)
        }
        _ => (false, None),
    }
}

/// What a saved message says about the part that made it.
pub(super) fn descriptor(payload: &Value) -> Dictionary {
    let part = |name| field(payload, name).filter(|part| is_true(part));
    let native = part("native_text_v1").and_then(|native| field(native, "automation"));
    Dictionary::or_empty(part("local_automation_v1").or(native))
}

/// Whether a saved message has this result, alone or together with others.
pub(super) fn admits(payload: &Value, identity: &str) -> bool {
    let row = descriptor(payload);
    if !row.has("identities") {
        return row.value("identity") == identity;
    }
    let all = row.value("identities");
    let is_list = !is_dictionary(&all);
    is_list && members(&all).is_some_and(|all| all.iter().any(|one| one == identity))
}

/// The saved message with this result, if the chat already has it.
async fn completion<'a>(run: &Live<'a>, event: &Live<'_>, route: &Value) -> Done<Option<Live<'a>>> {
    let Some(owner) = active(run).await? else {
        return Ok(None);
    };
    let route = if is_true(route) {
        str_of(route)
    } else {
        text(event, "session_key").await?
    };
    let Some(entry) = entry_of(&owner, &route).await? else {
        return Ok(None);
    };
    let identity = producer(run, event).await?;
    let chat = route_owner(&owner, &entry).await?;
    let rows = rows_of(&owner, &chat, true).await?;
    let contents = contents(&rows, None).await?;
    let place = contents
        .iter()
        .position(|content| admits(content, &identity));
    let Some(place) = place else {
        return Ok(None);
    };
    let row = rows.item(place).await?;
    run.made_by("gateway.session_authority:admission_row", [row])
        .await
}
