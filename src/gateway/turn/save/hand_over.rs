//! The last steps of a turn: the answer goes to the chat, and the work that waited for the end starts.

use serde_json::{Value, json};

use super::super::tools::{or_log, or_nothing, quiet, sleep, some, spawn, tell};
use crate::gateway::{
    access::{
        ask::{Done, except, must},
        dictionary::Dictionary,
        steps::member,
    },
    busy::{NONE, values},
    python::{first_letters, str_of},
    rules::{
        Rule,
        live::Live,
        values::{Object, Truth, is_true},
    },
};

const PROGRAMS: &str = "terminal_backends.process_registry:process_registry";
const PLACE: &str = "gateway.platforms.helpers:typing_metadata_for_turn";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_turn_persistence:GatewayTurnPersistenceMixin._hmwa_post_turn_hooks",
        |call, response: Value| async {
            let run = Live::argument(call, "self");
            let result = Live::argument(call, "agent_result");
            let about = Live::argument(call, "hook_ctx").part_of("copy", ()).await?;
            let model: Value = result.call("get", ("model", "")).await?;
            let provider: Value = result.call("get", ("provider", "")).await?;
            let more = json!({
                "response": first_letters(&or_nothing(&response), 500),
                "model": model,
                "provider": provider,
            });
            tell(&about, "update", [more]).await?;
            run.make("hooks.emit", ("agent:end", about)).await?;
            if let Err(error) = except(watch_programs(&run).await)? {
                tracing::error!("Process watcher setup error: {}", error.text());
            }
            let queue = Object::name(&format!("{PROGRAMS}.completion_queue"));
            let drained = run.make("_drain_watch_notifications", [queue]).await;
            if let Err(error) = except(drained)? {
                tracing::debug!("Watch queue drain error: {}", error.text());
            }
            Ok(())
        }
    )
    .keeps(&["agent_result", "hook_ctx"]),
    turn!(
        "gateway.run_turn_persistence:GatewayTurnPersistenceMixin._usage_window_chat_wording",
        |call, response: Value| async {
            let result = Live::argument(call, "agent_result");
            let [is_full, time]: [Value; 2] =
                values(&result, &["usage_window_message", "failure_resets_at"]).await?;
            if !is_true(&is_full) || !is_true(&response) {
                return Ok(response);
            }
            let words = "agent.plan_limits:chat_refusal_wording";
            result.function(words, (response, time)).await
        }
    ),
    turn!(
        "gateway.run_turn_persistence:GatewayTurnPersistenceMixin._deliver_turn_response_then_limit_offer",
        |call, intentional_silence: Truth| async {
            let run = Live::argument(call, "self");
            let result = Live::argument(call, "agent_result");
            let source = Live::argument(call, "source");
            let args = [
                "event",
                "source",
                "session_entry",
                "session_key",
                "run_generation",
                "agent_result",
                "agent_messages",
                "response",
                "footer_line",
                "intentional_silence",
            ];
            let args = args.map(Object::argument);
            let sent: Value = run.call("_hmwa_deliver_turn_response", args).await?;
            let is_there = is_true(&sent) || result.says("get", ["already_sent"]).await?;
            if is_there && !intentional_silence.0 {
                tell(&run, "_note_bot_reply", [&source]).await?;
            }
            tell(&run, "_hold_bot_chain_after_failure", (&source, &result)).await?;
            let limit: Value = result.call("get", ["usage_limit"]).await?;
            if Dictionary::of(&limit).is_some() {
                let named = json!({
                    "session_key": Object::argument("session_key"),
                    "generation": Object::argument("run_generation"),
                });
                let args = (Object::argument("event"), limit);
                run.make_named("_schedule_usage_limit_offer", args, named)
                    .await?;
            }
            Ok(sent)
        }
    ),
    turn!(
        "gateway.run_turn_persistence:GatewayTurnPersistenceMixin._ledger_uncertain_streamed_final",
        |call| async {
            let Some(adapter) = Live::optional(call, "adapter") else {
                return Ok(false);
            };
            let Some(note) = adapter.method("ledger_attempted_final").await? else {
                return Ok(false);
            };
            let args = ["event", "session_key", "response"].map(Object::argument);
            let error = "Timed out: the streamed send may not have landed";
            let saved: Value = note.call_named("", args, json!({"error": error})).await?;
            Ok(saved == true)
        }
    ),
    turn!(
        "gateway.run_turn_persistence:GatewayTurnPersistenceMixin._hmwa_stop_typing_for_turn",
        |call| async {
            let run = Live::argument(call, "self");
            let source = Live::argument(call, "source");
            quiet(stop_typing(&run, &source).await).map(drop)
        }
    ),
    turn!(
        "gateway.run_turn_persistence:GatewayTurnPersistenceMixin._hmwa_pause_typing_after_silence",
        |call| async {
            let run = Live::argument(call, "self");
            let [source, event] = ["source", "event"].map(|name| Live::argument(call, name));
            let adapter = run.make("_delivery_adapter_for", [&source]).await?;
            let Some(adapter) = adapter else {
                return Ok(());
            };
            let Some(paused) = adapter.child("_typing_paused").await? else {
                return Ok(());
            };
            let in_turn: Option<Value> = event.known_field("_turn_marker_handoff").await?;
            if in_turn != Some(true.into()) || !paused.is_one_of(&["builtins:set"]).await? {
                return Ok(());
            }
            let chat: Value = source.field("chat_id").await?;
            let own = Object::argument("event.source");
            let place = place_of(&run, &adapter, &chat, own).await?;
            let key = "gateway.platforms.helpers:typing_pause_key";
            let key: Value = run.function(key, (chat, place)).await?;
            tell(&paused, "add", [key]).await
        }
    ),
    turn!(
        "gateway.run_turn_persistence:GatewayTurnPersistenceMixin._hmwa_deliver_turn_response",
        |call, response: Value, _footer_line: Value, _intentional_silence: Truth| async {
            let given = |name| Live::argument(call, name);
            let run = given("self");
            let is_muted = run.other("gateway.run_turn_persistence:diagnostic_wake_muted");
            if is_muted.says("", [given("event")]).await? {
                return Ok(None);
            }
            let source = given("source");
            let adapter = run.make("_delivery_adapter_for", [&source]).await?;
            let last = Last {
                run,
                event: given("event"),
                result: given("agent_result"),
                source,
                adapter,
                footer: _footer_line,
                is_silent: _intentional_silence.0,
            };
            Box::pin(last.hand_over(response)).await
        }
    ),
    turn!(
        "gateway.run_turn_persistence:GatewayTurnPersistenceMixin._hmwa_discard_stale_result",
        |call, _quick_key: Value, run_generation: Value| async {
            tracing::info!(
                "Discarding stale agent result for {} — generation {} is no longer current",
                some(&_quick_key).map_or_else(|| "?".to_owned(), str_of),
                str_of(&run_generation)
            );
            let run = Live::argument(call, "self");
            let source = Object::argument("source");
            let adapter = run.make("_delivery_adapter_for", [source]).await?;
            let args = (adapter, _quick_key, run_generation);
            run.make("_pop_post_delivery_callback", args)
                .await
                .map(drop)
        }
    ),
];

/// The agent can start a program that works on after the turn. Each one gets a task that looks at it.
async fn watch_programs(run: &Live<'_>) -> Done<()> {
    let programs = run.other(PROGRAMS);
    let waiting = programs.part("pending_watchers").await?;
    programs.set("pending_watchers", NONE).await?;
    for (index, program) in waiting.items().await?.iter().enumerate() {
        spawn(run, "_run_process_watcher", [program]).await?;
        if index % 100 == 99 {
            sleep(run, 0).await?;
        }
    }
    Ok(())
}

/// The thread and the workspace of the message, for a chat app that needs them to show that somebody types.
async fn place_of<'a>(
    run: &Live<'a>,
    adapter: &Live<'a>,
    chat: &Value,
    source: Object,
) -> Done<Option<Live<'a>>> {
    let event = Object::argument("event");
    let anchor = run.make("_reply_anchor_for_event", [&event]).await?;
    let thread = run.make("_event_thread_metadata", (event, source)).await?;
    run.made_by(PLACE, (adapter, chat, anchor, thread)).await
}

async fn stop_typing(run: &Live<'_>, source: &Live<'_>) -> Done<()> {
    let adapter = run.make("_delivery_adapter_for", [source]).await?;
    let Some(adapter) = adapter else {
        return Ok(());
    };
    if !adapter.is_true().await? {
        return Ok(());
    }
    let class = must(run.made_by("builtins:type", [&adapter]).await?)?;
    let chat: Value = source.field("chat_id").await?;
    let stop = "_stop_typing_with_metadata";
    if class.method(stop).await?.is_some() {
        let place = place_of(run, &adapter, &chat, Object::argument("source")).await?;
        return tell(&adapter, stop, (chat, place)).await;
    }
    if class.method("stop_typing").await?.is_some() {
        tell(&adapter, "stop_typing", [chat]).await?;
    }
    Ok(())
}

/// The last step of a turn.
struct Last<'a> {
    run: Live<'a>,
    event: Live<'a>,
    source: Live<'a>,
    result: Live<'a>,
    adapter: Option<Live<'a>>,
    /// The small line with facts below the answer.
    footer: Value,
    is_silent: bool,
}

impl Last<'_> {
    /// Gives the text that the adapter has to send. `None` means that the chat has it.
    async fn hand_over(&self, text: Value) -> Done<Option<Value>> {
        let (run, event) = (&self.run, &self.event);
        let mut text = text;
        if self.is_silent {
            let session: Value = run.given("session_entry").field("session_id").await?;
            tracing::info!(
                "Suppressing intentional silence marker for session {}",
                str_of(&session)
            );
            text = "".into();
        }
        let keys = [
            "already_sent",
            "failed",
            "media_already_delivered",
            "delivery_uncertain",
            "interrupted",
        ];
        let facts: Vec<Value> = values(&self.result, &keys).await?;
        let facts: Vec<bool> = facts.iter().map(is_true).collect();
        let [was_sent, has_failed, has_files, is_unsure, was_stopped] = facts[..] else {
            return Ok(Some(text));
        };
        let is_spoken = self.is_spoken(&text, was_stopped).await?;
        if !is_spoken && !self.was_heard().await? {
            let messages = Object::argument("agent_messages");
            let args = (event, &text, messages);
            let named = json!({"already_sent": was_sent});
            let wants_voice = "_should_send_voice_reply";
            let wants_voice: Value = run.call_named(wants_voice, args, named).await?;
            if is_true(&wants_voice) {
                run.make("_send_voice_reply", (event, &text)).await?;
            }
        }
        // The text of an error is new for the person, also when the letters before it went out.
        if !was_sent || has_failed {
            return Ok(Some(text));
        }
        let adapter = match &self.adapter {
            Some(adapter) if adapter.is_true().await? => Some(adapter),
            _ => None,
        };
        if let Some(adapter) = adapter {
            self.complete(adapter, &text, has_files, is_unsure).await?;
        }
        // `/loop` and `/goal` read the answer here.
        let kept = event.set("_streamed_final_response", or_nothing(&text));
        quiet(kept.await)?;
        Ok(None)
    }

    /// The person saw the letters. The files, the last line and a note about a send that is not sure still go out.
    async fn complete(
        &self,
        adapter: &Live<'_>,
        text: &Value,
        has_files: bool,
        is_unsure: bool,
    ) -> Done<()> {
        let (run, event) = (&self.run, &self.event);
        let has_footer = is_true(&self.footer) && !self.is_silent;
        let has_text = is_true(text);
        let mut is_there = false;
        if has_text && !has_files {
            let place = run
                .make("_event_thread_metadata", (event, &self.source))
                .await?;
            let mark = "gateway.run_turn_persistence:_mark_notify_metadata";
            let place = run.made_by(mark, [place]).await?;
            let nothing = Value::from("");
            let footer = if self.is_silent {
                &nothing
            } else {
                &self.footer
            };
            let named = json!({"footer_line": footer, "thread_metadata": place});
            let files = "_deliver_media_from_response";
            let sent: Value = run.call_named(files, (text, event, adapter), named).await?;
            is_there = is_true(&sent);
        }
        if has_text && is_unsure {
            let key = Object::argument("session_key");
            let args = (event, key, text, adapter);
            run.make("_ledger_uncertain_streamed_final", args).await?;
        }
        if has_footer && !is_there {
            let sent = self.send_footer(adapter).await;
            if let Err(error) = except(sent)? {
                tracing::debug!("trailing footer send failed: {}", error.text());
            }
        }
        Ok(())
    }

    async fn send_footer(&self, adapter: &Live<'_>) -> Done<()> {
        let place = (&self.event, &self.source);
        let place = self.run.make("_event_thread_metadata", place).await?;
        let chat: Value = self.source.field("chat_id").await?;
        let named = json!({"metadata": place});
        let sent = adapter.make_named("send", (chat, &self.footer), named);
        sent.await.map(drop)
    }

    /// In a phone call with a voice model, that model says the answer in its own words.
    async fn is_spoken(&self, text: &Value, was_stopped: bool) -> Done<bool> {
        let (run, event) = (&self.run, &self.event);
        let find = "_voice_realtime_controller_for_event";
        let Some(voice) = run.make(find, [event]).await? else {
            return Ok(false);
        };
        let question: Value = event.field("text").await?;
        let named = json!({"interrupted": was_stopped});
        let said = voice.call_named::<Value>("on_turn_complete", (question, text), named);
        let said = or_log(said.await, "realtime consult completion failed")?;
        if !said.is_some_and(|said| is_true(&said)) {
            return Ok(false);
        }
        event.set("voice_reply_consumed", true).await?;
        if run.says("_voice_discord_text_mirror", [voice]).await? {
            event.set("voice_text_mirror", true).await?;
        }
        let shows_text: Value = event.field("voice_text_mirror").await?;
        tracing::info!(
            "[{}] consult reply handed to the realtime voice model ({} chars, text mirror {})",
            member(&self.source, "platform").await?,
            or_nothing(text).chars().count(),
            str_of(&shows_text)
        );
        Ok(true)
    }

    /// Whether the person heard the answer while the agent wrote it.
    async fn was_heard(&self) -> Done<bool> {
        let Some(adapter) = &self.adapter else {
            return Ok(false);
        };
        let done = "_streaming_tts_turn_completed";
        if adapter.child(done).await?.is_none() {
            return Ok(false);
        }
        let args = ["session_key", "run_generation"].map(Object::argument);
        adapter.says(done, args).await
    }
}
