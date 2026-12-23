//! The result of a turn, as the database saves it. It comes before the answer goes out.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value, json};

use super::input::{Input, read};
use crate::gateway::{
    busy::{Step, made, values},
    commands::step::refusal,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Dict, Object, Tuple, is_true},
    },
};

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_results:record_unexecuted_failure",
        |call, reply: Value, reason: Value, error: Value| async {
            let near = Live::argument(call, "reply");
            if let Some(captured) = captured(&near).await?
                && !captured.call::<bool>("__contains__", ["result"]).await?
            {
                let mut text = [&error, &reply].into_iter().find(|text| is_true(text));
                let failed = Value::from("The admitted turn failed.");
                let text = text.get_or_insert(&failed);
                let result = json!({
                    "final_response": "", "messages": [], "failed": true, "completed": false,
                    "error": made("builtins:str", &[text]),
                });
                captured.put("", "result", result).await?;
                if is_true(&reason) {
                    let result = captured.part_of("__getitem__", ["result"]).await?;
                    near.function::<Value>(
                        "agent.turn_failure_copy:stamp_failure",
                        (result, reason, false),
                    )
                    .await?;
                }
            }
            Ok(Object::argument("reply"))
        }
    ),
    flow!(
        "gateway.session_results:record_terminal_failure",
        |call| async {
            let result = Live::argument(call, "result");
            if let Some(captured) = captured(&result).await? {
                captured.put("", "terminal_result", &result).await?;
            }
            Ok(result)
        }
    )
    .keeps(&["result"]),
    flow!(
        "gateway.session_results:_redacted",
        |call, value: Value| async {
            // The name is no argument of the function, so it can be any one.
            redacted(&Live::name(call, REDACT), value).await
        }
    ),
    flow!(
        "gateway.session_results:retain_result",
        |call, epoch: Value, row: Dict, result: Value| async {
            let store = Live::argument(call, "store");
            let hide = "gateway.session_results:_redacted";
            let result: Value = store.function(hide, [result]).await?;
            let named = json!({
                "epoch": epoch, "admission_id": row.0.get("admission_id"),
                "generation": row.0.get("generation"), "outcome": "completed", "result": result,
            });
            let row = store.make_named("admissions.settle", (), named).await?;
            read(row.as_ref()).await
        }
    ),
    flow!(
        "gateway.session_results:prepare_result",
        |call, row: Dict, response: Value, outcome: Value| async {
            let result = Live::optional(call, "result");
            let near = Live::argument(call, "row");
            let items = prepare(&near, &row.0, response, outcome, result).await?;
            Ok(Tuple { items })
        }
    )
    .keeps(&["result"]),
    flow!(
        "gateway.session_results:finish_result",
        |call, row: Dict, response: Value, outcome: Value| async {
            let items = finish(call, &row.0, response, outcome).await?;
            Ok(Tuple { items })
        }
    )
    .keeps(&["result", "prepared"]),
    flow!(
        "gateway.session_results:admission_result",
        |call, admission_id: Value| async {
            let store = Live::optional(call, "persistence")
                .unwrap_or_else(|| Live::argument(call, "store"));
            let has_queue = "builtins:hasattr";
            if !store
                .function::<bool>(has_queue, (&store, "admissions"))
                .await?
            {
                return Err(HermesError::new(
                    "persistence.core.errors:StoreUnavailable",
                    "no storage interface handle for the admission result",
                ));
            }
            let named = json!({"admission_id": admission_id});
            match store
                .make_named("admissions.settled_result", (), named)
                .await?
            {
                Some(saved) => saved.child("result").await,
                None => Ok(None),
            }
        }
    ),
];

const REDACT: &str = "agent.redact:redact_sensitive_text";

/// The result of the turn that runs now.
async fn captured<'a>(near: &Live<'a>) -> Step<Option<Live<'a>>> {
    let result = near.other("gateway.session_results:execution_result");
    result.make("get", ()).await
}

/// A picture in a text. A change in it would break the picture.
static PICTURE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^data:[\w.+-]+/[\w.+-]+;base64,[A-Za-z0-9+/=\s]*$").ok());

fn is_picture(text: &str) -> bool {
    PICTURE
        .as_ref()
        .is_some_and(|picture| picture.is_match(text))
}

/// Hides the keys and passwords in all texts of a value. Python gets all texts with one call.
async fn redacted(redact: &Live<'_>, mut value: Value) -> Step<Value> {
    let mut texts = Vec::new();
    each_text(&mut value, &mut |text| texts.push(std::mem::take(text)));
    if texts.is_empty() {
        return Ok(value);
    }
    let all = [made("builtins:map", &(redact, &texts))];
    let texts: Vec<Value> = redact.function("builtins:list", all).await?;
    let mut texts = texts.into_iter();
    let mut others = Vec::new();
    each_text(&mut value, &mut |text| match texts.next() {
        Some(Value::String(new)) => *text = new,
        other => others.extend(other),
    });
    // The function of Hermes gives a text for each text.
    if others.is_empty() {
        Ok(value)
    } else {
        Err(HermesError::new(
            "builtins:TypeError",
            "a text became another value",
        ))
    }
}

/// Goes through the texts in dictionaries and lists. The names of a dictionary and other values stay.
fn each_text(value: &mut Value, work: &mut impl FnMut(&mut String)) {
    match value {
        Value::String(text) if !is_picture(text) => work(text),
        Value::Array(items) => {
            for item in items {
                each_text(item, work);
            }
        }
        Value::Object(content) => {
            if let Some(Value::Array(pairs)) = content.get_mut("$map") {
                for pair in pairs {
                    if let Some(value) = pair.get_mut(1) {
                        each_text(value, work);
                    }
                }
            } else if !content.keys().any(|name| name.starts_with('$')) {
                for value in content.values_mut() {
                    each_text(value, work);
                }
            }
        }
        _ => {}
    }
}

/// How the turn ended, and the short result for the database. The result of the caller gets the marks of its end.
async fn prepare(
    near: &Live<'_>,
    row: &Map<String, Value>,
    response: Value,
    mut outcome: Value,
    result: Option<Live<'_>>,
) -> Step<(Value, Value)> {
    let mut result = if let Some(result) = result {
        result
    } else {
        let response = if is_true(&response) {
            response
        } else {
            "".into()
        };
        let empty = json!({
            "result": {"final_response": response, "messages": []}, "usage": {},
        });
        near.other("builtins:dict").part_of("", [empty]).await?
    };
    let value = result.part_of("__getitem__", ["result"]).await?;
    let [is_interrupted, has_failed, error, silenced]: [Value; 4] =
        values(&value, &["interrupted", "failed", "error", "silenced"]).await?;
    if is_true(&is_interrupted) {
        outcome = "interrupted".into();
    } else if is_true(&has_failed) || is_true(&error) {
        outcome = "failed".into();
    }
    if outcome == "failed" || outcome == "interrupted" {
        value
            .call::<()>(
                "update",
                [json!({&shown(&outcome): true, "completed": false})],
            )
            .await?;
    }
    if silenced == Value::Bool(true) && outcome == "completed" {
        let dict = near.other("builtins:dict");
        let without_text = json!({"final_response": "", "pre_transform_response": null});
        let value = dict.part_of_named("", [value], without_text).await?;
        let with_it = json!({"result": value});
        result = dict.part_of_named("", [result], with_it).await?;
    }
    let input = Input::of(row).ok_or_else(|| refusal("invalid_params"))?;
    let text = json!({"user_message": input.payload.get("text")});
    // The short form comes first, so that only the texts of this turn go through the next step.
    let short: Value = near
        .other("session_rules.results:compact_result")
        .call_named("", [result], text)
        .await?;
    let hide = "gateway.session_results:_redacted";
    Ok((outcome, near.function(hide, [short]).await?))
}

fn shown(value: &Value) -> String {
    crate::gateway::delivery::objects::shown(value)
}

/// Saves the end of a turn. When it is saved already, the saved one counts.
async fn finish(
    call: &Call,
    row: &Map<String, Value>,
    response: Value,
    outcome: Value,
) -> Step<(Option<Map<String, Value>>, Value)> {
    let store = Live::argument(call, "store");
    let epoch: Value = call.get("epoch").unwrap_or_default();
    let named = json!({
        "epoch": epoch, "admission_id": row.get("admission_id"),
        "generation": row.get("generation"),
    });
    let current = store
        .part_of_named("admissions.settled_result", (), named.clone())
        .await?;
    if let Some(saved) = current.child("result").await? {
        let row = read(current.child("record").await?.as_ref()).await?;
        let result = saved.part_of("__getitem__", ["result"]).await?;
        let response: Value = result.call("get", ["final_response"]).await?;
        let response = if is_true(&response) {
            response
        } else {
            "".into()
        };
        return Ok((row, response));
    }
    let result = Live::optional(call, "result");
    let prepared = match Live::optional(call, "prepared") {
        Some(prepared) if prepared.is_true().await? => prepared,
        _ => {
            let prepare = store.other("gateway.session_results:prepare_result");
            prepare
                .part_of("", (row, &response, &outcome, &result))
                .await?
        }
    };
    let outcome: Value = prepared.value(0).await?;
    let stored = prepared.part_of("__getitem__", [1]).await?;
    let notice = "gateway.session_settlement_recovery:owner_stop_notice";
    let mut notice: Value = store.function(notice, (&result, &outcome, row)).await?;
    let mut details = Value::Null;
    if notice.is_null() {
        let refused = "gateway.session_settlement_recovery:gateway_refusal_boundary";
        let refused: Option<Tuple<(Value, Value)>> =
            store.function(refused, (&result, &outcome)).await?;
        if let Some(refused) = refused {
            (notice, details) = refused.items;
        }
    }
    let boundary = if notice.is_null() {
        None
    } else {
        let named = json!({
            "notice": notice, "replace_after": row.get("transcript_mark"),
            "display_metadata": details,
        });
        let class = store.other("persistence.authority.admissions:TurnBoundary");
        class.make_named("", (), named).await?
    };
    let mut named = named;
    for (name, value) in [
        ("outcome", outcome),
        ("result", json!(stored)),
        ("transfers", json!(Live::optional(call, "transfers"))),
        ("boundary", json!(boundary)),
    ] {
        named[name] = value;
    }
    let settled = store.make_named("admissions.settle", (), named).await?;
    let is_automation = row
        .get("payload")
        .and_then(|payload| payload.get("local_automation_v1"));
    if is_automation.is_some() {
        let result = stored.part_of("__getitem__", ["result"]).await?;
        let session: Value = result.call("get", ["session_id"]).await?;
        let session = Some(&session).filter(|session| is_true(session));
        let session = session.or_else(|| row.get("target_session_id"));
        store
            .function::<Value>(
                "gateway.reply_delivery:reconcile_local_replies",
                (&store, session),
            )
            .await?;
    }
    Ok((read(settled.as_ref()).await?, response))
}
