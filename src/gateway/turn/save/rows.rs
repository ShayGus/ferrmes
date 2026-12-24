//! What the database keeps of a turn.

use serde_json::{Value, json};

use super::super::tools::{or_nothing, quiet, some, tell};
use crate::gateway::{
    access::{
        ask::{Done, except, must},
        dictionary::Dictionary,
        steps::member,
    },
    busy::{fields, made, values},
    python::str_of,
    rules::{
        Rule,
        live::Live,
        values::{Object, Truth, Tuple, is_true},
    },
};

const NOTICE: &str = "gateway.run_turn_persistence:failed_turn_notice";
const NOW: &str = "gateway.run_turn_persistence:time.time";
const NEW_ROW: &str = "_hmwa_user_transcript_entry";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_turn_persistence:GatewayTurnPersistenceMixin._hmwa_failed_turn_notice",
        |call| async {
            let result = Live::argument(call, "agent_result");
            let messages = result.make("get", ["messages"]).await?;
            let messages = match messages {
                Some(messages) if messages.is_true().await? => json!(messages),
                _ => json!([]),
            };
            let start: Value = result.call("get", ["current_turn_user_idx"]).await?;
            if let Some(start) = start.as_u64().and_then(|start| usize::try_from(start).ok())
                && let Some(all) = result.made_by("builtins:list", [&messages]).await?
                && start < all.length().await?
                && let Some(first) = all.item(start).await?
                && first.call::<Value>("get", ["role"]).await? == "user"
            {
                let rest = made("builtins:slice", &(start, Value::Null));
                let rest = all.make("__getitem__", [rest]).await?;
                return result.function::<Value>(NOTICE, [rest]).await;
            }
            let offset: Value = result.call("get", ("history_offset", 0)).await?;
            let find = "gateway.media_repair:_current_turn_messages";
            let own = result.made_by(find, (messages, offset)).await?;
            result.function(NOTICE, [own]).await
        }
    ),
    turn!(
        "gateway.run_turn_persistence:GatewayTurnPersistenceMixin._hmwa_add_failed_turn_notice",
        |call, response: Value, notice: Value| async {
            let _ = call;
            let text = or_nothing(&response);
            Ok(match crate::gateway::python::strip(&text) {
                "" => notice,
                text => format!("{text}\n\n{}", str_of(&notice)).into(),
            })
        }
    ),
    turn!(
        "gateway.run_turn_persistence:GatewayTurnPersistenceMixin._hmwa_close_failed_turn",
        |call, session_id: Value, notice: Value| async {
            let run = Live::argument(call, "self");
            let store = run.part("async_session_store").await?;
            let last: Value = store.call("transcript_tail_role", [&session_id]).await?;
            let open = run.other("gateway.run_turn_persistence:OPEN_TURN_TAIL_ROLES");
            if !open.says("__contains__", [last]).await? {
                return Ok(());
            }
            let kind = "gateway.run_turn_persistence:FAILED_TURN_DISPLAY_KIND";
            let row = json!({
                "role": "assistant",
                "content": notice,
                "timestamp": run.function::<Value>(NOW, ()).await?,
                "display_kind": Object::name(kind),
            });
            let args = (session_id, row);
            store.make("append_to_transcript", args).await.map(drop)
        }
    ),
    turn!(
        "gateway.run_turn_persistence:GatewayTurnPersistenceMixin._hmwa_classify_turn_failure",
        |call| async {
            let result = Live::argument(call, "agent_result");
            let is_hidden = "gateway.run:_is_gateway_hidden_reasoning_incomplete_turn";
            let is_hidden: Value = result.function(is_hidden, [&result]).await?;
            let history = Live::argument(call, "history");
            let is_long = "gateway.run_turn_context_overflow:is_context_overflow_failure_result";
            let args = (&result, history.length().await?);
            let is_long: Value = result.function(is_long, args).await?;
            let [has_failed, error]: [Value; 2] = values(&result, &["failed", "error"]).await?;
            let has_failed = is_true(&has_failed);
            let session: Value = Live::argument(call, "session_entry")
                .field("session_id")
                .await?;
            let session = str_of(&session);
            if is_true(&is_long) {
                tracing::info!(
                    "Skipping transcript persistence for context-overflow failure in session {session} to prevent \
                     session growth loop."
                );
            } else if has_failed {
                tracing::info!(
                    "Transient agent failure in session {session} — persisting user message so conversation context \
                     is preserved on retry."
                );
            } else if is_true(&is_hidden) {
                let error = if error.is_null() {
                    "processing incomplete".to_owned()
                } else {
                    str_of(&error)
                };
                tracing::warn!(
                    "Suppressing hidden-reasoning-only incomplete gateway turn for session {session}: {error}"
                );
            }
            Ok(Tuple {
                items: (has_failed, is_hidden, is_long),
            })
        }
    ),
    turn!(
        "gateway.run_turn_persistence:GatewayTurnPersistenceMixin._hmwa_user_transcript_entry",
        |call, ts: Value| async {
            let event = Live::optional(call, "event");
            row_of(&Live::argument(call, "prepared"), event.as_ref(), ts).await
        }
    ),
    turn!(
        "gateway.run_turn_persistence:GatewayTurnPersistenceMixin._hmwa_persist_turn_transcript",
        |call,
         session_key: Value,
         response: Value,
         agent_failed_early: Truth,
         hidden_reasoning_incomplete: Truth,
         is_context_overflow_failure: Truth| async {
            let given = |name| Live::argument(call, name);
            let (run, entry, event) = (given("self"), given("session_entry"), given("event"));
            let is_broken = agent_failed_early.0 || hidden_reasoning_incomplete.0;
            let rows = Rows {
                store: run.part("async_session_store").await?,
                session: entry.field("session_id").await?,
                result: given("agent_result"),
                source: given("source"),
                message: event.known_field("message_id").await?.unwrap_or_default(),
                key: session_key,
                run,
                event,
            };
            if !is_context_overflow_failure.0 {
                Box::pin(rows.save(&given("prepared"), &response, is_broken)).await?;
            }
            rows.end(&entry).await
        }
    ),
    turn!(
        "gateway.run_turn_persistence:GatewayTurnPersistenceMixin._hmwa_retain_content_policy_refused_turn",
        |call, sid: Value, session_key: Value, boundary_row_id: Value| async {
            let run = Live::argument(call, "self");
            let notice = Object::name("agent.turn_failure_copy:CONTENT_REFUSED_NOTICE");
            let named = json!({"notice": notice, "boundary_row_id": boundary_row_id});
            let hide = "async_session_store.retain_refused_turn_for_display";
            let hidden = run.make_named(hide, [&sid], named).await;
            let sid = str_of(&sid);
            match except(hidden)? {
                Err(error) => {
                    tracing::warn!(
                        "content-policy refusal: retaining the refused turn for {sid} raised: {}",
                        error.text()
                    );
                    return Ok(());
                }
                Ok(None) => {
                    tracing::warn!(
                        "content-policy refusal: could not retain the refused turn for {sid} (rewind found none); \
                         the chat may stay locked until the user runs /undo"
                    );
                    return Ok(());
                }
                Ok(Some(_)) => {}
            }
            if session_key.is_null() {
                return Ok(());
            }
            let [source, event] = ["source", "event"].map(|name| Live::optional(call, name));
            let mut words = None;
            if let Some(source) = &source {
                let args = (&session_key, source, event);
                words = run.make("_take_steer_before_eviction", args).await?;
            }
            quiet(run.make("_evict_cached_agent", [&session_key]).await)?;
            let args = (session_key, source, words);
            tell(&run, "_queue_steer_after_eviction", args).await
        }
    ),
];

/// The message of the person as a row of the database.
async fn row_of(prepared: &Live<'_>, event: Option<&Live<'_>>, time: Value) -> Done<Dictionary> {
    let own_text = prepared.child("persist_user_message").await?;
    let text = match own_text {
        Some(text) => Some(text),
        None => prepared.child("message_text").await?,
    };
    let names = [
        "persist_user_timestamp",
        "persist_user_display_kind",
        "persistence_owner",
    ];
    let [own_time, kind, owner]: [Value; 3] = fields(prepared, &names).await?;
    let mut row = Dictionary::default();
    row.put("role", "user");
    row.put("content", json!(text));
    row.put(
        "timestamp",
        if own_time.is_null() { time } else { own_time },
    );
    if is_true(&kind) {
        row.put("display_kind", kind);
    }
    let mut details = Dictionary::default();
    if is_true(&owner) {
        details.put("gateway_input_owner", owner);
    }
    let more = "gateway.response_filters:persisted_user_metadata_for_event";
    details.update(prepared.function(more, [event]).await?);
    if !details.0.is_empty() {
        row.put("display_metadata", details);
    }
    if let Some(event) = event {
        let id: Option<Value> = event.known_field("message_id").await?;
        if let Some(id) = id.filter(is_true) {
            row.put("message_id", str_of(&id));
        }
    }
    Ok(row)
}

/// The rows of one turn.
struct Rows<'a> {
    run: Live<'a>,
    store: Live<'a>,
    result: Live<'a>,
    source: Live<'a>,
    event: Live<'a>,
    session: Value,
    key: Value,
    /// The id of the message in the chat app.
    message: Value,
}

impl Rows<'_> {
    async fn add(&self, row: impl serde::Serialize, is_saved: &Value) -> Done<()> {
        let named = json!({"skip_db": is_saved});
        let args = (&self.session, row);
        self.store
            .make_named("append_to_transcript", args, named)
            .await
            .map(drop)
    }

    async fn save(&self, prepared: &Live<'_>, answer: &Value, is_broken: bool) -> Done<()> {
        let (run, result) = (&self.run, &self.result);
        let time: Value = run.function(NOW, ()).await?;
        let has_store = run.child("_session_db").await?.is_some();
        // The agent wrote its rows while it worked, so they must not come twice.
        let is_saved: Value = result.call("get", ("agent_persisted", has_store)).await?;
        let args = (&self.event, prepared, &time);
        let own_row = run.make(NEW_ROW, args).await?;
        let reason: Value = result.call("get", ["failure_reason"]).await?;
        if reason == "content_policy_blocked" {
            // The filter of the provider would refuse each later message too, so this turn leaves the conversation.
            if is_true(&is_saved) {
                let row: Value = result.call("get", ["refused_turn_boundary_row_id"]).await?;
                let named = json!({"source": self.source, "event": self.event});
                let args = (&self.session, &self.key, row);
                let hide = "_hmwa_retain_content_policy_refused_turn";
                run.make_named(hide, args, named).await?;
            }
            return Ok(());
        }
        let history = prepared.child("history").await?;
        let count = match &history {
            Some(history) => history.length().await?,
            None => 0,
        };
        let app = member(&self.source, "platform").await?;
        if count == 0 && app != "local" {
            self.first_row(&app, &time).await?;
        }
        if is_broken {
            return self.save_broken(own_row, &is_saved).await;
        }
        let start: Value = result.call("get", ("history_offset", count)).await?;
        let start = start.as_u64().and_then(|start| usize::try_from(start).ok());
        let start = start.unwrap_or_default();
        let messages = run.given("agent_messages");
        let length = messages.length().await?;
        if length <= start {
            self.add(own_row, &is_saved).await?;
            if is_true(answer) {
                let row = json!({"role": "assistant", "content": answer, "timestamp": time});
                self.add(row, &is_saved).await?;
            }
            return Ok(());
        }
        let mut needs_id = is_true(&self.message);
        for index in start..length {
            let Some(message) = messages.item(index).await? else {
                continue;
            };
            let [role, id]: [Value; 2] = values(&message, &["role", "message_id"]).await?;
            if role == "system" {
                continue;
            }
            let row = made("builtins:dict", &[&message]);
            let args = (row, json!({"timestamp": time}));
            let row = must(run.made_by("operator:or_", args).await?)?;
            if needs_id && role == "user" && id.is_null() {
                let id = str_of(&self.message);
                if !row.call::<bool>("__contains__", ["message_id"]).await? {
                    row.put("", "message_id", id).await?;
                    needs_id = false;
                }
            }
            self.add(row, &is_saved).await?;
        }
        Ok(())
    }

    /// The first row of a new conversation says which model and which tools it has.
    async fn first_row(&self, app: &str, time: &Value) -> Done<()> {
        let tools = self.result.make("get", ["tools"]).await?;
        let tools = match tools {
            Some(tools) if tools.is_true().await? => json!(tools),
            _ => json!([]),
        };
        let model = "gateway.run:_resolve_gateway_model";
        let model: Value = self.run.function(model, ()).await?;
        let row = json!({
            "role": "session_meta",
            "tools": tools,
            "model": model,
            "platform": app,
            "timestamp": time,
        });
        let args = (&self.session, row);
        self.store
            .make("append_to_transcript", args)
            .await
            .map(drop)
    }

    /// The turn failed. The database keeps the message of the person, and a note that nobody answered.
    async fn save_broken(&self, own_row: Option<Live<'_>>, is_saved: &Value) -> Done<()> {
        let (run, session) = (&self.run, &self.session);
        let id = some(&self.message).map(str_of);
        let is_there = match &id {
            Some(id) => {
                let has = "has_platform_message_id";
                self.store.says(has, (session, id)).await?
            }
            None => false,
        };
        if is_there {
            tracing::info!(
                "Skipping duplicate user turn (message_id={}) in session {}",
                id.unwrap_or_default(),
                str_of(session)
            );
        } else {
            self.add(own_row, is_saved).await?;
        }
        let note: Value = run.call("_hmwa_failed_turn_notice", [&self.result]).await?;
        tell(run, "_hmwa_close_failed_turn", (session, note)).await
    }

    async fn end(&self, entry: &Live<'_>) -> Done<()> {
        let tokens: Value = self.result.call("get", ("last_prompt_tokens", 0)).await?;
        let named = json!({
            "last_prompt_tokens": tokens,
            "touch_activity": !self.event.is_on("internal").await?,
        });
        let key: Value = entry.field("session_key").await?;
        self.store
            .make_named("update_session", [key], named)
            .await?;
        // The agent that waits in the memory counts these rows, or it starts again for the next message.
        let args = (&self.key, &self.session);
        tell(&self.run, "_refresh_agent_cache_message_count", args).await
    }
}
