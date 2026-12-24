//! The text that the chat gets, made from the result of the agent.

use serde_json::{Value, json};

use super::super::tools::{in_worker_named, or_nothing, quiet, some, tell};
use crate::gateway::{
    access::{
        ask::{Done, except, must},
        steps::member,
    },
    busy::values,
    python::{str_of, strip},
    rules::{
        Rule,
        live::Live,
        values::{Object, Tuple, is_true},
    },
};

const MAY_NOTIFY: &str = "gateway.run_turn_persistence:automatic_notices_allowed";
const SAY: &str = "gateway.run_turn_persistence:t";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_turn_persistence:GatewayTurnPersistenceMixin._is_intentional_silence",
        |call| async {
            let result = Live::argument(call, "agent_result");
            let is_silent = "gateway.response_filters:is_intentional_silence_agent_result";
            let args = (&result, Object::argument("response"));
            let is_silent = quiet(result.function::<Value>(is_silent, args).await)?;
            Ok(is_silent.unwrap_or_else(|| false.into()))
        }
    ),
    turn!(
        "gateway.run_turn_persistence:GatewayTurnPersistenceMixin._record_room_silence_decision",
        |call, session_key: Value, silent: Value| async {
            let run = Live::argument(call, "self");
            let result = Live::argument(call, "agent_result");
            if !is_true(&silent) || !is_true(&session_key) {
                return Ok(());
            }
            let verdict = Verdict::of(&run, &result, None).await?;
            let allowed = run.other("gateway.response_filters:silence_allowed");
            if allowed.says("", (&verdict.kind, &verdict.expected)).await? {
                return Ok(());
            }
            let text: Value = result.call("get", ["final_response"]).await?;
            let is_silent = run.other("gateway.response_filters:is_intentional_silence_response");
            if !is_silent.says("", [&text]).await? {
                return Ok(());
            }
            if except(record(&run, &session_key, &text).await)?.is_err() {
                tracing::warn!(
                    "Could not record the room silence decision for {}",
                    str_of(&session_key)
                );
            }
            Ok(())
        }
    ),
    turn!(
        "gateway.run_turn_persistence:GatewayTurnPersistenceMixin._hmwa_shape_agent_response",
        |call,
         _platform_name: Value,
         session_key: Value,
         _msg_start_time: f64,
         _run_start_session_id: Value| async {
            let given = |name| Live::argument(call, name);
            let answer = Answer {
                run: given("self"),
                result: given("agent_result"),
                source: given("source"),
                entry: given("session_entry"),
                app: str_of(&_platform_name),
                key: session_key,
                start: _msg_start_time,
                first_id: _run_start_session_id,
            };
            let items = Box::pin(answer.shape()).await?;
            Ok(Tuple { items })
        }
    ),
];

/// Who opened the last turn of a row of messages. It says whether the agent may stay silent.
struct Verdict<'a> {
    kind: Value,
    expected: Value,
    source: Live<'a>,
}

impl<'a> Verdict<'a> {
    async fn of(run: &Live<'a>, result: &Live<'a>, source: Option<&Live<'a>>) -> Done<Self> {
        let names = if source.is_some() {
            ["persist_user_display_kind", "reply_expected"]
        } else {
            ["display_kind", "reply_expected"]
        };
        let [kind, expected] = names.map(Object::argument);
        let given = source.cloned().unwrap_or_else(|| result.clone());
        let last = result.make("get", ("queued_terminal_source", given));
        let mut verdict = Self {
            kind: result
                .call("get", ("queued_terminal_display_kind", kind))
                .await?,
            expected: result
                .call("get", ("queued_terminal_reply_expected", expected))
                .await?,
            source: last.await?.unwrap_or_else(|| run.clone()),
        };
        // Another bot must not answer to a notice of this program.
        if source.is_some() && !run.other(MAY_NOTIFY).says("", [&verdict.source]).await? {
            verdict.expected = false.into();
        }
        Ok(verdict)
    }

    async fn may_be_silent(&self, run: &Live<'a>, result: &Live<'a>) -> Done<bool> {
        let args = (&self.source, &self.kind, &self.expected, result);
        run.says("_silence_allowed_for_source", args).await
    }
}

/// After a crash, Hermes must know that the agent chose to say nothing. So the last row and the turn go into the
/// data of the chat.
async fn record(run: &Live<'_>, key: &Value, text: &Value) -> Done<()> {
    let store = run.part("async_session_store").await?;
    let Some(entry) = store.make("lookup_by_session_key", [key]).await? else {
        return Ok(());
    };
    let token: Value = entry.field("active_turn_token").await?;
    if !token.is_string() {
        return Ok(());
    }
    let session: Value = entry.field("session_id").await?;
    let history = must(store.make("load_transcript", [session]).await?)?;
    let mut index = history.length().await?;
    while index > 0 {
        index -= 1;
        let row = must(history.item(index).await?)?;
        let (role, time, content): (Value, Value, Value) =
            values(&row, &["role", "timestamp", "content"]).await?;
        if role == "session_meta" || role == "system" {
            continue;
        }
        if role == "assistant" && !time.is_null() && content == *text {
            let note = json!({"token": token, "timestamp": time, "silent": true});
            let args = (key, "room_silence_decision", note);
            tell(&store, "set_session_metadata", args).await?;
        }
        break;
    }
    Ok(())
}

/// The answer of one turn.
struct Answer<'a> {
    run: Live<'a>,
    result: Live<'a>,
    source: Live<'a>,
    entry: Live<'a>,
    app: String,
    key: Value,
    start: f64,
    first_id: Value,
}

/// The text, whether the agent chose to say nothing, and the messages of the agent.
type Shaped<'a> = (Value, bool, Option<Live<'a>>);

impl<'a> Answer<'a> {
    async fn ask(&self, name: &str, args: impl serde::Serialize) -> Done<Value> {
        self.run.function(name, args).await
    }

    async fn known(&self, key: &str) -> Done<Value> {
        self.result.call("get", [key]).await
    }

    async fn shape(&self) -> Done<Shaped<'a>> {
        let (run, result, source) = (&self.run, &self.result, &self.source);
        let mut text = self.known("final_response").await?;
        let is_hidden = "gateway.run:_is_gateway_hidden_reasoning_incomplete_turn";
        if !is_true(&text) || is_true(&self.ask(is_hidden, [result]).await?) {
            text = "".into();
        }
        let mut is_silent = run.says("_is_intentional_silence", (result, &text)).await?;
        let is_local = member(source, "platform").await? == "local";
        if is_local && let Value::Bool(chosen) = self.known("silenced").await? {
            is_silent = chosen;
        }
        let verdict = Verdict::of(run, result, Some(source)).await?;
        let chat: Value = source.field("chat_id").await?;
        let chat = some(&chat).map_or_else(|| "unknown".to_owned(), str_of);
        let app = &self.app;
        if is_silent && !verdict.may_be_silent(run, result).await? {
            tracing::warn!("silence marker rejected on a user turn: platform={app} chat={chat}");
            is_silent = false;
            text = self
                .ask("gateway.run_turn:_unexpected_silence_reply", ())
                .await?;
        } else if is_silent {
            let is_machine = "gateway.response_filters:is_machinery_display_kind";
            if !is_true(&self.ask(is_machine, [&verdict.kind]).await?) {
                tracing::debug!(
                    "silence marker suppressed on an unaddressed or opted-in turn: platform={app} chat={chat}"
                );
            }
        }
        let has_person = is_true(&self.ask(MAY_NOTIFY, [source]).await?);
        if !has_person && (text == "(empty)" || is_true(&self.known("failed").await?)) {
            text = "".into();
        }
        if text == "(empty)" && !is_silent {
            text = self.nothing().await?;
        }
        let nothing = Vec::<Value>::new();
        let messages = result.make("get", ("messages", nothing)).await?;
        self.log(&text, &chat).await?;
        self.forget_restart().await?;
        if is_local {
            let judge = run.other("gateway.reply_delivery:local_silence_verdict");
            let args = (result, &verdict.kind, &verdict.expected);
            let named = json!({"candidate": is_silent});
            let is_local_silent = is_true(&judge.call_named("", args, named).await?);
            if is_silent && !is_local_silent {
                text = "".into();
            }
            is_silent = is_local_silent;
        }
        if !is_silent {
            text = self.clean(text, has_person).await?;
        }
        self.follow_chat().await?;
        if is_local {
            self.settle(is_silent, &verdict).await?;
        }
        Ok((text, is_silent, messages))
    }

    /// The model tried it again and again, and wrote nothing.
    async fn nothing(&self) -> Done<Value> {
        let say = self.run.other(SAY);
        let model = self.known("model").await?;
        let mut model = strip(&or_nothing(&model)).to_owned();
        if model.is_empty() {
            let label = "gateway.errors.empty_response_model_label";
            model = str_of(&say.call("", [label]).await?);
        }
        let explain = self
            .run
            .other("agent.turn_explainers:EMPTY_RESPONSE_EXPLANATION");
        let named = json!({"model": model});
        let text: Value = explain.call_named("format", (), named).await?;
        let named = json!({"error": text});
        say.call_named("", ["gateway.shared.warn_passthrough"], named)
            .await
    }

    async fn log(&self, text: &Value, chat: &str) -> Done<()> {
        let key = some(&self.key).map_or_else(|| "unknown".to_owned(), str_of);
        let now: f64 = self
            .run
            .function("gateway.run_turn_persistence:time.time", ())
            .await?;
        let calls: Value = self.result.call("get", ("api_calls", 0)).await?;
        tracing::info!(
            "response ready: platform={} chat={chat} session={key} time={:.1}s api_calls={} response={} chars",
            self.app,
            now - self.start,
            str_of(&calls),
            text.as_str().unwrap_or_default().chars().count()
        );
        Ok(())
    }

    /// The turn ended well, so the next message gets no note about a restart.
    async fn forget_restart(&self) -> Done<()> {
        let (run, key) = (&self.run, &self.key);
        let is_over = "gateway.run:_should_clear_resume_pending_after_turn";
        if !is_true(key) || !is_true(&self.ask(is_over, [&self.result]).await?) {
            return Ok(());
        }
        tell(run, "_clear_restart_failure_count", [key]).await?;
        let clear = "async_session_store.clear_resume_pending";
        if let Err(error) = except(run.make(clear, [key]).await)? {
            tracing::debug!(
                "clear_resume_pending failed for {}: {}",
                str_of(key),
                error.text()
            );
        }
        Ok(())
    }

    /// Says why there is no text, and hides the secrets in it.
    async fn clean(&self, text: Value, has_person: bool) -> Done<Value> {
        let end = "gateway.response_filters:strip_trailing_silence_marker";
        let mut text = self.ask(end, [text]).await?;
        if has_person {
            let count: usize = self.run.given("history").length().await?;
            let explain = self
                .run
                .other("gateway.run:_normalize_empty_agent_response");
            let named = json!({"history_len": count});
            text = explain.call_named("", (&self.result, text), named).await?;
        }
        let platform = self.source.child("platform").await?;
        let hide = "gateway.run:_sanitize_gateway_final_response";
        self.ask(hide, (platform, text)).await
    }

    /// The conversation can have a new id, because the agent made it shorter.
    async fn follow_chat(&self) -> Done<()> {
        let (run, entry) = (&self.run, &self.entry);
        let new = self.known("session_id").await?;
        let now: Value = entry.field("session_id").await?;
        if !is_true(&new) || new == now {
            return Ok(());
        }
        let (first, key) = (&self.first_id, &self.key);
        if now != *first {
            let key = some(key).map_or_else(|| "?".to_owned(), str_of);
            tracing::info!(
                "Skipping agent-result session split sync for {key} because the session binding moved from {} to {} \
                 before compression finished",
                str_of(first),
                str_of(&now)
            );
            return Ok(());
        }
        entry.set("session_id", &new).await?;
        let [quick_key, generation] = ["_quick_key", "run_generation"].map(Object::argument);
        tell(run, "_rebind_turn_lease", (quick_key, generation, &new)).await?;
        let store = run.part("async_session_store").await?;
        tell(&store, "_save", ()).await?;
        let args = (&new, key, &self.source);
        store.make("_record_gateway_session_peer", args).await?;
        let args = (&self.source, entry);
        let named = json!({"reason": "agent-result-compression"});
        in_worker_named::<Value>(run, "_sync_telegram_topic_binding", args, named)
            .await
            .map(drop)
    }

    /// The program on this computer reads the result later, so the result has to say whether the agent was silent.
    async fn settle(&self, is_silent: bool, verdict: &Verdict<'a>) -> Done<()> {
        let run = &self.run;
        let settle = "gateway.reply_delivery:settle_local_reply_for_runner";
        run.made_by(settle, (run, &self.result, is_silent)).await?;
        let captured = "gateway.session_results:execution_result.get";
        let Some(captured) = run.made_by(captured, ()).await? else {
            return Ok(());
        };
        let Some(receipt) = captured.make("get", ["result"]).await? else {
            return Ok(());
        };
        if !receipt.is_one_of(&["builtins:dict"]).await? {
            return Ok(());
        }
        receipt.put("", "silenced", is_silent).await?;
        if is_silent {
            let nothing = json!({"final_response": "", "pre_transform_response": null});
            return tell(&receipt, "update", [nothing]).await;
        }
        if verdict.may_be_silent(run, &self.result).await? {
            let text: Value = receipt.call("get", ["final_response"]).await?;
            let end = "gateway.response_filters:strip_trailing_silence_marker";
            let text = self.ask(end, [text]).await?;
            receipt.put("", "final_response", text).await?;
        }
        Ok(())
    }
}
