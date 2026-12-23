//! The small messages of a turn, such as "I read a file", go away when the answer is in the chat. It is all of
//! `gateway/run_turn_bubble_cleanup.py` of Hermes. And the marks of the app for a message that waited, such as an eye:
//! all of `gateway/run_turn_followup_ack.py` of Hermes.

use serde_json::{Value, json};

use super::{
    Result, caught,
    objects::shown,
    values::{dictionary, is_true},
};
use crate::gateway::rules::{
    Call, Rule,
    live::Live,
    values::{Object, Tuple},
};

const TIMEOUT: &str = "gateway.run_turn_bubble_cleanup:DELETE_TIMEOUT_SECONDS";
const CLEAN: &str =
    "gateway.run_turn_bubble_cleanup:register_bubble_cleanup.<locals>._cleanup_temp_bubbles";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_turn_bubble_cleanup:settle_turn_senders",
        &[TIMEOUT],
        |call| async {
            let tasks = Live::argument(call, "tasks");
            let mut senders = Vec::new();
            for index in 0..tasks.length().await? {
                senders.extend(tasks.item(index).await?);
            }
            if senders.is_empty() {
                return Ok(());
            }
            for sender in &senders {
                sender.call::<Value>("cancel", ()).await?;
            }
            let wait = Live::name(call, "gateway.run_turn_bubble_cleanup:asyncio");
            let timeout: Value = call.need(TIMEOUT).unwrap_or_default();
            let timeout = json!({"timeout": timeout});
            let _: Value = wait.call_named("wait", [&senders], timeout).await?;
            for sender in senders {
                if !sender.call::<bool>("done", ()).await? {
                    sender.call::<Value>("cancel", ()).await?;
                } else if !sender.call::<bool>("cancelled", ()).await?
                    && sender.make("exception", ()).await?.is_some()
                {
                    tracing::debug!("Bubble sender failed at handoff");
                }
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.run_turn_bubble_cleanup:register_bubble_cleanup",
        &[],
        |call, response: Value| async {
            let turn = Live::argument(call, "turn_ctx");
            let field = async |name: &str| turn.field::<Value>(name).await;
            let is_ok = dictionary(&response)
                .is_some_and(|response| !response.get("failed").is_some_and(is_true));
            let ids: Option<Vec<Value>> = turn.field("_cleanup_msg_ids").await?;
            let ids = ids.unwrap_or_default();
            let session = field("session_key").await?;
            let does_clean = is_true(&field("_cleanup_progress").await?);
            let adapter = turn.child("_cleanup_adapter").await?;
            let (Some(adapter), true) = (adapter, is_ok && does_clean && !ids.is_empty()) else {
                return Ok(());
            };
            let register = adapter.child("register_post_delivery_callback").await?;
            let (Some(register), true) = (register, is_true(&session)) else {
                return Ok(());
            };
            let known = json!({
                "adapter": adapter,
                "ids": ids,
                "chat_id": field("source.chat_id").await?,
                "session_key": session,
            });
            let clean = adapter.callback(CLEAN, known, &[]).await?;
            let named = json!({"generation": field("run_generation").await?});
            let args = json!([session, clean]);
            register
                .call_named::<Value>("", args, named)
                .await
                .map(drop)
        }
    ),
    flow!(
        CLEAN,
        &[TIMEOUT],
        |call, ids: Vec<Value>, chat_id: Value, session_key: String| async {
            let failed = delete(call, &chat_id, &ids).await?;
            if failed > 0 {
                let all = ids.len();
                tracing::info!(
                    "Temp bubble cleanup for session {session_key}: {failed} of {all} deletes failed"
                );
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.run_turn_followup_ack:_followup_processing_hooks_apply",
        &[],
        |call| async { shows_marks(call).await }
    ),
    flow!(
        "gateway.run_turn_followup_ack:_followup_cancel_outcome",
        &[],
        |call| async {
            let member = |name: &str| {
                let class = "gateway.platforms.base:ProcessingOutcome";
                Ok(Object::name(&format!("{class}.{name}")))
            };
            let adapter = Live::argument(call, "adapter").child("").await?;
            let expected = match adapter {
                Some(adapter) => adapter.child("_expected_cancelled_tasks").await?,
                None => None,
            };
            let Some(expected) = expected else {
                return member("FAILURE");
            };
            let asyncio = Live::name(call, "gateway.run_turn_followup_ack:asyncio");
            let task = match asyncio.make("current_task", json!([])).await {
                Err(error) if error.is("builtins:RuntimeError") => None,
                task => task?,
            };
            let Some(task) = task else {
                return member("FAILURE");
            };
            match expected.call::<bool>("__contains__", json!([task])).await {
                Ok(true) => member("CANCELLED"),
                Ok(false) => member("FAILURE"),
                Err(error) if error.is("builtins:TypeError") => member("FAILURE"),
                Err(error) => Err(error),
            }
        }
    ),
    flow!(
        "gateway.run_turn_followup_ack:_run_followup_processing_hook",
        &[],
        |call, hook_name: Value, args: Tuple<Vec<Value>>| async {
            mark(call, hook_name, args.items).await
        }
    ),
    flow!(
        "gateway.run_turn_followup_ack:_close_superseded_followup",
        &[],
        |call| async {
            let cancelled = Object::name("gateway.platforms.base:ProcessingOutcome.CANCELLED");
            let args = vec![json!(cancelled)];
            mark(call, "on_processing_complete".into(), args).await?;
            Ok(Object::argument("result"))
        }
    ),
];

/// Deletes the small messages at the same time. Returns how many stay in the chat.
async fn delete(call: &Call, chat: &Value, ids: &[Value]) -> Result<usize> {
    let timeout: f64 = call.need(TIMEOUT).unwrap_or_default();
    let adapter = Live::argument(call, "adapter");
    let asyncio = Live::name(call, "gateway.run_turn_bubble_cleanup:asyncio");
    let mut failed = 0;
    let mut fail = |id: &Value| {
        failed += 1;
        tracing::debug!("Temp bubble delete failed for {}", shown(id));
    };
    let mut deletes = Vec::new();
    for id in ids {
        let delete = async {
            let delete = adapter.later("delete_message", (chat, id)).await?;
            asyncio.later("wait_for", (delete, timeout)).await
        };
        match caught(delete.await)? {
            Ok(delete) => deletes.push((id, delete)),
            Err(_) => fail(id),
        }
    }
    if deletes.is_empty() {
        return Ok(failed);
    }
    let (ids, deletes): (Vec<_>, Vec<_>) = deletes.into_iter().unzip();
    let named = json!({"return_exceptions": true});
    let results: Vec<Value> = asyncio.call_named("gather", deletes, named).await?;
    for (id, result) in ids.into_iter().zip(results) {
        // An error has its arguments.
        if result == false || result.get("args").is_some() {
            fail(id);
        }
    }
    Ok(failed)
}

/// Whether the adapter shows that the gateway works on this message. A message that Hermes made itself has no number.
async fn shows_marks(call: &Call) -> Result<bool> {
    let adapter = Live::argument(call, "adapter").child("").await?;
    let event = Live::argument(call, "event").child("").await?;
    let (Some(adapter), Some(event)) = (adapter, event) else {
        return Ok(false);
    };
    let mut is_from_person = false;
    for name in ["message_id", "raw_message"] {
        let value: Option<Value> = event.known_field(name).await?;
        is_from_person |= value.is_some_and(|value| is_true(&value));
    }
    if !is_from_person {
        return Ok(false);
    }
    let base = "gateway.run_turn_followup_ack:BasePlatformAdapter";
    let base = Live::name(call, base).part("on_processing_start").await?;
    match adapter.child("__class__.on_processing_start").await? {
        Some(start) => Ok(!start.same(&base).await?),
        None => Ok(false),
    }
}

async fn mark(call: &Call, hook: Value, args: Vec<Value>) -> Result<()> {
    if !shows_marks(call).await? {
        return Ok(());
    }
    let adapter = Live::argument(call, "adapter");
    if let Some(run) = adapter.method("_run_processing_hook").await? {
        let mut all = vec![hook, json!(Live::argument(call, "event"))];
        all.extend(args);
        run.call::<Value>("", all).await?;
    }
    Ok(())
}
