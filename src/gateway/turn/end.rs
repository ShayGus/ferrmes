//! The end of a turn: which part of the answer the chat already has, and the end of the small tasks.

use serde_json::{Value, json};

use super::{
    run::cancelled,
    tools::{attributes, is_dict, or_log, or_nothing, quiet, some, tell, wait_for},
};
use crate::gateway::{
    access::ask::Done,
    busy,
    python::str_of,
    rules::{
        Rule,
        live::Live,
        values::{Object, Truth, Tuple, is_true},
    },
};

const ADAPTER: &str =
    "gateway.run_turn:GatewayTurnMixin._run_agent_bind_turn_wiring.<locals>.<lambda>";

pub(super) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_turn:GatewayTurnMixin._run_agent_stream_confirmed_final_delivery",
        |call| async {
            match Live::optional(call, "consumer") {
                Some(writer) => is_there(&writer, &Object::argument("final_text")).await,
                None => Ok(false),
            }
        }
    )
    .keeps(&["consumer", "final_text"]),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._run_agent_cleanup_turn_tasks",
        |call| async {
            let given = |name| Live::optional(call, name);
            let tasks = Tasks {
                small: [
                    given("progress_task"),
                    given("log_task"),
                    given("interrupt_monitor"),
                    given("_notify_task"),
                ],
                tracking: Live::argument(call, "tracking_task"),
                stream: given("stream_task"),
            };
            let [run, context] = ["self", "turn_ctx"].map(|name| Live::argument(call, name));
            tasks.end(&run, &context).await
        }
    )
    .keeps(&[
        "turn_ctx",
        "progress_task",
        "log_task",
        "interrupt_monitor",
        "_notify_task",
        "tracking_task",
        "stream_task",
    ]),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._run_agent_mark_streamed_delivery",
        |call| async {
            let Some(response) = Live::optional(call, "response") else {
                return Ok(());
            };
            let context = Live::argument(call, "turn_ctx");
            let writer = context.part("stream_consumer_holder").await?;
            let shown = Shown {
                run: Live::argument(call, "self"),
                writer: writer.item(0).await?,
                context,
                response,
            };
            Box::pin(shown.mark()).await
        }
    )
    .keeps(&["response", "turn_ctx"]),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._run_agent_bind_turn_wiring",
        |call| async {
            let [run, context, runner, source] = ["self", "turn_ctx", "turn_runner", "source"]
                .map(|name| Live::argument(call, name));
            let args = (
                &source,
                Object::argument("event_message_id"),
                Object::argument("_native_slack_task_cards"),
            );
            let threads = run.part_of("_run_agent_progress_threading", args).await?;
            let place = threads.item(2).await?;
            let known = json!({"self": run, "source": source});
            let adapter = run.callback(ADAPTER, known, &[]).await?;
            let events = run.made_by("asyncio:get_running_loop", ()).await?;
            for (name, value) in [
                ("_progress_metadata", threads.item(0).await?),
                ("_progress_reply_to", threads.item(1).await?),
                ("_loop_for_step", events),
                ("_hooks_ref", run.child("hooks").await?),
            ] {
                context.set(name, value).await?;
            }
            for name in [
                "_step_callback_sync",
                "_event_callback_sync",
                "_status_callback_sync",
            ] {
                context.set(name, runner.part(name).await?).await?;
            }
            tell(&context, "bind_status_adapter", [adapter]).await?;
            let chat = source.child("chat_id").await?;
            context.set("_status_chat_id", chat).await?;
            context.set("_status_thread_metadata", &place).await?;
            Ok(place)
        }
    )
    .keeps(&["turn_ctx", "turn_runner", "source"]),
    inner!(ADAPTER, |call| async {
        let source = Live::argument(call, "source");
        let find = "_delivery_adapter_for";
        Live::argument(call, "self").make(find, [source]).await
    }),
];

/// Whether the chat has the whole last answer. The adapter can say that it sent the answer, but the end of it can
/// still be missing.
async fn is_there(writer: &Live<'_>, text: &Object) -> Done<bool> {
    if writer.is_on("final_response_sent").await? {
        let mut is_other = false;
        if let Some(same) = writer.method("delivered_final_matches").await? {
            let same = quiet(same.call::<Value>("", [text]).await)?;
            is_other = same == Some(false.into());
        }
        return Ok(!is_other);
    }
    let Some(has) = writer.method("has_durably_delivered_text").await? else {
        return Ok(false);
    };
    Ok(quiet(has.says("", [text]).await)?.unwrap_or_default())
}

/// The small tasks of a turn.
struct Tasks<'a> {
    small: [Option<Live<'a>>; 4],
    tracking: Live<'a>,
    stream: Option<Live<'a>>,
}

impl Tasks<'_> {
    /// Ends all tasks and makes the chat free for the next message.
    async fn end(&self, run: &Live<'_>, context: &Live<'_>) -> Done<()> {
        for task in self.small.iter().flatten() {
            tell(task, "cancel", ()).await?;
        }
        if let Some(stream) = &self.stream {
            let writer = context.child("stream_consumer_holder").await?;
            let writer = match writer {
                Some(holder) if holder.is_true().await? => holder.item(0).await?,
                _ => None,
            };
            if writer.is_some() {
                tell(run, "_await_stream_task", [stream]).await?;
            } else {
                tell(stream, "cancel", ()).await?;
                cancelled(wait_for(stream).await)?;
            }
        }
        let voice = context.part("streaming_tts_consumer_holder").await?;
        if let Some(voice) = voice.item(0).await?
            && !voice.is_on("done").await?
        {
            tell(&voice, "abort", ["cleanup"]).await?;
            let named = json!({"timeout": 2.0});
            quiet(voice.call_named::<()>("wait_complete", (), named).await)?;
        }
        tell(&self.tracking, "cancel", ()).await?;
        let [key, generation] = attributes(context, ["session_key", "run_generation"]).await?;
        if is_true(&key) {
            // After `/stop` or `/new`, the chat belongs to another turn.
            let named = json!({"run_generation": generation});
            let release = "_release_running_agent_state";
            run.call_named::<()>(release, [key], named).await?;
        }
        if run.is_on("_draining").await? {
            tell(run, "_update_runtime_status", ["draining"]).await?;
        }
        let [progress, log, interrupt, life] = &self.small;
        let tracking = Some(&self.tracking);
        let all = [
            progress.as_ref(),
            log.as_ref(),
            interrupt.as_ref(),
            tracking,
            life.as_ref(),
        ];
        for task in all.into_iter().flatten() {
            let ended = cancelled(wait_for(task).await);
            or_log(ended, "background turn task failed during cleanup")?;
        }
        Ok(())
    }
}

/// An answer that the chat saw while the agent wrote it.
struct Shown<'a> {
    run: Live<'a>,
    context: Live<'a>,
    writer: Option<Live<'a>>,
    response: Live<'a>,
}

/// A change of the message in the chat, and the lines of the log about it.
struct Edit<'e> {
    text: Option<Live<'e>>,
    /// The text of the line, and its values.
    done: (&'e str, [Value; 2]),
    refused: &'e str,
    broken: &'e str,
}

impl<'a> Shown<'a> {
    /// Notes in the result that the chat has the whole answer. If the end of it is missing, the message in the chat
    /// gets it.
    async fn mark(&self) -> Done<()> {
        let (run, response) = (&self.run, &self.response);
        if !is_dict(response).await? || response.says("get", ["failed"]).await? {
            return Ok(());
        }
        // The person of such a turn sees only the result, and never the letters before it.
        let is_finite = "gateway.session_finite:finite_turn_required";
        if run.function::<Value>(is_finite, ()).await? == true {
            return Ok(());
        }
        let last = response.make("get", ["final_response"]).await?;
        let known: Tuple<(Value, Value, Value)> = Tuple {
            items: busy::values(
                response,
                &[
                    "final_response",
                    "response_previewed",
                    "response_transformed",
                ],
            )
            .await?,
        };
        let (text, was_shown, is_changed) = known.items;
        let (was_shown, is_changed) = (is_true(&was_shown), is_true(&is_changed));
        let is_empty = !is_true(&text) || text == "(empty)";
        let mut has_all = match &self.writer {
            Some(writer) => writer.is_on("final_content_delivered").await?,
            None => false,
        };
        let mut is_short = false;
        if has_all
            && !is_empty
            && let Some(writer) = &self.writer
            && let Some(same) = writer.method("delivered_final_matches").await?
        {
            let same = quiet(same.call::<Value>("", [&last]).await)?;
            is_short = same == Some(false.into());
            has_all = !is_short;
        }
        let confirm = "_run_agent_stream_confirmed_final_delivery";
        let named = json!({"previewed": was_shown});
        let own_text = last.as_ref().filter(|_| is_true(&text));
        let own_text = own_text.map_or_else(|| "".into(), |text| json!(text));
        let args = (&self.writer, own_text);
        let Truth(is_there) = run.call_named(confirm, args, named).await?;
        if is_empty {
            return Ok(());
        }
        let key: Value = self.context.field("session_key").await?;
        let key = some(&key).map_or_else(|| "?".to_owned(), str_of);
        let shown = [is_there, was_shown, has_all, is_changed].map(|is| str_of(&is.into()));
        let [is_there_text, was_shown_text, has_all_text, is_changed_text] = &shown;
        if !is_changed && (is_there || has_all) {
            tracing::info!(
                "Suppressing normal final send for session {key}: final delivery already confirmed \
                 (streamed={is_there_text} previewed={was_shown_text} content_delivered={has_all_text})."
            );
            let mut is_unsure = false;
            if let Some(writer) = &self.writer {
                let unsure: Option<Value> = writer.known_field("delivery_uncertain").await?;
                is_unsure = unsure == Some(true.into());
            }
            tell(response, "__setitem__", ("already_sent", true)).await?;
            let unsure = ("delivery_uncertain", is_unsure);
            return tell(response, "__setitem__", unsure).await;
        }
        let Some(writer) = &self.writer else {
            return Ok(());
        };
        if !is_changed && is_short {
            return self.complete(writer, last, &key).await;
        }
        if self.change(writer, last, is_changed, &key).await? {
            return Ok(());
        }
        let shows_letters: Option<Value> = writer.known_field("stream_deltas_enabled").await?;
        if shows_letters.is_none_or(|shows| is_true(&shows)) {
            let length = or_nothing(&text).chars().count();
            tracing::warn!(
                "Normal final-send NOT suppressed despite active stream consumer for session {key}: \
                 streamed={is_there_text} previewed={was_shown_text} content_delivered={has_all_text} \
                 transformed={is_changed_text} final_len={length} — possible duplicate send (see wecom ack-timeout \
                 RCA)."
            );
        }
        Ok(())
    }

    /// Changes the message in the chat into the last text: a plugin changed the text, or the end of it did not arrive.
    /// `false` means that Hermes has to send the answer.
    async fn change(
        &self,
        writer: &Live<'a>,
        last: Option<Live<'a>>,
        is_changed: bool,
        key: &str,
    ) -> Done<bool> {
        let message: Option<Value> = writer.known_field("message_id").await?;
        let message = message.unwrap_or_default();
        if is_changed {
            if !is_true(&message) {
                return Ok(true);
            }
            let edit = Edit {
                text: last,
                done: (
                    "Edited streamed message %s for session %s to include plugin-transformed content.",
                    [message, key.into()],
                ),
                refused: "Transformed-final edit failed for session %s (%s); sending transformed response via normal \
                          final send.",
                broken: "Failed to edit streamed message for session %s: %s",
            };
            return self.edit(writer, edit, key).await.map(|()| true);
        }
        let source = self.context.part("source").await?;
        let chat = source.known_field::<Value>("chat_id").await?;
        let chat = chat.unwrap_or_else(|| "".into());
        let owns = writer.other("gateway.run_turn_final_reconcile:owns_reconcilable_preview");
        if owns.says("", (writer, chat, &last)).await? {
            let edit = Edit {
                text: writer.make("_clean_for_display", [last]).await?,
                done: (
                    "Finished streamed preview %s in place for session %s (final not confirmed).",
                    [message, key.into()],
                ),
                refused: "Unconfirmed-final preview edit failed for session %s (%s); sending normally.",
                broken: "Unconfirmed-final preview edit failed for session %s: %s; sending normally.",
            };
            return self.edit(writer, edit, key).await.map(|()| true);
        }
        Ok(false)
    }

    /// The end of the answer is not in the chat yet.
    async fn complete(&self, writer: &Live<'a>, text: Option<Live<'a>>, key: &str) -> Done<()> {
        let message: Value = writer.field("message_id").await?;
        if writer.is_on("_turn_split_delivery").await? {
            // The id belongs only to the last part of the answer.
            tracing::info!(
                "Stale streamed finalize detected for session {key} on a multi-message split; skipping the in-place \
                 reconciliation edit and delivering the complete response via normal final send (#78541)."
            );
            return Ok(());
        }
        if !is_true(&message)
            || message == "__no_edit__"
            || writer.child("adapter").await?.is_none()
        {
            tracing::info!(
                "Stale streamed finalize detected for session {key} with no editable message; delivering complete \
                 response via normal final send (#71643)."
            );
            return Ok(());
        }
        let edit = Edit {
            text,
            done: (
                "Reconciled stale streamed finalize for session %s: edited message %s with the complete response \
                 (#71643).",
                [key.into(), message],
            ),
            refused: "Stale-finalize reconciliation edit failed for session %s (%s); sending complete response via \
                      normal final send.",
            broken: "Stale-finalize reconciliation edit failed for session %s: %s; sending complete response via \
                     normal final send.",
        };
        self.edit(writer, edit, key).await
    }

    async fn edit(&self, writer: &Live<'a>, edit: Edit<'_>, key: &str) -> Done<()> {
        let source = self.context.part("source").await?;
        let (line, [first, second]) = edit.done;
        let named = json!({
            "sk": key, "ok": Tuple { items: (line, first, second) }, "fail_result": edit.refused,
            "fail_exc": edit.broken,
        });
        let args = (writer, source, &self.response, edit.text);
        let change = self
            .run
            .other("gateway.run_turn_final_reconcile:edit_streamed_message");
        change.call_named::<()>("", args, named).await
    }
}
