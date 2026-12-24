//! A conversation that is too long for the model, also after the agent made it shorter. The chat gets a new one.

use serde_json::{Value, json};

use super::super::tools::{in_worker_named, or_nothing, some, tell};
use crate::gateway::{
    access::{
        ask::{Done, must},
        steps::member,
    },
    busy::{fields, made, partial, values},
    python::str_of,
    rules::{
        Rule,
        live::Live,
        values::{Object, Tuple, is_true},
    },
};

const DETACHED: &str = "gateway.run_turn_persistence:detached_route_of";
const ACTIVE: &str = "gateway.session_authorities:active_authority";
const ADMISSION: &str = "gateway.session_ingress:executing_admission.get";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_turn_persistence:GatewayTurnPersistenceMixin._hmwa_compression_exhaustion_reset",
        |call, response: Value, session_key: Value| async {
            let full = Full {
                run: Live::argument(call, "self"),
                source: Live::argument(call, "source"),
                result: Live::argument(call, "agent_result"),
                event: Live::optional(call, "event"),
                key: session_key,
            };
            let entry = Live::optional(call, "session_entry");
            let items = Box::pin(full.end(response, entry)).await?;
            Ok(Tuple { items })
        }
    ),
    turn!(
        "gateway.run_turn_persistence:GatewayTurnPersistenceMixin._hmwa_replay_exhausted_request",
        |call, session_key: Value| async {
            let Some(event) = Live::optional(call, "event") else {
                return Ok(());
            };
            let again = Again {
                run: Live::argument(call, "self"),
                result: Live::argument(call, "agent_result"),
                event,
            };
            Box::pin(again.start(&session_key)).await
        }
    ),
    turn!(
        "gateway.run_turn_persistence:GatewayTurnPersistenceMixin._hmwa_fresh_session_has_pending_input",
        |call| async {
            let run = Live::argument(call, "self");
            let Some(entry) = Live::optional(call, "session_entry") else {
                return Ok(false);
            };
            let Some(owner) = run.made_by(ACTIVE, [&run]).await? else {
                return Ok(false);
            };
            let session: Value = entry.field("session_id").await?;
            let session: Value = owner.call("logical_owner", [session]).await?;
            let store = "gateway.session_persistence:authority_persistence";
            let store = must(run.made_by(store, [&owner]).await?)?;
            let named = json!({"session_id": session});
            let rows = store.make_named("admissions.list", (), named).await?;
            match rows {
                Some(rows) => rows.is_true().await,
                None => Ok(false),
            }
        }
    ),
    turn!(
        "gateway.run_turn_persistence:GatewayTurnPersistenceMixin._hmwa_defer_exhaustion_reset",
        |call, session_key: Value| async {
            let run = Live::argument(call, "self");
            let source = Live::argument(call, "source");
            if member(&source, "platform").await? != "local"
                || !run.other(ADMISSION).says("", ()).await?
            {
                return Ok(false);
            }
            let Some(owner) = run.made_by(ACTIVE, [&run]).await? else {
                return Ok(false);
            };
            let reset = run.part("_hmwa_rotate_exhausted_session").await?;
            let args = (
                reset,
                Object::argument("session_entry"),
                &session_key,
                source,
            );
            let reset = partial(&run, args, json!({})).await?;
            owner.put("deferred_resets", session_key, reset).await?;
            Ok(true)
        }
    ),
    turn!(
        "gateway.run_turn_persistence:GatewayTurnPersistenceMixin._hmwa_rotate_exhausted_session",
        |call, session_key: Value| async {
            let run = Live::argument(call, "self");
            let entry = Live::argument(call, "session_entry");
            let old: Value = entry.field("session_id").await?;
            tracing::info!(
                "Auto-resetting session {} after compression exhaustion.",
                str_of(&old)
            );
            let reset = "gateway.session_automation:reset_and_rehome_messages";
            let args = (&run, &session_key, &old);
            let reset = must(run.made_by(reset, args).await?)?;
            let (new, open) = (reset.item(0).await?, reset.item(1).await?);
            let fresh = Fresh {
                run: &run,
                key: &session_key,
                old: &old,
            };
            let moved = Box::pin(fresh.fill(new.as_ref())).await;
            // From now on, the new conversation may take a message.
            tell(&must(open)?, "", ()).await?;
            moved?;
            Ok(new.unwrap_or(entry))
        }
    ),
];

/// A turn that is over, and its conversation.
struct Full<'a> {
    run: Live<'a>,
    source: Live<'a>,
    result: Live<'a>,
    event: Option<Live<'a>>,
    key: Value,
}

impl<'a> Full<'a> {
    async fn is(&self, what: &str) -> Done<bool> {
        self.result.says("get", [what]).await
    }

    /// Starts a new conversation, if the old one can not go on.
    async fn end(
        &self,
        mut text: Value,
        entry: Option<Live<'a>>,
    ) -> Done<(Value, Option<Live<'a>>)> {
        let (run, source, key) = (&self.run, &self.source, &self.key);
        let session = match &entry {
            Some(entry) => str_of(&entry.field("session_id").await?),
            None => "?".to_owned(),
        };
        if self.is("compression_deferred").await? {
            tracing::info!(
                "Compression deferred for session {session} — the compression lock is held by a concurrent \
                 compressor. Keeping the session intact; the next message retries normally."
            );
            return Ok((text, entry));
        }
        if !self.is("compression_exhausted").await? {
            return Ok((text, entry));
        }
        let is_detached = run.other(DETACHED).says("", [source]).await?;
        if is_detached || member(source, "platform").await? == "api_server" {
            // The caller of the API knows the conversation by its id, so it keeps this id.
            tracing::info!("Keeping session {session} after compression exhaustion.");
            if is_detached {
                let help = "gateway.run:_context_overflow_reply";
                let help: String = run.function(help, ()).await?;
                let old = or_nothing(&text);
                if old.is_empty() {
                    text = help.into();
                } else if !old.contains(&help) {
                    text = format!("{old}\n\n{help}").into();
                }
            }
            return Ok((text, entry));
        }
        let Some(mut entry) = entry else {
            return Ok((text, None));
        };
        if !is_true(key) {
            return Ok((text, Some(entry)));
        }
        let event = &self.event;
        let later = "_hmwa_defer_exhaustion_reset";
        if run.says(later, (&entry, key, source)).await? {
            // The new conversation starts after this turn. The words that wait for the agent go with it.
            let words = run.make("_take_steer_before_eviction", (key, source, event));
            let words = words.await?;
            tell(run, "_queue_steer_after_eviction", (key, source, words)).await?;
        } else {
            let args = (&entry, key, source, event);
            entry = run.part_of("_hmwa_rotate_exhausted_session", args).await?;
            let args = (event, &self.result, &entry, key, source);
            tell(run, "_hmwa_replay_exhausted_request", args).await?;
        }
        let say = "gateway.run_turn_persistence:t";
        let note: String = run
            .function(say, ["gateway.session.auto_reset_context_exhausted"])
            .await?;
        Ok(((or_nothing(&text) + &note).into(), Some(entry)))
    }
}

/// A new conversation that gets the messages that wait.
struct Fresh<'f, 'a> {
    run: &'f Live<'a>,
    key: &'f Value,
    old: &'f Value,
}

impl Fresh<'_, '_> {
    async fn fill(&self, new: Option<&Live<'_>>) -> Done<()> {
        let (run, key) = (self.run, self.key);
        let wakes = "gateway.session_automation:move_route_wakes";
        run.made_by(wakes, (run, key, self.old)).await?;
        let [source, event] = ["source", "event"].map(Object::argument);
        let words = run.make("_take_steer_before_eviction", (key, &source, event));
        let words = words.await?;
        run.make("_evict_cached_agent", [key]).await?;
        let queue = run.make("_overflow_queue", [key]).await?;
        let queue = match queue {
            Some(queue) if queue.is_true().await? => run.made_by("builtins:list", [queue]).await?,
            _ => None,
        };
        let named = json!({"reason": "compression_exhausted_reset"});
        run.make_named("_clear_conversation_scope", [key], named)
            .await?;
        if let Some(queue) = queue {
            let state = run.part_of("_session_state", [key]).await?;
            let add = "conversation.queued_events.extend";
            tell(&state, add, [queue]).await?;
        }
        tell(run, "_queue_steer_after_eviction", (key, &source, words)).await?;
        let Some(new) = new else { return Ok(()) };
        // A topic of Telegram remembers its conversation, and that one is the old one.
        let named = json!({"reason": "compression-exhausted-reset"});
        let sync = "_sync_telegram_topic_binding";
        in_worker_named::<Value>(run, sync, (source, new), named)
            .await
            .map(drop)
    }
}

/// The message that got no answer, because the conversation was too long.
struct Again<'a> {
    run: Live<'a>,
    result: Live<'a>,
    event: Live<'a>,
}

impl Again<'_> {
    /// Whether the person already saw something, or whether Hermes must not try it again.
    async fn is_over(&self) -> Done<bool> {
        let (run, event) = (&self.run, &self.event);
        if event.is_on("internal").await? {
            return Ok(true);
        }
        let has_more = "queued_terminal_inbound_id";
        let [was_sent, was_shown]: [Value; 2] =
            values(&self.result, &["already_sent", "response_previewed"]).await?;
        if self.result.call::<bool>("__contains__", [has_more]).await?
            || is_true(&was_sent)
            || is_true(&was_shown)
            || run.says("_pending_event_audio_paths", [event]).await?
        {
            return Ok(true);
        }
        // Nobody would take the message from the queue.
        let is_admitted = run.other(ADMISSION).says("", ()).await?;
        Ok(is_admitted && !event.is_on("_adapter_drains_after").await?)
    }

    /// Whether the agent used a tool for this message. A second try would do it again.
    async fn has_worked(&self) -> Done<Option<bool>> {
        let (run, result) = (&self.run, &self.result);
        let messages = result.make("get", ["messages"]).await?;
        let messages = match messages {
            Some(messages) if messages.is_true().await? => messages,
            _ => must(run.made_by("builtins:list", ()).await?)?,
        };
        let count = messages.length().await?;
        let [offset, reason, calls]: [Value; 3] =
            values(result, &["history_offset", "turn_exit_reason", "api_calls"]).await?;
        let offset = offset.as_i64().unwrap_or_default();
        let is_past = usize::try_from(offset).is_ok_and(|offset| offset > count);
        let start = "session_rules.results:current_turn_user_index";
        let start: Option<i64> = run.function(start, (result, &messages)).await?;
        // The role and the tools of each message.
        let part = |key: &str| {
            let get = made("operator:methodcaller", &["get", key]);
            made("builtins:map", &(get, &messages))
        };
        let rows = made("builtins:zip", &(part("role"), part("tool_calls")));
        let rows: Vec<Tuple<(Value, Value)>> = run.function("builtins:list", [rows]).await?;
        let mut first = 0;
        if let Some(start) = start {
            first = usize::try_from(offset.min(start)).unwrap_or_default();
        } else if reason == "context_compression_timeout"
            && calls == 0
            && usize::try_from(offset) == Ok(count)
        {
            first = count;
        } else if is_past && !rows.iter().any(|row| row.items.0 == "user") {
            return Ok(None);
        }
        let mut new = rows.iter().skip(first);
        Ok(Some(new.any(
            |Tuple {
                 items: (role, tools),
             }| { role == "tool" || role == "function" || is_true(tools) },
        )))
    }

    /// Puts the message in front of the queue of the new conversation, one time.
    async fn start(&self, key: &Value) -> Done<()> {
        let (run, event) = (&self.run, &self.event);
        if self.is_over().await? || self.has_worked().await? != Some(false) {
            return Ok(());
        }
        let entry = Object::argument("session_entry");
        if run
            .says("_hmwa_fresh_session_has_pending_input", [entry])
            .await?
        {
            return Ok(());
        }
        let source = Object::argument("source");
        let adapter = run.make("_delivery_adapter_for", [source]).await?;
        let state = run.part_of("_session_state", [key]).await?;
        let state = state.part("persistent").await?;
        let [id, text]: [Value; 2] = fields(event, &["message_id", "text"]).await?;
        let text = format!("{}\0{}", or_nothing(&id), or_nothing(&text));
        let Some(adapter) = adapter else {
            return Ok(());
        };
        let has_queue = match adapter.child("_pending_messages").await? {
            Some(queue) => queue.is_one_of(&["builtins:dict"]).await?,
            None => false,
        };
        let last: Value = state.field("exhaustion_replayed").await?;
        if !has_queue || last == text {
            return Ok(());
        }
        state.set("exhaustion_replayed", text).await?;
        run.make("_requeue_event_at_front", (key, event, adapter))
            .await?;
        tracing::info!(
            "Re-running the request of session {}'s exhausted turn on its fresh session",
            some(key).map_or_else(String::new, str_of)
        );
        Ok(())
    }
}
