//! Ends a live message that stopped in the middle: an edit gives it the whole answer. It is all of
//! `gateway/run_turn_final_reconcile.py` of Hermes.
//!
//! An app can refuse the last edits of a live message. A new message with the whole answer would then give most of the
//! text two times.

use serde_json::{Map, Value, json};

use super::{
    Result, caught,
    failures::{flood_wait, is_flood},
    objects::shown,
    python_text::len,
    values::{dictionary, is_true},
};
use crate::gateway::rules::{
    Call, Rule,
    live::Live,
    values::{AnyText, Tuple},
};

const LONGEST_WAIT: &str = ":_SEND_RETRY_INLINE_WAIT_CAP_SECS";
const MOST_WAITS: &str = ":_MAX_FLOOD_WAITS";
const SLACK: &str = ":_FLOOD_WAIT_SLACK_SECS";
/// The result when a newer turn has the chat now.
const REPLACED: &str = "gateway.run_turn_final_reconcile:TURN_REPLACED";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_turn_final_reconcile:_flood_wait",
        &[],
        |call| async { asked_wait(&Live::argument(call, "result")).await }
    ),
    flow!(
        "gateway.run_turn_final_reconcile:_edit_carries_whole",
        &[],
        |call, chat_id: Value, content: String| async {
            is_one_edit(&Live::argument(call, "adapter"), &chat_id, &content).await
        }
    ),
    flow!(
        "gateway.run_turn_final_reconcile:owns_reconcilable_preview",
        &[],
        |call, chat_id: Value, content: Option<String>| async {
            can_end(&Live::argument(call, "consumer"), &chat_id, content).await
        }
    ),
    flow!(
        "gateway.run_turn_final_reconcile:_accepts_metadata",
        &[],
        |call| async { takes_metadata(&Live::argument(call, "edit_message")).await }
    ),
    flow!(
        "gateway.run_turn_final_reconcile:edit_preview_to_final",
        &[LONGEST_WAIT, MOST_WAITS, SLACK],
        |call, chat_id: Value, message_id: Value, content: Value, metadata: Value| async {
            let edit = Edit {
                call,
                adapter: Live::argument(call, "adapter"),
                still_current: Live::argument(call, "still_current").child("").await?,
                chat: chat_id,
                message: message_id,
                metadata,
            };
            edit.run(content).await
        }
    ),
    flow!(
        "gateway.run_turn_final_reconcile:edit_streamed_message",
        &[LONGEST_WAIT, MOST_WAITS, SLACK],
        |call,
         content: Value,
         sk: Value,
         ok: Tuple<Vec<Value>>,
         fail_result: Value,
         fail_exc: Value| async {
            let error = match end_live_message(call, content).await? {
                End::Done => {
                    let Some((text, values)) = ok.items.split_first() else {
                        return Ok(());
                    };
                    tracing::info!("{}", line(call, text, values).await?);
                    return Ok(());
                }
                End::Replaced => return Ok(()),
                End::Refused(error) => line(call, &fail_result, &[sk, error]).await?,
                End::Broken(error) => line(call, &fail_exc, &[sk, error.into()]).await?,
            };
            tracing::warn!("{error}");
            Ok(())
        }
    ),
];

/// How long the app asked to wait. `None` for another kind of failure.
async fn asked_wait(result: &Live<'_>) -> Result<Option<f64>> {
    let AnyText(error) = result.known_field("error").await?.unwrap_or_default();
    if !is_flood(&error) {
        return Ok(None);
    }
    let wait: Option<Value> = result.known_field("retry_after").await?;
    let wait = wait.and_then(|wait| wait.as_f64());
    let wait = wait.filter(|wait| *wait > 0.0);
    Ok(Some(wait.unwrap_or_else(|| flood_wait(&error, 60.0))))
}

/// Whether one edit can show the whole text. Some apps cut a long edit and still say that all is well.
async fn is_one_edit(adapter: &Live<'_>, chat: &Value, content: &str) -> Result<bool> {
    let does_split: Option<Value> = adapter.known_field("SPLITS_OVERSIZED_FINAL_EDIT").await?;
    if does_split == Some(true.into()) {
        return Ok(true);
    }
    let (most, measure): (Value, _) = if adapter
        .is_one_of(&["gateway.platforms.base:BasePlatformAdapter"])
        .await?
    {
        let chat = json!([chat]);
        let most = adapter.call("max_message_length_for_chat", chat.clone());
        let size = adapter.part_of("message_len_fn_for_chat", chat);
        (most.await?, Some(size.await?))
    } else {
        let most = adapter.known_field("MAX_MESSAGE_LENGTH").await?;
        (most.unwrap_or_else(|| 4096.into()), None)
    };
    let Some(most) = most.as_i64() else {
        return Ok(false);
    };
    let mut texts = vec![content.to_owned()];
    if let Some(format) = adapter.method("format_message").await? {
        texts.push(format.call("", json!([content])).await?);
    }
    for text in texts {
        let size: i64 = match &measure {
            Some(measure) => measure.call("", json!([text])).await?,
            None => i64::try_from(len(&text)).unwrap_or(i64::MAX),
        };
        if size > most {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether one edit of the live message can show the whole answer, and no other message can have a part of it.
async fn can_end(consumer: &Live<'_>, chat: &Value, content: Option<String>) -> Result<bool> {
    let Some(consumer) = consumer.child("").await? else {
        return Ok(false);
    };
    let message: Option<Value> = consumer.known_field("message_id").await?;
    let is_message = message.is_some_and(|id| is_true(&id) && id != "__no_edit__");
    let Some(adapter) = consumer.child("adapter").await?.filter(|_| is_message) else {
        return Ok(false);
    };
    for problem in [
        "_turn_split_delivery",
        "_use_native_streaming",
        "_delivery_ambiguous",
        "delivery_uncertain",
        "_preview_uncertain",
        "_egress_declined",
    ] {
        if consumer.known_field::<Value>(problem).await? == Some(true.into()) {
            return Ok(false);
        }
    }
    let Some(content) = content else {
        return Ok(true);
    };
    let shown = match consumer.method("_clean_for_display").await? {
        Some(clean) => clean.call("", json!([content])).await?,
        None => content,
    };
    is_one_edit(&adapter, chat, &shown).await
}

/// Whether an adapter lets the caller give the topic of the chat for an edit.
pub(super) async fn takes_metadata(edit: &Live<'_>) -> Result<bool> {
    let inspect = edit.other("gateway.run_turn_final_reconcile:inspect");
    let signature = match inspect.part_of("signature", json!([edit])).await {
        Err(error) if error.is("builtins:TypeError") || error.is("builtins:ValueError") => {
            return Ok(false);
        }
        signature => signature?,
    };
    let parameters: Map<String, Value> = signature.field("parameters").await?;
    if parameters.contains_key("metadata") {
        return Ok(true);
    }
    let names = signature.part("parameters").await?;
    for name in parameters.keys() {
        let parameter = names.part_of("__getitem__", json!([name])).await?;
        // `**kwargs`
        if parameter.field::<i64>("kind.value").await? == 4 {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The last edit of a live message.
struct Edit<'a> {
    call: &'a Call,
    adapter: Live<'a>,
    still_current: Option<Live<'a>>,
    chat: Value,
    message: Value,
    metadata: Value,
}

impl<'a> Edit<'a> {
    async fn is_current(&self) -> Result<bool> {
        match &self.still_current {
            Some(is_current) => Ok(is_true(&is_current.call("", json!([])).await?)),
            None => Ok(true),
        }
    }

    /// The result of the adapter, or [`REPLACED`]. When the app refuses, the next try comes after the wait that the
    /// app asked for, if it is short.
    async fn run(&self, content: Value) -> Result<Option<Live<'a>>> {
        let replaced = || Ok(Some(Live::name(self.call, REPLACED)));
        let mut edit = json!({
            "chat_id": self.chat,
            "message_id": self.message,
            "content": content,
            "finalize": true,
        });
        let method = self.adapter.part("edit_message").await?;
        if is_true(&self.metadata) && takes_metadata(&method).await? {
            edit["metadata"] = self.metadata.clone();
        }
        if !self.is_current().await? {
            return replaced();
        }
        let send = || method.make_named("", json!([]), edit.clone());
        let mut result = send().await?;
        let most: usize = self.call.need(MOST_WAITS).unwrap_or_default();
        let longest: f64 = self.call.need(LONGEST_WAIT).unwrap_or_default();
        let slack: f64 = self.call.need(SLACK).unwrap_or_default();
        for _ in 0..most {
            let Some(refused) = &result else { break };
            if !is_failed(refused).await? {
                break;
            }
            let Some(wait) = asked_wait(refused).await?.filter(|wait| *wait <= longest) else {
                break;
            };
            let message = shown(&self.message);
            tracing::info!(
                "Streamed preview {message}: final edit flood-refused, retrying in {wait:.0}s"
            );
            let asyncio = Live::name(self.call, "gateway.run_turn_final_reconcile:asyncio");
            let _: Value = asyncio.call("sleep", [wait + slack]).await?;
            if !self.is_current().await? {
                tracing::info!(
                    "Streamed preview {message}: turn no longer current after the flood wait; not finishing it"
                );
                return replaced();
            }
            let raw: Option<Value> = refused.known_field("raw_response").await?;
            let raw = raw.as_ref().and_then(dictionary);
            let is_part = raw.and_then(|raw| raw.get("partial_overflow"));
            if is_part.is_some_and(is_true) {
                // The first part is in the chat, so only the rest goes out again.
                let named = json!({"reply_to": null, "metadata": self.metadata});
                let args = json!([self.chat, refused]);
                let rest = self.adapter.make_named("_resume_partial_send", args, named);
                let Some(rest) = rest.await? else { break };
                result = Some(rest);
            } else {
                result = send().await?;
            }
        }
        Ok(result)
    }
}

/// `not getattr(result, "success", True)`.
async fn is_failed(result: &Live<'_>) -> Result<bool> {
    let is_sent: Option<Value> = result.known_field("success").await?;
    Ok(is_sent.is_some_and(|is_sent| !is_true(&is_sent)))
}

/// How the last edit of a live message ended.
enum End {
    Done,
    /// The chat belongs to a newer turn.
    Replaced,
    /// The app refused it with this error.
    Refused(Value),
    Broken(String),
}

/// Ends the live message of a turn, and notes in `response` that the chat has the answer.
async fn end_live_message(call: &Call, content: Value) -> Result<End> {
    let consumer = Live::argument(call, "consumer");
    let edit = async {
        let metadata: Option<Value> = consumer.known_field("metadata").await?;
        let edit = Edit {
            call,
            adapter: consumer.part("adapter").await?,
            still_current: consumer.child("_run_still_current").await?,
            chat: Live::argument(call, "source").field("chat_id").await?,
            message: consumer.field("message_id").await?,
            metadata: metadata.unwrap_or_default(),
        };
        edit.run(content).await
    };
    let result = match caught(edit.await)? {
        Ok(result) => result,
        Err(error) => return Ok(End::Broken(error.text())),
    };
    if let Some(result) = &result {
        if result.same(&Live::name(call, REPLACED)).await? {
            return Ok(End::Replaced);
        }
        if is_failed(result).await? {
            let error: Option<Value> = result.known_field("error").await?;
            return Ok(End::Refused(error.unwrap_or_default()));
        }
    }
    let response = Live::argument(call, "response");
    let _: Value = response.call("__setitem__", ("already_sent", true)).await?;
    Ok(End::Done)
}

/// A line of the log. The caller gives the text with the places for the values, as `logging` of Python has it.
async fn line(call: &Call, text: &Value, values: &[Value]) -> Result<String> {
    let values = Tuple {
        items: values.to_vec(),
    };
    let write = Live::name(call, "operator:mod");
    write.call("", (text, values)).await
}
