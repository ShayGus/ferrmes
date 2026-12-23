//! The answer that a person sees while the agent writes it.

use serde_json::{Value, json};

use super::super::tools::{attributes, is_dict, or_nothing, sleep, tell};
use crate::gateway::{
    access::ask::{Done, except, is_a},
    busy::{NONE, partial, values},
    python::strip,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        values::{Object, Tuple, is_true, is_word},
    },
};

const FINITE: &str = "gateway.run_turn_runner:_finite_viewer_turn";
const LETTERS: &str =
    "gateway.run_turn_runner:TurnRunner._setup_stream_consumer.<locals>.stream_delta_cb";
const SEAL: &str =
    "gateway.run_turn_runner:TurnRunner._setup_stream_consumer.<locals>.seal_streamed_reply";
const REMARK: &str =
    "gateway.run_turn_runner:TurnRunner._setup_stream_consumer.<locals>.interim_assistant_cb";

/// What the functions below know. They are parts of one turn.
const KNOWN: &[&str] = &["self", "context", "writer", "voice", "sinks", "segment"];

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_turn_runner:run_turn_stream_consumer",
        |call, task_id: Value| async {
            let holder = Live::argument(call, "stream_consumer_holder");
            // The agent makes the writer in its own thread.
            for _ in 0..200 {
                let Some(writer) = holder.item(0).await? else {
                    sleep(&holder, 0.05).await?;
                    continue;
                };
                let task = holder.other("gateway.run_turn_runner:bind_terminal_task");
                return task.within("", [task_id], tell(&writer, "run", ())).await;
            }
            Ok(())
        }
    )
    .keeps(&["stream_consumer_holder"]),
    turn!(
        "gateway.run_turn_runner:_finite_viewer_turn",
        |call| async {
            let is_finite = Live::name(call, "gateway.session_finite:finite_turn_required");
            Ok(is_finite.call::<Value>("", ()).await? == true)
        }
    ),
    turn!(
        "gateway.run_turn_runner:TurnRunner._setup_stream_consumer",
        |call, platform_key: Value| async {
            let run = Live::argument(call, "self");
            let context = run.given("self._ctx");
            let [is_muted, is_quiet] = attributes(
                &context,
                ["mute_notification_reply", "voice_consult_silent"],
            )
            .await?;
            if is_true(&is_muted) || is_true(&is_quiet) {
                let items = (None, None, None, false);
                return Ok(Tuple { items });
            }
            Box::pin(Setup { run, context }.make(platform_key)).await
        }
    ),
    inner!(SEAL, |call| async { Part::of(call).seal().await }).keeps(KNOWN),
    inner!(LETTERS, |call, text: Value, is_local: bool| async {
        Part::of(call).letters(&text, is_local).await
    })
    .keeps(KNOWN),
    inner!(REMARK, |call,
                    text: Value,
                    already_streamed: Value,
                    is_local: bool| async {
        let is_shown = is_true(&already_streamed);
        Part::of(call).remark(&text, is_shown, is_local).await
    })
    .keeps(KNOWN),
    turn!(
        "gateway.run_turn_runner:TurnRunner._close_native_stream_boundary",
        |call, reason: String, placeholder: Value, reopen: Value| async {
            let run = Live::argument(call, "self");
            let Some(writer) = run.make("_stream_consumer", ()).await? else {
                return Ok(true);
            };
            if !writer.is_on("_use_native_streaming").await? {
                return Ok(true);
            }
            let named = json!({"reason": reason, "reopen": reopen});
            let mut stop = None;
            let closed = close(&writer, placeholder, named, &mut stop).await;
            match except(closed)? {
                Ok(is_closed) => {
                    if !is_closed {
                        tracing::warn!(
                            "{reason} boundary failed to close stream properly — prompt may still appear in \
                             typing bubble"
                        );
                    }
                    Ok(is_closed)
                }
                Err(error) => {
                    if let Some(stop) = stop {
                        stop.put("", "cancelled", true).await?;
                    }
                    tracing::warn!("{reason} boundary timed out or failed: {}", error.text());
                    Ok(false)
                }
            }
        }
    ),
    turn!(
        "gateway.run_turn_runner:TurnRunner._finish_stream_consumer",
        |call| async {
            let result = Live::optional(call, "result");
            let writer = Live::optional(call, "stream_consumer");
            finish(
                &Live::argument(call, "self"),
                result.as_ref(),
                writer.as_ref(),
            )
            .await
        }
    ),
];

/// Ends the message that the app writes now, so that a question comes below it. `stop` gets the thing that says that
/// nobody waits any more.
async fn close<'a>(
    writer: &Live<'a>,
    placeholder: Value,
    named: Value,
    stop: &mut Option<Live<'a>>,
) -> Done<bool> {
    let end = "close_for_approval_prompt";
    let Some(mut end) = writer.make_named(end, [placeholder], named).await? else {
        return Ok(true);
    };
    if end.is_one_of(&["builtins:tuple"]).await? {
        *stop = end.item(1).await?;
        let Some(work) = end.item(0).await? else {
            return Ok(true);
        };
        end = work;
    }
    if end.child("result").await?.is_none() {
        return Ok(true);
    }
    let named = json!({"timeout": 10});
    Ok(is_true(&end.call_named("result", (), named).await?))
}

/// Gives the last text to the writer. A turn that did not end well keeps the text that the person has.
async fn finish(run: &Live<'_>, result: Option<&Live<'_>>, writer: Option<&Live<'_>>) -> Done<()> {
    let dictionary = match result {
        Some(result) if is_dict(result).await? => Some(result),
        _ => None,
    };
    let mut last = Value::Null;
    if let Some(result) = dictionary {
        last = result.call("get", ["final_response"]).await?;
        if last.is_string() {
            let length = run.function::<usize>("builtins:len", [Object::argument("agent_history")]);
            let named = json!({"history_offset": length.await?});
            let messages = result.make("get", ("messages", NONE)).await?;
            let repair = "gateway.run_turn_runner:repair_explicit_computer_use_media_paths";
            let repair = run.other(repair);
            last = repair.call_named("", (last, messages), named).await?;
            result.put("", "final_response", &last).await?;
        }
    }
    let context = run.given("self._ctx");
    context.put("result_holder", 0, result).await?;
    let Some(writer) = writer else {
        return Ok(());
    };
    let is_text = last
        .as_str()
        .is_some_and(|text| !strip(text).is_empty() && text != "(empty)");
    let is_good = match dictionary {
        Some(result) if is_text => {
            let [is_failed, is_stopped, is_complete]: [Value; 3] =
                values(result, &["failed", "interrupted", "completed"]).await?;
            !is_true(&is_failed) && !is_true(&is_stopped) && is_complete != false
        }
        _ => false,
    };
    if !is_good {
        return tell(writer, "finish", ()).await;
    }
    match writer.call::<()>("finish", [last]).await {
        // An older writer takes no text.
        Err(error) if is_a(writer, &error, &["builtins:TypeError"]).await? => {
            tell(writer, "finish", ()).await
        }
        done => done,
    }
}

type Ways<'a> = Tuple<(Option<Live<'a>>, Option<Live<'a>>, Option<Live<'a>>, bool)>;

/// The start of a turn: who gets the letters, and who gets the remarks between two tools.
struct Setup<'a> {
    run: Live<'a>,
    context: Live<'a>,
}

impl<'a> Setup<'a> {
    async fn make(&self, platform_key: Value) -> Done<Ways<'a>> {
        let (run, context) = (&self.run, &self.context);
        let voice = context.part("streaming_tts_consumer_holder").await?;
        let voice = voice.item(0).await?;
        let [runner, source, settings] = ["_runner", "_ctx.source", "_ctx.user_config"]
            .map(|path| Object::argument(&format!("self.{path}")));
        let find = "gateway.run_config_loaders:streaming_config_for_source";
        let plan = run.other(find).part_of("", (&runner, &source)).await?;
        let args = (settings, platform_key, "streaming");
        let own: Value = context.call("resolve_display_setting", args).await?;
        // A plugin changes the answer before the person may see it, so nothing goes out early.
        let is_held = run
            .other("gateway.run_turn_runner:stream_held")
            .says("", ())
            .await?;
        let gateway = run.given("self._runner");
        let shows_thoughts = match gateway.method("_show_reasoning_for_source").await? {
            Some(shows) => shows.says("", [&source]).await?,
            None => false,
        };
        let [is_heartbeat, has_remarks] = attributes(
            context,
            ["scheduled_heartbeat", "interim_assistant_messages_enabled"],
        )
        .await?;
        let is_free = !is_held && !is_true(&is_heartbeat);
        let wants_letters = is_free && !shows_thoughts && plan.says("enabled_for", [own]).await?;
        let wants_remarks =
            is_true(&has_remarks) && is_free && !run.other(FINITE).says("", ()).await?;
        let mut writer = None;
        if wants_letters || wants_remarks {
            match except(
                self.writer(&plan, wants_letters, wants_remarks, &mut writer)
                    .await,
            )? {
                Ok(()) => {}
                Err(error) => tracing::debug!("Could not set up stream consumer: {}", error.text()),
            }
        }
        let mut sinks = Vec::new();
        if let Some(writer) = &writer
            && writer.is_on("stream_deltas_enabled").await?
        {
            sinks.push(json!(writer));
        }
        sinks.extend(voice.as_ref().map(|voice| json!(voice)));
        let has_sinks = !sinks.is_empty();
        let platform: Option<Value> = context.known_field("source.platform").await?;
        let is_local = platform.is_some_and(|platform| is_word(&platform, "local"));
        // Whether the person saw letters since the last end of a part. The functions share it.
        let segment = run.made_by("builtins:list", [[false]]).await?;
        let known = json!({
            "self": run,
            "context": context,
            "writer": &writer,
            "voice": voice,
            "sinks": sinks,
            "segment": segment,
            "is_local": is_local,
            "already_streamed": false,
        });
        if is_local {
            let seal = run.callback(SEAL, known.clone(), &[]).await?;
            context.set("seal_streamed_reply", seal).await?;
        }
        let mut letters = None;
        if has_sinks || run.child("_approval_owner").await?.is_some() {
            letters = run.callback(LETTERS, known.clone(), &["text"]).await?;
        }
        let remark = run.callback(REMARK, known, &["text"]).await?;
        Ok(Tuple {
            items: (writer, letters, remark, wants_remarks),
        })
    }

    /// The writer of the chat. `made` has it also when a later step fails.
    async fn writer(
        &self,
        plan: &Live<'a>,
        wants_letters: bool,
        wants_remarks: bool,
        made: &mut Option<Live<'a>>,
    ) -> Done<()> {
        let context = &self.context;
        let class = self
            .run
            .other("gateway.stream_consumer:GatewayStreamConsumer");
        let runner = self.run.given("self._runner");
        let source = context.part("source").await?;
        let Some(adapter) = runner.make("_delivery_adapter_for", [&source]).await? else {
            return Ok(());
        };
        if !adapter.is_true().await? {
            return Ok(());
        }
        let can_edit: Option<Value> = adapter.known_field("SUPPORTS_MESSAGE_EDITING").await?;
        let can_write = can_edit.is_none_or(|can| is_true(&can))
            || adapter.is_on("SUPPORTS_NATIVE_STREAMING").await?;
        let named = json!({"on_missing_cursor": if wants_remarks { "fallback" } else { "raise" }});
        let args = (&source, plan, &adapter);
        let build = "_build_stream_consumer_config";
        let parts = runner.part_of_named(build, args, named).await?;
        let on_new_message = match context.child("progress_queue").await? {
            Some(queue) => {
                let reset = Tuple {
                    items: ["__reset__"],
                };
                let args = (queue.part("put").await?, reset);
                Some(partial(context, args, json!({})).await?)
            }
            None => None,
        };
        let named = json!({
            "adapter": adapter,
            "chat_id": source.child("chat_id").await?,
            "config": parts.item(0).await?,
            "metadata": context.child("_status_thread_metadata").await?,
            "on_new_message": on_new_message,
            "on_before_finalize": parts.item(1).await?,
            "initial_reply_to_id": context.child("event_message_id").await?,
            "run_still_current": context.child("_run_still_current").await?,
        });
        let writer = class.part_of_named("", (), named).await?;
        *made = Some(writer.clone());
        context.put("stream_consumer_holder", 0, &writer).await?;
        // A writer that gets only remarks never sees the letters of the last answer.
        writer
            .set("stream_deltas_enabled", wants_letters && can_write)
            .await
    }
}

/// A function that the agent calls while it writes.
struct Part<'a> {
    run: Live<'a>,
    context: Live<'a>,
    segment: Live<'a>,
    voice: Option<Live<'a>>,
    writer: Option<Live<'a>>,
    sinks: Live<'a>,
}

impl<'a> Part<'a> {
    fn of(call: &'a Call) -> Self {
        Self {
            run: Live::argument(call, "self"),
            context: Live::argument(call, "context"),
            segment: Live::argument(call, "segment"),
            voice: Live::optional(call, "voice"),
            writer: Live::optional(call, "writer"),
            sinks: Live::argument(call, "sinks"),
        }
    }

    /// Whether the turn still has the chat.
    async fn is_current(&self) -> Done<bool> {
        self.context.says("_run_still_current", ()).await
    }

    async fn publish(&self, event: &str, content: Value) -> Done<bool> {
        self.run.says("_publish_execution", (event, content)).await
    }

    async fn has_letters(&self) -> Done<bool> {
        self.segment.value(0).await
    }

    async fn note(&self, has_letters: bool) -> Done<()> {
        self.segment.put("", 0, has_letters).await
    }

    /// The next message will have the end of this answer, so the text that the person saw ends here.
    async fn seal(&self) -> Done<()> {
        let has_letters = self.has_letters().await?;
        let held: Value = self.context.field("queued_held_reply").await?;
        if !(has_letters || is_true(&held)) || !self.is_current().await? {
            return Ok(());
        }
        let text = if has_letters { "".into() } else { held };
        let content = json!({"text": text, "already_streamed": has_letters});
        self.publish("message.interim", content).await?;
        self.note(false).await?;
        self.context.set("queued_held_reply", "").await
    }

    /// Some new letters. `None` means that a tool comes next.
    async fn letters(&self, text: &Value, is_local: bool) -> Done<()> {
        if !self.is_current().await? {
            return Ok(());
        }
        let mut is_seen = self.sinks.is_true().await?;
        let content = json!({"text": text});
        if !text.is_null() {
            is_seen |= self.publish("message.delta", content).await?;
            if is_true(text) {
                self.note(true).await?;
            }
        } else if is_local && self.has_letters().await? {
            self.note(false).await?;
            self.publish("message.delta", content).await?;
        }
        for sink in self.sinks.items().await? {
            tell(&sink, "on_delta", [text]).await?;
        }
        if !text.is_null() && (!is_seen || self.run.other(FINITE).says("", ()).await?) {
            // The agent must know that nobody saw these letters.
            let nobody = "gateway.run_turn_runner:_NoStreamConsumer";
            return Err(HermesError::new(nobody, ""));
        }
        Ok(())
    }

    /// A remark of the agent between two tools. `is_shown` says that its letters went out before.
    async fn remark(&self, text: &Value, is_shown: bool, is_local: bool) -> Done<()> {
        if !self.is_current().await? {
            return Ok(());
        }
        let has_text = !strip(&or_nothing(text)).is_empty();
        if is_local && has_text {
            let content = json!({"text": text, "already_streamed": is_shown});
            let is_seen = self.publish("message.interim", content).await?;
            self.note(false).await?;
            self.speak(text, is_shown).await?;
            if !is_shown && !is_seen {
                return Ok(());
            }
        } else {
            self.speak(text, is_shown).await?;
        }
        if let Some(writer) = &self.writer {
            if is_shown && (is_local || writer.is_on("stream_deltas_enabled").await?) {
                return tell(writer, "on_segment_break", ()).await;
            }
            return tell(writer, "on_commentary", [text]).await;
        }
        if !is_shown && has_text && self.context.is_on("_status_adapter").await? {
            let place = Object::argument("context._status_thread_metadata");
            let line = "interim_assistant_callback scheduling error";
            return tell(&self.run, "_send_status_text", (text, place, line)).await;
        }
        Ok(())
    }

    /// The voice says the letters that it has, and then the remark.
    async fn speak(&self, text: &Value, is_shown: bool) -> Done<()> {
        let Some(voice) = &self.voice else {
            return Ok(());
        };
        tell(voice, "on_delta", [Value::Null]).await?;
        if !is_shown {
            tell(voice, "on_delta", [text]).await?;
            tell(voice, "on_delta", [Value::Null]).await?;
        }
        Ok(())
    }
}
