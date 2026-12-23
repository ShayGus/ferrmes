//! The ids of an answer and of its items. The same request always gets the same ids.

use std::collections::HashMap;

use base16ct::lower;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::gateway::{
    python::json_dumps_compact,
    rules::{
        Answer, Rule,
        values::{Plain, Tuple},
    },
};

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.platforms.api_server_response_identity:durable_response_id",
        &[],
        |call| Some(durable_response_id(&call.get::<String>("request_key")?).into()),
    ),
    Rule::plain(
        "gateway.platforms.api_server_response_identity:next_item_id",
        &[],
        |call| {
            let kind = Kind {
                items: (
                    call.get("kind")?,
                    call.get("call_id")?,
                    call.get("commentary")?,
                ),
            };
            let mut seen = seen(&call.get("counters")?)?;
            let id = item_id(&call.get::<String>("response_id")?, &mut seen, kind)?;
            Some(Answer::from(id).changes("counters", json!({"$map": Vec::from_iter(seen)})))
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_response_identity:identify_output",
        &[],
        |call| {
            let items: Vec<Plain> = call.get("items")?;
            let answer: String = call.get("response_id")?;
            let items = items.into_iter().map(|Plain(item)| item).collect();
            let items = with_ids(items, &answer)?.into_iter().map(Plain);
            Answer::of(&items.collect::<Vec<_>>())
        },
    ),
];

/// The id of the answer to a request with an `Idempotency-Key`.
pub(super) fn durable_response_id(key: &str) -> String {
    let id = lower::encode_string(&Sha256::digest(key));
    format!("resp_{}", &id[..28])
}

/// The kind of an item, the id of its tool call, and whether it is only a comment on the work.
pub(super) type Kind = Tuple<(String, Option<String>, bool)>;

/// How many items of each kind have an id.
pub(super) type Seen = HashMap<Kind, u64>;

fn seen(counters: &Value) -> Option<Seen> {
    let counters = counters.as_object()?;
    match counters.get("$map") {
        Some(pairs) => {
            let pairs: Vec<(Kind, u64)> = serde_json::from_value(pairs.clone()).ok()?;
            Some(pairs.into_iter().collect())
        }
        None => counters.is_empty().then(HashMap::new),
    }
}

/// Items with the ids that they always get for this answer. `None` is an item of an unknown kind.
pub(super) fn with_ids(mut items: Vec<Value>, answer: &str) -> Option<Vec<Value>> {
    let mut seen = Seen::new();
    for item in &mut items {
        let is_comment = item.get("phase").is_some_and(|phase| phase == "commentary");
        let item = item.as_object_mut()?;
        let call_id = match item.get("call_id") {
            None | Some(Value::Null) => None,
            Some(id) => Some(id.as_str()?.to_owned()),
        };
        let kind = item.get("type")?.as_str()?.to_owned();
        let items = (kind, call_id, is_comment);
        let id = item_id(answer, &mut seen, Kind { items })?;
        item.insert("id".to_owned(), id.into());
    }
    Some(items)
}

/// The id of the next item. `None` is an item of an unknown kind.
pub(super) fn item_id(answer: &str, seen: &mut Seen, kind: Kind) -> Option<String> {
    let (name, call, is_comment) = &kind.items;
    let start = match name.as_str() {
        "function_call" => "fc",
        "function_call_output" => "fco",
        "reasoning" => "rs",
        "message" => "msg",
        _ => return None,
    };
    let place = seen.get(&kind).copied().unwrap_or_default();
    let id = json_dumps_compact(&(answer, name, call, is_comment, place)).ok()?;
    let id = lower::encode_string(&Sha256::digest(id));
    seen.insert(kind, place + 1);
    Some(format!("{start}_{}", &id[..24]))
}
