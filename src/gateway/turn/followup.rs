//! The messages that came while the agent worked. The last part of a turn takes them, and the next turn answers them.

use serde_json::{Value, json};

use super::tools::{CANCELLED, attributes, is_dict, or_nothing, quiet, some, tell};
use crate::gateway::{
    access::{
        ask::{Done, except, must},
        dictionary::{Dictionary, field},
        steps::member,
    },
    busy,
    python::{first_letters, str_of},
    rules::{
        Rule,
        live::Live,
        values::{Object, Truth, Tuple, is_true},
    },
};

const PLACEHOLDER: &str = "gateway.run:_build_media_placeholder";
const HOOK: &str = "gateway.run_turn_followup_ack:_run_followup_processing_hook";

pub(super) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_turn:GatewayTurnMixin._run_agent_drain_pending",
        |call, session_key: Value| async {
            let waiting = Waiting {
                run: Live::argument(call, "self"),
                source: Live::argument(call, "source"),
                result: Live::optional(call, "result"),
                adapter: Live::optional(call, "adapter"),
                key: session_key,
            };
            let items = Box::pin(waiting.next()).await?;
            Ok(Tuple { items })
        }
    ),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._run_agent_deliver_first_response",
        |call| async {
            let first = First {
                run: Live::argument(call, "self"),
                context: Live::argument(call, "turn_ctx"),
                adapter: Live::optional(call, "adapter"),
                result: Live::optional(call, "result"),
            };
            let stream = Live::optional(call, "stream_task");
            let response = Live::optional(call, "response");
            Box::pin(first.deliver(response, stream.as_ref())).await
        }
    )
    .keeps(FIRST_KEPT),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._run_agent_queued_followup",
        |call, pending: Value| async {
            let context = Live::argument(call, "turn_ctx");
            let last = Last {
                run: Live::argument(call, "self"),
                source: context.part("source").await?,
                key: context.field("session_key").await?,
                id: context.field("session_id").await?,
                generation: context.field("run_generation").await?,
                context,
                adapter: Live::optional(call, "adapter"),
                event: Live::optional(call, "pending_event"),
                result: Live::argument(call, "result"),
                text: pending,
            };
            Box::pin(last.follow()).await
        }
    )
    .keeps(FIRST_KEPT),
];

const FIRST_KEPT: &[&str] = &[
    "turn_ctx",
    "adapter",
    "pending_event",
    "response",
    "result",
    "stream_task",
];

/// The messages that wait for the end of a turn.
struct Waiting<'a> {
    run: Live<'a>,
    source: Live<'a>,
    result: Option<Live<'a>>,
    adapter: Option<Live<'a>>,
    key: Value,
}

/// The next message, and its text.
type Next<'a> = (Option<Live<'a>>, Value);

impl<'a> Waiting<'a> {
    fn shown_key(&self) -> String {
        some(&self.key).map_or_else(|| "?".to_owned(), str_of)
    }

    async fn next(&self) -> Done<Next<'a>> {
        const NOTHING: Next<'static> = (None, Value::Null);
        let run = &self.run;
        let generation = Object::argument("run_generation");
        let owns_queue = run
            .part_of("_run_still_current_fn", (&self.key, generation))
            .await?;
        // After `/stop` or `/new`, the queue belongs to the next conversation.
        if !owns_queue.says("", ()).await? {
            return Ok(NOTHING);
        }
        let has_result = match &self.result {
            Some(result) => result.is_true().await?,
            None => false,
        };
        let place = match (&self.result, &self.adapter) {
            (Some(result), Some(adapter)) if has_result && is_true(&self.key) => {
                Some((result, adapter))
            }
            _ => None,
        };
        let (mut event, mut text) = NOTHING;
        if let Some((result, adapter)) = place {
            let take = "gateway.run:_dequeue_pending_event";
            event = run.made_by(take, (adapter, &self.key)).await?;
            let args = (result, adapter, &self.source, &self.key, &event);
            if run.says("_defer_past_failed_settlement", args).await? {
                return Ok(NOTHING);
            }
            // More messages can wait behind this one, and they keep their order.
            let args = (&self.key, adapter, event);
            event = run.make("_promote_queued_event", args).await?;
            text = self.text(result, adapter, event.as_ref()).await?;
            if !owns_queue.says("", ()).await? {
                return Ok(NOTHING);
            }
        }
        let args = (
            &self.result,
            &self.adapter,
            &self.source,
            &self.key,
            event,
            text,
        );
        let merge = "_merge_leftover_steer";
        let next = run.part_of(merge, args).await?;
        let args = (
            &self.result,
            next.item(0).await?,
            next.value::<Value>(1).await?,
        );
        let next = run.part_of("_discard_pending_command", args).await?;
        let (event, text) = (next.item(0).await?, next.value::<Value>(1).await?);
        if !run.is_on("_draining").await? {
            return Ok((event, text));
        }
        let mut was_first = false;
        if let Some(event) = &event {
            let was: Option<Value> = event.known_field("_admitted_before_drain").await?;
            was_first = was == Some(true.into());
        }
        if was_first {
            return Ok((event, text));
        }
        // The gateway stops now. It answers only the messages that it took before.
        if event.is_some() || is_true(&text) {
            let (key, what) = (
                self.shown_key(),
                run.call("_status_action_label", ()).await?,
            );
            let what = str_of(&what);
            tracing::info!("Discarding pending follow-up for session {key} during gateway {what}");
        }
        let Some((_, adapter)) = place else {
            return Ok(NOTHING);
        };
        let take = "_take_wake_admitted_before_drain";
        let Some(event) = run.make(take, (&self.key, adapter)).await? else {
            return Ok(NOTHING);
        };
        let text = self.own_text(&event).await?;
        Ok((Some(event), text))
    }

    /// The text of a message, or a short word for a message with only a picture or a file.
    async fn own_text(&self, event: &Live<'_>) -> Done<Value> {
        let text: Value = event.field("text").await?;
        if is_true(&text) {
            return Ok(text);
        }
        self.run.function(PLACEHOLDER, [event]).await
    }

    async fn text(
        &self,
        result: &Live<'_>,
        adapter: &Live<'_>,
        event: Option<&Live<'_>>,
    ) -> Done<Value> {
        let run = &self.run;
        let Some(event) = event else {
            let known: Tuple<(Value, Value)> = Tuple {
                items: busy::values(result, &["interrupted", "interrupt_message"]).await?,
            };
            let (was_stopped, message) = known.items;
            if !is_true(&was_stopped) || !is_true(&message) {
                return Ok(Value::Null);
            }
            let is_command = run.other("gateway.run:_is_control_interrupt_message");
            if is_command.says("", [&message]).await? {
                let (key, message) = (self.shown_key(), str_of(&message));
                tracing::info!("Ignoring control interrupt message for session {key}: {message}");
                return Ok(Value::Null);
            }
            // The queue in the database can have this message already.
            let has_own = run.other("gateway.session_ingress:executing_admission");
            let has_own = has_own.says("get", ()).await?;
            return Ok(if has_own { Value::Null } else { message });
        };
        let has_voice = run.says("_pending_event_audio_paths", [event]).await?;
        let text = if has_voice {
            let text = or_nothing(&event.field("text").await?);
            let thread: Value = self.source.field("thread_id").await?;
            let place = some(&thread).map(|thread| json!({"thread_id": thread}));
            let named = json!({"log_context": "Voice-drain", "metadata": place});
            let args = (event, adapter, &self.source, text);
            let read = "_transcribe_and_echo_pending_voice";
            let read: Tuple<(Value, Value)> = run.call_named(read, args, named).await?;
            let text = read.items.0;
            if is_true(&text) {
                text
            } else {
                run.function(PLACEHOLDER, [event]).await?
            }
        } else {
            self.own_text(event).await?
        };
        if is_true(&text) {
            let start = str_of(&text);
            let start = first_letters(&start, 40);
            tracing::debug!("Processing queued message after agent completion: '{start}...'");
        }
        Ok(text)
    }
}

/// The first answer, when another message waits behind it.
struct First<'a> {
    run: Live<'a>,
    context: Live<'a>,
    adapter: Option<Live<'a>>,
    result: Option<Live<'a>>,
}

impl<'a> First<'a> {
    /// Gives the first answer to the chat, if it is not there yet.
    async fn deliver(&self, response: Option<Live<'a>>, stream: Option<&Live<'_>>) -> Done<()> {
        let (run, context) = (&self.run, &self.context);
        let fields = ["mute_notification_reply", "session_key"];
        let [is_muted, key] = attributes(context, fields).await?;
        if is_true(&is_muted) {
            return Ok(());
        }
        let shown_key = some(&key).map_or_else(|| "?".to_owned(), str_of);
        let writer = context.part("stream_consumer_holder").await?;
        let writer = writer.item(0).await?;
        if writer.is_some()
            && let Some(stream) = stream
            && let Err(error) = except(run.call::<()>("_await_stream_task", [stream]).await)?
        {
            let error = error.text();
            tracing::debug!("Stream consumer wait before queued message failed: {error}");
        }
        let own = match response {
            Some(response) if is_dict(&response).await? => Some(response),
            _ => self.result.clone(),
        };
        let own = match own {
            Some(own) => own,
            None => must(run.made_by("builtins:dict", ()).await?)?,
        };
        let known: Tuple<(Value, Value)> = Tuple {
            items: busy::values(&own, &["response_previewed", "failed"]).await?,
        };
        let (was_shown, has_failed) = known.items;
        let mut text = own.make("get", ("final_response", "")).await?;
        let confirm = "_run_agent_stream_confirmed_final_delivery";
        let named = json!({"previewed": is_true(&was_shown)});
        let confirm: Truth = run.call_named(confirm, (&writer, &text), named).await?;
        let mut is_there = confirm.0;
        let kind = context.child("persist_user_display_kind").await?;
        let expected = context.child("reply_expected").await?;
        let source = context.part("source").await?;
        let mut is_silent: Value = false.into();
        if run.says("_is_intentional_silence", (&own, &text)).await? {
            let may = "_silence_allowed_for_source";
            is_silent = run.call(may, (&source, &kind, &expected, &own)).await?;
            is_there &= is_true(&is_silent);
            text = self.say_nothing(is_true(&is_silent), &shown_key).await?;
        }
        if member(&source, "platform").await? == super::handle::LOCAL {
            let settle = run.other("gateway.run_turn:settle_queued_local_reply");
            let args = (run, context, &own, &text, &self.result, &is_silent);
            let settled = settle.part_of("", args).await?;
            is_silent = settled.value(0).await?;
            text = settled.item(1).await?;
        }
        let named = json!({"display_kind": kind, "reply_expected": expected});
        let record = "_record_room_silence_decision";
        run.call_named::<()>(record, (&key, &own, &is_silent), named)
            .await?;
        // The files of a failed turn stay where they are.
        let sends_files = !is_true(&has_failed);
        let has_text = match &text {
            Some(text) => text.is_true().await?,
            None => false,
        };
        if has_text {
            if is_there {
                tracing::info!(
                    "Queued follow-up for session {shown_key}: final text delivery confirmed; delivering explicit \
                     media before continuing."
                );
            } else {
                tracing::info!(
                    "Queued follow-up for session {shown_key}: final stream delivery not confirmed; sending first \
                     response before continuing."
                );
            }
            let send = self.send(&key, text, is_there, sends_files, writer).await;
            match except(send)? {
                Ok(is_sent) => self.mark(is_sent, sends_files).await?,
                Err(error) => {
                    let error = error.text();
                    tracing::warn!("Failed to send first response before queued message: {error}");
                }
            }
        }
        let generation = context.child("run_generation").await?;
        let args = (&self.adapter, &key, generation);
        let after = run.make("_pop_post_delivery_callback", args).await?;
        if let Some(after) = after
            && run.function("builtins:callable", [&after]).await?
        {
            quiet(after.call::<()>("", ()).await)?;
        }
        Ok(())
    }

    /// The text for an agent that wants to say nothing: no text, or a note for a person who waits for an answer.
    async fn say_nothing(&self, may: bool, key: &str) -> Done<Option<Live<'a>>> {
        if may {
            tracing::info!(
                "Queued follow-up for session {key}: suppressing intentional silence marker before continuing."
            );
            return self.run.made_by("builtins:str", ()).await;
        }
        tracing::warn!(
            "Queued follow-up for session {key}: replacing a human-turn silence marker."
        );
        let other = "gateway.run_turn:_unexpected_silence_reply";
        self.run.made_by(other, ()).await
    }

    async fn send(
        &self,
        key: &Value,
        text: Option<Live<'_>>,
        is_there: bool,
        sends_files: bool,
        writer: Option<Live<'_>>,
    ) -> Done<bool> {
        let context = &self.context;
        let named = json!({
            "source": context.part("source").await?,
            "adapter": self.adapter,
            "metadata": context.child("_status_thread_metadata").await?,
            "event_message_id": context.child("event_message_id").await?,
            "text_already_delivered": is_there,
            "deliver_media": sends_files,
            "stream_consumer": writer,
            "session_key": key,
            "inbound_message_id": context.child("inbound_message_id").await?,
        });
        let send = "_deliver_queued_first_response";
        let is_sent: Truth = self.run.call_named(send, [text], named).await?;
        Ok(is_sent.0)
    }

    /// Notes in the result that the chat has the answer and its files, so that nobody sends them again.
    async fn mark(&self, is_sent: bool, sends_files: bool) -> Done<()> {
        if is_sent
            && let Some(result) = &self.result
            && is_dict(result).await?
        {
            let set = "__setitem__";
            tell(result, set, ("already_sent", true)).await?;
            tell(result, set, ("media_already_delivered", sends_files)).await?;
        }
        Ok(())
    }
}

/// A turn that ends, with the message that waits behind it.
struct Last<'a> {
    run: Live<'a>,
    context: Live<'a>,
    source: Live<'a>,
    key: Value,
    id: Value,
    generation: Value,
    adapter: Option<Live<'a>>,
    event: Option<Live<'a>>,
    result: Live<'a>,
    text: Value,
}

/// What the next turn needs for its agent.
struct Question<'a> {
    source: Live<'a>,
    key: Value,
    text: Value,
    saved_text: Value,
    /// The message that the answer belongs to.
    answered: Value,
    message: Value,
    prompt: Option<Live<'a>>,
    kind: Option<Live<'a>>,
    /// The adapter and the message for the signs in the chat, such as a reaction.
    signs: (Option<Live<'a>>, Option<Live<'a>>),
}

impl<'a> Last<'a> {
    fn shown_key(&self) -> String {
        some(&self.key).map_or_else(|| "?".to_owned(), str_of)
    }

    async fn follow(&self) -> Done<Value> {
        let (run, context) = (&self.run, &self.context);
        let start = or_nothing(&self.text);
        let start = first_letters(&start, 40);
        tracing::debug!("Processing pending message: '{start}...'");
        // The next agent must not see the stop sign of this one.
        if let Some(adapter) = &self.adapter
            && is_true(&self.key)
            && let Some(active) = adapter.child("_active_sessions").await?
            && active.says("__contains__", [&self.key]).await?
        {
            let active = active.part_of("__getitem__", [&self.key]).await?;
            tell(&active, "clear", ()).await?;
        }
        let depth: u64 = context.field("_interrupt_depth").await?;
        if depth >= run.field("_MAX_INTERRUPT_DEPTH").await? {
            return self.put_back(depth).await;
        }
        let response = Object::argument("response");
        if !self.result.says("get", ["interrupted"]).await? {
            let clean = "gateway.run_turn:register_bubble_cleanup";
            run.function::<()>(clean, (&response, context)).await?;
            let args = (
                context,
                &self.adapter,
                &response,
                &self.result,
                Object::argument("stream_task"),
            );
            tell(run, "_run_agent_deliver_first_response", args).await?;
        }
        let history = context.child("history").await?;
        let history = self.result.make("get", ("messages", history)).await?;
        let Some(question) = self.question(history.as_ref()).await? else {
            return Ok(json!(self.result));
        };
        self.show_typing(&question).await?;
        if self.is_old().await? {
            return Ok(json!(self.result));
        }
        let (signs, event) = &question.signs;
        let is_private: Value = run.call("_reply_is_private", [event]).await?;
        let args = (&self.key, &is_private, &self.source, event, &self.text);
        if !run.says("_rotate_durable_active_turn", args).await? {
            return Ok(json!(self.result));
        }
        let hook = run.other(HOOK);
        tell(&hook, "", (signs, event, "on_processing_start")).await?;
        let done = Box::pin(self.run_next(&question, history, depth, &is_private)).await;
        let outcome = match &done {
            Ok(Ran::Closed(_)) => None,
            Ok(Ran::Agent(_)) => Some(self.outcome("SUCCESS").await?),
            Err(error) if error.is(CANCELLED) => {
                let outcome = "gateway.run_turn_followup_ack:_followup_cancel_outcome";
                run.made_by(outcome, [signs]).await?
            }
            Err(_) => Some(self.outcome("FAILURE").await?),
        };
        if !matches!(done, Ok(Ran::Closed(_))) {
            let args = (signs, event, "on_processing_complete", outcome);
            tell(&hook, "", args).await?;
        }
        match done? {
            Ran::Closed(result) => Ok(json!(result)),
            Ran::Agent(result) => self.join(result, &question, is_private).await,
        }
    }

    async fn outcome(&self, name: &str) -> Done<Live<'a>> {
        let outcome = self.run.other("gateway.run_turn:ProcessingOutcome");
        outcome.part(name).await
    }

    /// The person sends messages faster than the agent can fail. Then the message waits for a turn of its own.
    async fn put_back(&self, depth: u64) -> Done<Value> {
        let (run, key) = (&self.run, str_of(&self.key));
        tracing::warn!(
            "Interrupt recursion depth {depth} reached for session {key} — queueing message instead of recursing."
        );
        let args = (&self.key, &self.source, &self.event, &self.text);
        tell(run, "_requeue_at_depth_cap", args).await?;
        let result = self.context.part("result_holder").await?;
        if let Some(result) = result.item(0).await?
            && result.is_true().await?
        {
            return Ok(json!(result));
        }
        let history = self.context.child("history").await?;
        let response = Object::argument("response");
        Ok(json!({"final_response": response, "messages": history}))
    }

    /// Whether `/stop` or `/new` ended this chain of messages.
    async fn is_old(&self) -> Done<bool> {
        let args = (
            &self.key,
            &self.generation,
            &self.source,
            &self.event,
            &self.text,
        );
        self.run.says("_followup_superseded", args).await
    }

    /// Prepares the message as the first one of a turn. `None` means that nobody answers it.
    async fn question(&self, history: Option<&Live<'_>>) -> Done<Option<Question<'a>>> {
        let run = &self.run;
        let kind = "gateway.run_turn:display_kind_for_event";
        let kind = run.made_by(kind, [&self.event]).await?;
        let scope = "_follow_up_turn_event";
        let Some(event) = &self.event else {
            let args = (
                &self.source,
                &self.key,
                &self.source,
                Value::Null,
                &self.text,
            );
            let scope = run.open(scope, args, json!({})).await?;
            let signs = scope.object()?;
            let signs = (signs.item(0).await?, signs.item(1).await?);
            scope.leave(Ok(())).await?;
            return Ok(Some(Question {
                source: self.source.clone(),
                key: self.key.clone(),
                text: self.text.clone(),
                saved_text: Value::Null,
                answered: Value::Null,
                message: Value::Null,
                prompt: self.context.child("channel_prompt").await?,
                kind,
                signs,
            }));
        };
        let source = event.child("source").await?;
        let source = source.unwrap_or_else(|| self.source.clone());
        if run.says("_is_goal_continuation_event", [event]).await? {
            let round: Option<Value> = event.known_field("_goal_round").await?;
            let is_active = "_goal_still_active_for_session";
            if !run.says(is_active, (&self.id, round)).await? {
                let key = self.shown_key();
                tracing::info!("Discarding stale goal continuation for session {key}");
                return Ok(None);
            }
        }
        let find = run.call::<Value>("_session_key_for_source", [&source]);
        let key = except(find.await)?.unwrap_or_else(|_| {
            let key = self.shown_key();
            tracing::debug!("Queued follow-up session-key resolution failed; reusing {key}");
            self.key.clone()
        });
        let args = (&source, &self.key, &self.source, event, &self.text);
        let scope = run.open(scope, args, json!({})).await?;
        let work = async {
            let signs = scope.object()?;
            let signs = (signs.item(0).await?, signs.item(1).await?);
            let named =
                json!({"event": event, "source": source, "history": history, "session_key": key});
            let read = "_prepare_profile_scoped_inbound_message_text";
            let text: Value = run.call_named(read, (), named).await?;
            Ok((signs, text))
        };
        let work = work.await;
        let (signs, text) = scope.leave(work).await?;
        if text.is_null() {
            return Ok(None);
        }
        let save = "gateway.run_inbound_media:durable_user_text";
        let saved_text = run.function(save, (event, &text)).await?;
        let answered = run.call("_reply_anchor_for_event", [event]).await?;
        let fields = [
            "message_id",
            "internal",
            "inherit_channel_pin",
            "channel_prompt",
        ];
        let [message, is_internal, inherits, prompt] = attributes(event, fields).await?;
        let is_human = !is_true(&is_internal);
        let reuses = match (is_human, inherits) {
            (false, _) => is_internal,
            (true, Value::Null) => false.into(),
            (true, inherits) => inherits,
        };
        let named = json!({"internal": reuses});
        let args = (&key, prompt, &source);
        let channel = run
            .part_of_named("_pinned_channel_inputs", args, named)
            .await?;
        if is_human {
            tell(run, "_persist_prompt_pins", (&key, &self.id)).await?;
        }
        Ok(Some(Question {
            source: must(channel.item(1).await?)?,
            key,
            text,
            saved_text,
            answered,
            message: some(&message).map(str_of).into(),
            prompt: channel.item(0).await?,
            kind,
            signs,
        }))
    }

    /// Shows that Hermes works on the next message. The voice of the last answer must not keep the next one silent.
    async fn show_typing(&self, question: &Question<'_>) -> Done<()> {
        let run = &self.run;
        let adapter = run.make("_delivery_adapter_for", [&self.source]).await?;
        let Some(adapter) = adapter else {
            return Ok(());
        };
        if is_true(&self.key)
            && !self.generation.is_null()
            && let Some(ended) = adapter.child("_streaming_tts_completed_turns").await?
            && let Some(name) = adapter.method("_streaming_tts_turn_key").await?
        {
            let name = name.make("", (&self.key, &self.generation)).await?;
            if let Some(name) = name
                && name.is_true().await?
            {
                tell(&ended, "discard", [name]).await?;
            }
        }
        let show = async {
            let chat = self.source.part("chat_id").await?;
            let place = self.context.child("_status_thread_metadata").await?;
            let about = "gateway.run_turn:typing_metadata_for_turn";
            let args = (&adapter, &chat, &question.answered, place);
            let named = json!({"metadata": run.made_by(about, args).await?});
            adapter
                .call_named::<()>("send_typing", [&chat], named)
                .await
        };
        quiet(show.await).map(drop)
    }

    async fn run_next(
        &self,
        question: &Question<'a>,
        history: Option<Live<'a>>,
        depth: u64,
        is_private: &Value,
    ) -> Done<Ran<'a>> {
        let (run, context) = (&self.run, &self.context);
        let (signs, event) = &question.signs;
        let refresh = "_refresh_agent_cache_message_count";
        tell(run, refresh, (&self.key, &self.id)).await?;
        if self.is_old().await? {
            let close = "gateway.run_turn_followup_ack:_close_superseded_followup";
            let args = (signs, event, &self.result);
            return run.made_by(close, args).await.map(Ran::Closed);
        }
        let expected = match &self.event {
            Some(event) => event.child("reply_expected").await?,
            None => None,
        };
        let kind = match &self.event {
            Some(event) => event.child("message_type").await?,
            None => None,
        };
        let work = async {
            // A late `/steer` belongs to the first answer, so that answer closes only now.
            if let Some(seal) = context.child("seal_streamed_reply").await? {
                tell(&seal, "", ()).await?;
            }
            let mut metadata = Dictionary::default();
            for (find, of) in [
                ("display_metadata_for_event", &self.event),
                ("reply_expected_metadata", &expected),
                ("diagnostic_metadata", &self.event),
            ] {
                let find = format!("gateway.run_turn:{find}");
                metadata.update(run.function(&find, [of]).await?);
            }
            let named = json!({
                "message": question.text,
                "context_prompt": context.child("context_prompt").await?,
                "history": history,
                "source": question.source,
                "session_id": self.id,
                "session_key": question.key,
                "run_generation": self.generation,
                "_interrupt_depth": depth + 1,
                "event_message_id": question.answered,
                "inbound_message_id": question.message,
                "channel_prompt": question.prompt,
                "message_type": kind,
                "persist_user_message": question.saved_text,
                "persist_user_display_kind": question.kind,
                "reply_expected": expected,
                "persist_user_display_metadata": (!metadata.0.is_empty()).then_some(metadata),
            });
            run.make_named("_run_agent", (), named).await
        };
        // The next message can come from another person, and then the questions of the agent go to that one.
        let args = (&self.key, &self.source, event, &self.text);
        let named = json!({"private": is_private});
        let scope = "_follow_up_turn_scope";
        run.within_named(scope, args, named, work)
            .await
            .map(Ran::Agent)
    }

    /// The result of the whole chain. Its last message counts for the delivery of the answer.
    async fn join(
        &self,
        result: Option<Live<'a>>,
        question: &Question<'_>,
        is_private: Value,
    ) -> Done<Value> {
        const LAST: &str = "queued_terminal_inbound_id";
        let run = &self.run;
        let join = "gateway.run:_preserve_queued_followup_history_offset";
        let joined = run.made_by(join, (&self.result, result)).await?;
        let Some(joined) = joined else {
            return Ok(Value::Null);
        };
        if !is_dict(&joined).await? || joined.says("__contains__", [LAST]).await? {
            return Ok(json!(joined));
        }
        let mut category: Value = "result".into();
        let mut expected = None;
        if let Some(event) = &self.event {
            expected = event.child("reply_expected").await?;
            let [is_internal, about] = attributes(event, ["internal", "metadata"]).await?;
            let own = field(&about, "notification_category");
            if is_true(&is_internal)
                && let Some(own) = own
            {
                category = own.clone();
            }
        }
        let new = json!({
            LAST: question.message,
            "queued_terminal_display_kind": question.kind,
            "queued_terminal_reply_expected": expected,
            "queued_terminal_source": question.source,
            "queued_terminal_reply_private": is_private,
            "queued_terminal_notification_category": category,
        });
        let joined = must(run.made_by("builtins:dict", [joined]).await?)?;
        tell(&joined, "update", [new]).await?;
        Ok(json!(joined))
    }
}

/// The end of the next turn.
enum Ran<'a> {
    /// `/stop` or `/new` came before its agent.
    Closed(Option<Live<'a>>),
    Agent(Option<Live<'a>>),
}
