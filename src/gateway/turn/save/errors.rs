//! An error of Python ended the turn. The person gets a text without secrets, and the database keeps the question.

use serde_json::{Value, json};

use super::super::tools::{attributes, or_log, or_nothing, quiet, tell};
use crate::gateway::{
    access::{
        ask::{Done, must},
        dictionary::Dictionary,
        steps::member,
    },
    python::{first_letters, number, str_of},
    rules::{
        Rule,
        live::Live,
        values::{Object, is_true},
    },
};

const SAY: &str = "gateway.run_turn_persistence:t";
const MAY_NOTIFY: &str = "gateway.run_turn_persistence:automatic_notices_allowed";
const RECORD: &str = "gateway.session_results:record_unexecuted_failure";
const PARTIAL: &str = "gateway.run_turn_persistence:PARTIAL_FAILED_TURN_NOTICE";
const HIDE: &str = "_hmwa_retain_content_policy_refused_turn";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_turn_persistence:GatewayTurnPersistenceMixin._hmwa_agent_error_reply",
        |call, session_key: Value| async {
            let failed = Failed {
                run: Live::argument(call, "self"),
                error: Live::argument(call, "e"),
                event: Live::argument(call, "event"),
                source: Live::argument(call, "source"),
                entry: Live::optional(call, "session_entry"),
                prepared: Live::argument(call, "prepared"),
                key: session_key,
            };
            Box::pin(failed.reply()).await
        }
    )
    .keeps(KEPT),
    turn!(
        "gateway.run_turn_persistence:GatewayTurnPersistenceMixin._hmwa_content_policy_error_reply",
        |call, session_key: Value| async {
            let failed = Failed {
                run: Live::argument(call, "self"),
                error: Live::argument(call, "e"),
                event: Live::argument(call, "event"),
                source: Live::argument(call, "source"),
                entry: Live::optional(call, "session_entry"),
                prepared: Live::argument(call, "prepared"),
                key: session_key,
            };
            Box::pin(failed.refusal()).await
        }
    )
    .keeps(KEPT),
];

const KEPT: &[&str] = &["e", "event", "source", "session_entry", "prepared"];

/// A turn that an error ended.
struct Failed<'a> {
    run: Live<'a>,
    error: Live<'a>,
    event: Live<'a>,
    source: Live<'a>,
    entry: Option<Live<'a>>,
    prepared: Live<'a>,
    key: Value,
}

impl<'a> Failed<'a> {
    async fn say(&self, name: &str, named: Value) -> Done<String> {
        let say = self.run.other(SAY);
        say.call_named("", [format!("gateway.errors.{name}")], named)
            .await
    }

    /// Whether the message of this turn is in the database, with the text and the owner of this turn.
    async fn save_question(&self, entry: &Live<'_>) -> Done<()> {
        let (run, prepared) = (&self.run, &self.prepared);
        let store = run.part("async_session_store").await?;
        let owner = attributes(prepared, ["persistence_session_id", "persistence_owner"]).await?;
        if store.says("has_input_owner", owner).await? {
            return Ok(());
        }
        let now = "gateway.run_turn_persistence:time.time";
        let now: Value = run.function(now, ()).await?;
        let args = (&self.event, prepared, now);
        let row = run.make("_hmwa_user_transcript_entry", args).await?;
        let session: Value = entry.field("session_id").await?;
        store
            .make("append_to_transcript", (session, row))
            .await
            .map(drop)
    }

    /// The chat that can keep the question.
    async fn place(&self) -> Done<Option<&Live<'a>>> {
        let has_text = self.prepared.child("message_text").await?.is_some();
        Ok(self.entry.as_ref().filter(|_| has_text))
    }

    async fn save(&self) -> Done<()> {
        let Some(entry) = self.place().await? else {
            return Ok(());
        };
        self.save_question(entry).await?;
        // Nobody knows what the tools of this turn did.
        let session: Value = entry.field("session_id").await?;
        let args = (session, Object::name(PARTIAL));
        tell(&self.run, "_hmwa_close_failed_turn", args).await
    }

    async fn reply(&self) -> Done<Value> {
        let (run, error, source) = (&self.run, &self.error, &self.source);
        let args = (&self.event, source);
        tell(run, "_hmwa_stop_typing_for_turn", args).await?;
        let key = str_of(&self.key);
        let line = format!("Agent error in session {key}");
        let named = json!({"exc_info": error});
        let log = run.other("gateway.run_turn_persistence:logger.error");
        log.call_named::<()>("", ["%s", &line], named).await?;
        let [status, reason] = attributes(error, ["status_code", "reason"]).await?;
        let mut tokens = Value::from(0);
        if let Some(entry) = &self.entry {
            let known: Option<Value> = entry.known_field("last_prompt_tokens").await?;
            tokens = known.unwrap_or(tokens);
        }
        let history = self.prepared.child("history").await?;
        let is = |kind: &str| run.other(&format!("gateway.run_turn_context_overflow:{kind}"));
        let args = (error, &history, &tokens);
        if is("is_context_overflow_exception").says("", args).await? {
            let text = "gateway.run:_context_overflow_reply";
            let text: Value = run.function(text, ()).await?;
            return run.function(RECORD, [text]).await;
        }
        if is("is_content_policy_exception").says("", args).await? {
            let args = [
                "e",
                "event",
                "source",
                "session_entry",
                "session_key",
                "prepared",
            ];
            let reply = "_hmwa_content_policy_error_reply";
            return run.call(reply, args.map(Object::argument)).await;
        }
        let saved = self.save().await;
        or_log(
            saved,
            "Failed to persist inbound user message after agent exception",
        )?;
        let hint = self.hint(&status).await?;
        if !run.other(MAY_NOTIFY).says("", [source]).await? {
            let text = self.say("generic_failed", json!({})).await?;
            run.function::<Value>(RECORD, [text]).await?;
            return Ok(Value::Null);
        }
        if reason == "launch_credentials_unavailable" {
            let text = "agent.turn_failure_copy:launch_credentials_copy";
            let text: Value = run.function(text, [error]).await?;
            return run.function(RECORD, (text, reason)).await;
        }
        // A person at this computer sees the real error.
        let mut own_error = None;
        if member(source, "platform").await? == "local" {
            let kind = "gateway.run_turn_persistence:error_type_name";
            let kind: String = run.function(kind, [error]).await?;
            let text: String = run.function("builtins:str", [error]).await?;
            let text = format!("{kind}: {text}");
            own_error = Some(first_letters(&text, 500).to_owned());
        }
        let text = self
            .say("generic_failed_with_hint", json!({"hint": hint}))
            .await?;
        let add = "_hmwa_add_failed_turn_notice";
        let text: Value = run.call(add, (text, Object::name(PARTIAL))).await?;
        let record = run.other(RECORD);
        record
            .call_named("", [text], json!({"error": own_error}))
            .await
    }

    /// The agent of this turn.
    async fn agent(&self) -> Done<Option<Live<'a>>> {
        let state = self.run.part_of("_session_state", [&self.key]).await?;
        state.child("turn.agent").await
    }

    async fn provider(&self, agent: Option<&Live<'_>>) -> Done<Value> {
        Ok(match agent {
            Some(agent) => agent.known_field("provider").await?.unwrap_or_default(),
            None => Value::Null,
        })
    }

    /// What the person can do, for the number of the error from the provider.
    async fn hint(&self, status: &Value) -> Done<String> {
        let run = &self.run;
        match status.as_i64() {
            Some(400) => self.say("hint_rejected", json!({})).await,
            Some(401) => {
                let agent = self.agent().await?;
                let provider = self.provider(agent.as_ref()).await?;
                let command = "agent.turn_failure_copy:relogin_command_hint";
                let command: Value = run.function(command, (provider, agent)).await?;
                self.say("hint_auth", json!({"relogin": command})).await
            }
            Some(402) => self.say("hint_quota", json!({})).await,
            Some(429) => {
                let body = quiet(self.body().await)?.unwrap_or_default();
                let body = Dictionary::or_empty(Some(&body));
                if body.value("type") != "usage_limit_reached" {
                    return self.say("hint_rate_limited", json!({})).await;
                }
                let seconds = body.some("resets_in_seconds").and_then(number);
                match seconds.filter(|seconds| *seconds > 0.0) {
                    Some(seconds) => {
                        let hours: Value = run.function("math:ceil", [seconds / 3600.0]).await?;
                        let named = json!({"hours": hours});
                        self.say("hint_usage_limit_resets", named).await
                    }
                    None => self.say("hint_usage_limit", json!({})).await,
                }
            }
            Some(529) => self.say("hint_overloaded", json!({})).await,
            _ => Ok(String::new()),
        }
    }

    /// What the provider wrote about the error.
    async fn body(&self) -> Done<Value> {
        let body = must(self.error.make("response.json", ()).await?)?;
        body.call("get", ("error", json!({}))).await
    }

    async fn hide_question(&self) -> Done<()> {
        let Some(entry) = self.place().await? else {
            return Ok(());
        };
        self.save_question(entry).await?;
        let run = &self.run;
        let owner = ["persistence_session_id", "persistence_owner"];
        let owner = attributes(&self.prepared, owner).await?;
        let find = "async_session_store.live_input_row";
        let Some(row) = run.make(find, owner).await? else {
            let session: Value = entry.field("session_id").await?;
            tracing::warn!(
                "content-policy refusal: no active row for the refused input in {}; the chat may stay locked until \
                 the user runs /undo",
                or_nothing(&session)
            );
            return Ok(());
        };
        let (session, row) = (row.item(0).await?, row.item(1).await?);
        let named = json!({"source": self.source, "event": self.event});
        run.make_named(HIDE, (session, &self.key, row), named)
            .await
            .map(drop)
    }

    /// The provider refused the text. The message stays in the chat, but the model does not get it again.
    async fn refusal(&self) -> Done<Value> {
        const COPY: &str = "agent.turn_failure_copy";
        let run = &self.run;
        let hidden = self.hide_question().await;
        or_log(
            hidden,
            "Failed to retain the refused user message after agent exception",
        )?;
        if !run.other(MAY_NOTIFY).says("", [&self.source]).await? {
            let text = self.say("generic_failed", json!({})).await?;
            run.function::<Value>(RECORD, [text]).await?;
            return Ok(Value::Null);
        }
        let agent = self.agent().await?;
        let provider = self.provider(agent.as_ref()).await?;
        let label = if is_true(&provider) {
            let label = format!("{COPY}:provider_label_for");
            run.function(&label, [provider]).await?
        } else {
            Value::from("The provider")
        };
        let sum = "agent.api_error_summary:ApiErrorSummaryMixin._summarize_api_error";
        let sum: Value = run.function(sum, [&self.error]).await?;
        let copy = run.other(&format!("{COPY}:content_policy_copy"));
        let named = json!({"label": label, "summary": sum});
        let text: String = copy.call_named("", (), named).await?;
        let args = (format!("⚠️ {text}"), "content_policy_blocked");
        run.function(RECORD, args).await
    }
}
