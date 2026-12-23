//! A message that a chat app sends a second time. It must be the same message of the queue, and not a new one.

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::{TEXT_PART, files_in, object, own, payload_of, text_of};
use crate::gateway::{
    busy::Step,
    python::{is_true, json_dumps_compact, sorted},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Plain, is_word},
    },
};

/// The history of a thread. The app gets it again after a restart, and it can be different then.
const ARRIVAL_FIELD: &str = "channel_context";

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!("gateway.session_ingress_media:ingress_fingerprint", |call, payload: Plain| async {
        let payload = payload.0.as_object().cloned().unwrap_or_default();
        let near = Live::argument(call, "payload");
        fingerprint(&near, &payload, Live::optional(call, "raw")).await
    })
    .keeps(&["raw"]),
    plain!(
        "gateway.session_ingress_media:_committed_arrival_context",
        &[],
        |call, payload: Plain, retained: Plain| {
            let kept = with_first_arrival(payload.0.as_object()?, retained.0.as_object()?);
            Some(Plain(Value::Object(kept?)))
        }
    ),
    flow!("gateway.session_ingress_media:reconcile_native_retry", |call, payload: Plain| async {
        let payload = payload.0.as_object().cloned().unwrap_or_default();
        let store = Live::argument(call, "store");
        let named = json!({
            "principal_id": store.given("principal_id"), "session_id": store.given("session_id"),
            "request_id": store.given("request_id"),
        });
        let row = store.make_named("admissions.find", (), named).await?;
        let raw = Live::optional(call, "raw");
        reconcile(&store, row, payload, raw).await.map(|payload| Plain(Value::Object(payload)))
    })
    .keeps(&["raw"]),
];

/// `json.dumps(value, sort_keys=True, separators=(",", ":"))`.
fn text(value: Value) -> Step<String> {
    let failed =
        |error: serde_json::Error| HermesError::new("builtins:ValueError", error.to_string());
    json_dumps_compact(&sorted(value)).map_err(failed)
}

/// The check sum of a message as it came. A file counts by its bytes, because each copy has another name.
async fn fingerprint(
    near: &Live<'_>,
    payload: &Map<String, Value>,
    raw: Option<Live<'_>>,
) -> Step<String> {
    let mut payload = payload.clone();
    if let Some(own_part) = payload.get_mut(TEXT_PART).and_then(Value::as_object_mut) {
        own_part.shift_remove("ingress_sha256");
        if let Some(Value::Array(files)) = own_part.get_mut("media") {
            for file in files {
                *file = json!([file["sha256"], file["size"]]);
            }
        }
    }
    let mut all = text(Value::Object(payload))?;
    if let Some(raw) = raw {
        // The body of the provider can have any object of Python.
        let named = json!({
            "sort_keys": true, "separators": {"$tuple": [",", ":"]}, "default": raw.other("builtins:repr"),
        });
        let raw: String = own(near, "json.dumps")
            .call_named("", [&raw], named)
            .await?;
        all = format!(r#"{{"payload":{all},"raw_message":{raw}}}"#);
    }
    Ok(base16ct::lower::encode_string(&Sha256::digest(all)))
}

/// The new copy of a message with the parts of the first copy that can change without a change of the message.
fn with_first_arrival(
    payload: &Map<String, Value>,
    first: &Map<String, Value>,
) -> Option<Map<String, Value>> {
    let empty = Map::new();
    let first = object(first, TEXT_PART)?;
    let mut new = object(payload, TEXT_PART)?.clone();
    let mut event = object(&new, "event").cloned().unwrap_or_default();
    event.shift_remove(ARRIVAL_FIELD);
    if let Some(text) = object(first, "event").and_then(|event| event.get(ARRIVAL_FIELD)) {
        event.insert(ARRIVAL_FIELD.to_owned(), text.clone());
    }
    new.insert("event".to_owned(), Value::Object(event));
    // Slack gives the shown name of the sender again after each start. It does not say who the sender is.
    let old = object(first, "source").unwrap_or(&empty);
    let place = object(&new, "source").unwrap_or(&empty);
    let is_slack =
        |place: &Map<String, Value>| place.get("platform").is_some_and(|app| app == "slack");
    let person = place.get("user_id").filter(|person| is_true(person));
    let is_sealed = object(&new, "provenance").is_some_and(|from| from.contains_key("relay"));
    if is_slack(place)
        && is_slack(old)
        && person.is_some()
        && person == old.get("user_id")
        && !is_sealed
    {
        let mut place = place.clone();
        place.shift_remove("user_name");
        if let Some(name) = old.get("user_name") {
            place.insert("user_name".to_owned(), name.clone());
        }
        new.insert("source".to_owned(), Value::Object(place));
    }
    let mut payload = payload.clone();
    payload.insert(TEXT_PART.to_owned(), Value::Object(new));
    Some(payload)
}

/// The part of the row for a message, or the part of the first copy when it is the same message.
async fn reconcile(
    store: &Live<'_>,
    row: Option<Live<'_>>,
    mut payload: Map<String, Value>,
    raw: Option<Live<'_>>,
) -> Step<Map<String, Value>> {
    let fresh = files_in(&payload, TEXT_PART).to_vec();
    let first = match &row {
        Some(row) => payload_of(row).await?,
        None => Map::new(),
    };
    if let Some(old) = object(&first, TEXT_PART) {
        if let Some(time) = old.get("timestamp")
            && let Some(new) = payload.get_mut(TEXT_PART).and_then(Value::as_object_mut)
        {
            new.insert("timestamp".to_owned(), time.clone());
        }
        if let Some(changed) = with_first_arrival(&payload, &first) {
            payload = changed;
        }
    }
    let known = object(&first, TEXT_PART).and_then(|old| old.get("ingress_sha256"));
    let is_same = match known.filter(|known| !known.is_null()) {
        Some(known) => *known == fingerprint(store, &payload, raw).await?,
        None => false,
    };
    let resolved = if is_same {
        first
    } else {
        let old = files_in(&first, TEXT_PART);
        let bytes = |files: &[Value]| -> Vec<Value> {
            files
                .iter()
                .map(|file| json!([file["sha256"], file["size"]]))
                .collect()
        };
        if fresh.is_empty() || old.is_empty() || bytes(old) != bytes(&fresh) {
            return Ok(payload);
        }
        if let Some(new) = payload.get_mut(TEXT_PART).and_then(Value::as_object_mut) {
            new.insert("media".to_owned(), json!(old));
        }
        payload
    };
    let kept = files_in(&resolved, TEXT_PART);
    if let Some(row) = &row
        && !kept.is_empty()
        && !is_word(&row.field("status").await?, "terminal")
    {
        // The turn of this row did not end, so it still needs the files.
        own(store, "restore_native_media")
            .call::<Value>("", [kept])
            .await?;
    }
    let is_kept = |file: &Value| {
        kept.iter()
            .any(|kept| text_of(kept, "path") == text_of(file, "path"))
    };
    let lost: Vec<_> = fresh.into_iter().filter(|file| !is_kept(file)).collect();
    if !lost.is_empty() {
        // Nobody uses the new copy of the files.
        let items: Vec<_> = lost
            .iter()
            .filter_map(|file| text_of(file, "path"))
            .collect();
        let paths = json!({"$set": items});
        own(store, "drop_capture_lease")
            .call::<Value>("", [paths])
            .await?;
        let named = json!({"retain_history": false});
        own(store, "release_unheld_media")
            .call_named::<Value>("", (store, lost), named)
            .await?;
    }
    Ok(resolved)
}
