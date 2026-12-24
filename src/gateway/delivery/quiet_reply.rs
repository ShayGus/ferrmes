//! The end of a turn in a program that runs on this computer. When the agent decided to say nothing, its rows in the
//! saved chat stay hidden. Until that is clear, the store holds them back.

use serde_json::{Map, Value, json};

use super::{Result, caught, values::is_true};
use crate::gateway::rules::{
    Rule,
    live::Live,
    values::{Dict, Tuple, is_word},
};

const RESULT: &str = "final_response";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.reply_delivery:settle_local_reply_for_runner",
        &[],
        |call| async {
            let result = Live::argument(call, "result");
            let find = result.other("gateway.session_authorities:active_authority");
            let Some(owner) = find.make("", [result.given("runner")]).await? else {
                return Ok(());
            };
            let work = result.other("gateway.reply_delivery:settle_local_reply");
            let store = owner.part("persistence").await?;
            let threads = result.other("gateway.reply_delivery:asyncio.to_thread");
            threads
                .run("", (work, store, &result, result.given("silent")))
                .await?;
            let kept = result.other("gateway.session_results:execution_result");
            let Some(kept) = kept.make("get", ()).await? else {
                return Ok(());
            };
            if let Some(kept) = kept.make("get", ["result"]).await?
                && kept.is_one_of(&["builtins:dict"]).await?
            {
                let is_silent: Value = result.call("__getitem__", ["silenced"]).await?;
                kept.run("__setitem__", ("silenced", &is_silent)).await?;
                if is_true(&is_silent) {
                    empty(&kept).await?;
                }
            }
            Ok(())
        }
    ),
    plain!(
        "gateway.reply_delivery:managed_reply_kwargs",
        &[],
        |call, frame: Dict| {
            let text = frame.0.get("policy")?.get("request_json");
            let text = text.and_then(Value::as_str).filter(|text| !text.is_empty());
            let request: Value = serde_json::from_str(text.unwrap_or("{}")).ok()?;
            let kind = request
                .get("turn_v1")
                .and_then(|turn| turn.get("automation_kind"));
            match kind.filter(|kind| is_true(kind)) {
                Some(kind) => {
                    json!({"hold_silence_reply": true, "persist_user_display_kind": kind})
                }
                None => json!({}),
            }
        }
    ),
    flow!(
        "gateway.reply_delivery:settle_stale_local_reply",
        &[],
        |call| async {
            let result = Live::argument(call, "result");
            let args = (&result, result.given("kind"), result.given("expected"));
            let verdict = "gateway.reply_delivery:local_silence_verdict";
            let is_silent: Value = result.function(verdict, args).await?;
            settle(&result, &is_silent).await
        }
    ),
    flow!(
        "gateway.reply_delivery:settle_queued_local_reply",
        &[],
        |call, text: Value| async {
            let result = Live::argument(call, "result");
            let (is_silent, text) = queued(&result, text).await?;
            Ok(Tuple {
                items: (is_silent, text),
            })
        }
    ),
    flow!(
        "gateway.reply_delivery:local_silence_verdict",
        &[],
        |call, kind: Value, expected: Value, candidate: Option<Value>| async {
            let result = Live::argument(call, "result");
            let get = async |name: &str| result.call::<Value>("get", [name]).await;
            if let Value::Bool(is_silent) = get("silenced").await? {
                return Ok(is_silent);
            }
            let may_be = if let Some(may_be) = candidate {
                is_true(&may_be)
            } else {
                let allowed = result.other("gateway.response_filters:silence_allowed");
                allowed.says("", (kind, expected)).await?
            };
            if !may_be {
                return Ok(false);
            }
            for name in ["failed", "partial", "interrupted", "error"] {
                if is_true(&get(name).await?) {
                    return Ok(false);
                }
            }
            let text = Some(get(RESULT).await?).filter(is_true);
            let text = text.unwrap_or_else(|| "".into());
            let check = "gateway.response_filters:is_intentional_silence_agent_result";
            result.other(check).says("", (&result, text)).await
        }
    ),
    flow!(
        "gateway.reply_delivery:settle_managed_reply",
        &[],
        |call| async {
            let result = Live::argument(call, "result");
            let args = (&result, result.given("automation_kind"), ());
            let verdict = "gateway.reply_delivery:local_silence_verdict";
            let is_silent: bool = result.function(verdict, args).await?;
            let text = if is_silent {
                Value::from("")
            } else {
                let text: Value = result.call("get", [RESULT]).await?;
                without_mark(&result, text).await?
            };
            let settle = result.other("gateway.reply_delivery:settle_local_reply");
            let args = (result.given("store"), &result, is_silent);
            let session = json!({"session_id": result.given("session_id")});
            settle.run_named("", args, session).await?;
            result.run("__setitem__", (RESULT, &text)).await?;
            Ok(text)
        }
    ),
    flow!(
        "gateway.reply_delivery:settle_local_reply",
        &[],
        |call, silent: Value| async { show(&Live::argument(call, "result"), &silent).await }
    ),
    flow!(
        "gateway.reply_delivery:reconcile_local_replies",
        &[],
        |call| async {
            if caught(reconcile(&Live::argument(call, "store")).await)?.is_err() {
                tracing::warn!(
                    "Could not reconcile LOCAL reply visibility; keeping pending rows hidden"
                );
            }
            Ok(())
        }
    ),
];

/// Takes the text out of a result.
async fn empty(result: &Live<'_>) -> Result<()> {
    let nothing = json!({"final_response": "", "pre_transform_response": null});
    result.run_named("update", (), nothing).await
}

async fn settle(result: &Live<'_>, is_silent: &Value) -> Result<()> {
    let work = result.other("gateway.reply_delivery:settle_local_reply_for_runner");
    work.run("", (result.given("runner"), result, is_silent))
        .await
}

/// The text without the mark of the model for "say nothing" at its end.
async fn without_mark(any: &Live<'_>, text: Value) -> Result<Value> {
    let text = if is_true(&text) { text } else { "".into() };
    let work = "gateway.response_filters:strip_trailing_silence_marker";
    any.function(work, [text]).await
}

/// The end of a turn that has a next message waiting.
async fn queued(result: &Live<'_>, mut text: Value) -> Result<(Value, Value)> {
    let about = result.given("context");
    let kind = about.part("persist_user_display_kind").await;
    let kind = match kind {
        Ok(kind) => json!(kind),
        Err(_) => Value::Null,
    };
    let expected: Value = about.field("reply_expected").await?;
    let verdict = result.other("gateway.reply_delivery:local_silence_verdict");
    let candidate = json!({"candidate": result.given("candidate")});
    let is_silent: Value = verdict
        .call_named("", (result, &kind, &expected), candidate)
        .await?;
    let is_quiet = is_true(&is_silent);
    if !is_quiet && !is_true(&text) {
        let fill = result.other("gateway.run:_normalize_empty_agent_response");
        text = fill
            .call_named("", (result, ""), json!({"history_len": 0}))
            .await?;
    }
    settle(result, &is_silent).await?;
    let get = async |name: &str| result.call::<Value>("get", [name]).await;
    let is_held = is_true(&get("silence_turn_id").await?)
        && !is_quiet
        && !is_true(&get("response_previewed").await?);
    if is_held {
        let check = result.other("gateway.response_filters:is_intentional_silence_response");
        if !check.says("", [&text]).await? {
            // The program shows the text only when its next work begins.
            let work = "gateway.response_filters:strip_trailing_silence_marker";
            let held: Value = result.function(work, [&text]).await?;
            about.set("queued_held_reply", held).await?;
        }
    }
    let Some(first) = result.given("original").child("").await? else {
        return Ok((is_silent, text));
    };
    if first.is_one_of(&["builtins:dict"]).await? {
        first.run("__setitem__", ("silenced", &is_silent)).await?;
        if is_quiet {
            empty(&first).await?;
        } else {
            let source = about.part("source").await?;
            let args = (source, kind, expected, result);
            let runner = result.given("runner");
            if runner.says("_silence_allowed_for_source", args).await? {
                let work = "gateway.response_filters:strip_trailing_silence_marker";
                let old: Value = first.call("get", [RESULT]).await?;
                let new: Value = result.function(work, [old]).await?;
                first.run("__setitem__", (RESULT, new)).await?;
            }
        }
    }
    Ok((is_silent, text))
}

/// Shows or hides the held rows of a turn. If the store fails, the rows stay held and the answer goes on.
async fn show(result: &Live<'_>, is_silent: &Value) -> Result<()> {
    let is_silent = is_true(is_silent);
    let is_silent: Value = result.call("setdefault", ("silenced", is_silent)).await?;
    let is_quiet = is_true(&is_silent);
    if is_quiet {
        empty(result).await?;
    }
    let turn: Value = result.call("get", ["silence_turn_id"]).await?;
    if !turn.is_string() {
        return Ok(());
    }
    let store = result.given("store");
    let work = async {
        let mut session: Value = result.given("session_id").field("").await?;
        if !is_true(&session) {
            session = result.call("__getitem__", ["session_id"]).await?;
        }
        let mut is_done = false;
        for part in parts_of(&store, session).await? {
            let about = json!({"turn_id": turn, "hidden": is_silent});
            let change = "messages.settle_reply_visibility";
            let changed: Value = store.call_named(change, (part, ()), about).await?;
            is_done |= is_true(&changed);
        }
        Ok(is_done)
    };
    match caught(work.await)? {
        Ok(true) => {}
        Ok(false) => {
            tracing::warn!("LOCAL reply visibility not settled; leaving the hold pending");
            return Ok(());
        }
        Err(_) => {
            tracing::warn!("Could not settle LOCAL reply visibility; leaving the hold pending");
            return Ok(());
        }
    }
    let Some(rows) = result.make("get", ["messages"]).await? else {
        return Ok(());
    };
    for row in rows.items().await? {
        let about: Value = row.call("get", ["display_metadata"]).await?;
        let mut about = about.as_object().cloned().unwrap_or_default();
        if about.get("pending_silence_turn") != Some(&turn) {
            continue;
        }
        if !is_quiet {
            row.run("pop", ("display_kind", ())).await?;
        }
        about.shift_remove("pending_silence_turn");
        about.insert("settled_silence_turn".to_owned(), turn.clone());
        row.run("__setitem__", ("display_metadata", about)).await?;
    }
    Ok(())
}

/// The numbers of a chat. After a compression a chat goes on under a new number.
async fn parts_of(store: &Live<'_>, session: Value) -> Result<Vec<Value>> {
    let Some(parts) = store.make("lineage.lineage", [&session]).await? else {
        return Ok(vec![session]);
    };
    let parts: Vec<Value> = store.function("builtins:list", [parts]).await?;
    Ok(if parts.is_empty() {
        vec![session]
    } else {
        parts
    })
}

/// Shows or hides the rows that are still held although their turn ended, for example after a restart.
async fn reconcile(store: &Live<'_>) -> Result<()> {
    let session: Value = store.given("session_id").field("").await?;
    let mut owners: Vec<(Value, Value)> = Vec::new();
    for part in parts_of(store, session.clone()).await? {
        let held = store.part_of("messages.pending_reply_holds", [part]);
        let held: Vec<Tuple<(Value, Value)>> =
            store.function("builtins:list", [held.await?]).await?;
        for Tuple { items } in held {
            if !owners.contains(&items) {
                owners.push(items);
            }
        }
    }
    for (turn, admission) in owners {
        if !is_true(&admission) {
            continue;
        }
        let about = json!({ "admission_id": admission });
        let record = store.make_named("admissions.get", (), about.clone());
        let Some(record) = record.await? else {
            continue;
        };
        if !is_word(&record.field("status").await?, "terminal") {
            continue;
        }
        let saved = store.make_named("admissions.settled_result", (), about);
        let saved: Map<String, Value> = match saved.await? {
            Some(saved) => saved
                .known_field::<Dict>("result")
                .await?
                .map(|saved| saved.0),
            None => None,
        }
        .unwrap_or_default();
        let is_silenced = saved.get("result").and_then(|saved| saved.get("silenced"));
        let is_silent = is_word(&record.field("outcome").await?, "completed")
            && is_silenced == Some(&Value::Bool(true));
        let result = json!({"session_id": session, "silence_turn_id": turn});
        let settle = store.other("gateway.reply_delivery:settle_local_reply");
        settle.run("", (store, result, is_silent)).await?;
    }
    Ok(())
}
