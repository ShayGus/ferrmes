//! The way of a message through a turn: the start, the agent, and the answer. It is the first part of
//! `gateway/run_turn.py` of Hermes.

use std::time::Duration;

use serde_json::{Value, json};

use super::{
    guard::{self, Setup},
    tools::{attributes, or_nothing, quiet, some, tell},
};
use crate::gateway::{
    access::{
        ask::{Done, must},
        dictionary::Dictionary,
        steps::member,
    },
    busy::{self, made},
    delivery::objects::translated,
    python::str_of,
    rules::{
        Rule,
        live::Live,
        values::{HermesPath, Object, Truth, Tuple, is_true},
    },
};

pub(super) const LOCAL: &str = "local";
const PROFILE_SCOPE: &str = "gateway.run:_profile_runtime_scope";
const STANDALONE: &str = "tui_gateway.launch_profile_policy:launch_profile_scope_if_multiplexed";

pub(super) const RULES: &[Rule] = &[
    turn!("gateway.run_turn:_tool_call_logger", |call| async {
        let logs = Live::name(call, "logging:getLogger");
        tool_log(&logs).await
    }),
    turn!("gateway.run_turn:_unexpected_silence_reply", |call| async {
        let near = Live::name(call, "agent.i18n:t");
        translated(&near, "gateway.errors.unexpected_silence", json!({})).await
    }),
    turn!(
        "gateway.run_turn:bound_model_input_without_hygiene",
        |call, limit: usize| async { newest(&Live::argument(call, "history"), limit).await }
    ),
    turn!("gateway.run_turn:hygiene_no_commit_reason", |call| async {
        why_not_shorter(&Live::argument(call, "agent")).await
    }),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._event_thread_metadata",
        |call| async {
            let [run, event, source] =
                ["self", "event", "source"].map(|name| Live::argument(call, name));
            let anchor = run.make("_reply_anchor_for_event", [event]).await?;
            run.make("_thread_metadata_for_source", (source, anchor))
                .await
        }
    ),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._pop_post_delivery_callback",
        |call, key: Value, generation: Value| async {
            let Some(adapter) = Live::optional(call, "adapter") else {
                return Ok(None);
            };
            let class = must(adapter.made_by("builtins:type", [&adapter]).await?)?;
            let pop = "pop_post_delivery_callback";
            if class.child(pop).await?.is_some() {
                let named = json!({"generation": generation});
                return adapter.make_named(pop, [key], named).await;
            }
            match adapter.child("_post_delivery_callbacks").await? {
                Some(callbacks) => callbacks.make("pop", (key, Value::Null)).await,
                None => Ok(None),
            }
        }
    ),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._handle_message_with_agent",
        |call, _quick_key: Value, run_generation: Value| async {
            let message = Message {
                run: Live::argument(call, "self"),
                event: Live::argument(call, "event"),
                quick_key: _quick_key,
                generation: run_generation,
            };
            Box::pin(message.answer(Live::argument(call, "source"))).await
        }
    ),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._profile_scope_for_source",
        |call| async {
            let [run, source] = ["self", "source"].map(|name| Live::argument(call, name));
            let home: Option<HermesPath> =
                run.call("_profile_scope_key_for_source", [&source]).await?;
            let scope = match home {
                Some(home) => run.made_by(PROFILE_SCOPE, [home]).await?,
                None => run.make("_standalone_launch_scope", ()).await?,
            };
            let local = "gateway.session_policy:local_desktop_turn";
            run.made_by(local, (&run, source, scope)).await
        }
    ),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._profile_scope_key_for_source",
        |call| async {
            let [run, source] = ["self", "source"].map(|name| Live::argument(call, name));
            if !has_profiles(&run).await? {
                return Ok(None);
            }
            run.make("_resolve_profile_home_for_source", [source]).await
        }
    ),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._async_profile_scope_for_source",
        |call| async {
            let [run, source] = ["self", "source"].map(|name| Live::argument(call, name));
            let home: Option<HermesPath> =
                run.call("_profile_scope_key_for_source", [source]).await?;
            if let Some(home) = home {
                let scope = "gateway.run:_async_profile_runtime_scope";
                return run.made_by(scope, [home]).await;
            }
            let scope =
                "tui_gateway.launch_profile_policy:async_launch_profile_scope_if_multiplexed";
            run.made_by(scope, ()).await
        }
    ),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._standalone_launch_scope",
        |call| async { Live::name(call, STANDALONE).make("", ()).await }
    ),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._media_delivery_scope_for_source",
        |call| async {
            let [run, source] = ["self", "source"].map(|name| Live::argument(call, name));
            if !has_profiles(&run).await? {
                return run.made_by("contextlib:nullcontext", ()).await;
            }
            let home = "_resolve_profile_home_for_source";
            let home = run.make(home, [source]).await?;
            run.made_by(PROFILE_SCOPE, (home, json!({}))).await
        }
    ),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._reset_notice_session_info",
        |call| async {
            let [run, source] = ["self", "source"].map(|name| Live::argument(call, name));
            let work = run.call::<Value>("_format_session_info", [&source]);
            run.within("_profile_scope_for_source", [&source], work)
                .await
        }
    ),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._format_session_info",
        |call| async {
            let run = Live::argument(call, "self");
            about_model(&run, Live::optional(call, "source").as_ref()).await
        }
    ),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._resolve_enabled_toolsets_for_source",
        |call, platform_key: Value| async {
            let [run, source, settings] =
                ["self", "source", "user_config"].map(|name| Live::argument(call, name));
            tools_of(&run, &source, settings, &platform_key).await
        }
    ),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._resolve_turn_toolsets",
        |call, platform_key: Value| async {
            let [run, source, settings] =
                ["self", "source", "user_config"].map(|name| Live::argument(call, name));
            let find = "_resolve_enabled_toolsets_for_source";
            let args = (&settings, source, platform_key);
            let on: Value = run.call(find, args).await?;
            let agent: Option<Value> = settings.call("get", ["agent"]).await?;
            let off = Dictionary::or_empty(agent.as_ref()).value("disabled_toolsets");
            let read = "agent.skill_utils:parse_config_string_list";
            let off: Value = run.function(read, [off]).await?;
            let off = some(&off).cloned();
            Ok(Tuple { items: (on, off) })
        }
    ),
];

/// Whether several profiles share this gateway.
async fn has_profiles(run: &Live<'_>) -> Done<bool> {
    match run.child("config").await? {
        Some(settings) => settings.is_on("multiplex_profiles").await,
        None => Ok(false),
    }
}

/// The log file for the tools that the agent uses. All turns share it, or each line would be there two times.
pub(super) async fn tool_log<'a>(near: &Live<'a>) -> Done<Live<'a>> {
    let logs = near.other("logging:getLogger");
    let log = logs.part_of("", ["hermes.tool_calls"]).await?;
    let work = async {
        if log.is_on("handlers").await? {
            return Ok(());
        }
        let home: HermesPath = near.other("gateway.run:_hermes_home").field("").await?;
        let folder = home.path.join("logs");
        let named = json!({"parents": true, "exist_ok": true});
        let path = HermesPath {
            path: folder.clone(),
        };
        let path = must(near.made_by("pathlib:Path", [path]).await?)?;
        path.call_named::<()>("mkdir", (), named).await?;
        let named = json!({"maxBytes": 5 * 1024 * 1024, "backupCount": 3, "encoding": "utf-8"});
        let file = HermesPath {
            path: folder.join("tool_calls.log"),
        };
        let handler = near.other("logging.handlers:RotatingFileHandler");
        let handler = handler.part_of_named("", [file], named).await?;
        let form = made("agent.redact:RedactingFormatter", &["%(message)s"]);
        tell(&handler, "setFormatter", [form]).await?;
        tell(&log, "setLevel", [Object::name("logging:INFO")]).await?;
        log.set("propagate", false).await?;
        tell(&log, "addHandler", [&handler]).await
    };
    let lock = near.other("gateway.run_turn:_tool_call_logger_lock");
    lock.hold("", work).await?;
    Ok(log)
}

/// The messages that the model gets when nobody could make a long conversation shorter: the setup at the start, and the
/// newest ones from a message of the person on.
async fn newest<'a>(history: &Live<'a>, limit: usize) -> Done<Live<'a>> {
    let length = history.length().await?;
    if length <= limit {
        return Ok(history.clone());
    }
    let roles: Vec<Value> = history.field("").await?;
    let role = |message: &Value| {
        let message = Dictionary::of(message)?;
        Some(message.value("role"))
    };
    let is_setup = |message: &&Value| {
        role(message).is_some_and(|role| role == "system" || role == "session_meta")
    };
    let head = roles.iter().take_while(is_setup).count();
    // A limit of zero keeps all but the last setup message, as `-1` does in Python.
    let head = match limit.checked_sub(1) {
        Some(most) => head.min(most),
        None => return keep_none(history).await,
    };
    let mut tail = length - (limit - head);
    while roles
        .get(tail)
        .and_then(role)
        .is_some_and(|role| role != "user")
    {
        tail += 1;
    }
    let part = |from: Value, to: Value| {
        let slice = made("builtins:slice", &(from, to));
        history.part_of("__getitem__", [slice])
    };
    let head = part(Value::Null, head.into()).await?;
    let tail = part(tail.into(), Value::Null).await?;
    head.part_of("__add__", [tail]).await
}

async fn keep_none<'a>(history: &Live<'a>) -> Done<Live<'a>> {
    history
        .part_of("__getitem__", [made("builtins:slice", &[0])])
        .await
}

/// Why a try to make a conversation shorter changed nothing.
async fn why_not_shorter(agent: &Live<'_>) -> Done<String> {
    let fields = [
        "_last_compression_attempt_recorded",
        "_compression_skipped_due_to_lock",
        "_compression_blocked_transient",
        "_last_compression_attempt_in_place",
        "_last_compression_timed_out",
        "_last_compression_summary_warning",
    ];
    let known = attributes(agent, fields).await?;
    let [was_tried, lock, blocked, in_place, was_slow, warning] = known;
    if !is_true(&was_tried) {
        return Ok("compression did not run".to_owned());
    }
    if lock == true || lock.is_string() {
        return Ok("attempt skipped: compression lease held by another process".to_owned());
    }
    if is_true(&blocked) {
        return Ok(format!("attempt blocked: {}", str_of(&blocked)));
    }
    if in_place.is_null() {
        let what = if is_true(&was_slow) {
            "summary timed out"
        } else {
            "aborted before commit"
        };
        let warning = some(&warning).map_or_default(|warning| format!(": {}", str_of(warning)));
        return Ok(format!("attempt {what}{warning}"));
    }
    let has_store = agent.child("_session_db").await?.is_some();
    let why = if has_store {
        "in-place commit did not complete"
    } else {
        "no session_db on the hygiene agent"
    };
    Ok(why.to_owned())
}

/// The message of a person that gets its answer now.
struct Message<'a> {
    run: Live<'a>,
    event: Live<'a>,
    quick_key: Value,
    /// The number of the turn in its chat. A newer turn, `/stop` or `/new` makes it old.
    generation: Value,
}

impl<'a> Message<'a> {
    async fn answer(&self, source: Live<'a>) -> Done<Value> {
        let (run, event) = (&self.run, &self.event);
        let began: Value = run.function("time:time", ()).await?;
        let app = member(&source, "platform").await?;
        let [text, answered] = attributes(event, ["text", "reply_to_message_id"]).await?;
        let [person, chat] = attributes(&source, ["user_id", "chat_id"]).await?;
        let hidden = async |id: Value| -> Done<String> {
            let hide = "gateway.platforms.helpers:hash_for_log";
            run.function(hide, [id]).await
        };
        let (person, chat) = (hidden(person).await?, hidden(chat).await?);
        let (length, answered) = (or_nothing(&text).chars().count(), str_of(&answered));
        tracing::info!(
            "inbound message: platform={app} user={person} chat={chat} msg_len={length} reply_to_id={answered}"
        );
        let set_up = guard::set_up(run, event, source, &self.quick_key, &self.generation);
        let (setup, reply) = Box::pin(set_up).await?;
        let Some(setup) = setup else {
            return Ok(reply);
        };
        if setup.hook.is_none() {
            tell(run, "_clear_session_env", [setup.tokens]).await?;
            return Ok(Value::Null);
        }
        let done = match Box::pin(self.turn(&setup, &app, &began)).await {
            Err(error) if !error.is_cancel() => {
                let args = (
                    error,
                    event,
                    &setup.source,
                    &setup.entry,
                    &setup.key,
                    &setup.prepared,
                );
                run.make("_hmwa_agent_error_reply", args).await
            }
            done => done,
        };
        tell(run, "_clear_session_env", [setup.tokens]).await?;
        done.map(|reply| json!(reply))
    }

    /// Runs the agent, and gives its answer to the chat.
    async fn turn(&self, setup: &Setup<'a>, app: &str, began: &Value) -> Done<Option<Live<'a>>> {
        let (run, event) = (&self.run, &self.event);
        let (source, key, prepared) = (&setup.source, &setup.key, &setup.prepared);
        let (quick_key, generation) = (&self.quick_key, &self.generation);
        let first_id: Value = setup.entry.field("session_id").await?;
        let clock = run.other("time:monotonic");
        let started: f64 = clock.call("", ()).await?;
        event.set("_heartbeat_execution_started", true).await?;
        let result = self.run_agent(setup, &first_id).await?;
        let seconds = clock.call::<f64>("", ()).await? - started;
        self.take_end(&result).await?;
        tell(run, "_hmwa_stop_typing_for_turn", (event, source)).await?;

        let kind = prepared.child("persist_user_display_kind");
        let kind = kind.await?;
        let expected = event.child("reply_expected").await?;
        if !run
            .says("_is_session_run_current", (quick_key, generation))
            .await?
        {
            if app == LOCAL {
                let settle = "gateway.run_turn:settle_stale_local_reply";
                let args = (run, &result, &kind, &expected);
                run.function::<()>(settle, args).await?;
            }
            let args = (source, quick_key, generation);
            tell(run, "_hmwa_discard_stale_result", args).await?;
            return Ok(None);
        }
        let history = prepared.part("history").await?;
        let args = (
            &result,
            source,
            &history,
            &setup.entry,
            key,
            quick_key,
            generation,
            &first_id,
            app,
            began,
        );
        let named = json!({"persist_user_display_kind": kind, "reply_expected": expected});
        let shape = "_hmwa_shape_agent_response";
        let shaped = run.part_of_named(shape, args, named).await?;
        let response = shaped.item(0).await?;
        let Truth(is_silent) = shaped.value(1).await?;
        let messages = shaped.item(2).await?;
        if is_silent {
            let pause = "_hmwa_pause_typing_after_silence";
            tell(run, pause, (event, source)).await?;
        }
        let args = (&result, response, source, is_silent);
        let response = run.make("_hmwa_prepend_reasoning", args).await?;
        let wording = "_usage_window_chat_wording";
        let mut response = run.make(wording, (&result, response)).await?;
        let footer: Value = run
            .call("_hmwa_runtime_footer_line", (&result, source, seconds))
            .await?;
        if is_true(&footer)
            && let Some(text) = &response
            && text.is_true().await?
            && !is_silent
            && !result.says("get", ["already_sent"]).await?
        {
            let class = "gateway.runtime_footer:FooteredReply";
            response = run.made_by(class, (text, &footer)).await?;
        }
        let args = (&setup.hook, &result, &response);
        tell(run, "_hmwa_post_turn_hooks", args).await?;

        let end = End {
            result,
            messages,
            response,
            footer,
            is_silent,
        };
        self.finish(setup, end).await
    }

    /// Saves the turn, and gives the answer to the chat.
    async fn finish(&self, setup: &Setup<'a>, end: End<'a>) -> Done<Option<Live<'a>>> {
        let (run, event) = (&self.run, &self.event);
        let (source, key, prepared) = (&setup.source, &setup.key, &setup.prepared);
        let kind = prepared.child("persist_user_display_kind").await?;
        let expected = event.child("reply_expected").await?;
        let history = prepared.part("history").await?;
        let End {
            result,
            messages,
            mut response,
            footer,
            is_silent,
        } = end;
        let classify = "_hmwa_classify_turn_failure";
        let args = (&result, history, &setup.entry);
        let failure: Tuple<(Value, Value, Value)> = run.call(classify, args).await?;
        let (has_failed, is_hidden, is_too_long) = failure.items;
        if is_true(&has_failed)
            && !is_true(&is_too_long)
            && run
                .other("gateway.run_turn:automatic_notices_allowed")
                .says("", [source])
                .await?
        {
            let notice = run.make("_hmwa_failed_turn_notice", [&result]).await?;
            let args = (response, notice);
            response = run.make("_hmwa_add_failed_turn_notice", args).await?;
        }
        let reset = "_hmwa_compression_exhaustion_reset";
        let args = (&result, response, &setup.entry, key, source);
        let ended = run
            .part_of_named(reset, args, json!({"event": event}))
            .await?;
        let (response, entry) = (ended.item(0).await?, ended.item(1).await?);
        let named = json!({
            "event": event, "source": source, "session_entry": entry, "session_key": key, "agent_result": result,
            "agent_messages": messages, "prepared": prepared, "response": response, "agent_failed_early": has_failed,
            "hidden_reasoning_incomplete": is_hidden, "is_context_overflow_failure": is_too_long,
        });
        let save = "_hmwa_persist_turn_transcript";
        run.call_named::<()>(save, (), named).await?;
        let named = json!({"display_kind": kind, "reply_expected": expected});
        let record = "_record_room_silence_decision";
        run.call_named::<()>(record, (key, &result, is_silent), named)
            .await?;
        let args = (
            event,
            source,
            entry,
            key,
            &self.generation,
            result,
            messages,
            response,
            footer,
            is_silent,
        );
        run.make("_deliver_turn_response_then_limit_offer", args)
            .await
    }

    async fn run_agent(&self, setup: &Setup<'a>, id: &Value) -> Done<Live<'a>> {
        let (run, event) = (&self.run, &self.event);
        let (prompt, place) = setup.channel.clone().unwrap_or_default();
        let fields = ["message_id", "reply_expected", "_heartbeat_session_id"];
        let [message, expected, heartbeat] = attributes(event, fields).await?;
        let find = |name: &str| run.other(&format!("gateway.run_turn:{name}"));
        let about = Dictionary::or_empty(Some(
            &find("persisted_user_metadata_for_event")
                .call("", [event])
                .await?,
        ));
        let expects: Dictionary = find("reply_expected_metadata")
            .call("", [&expected])
            .await?;
        let muted: Dictionary = find("diagnostic_metadata").call("", [event]).await?;
        let prepared = |name: &'static str| setup.prepared.child(name);
        let mut metadata = Dictionary::default();
        let owner: Value = setup.prepared.field("persistence_owner").await?;
        metadata.put("gateway_input_owner", owner);
        for part in [about, expects, muted] {
            metadata.update(part);
        }
        let named = json!({
            "message": prepared("message_text").await?,
            "context_prompt": prepared("context_prompt").await?,
            "history": prepared("history").await?,
            "source": place,
            "session_id": id,
            "session_key": setup.key,
            "run_generation": self.generation,
            "event_message_id": run.make("_reply_anchor_for_event", [event]).await?,
            "inbound_message_id": some(&message).map(str_of),
            "channel_prompt": prompt,
            "title_user_message": prepared("title_user_message").await?,
            "persist_user_message": prepared("persist_user_message").await?,
            "persist_user_timestamp": prepared("persist_user_timestamp").await?,
            "persist_user_display_kind": prepared("persist_user_display_kind").await?,
            "reply_expected": expected,
            "persist_user_display_metadata": metadata,
            "message_type": event.child("message_type").await?,
            "scheduled_heartbeat": is_true(&heartbeat),
        });
        run.part_of_named("_run_agent", (), named).await
    }

    /// The agent can answer more messages in one turn. Then the last one of them counts for the delivery.
    async fn take_end(&self, result: &Live<'_>) -> Done<()> {
        const LAST: &str = "queued_terminal_inbound_id";
        const PRIVATE: &str = "queued_terminal_reply_private";
        const KIND: &str = "queued_terminal_notification_category";
        const MUTED: &str = "_notification_reply_muted";
        let (run, event) = (&self.run, &self.event);
        let class = Object::name("builtins:dict");
        if !run.function("builtins:isinstance", (result, class)).await? {
            return Ok(());
        }
        let known: Vec<Value> = run.function("builtins:list", [result]).await?;
        let known = |name: &str| known.iter().any(|key| key == name);
        if ![LAST, PRIVATE, KIND, MUTED].into_iter().any(known) {
            return Ok(());
        }
        let values: Vec<Value> = busy::values(result, &[LAST, PRIVATE, KIND, MUTED]).await?;
        let value = |place: usize| values.get(place).cloned().unwrap_or_default();
        if is_true(&value(0)) {
            event.set("ledger_message_id", str_of(&value(0))).await?;
        }
        if known(PRIVATE) {
            event.set("_reply_private", value(1)).await?;
        }
        if known(KIND) {
            let set = "metadata.__setitem__";
            tell(event, set, ("notification_category", value(2))).await?;
        }
        if value(3).is_boolean() {
            event.set(MUTED, value(3)).await?;
        }
        Ok(())
    }
}

/// What the agent gave, as the chat shows it.
struct End<'a> {
    result: Live<'a>,
    messages: Option<Live<'a>>,
    response: Option<Live<'a>>,
    footer: Value,
    /// The agent decided to say nothing.
    is_silent: bool,
}

/// The size of a text in numbers that are easy to read, such as `1.0M` or `200K`.
fn short_size(size: u64) -> String {
    match size {
        1_000_000.. => {
            let millions = Duration::from_micros(size).as_secs_f64();
            format!("{millions:.1}M")
        }
        1_000.. => format!("{}K", size / 1_000),
        _ => size.to_string(),
    }
}

/// The model, the provider and the size of the context, so that a person sees a wrong one.
async fn about_model(run: &Live<'_>, source: Option<&Live<'_>>) -> Done<String> {
    let channel = match source {
        Some(source) => run.make("_serving_channel_config", [source]).await?,
        None => None,
    };
    let find = "gateway.session_info_route:channel_override_route";
    let route = must(run.made_by(find, (channel, source)).await?)?;
    let named = json!({"model": route.item(0).await?, "route": route.item(1).await?});
    let provider: Value = route.value(2).await?;
    let find = run.other("gateway.run:_resolve_gateway_model_context");
    let mut found = find.part_of_named("", (), named).await?;
    if is_true(&provider) {
        let named = json!({"provider": provider});
        let replace = run.other("dataclasses:replace");
        found = replace.part_of_named("", [&found], named).await?;
    }
    let fields = [
        "model",
        "provider",
        "context_length",
        "context_source",
        "base_url",
    ];
    let [model, provider, length, origin, host] = attributes(&found, fields).await?;
    let origin = match origin.as_str() {
        Some("config") => "config",
        Some("default") => {
            "fallback, not a detected limit — set model.context_length in config to override"
        }
        _ => "detected",
    };
    let length = length.as_u64().map_or_else(|| str_of(&length), short_size);
    let provider = or_nothing(&provider);
    let shown = if provider.is_empty() {
        "openrouter"
    } else {
        &provider
    };
    let line = async |key: &str, named: Value| -> Done<String> {
        translated(run, &format!("gateway.session.info_{key}"), named).await
    };
    let mut lines = vec![
        line("model", json!({"model": model})).await?,
        line("provider", json!({"provider": shown})).await?,
        line("context", json!({"tokens": length, "source": origin})).await?,
    ];
    if provider == "moa" {
        // Several models answer together, and one of them does all the work with the tools.
        let settings: Dictionary = run.function("hermes_cli.config:load_config", ()).await?;
        let normal = "hermes_cli.moa_config:normalize_moa_config";
        let settings: Dictionary = run.function(normal, [settings.value("moa")]).await?;
        let preset = settings.part("presets").part(&str_of(&model));
        let main = preset.part("aggregator");
        if !main.0.is_empty() {
            let named = json!({"provider": main.value("provider"), "model": main.value("model")});
            lines.push(line("acting_model", named).await?);
        }
    }
    if is_true(&host) {
        let name = "gateway.run_turn:base_url_hostname";
        let name: Value = run.function(name, [&host]).await?;
        if ["localhost", "127.0.0.1", "0.0.0.0"]
            .iter()
            .any(|own| name == *own)
        {
            lines.push(line("endpoint", json!({"url": host})).await?);
        }
    }
    Ok(lines.join("\n"))
}

/// The groups of tools for a chat. The adapter of an app can choose others, and they get the same checks.
async fn tools_of(
    run: &Live<'_>,
    source: &Live<'_>,
    settings: Live<'_>,
    app: &Value,
) -> Done<Vec<Value>> {
    let own = async {
        match run.make("_delivery_adapter_for", [source]).await? {
            Some(adapter) => adapter.call("toolsets_for_source", [source]).await,
            None => Ok(Value::Null),
        }
    };
    let own = quiet(own.await)?.unwrap_or_default();
    let settings = if let Some(own) = own.as_array() {
        let apps: Option<Value> = settings.call("get", ["platform_toolsets"]).await?;
        let mut apps = Dictionary::or_empty(apps.as_ref());
        let own: Vec<_> = own.iter().map(str_of).collect();
        apps.set(app.clone(), own.into());
        let settings = must(run.made_by("builtins:dict", [settings]).await?)?;
        tell(&settings, "__setitem__", ("platform_toolsets", apps)).await?;
        settings
    } else {
        settings
    };
    let find = "tools.toolsets:_get_platform_tools";
    let tools = run.made_by(find, (settings, app)).await?;
    run.function("builtins:sorted", [tools]).await
}
