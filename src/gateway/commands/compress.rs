//! `/compress`: makes the chat shorter now. A summary takes the place of the old messages.

use serde::Serialize;
use serde_json::{Map, Value, json};

use super::{
    command::{Place, text},
    loose::{text as text_of, to_text},
    status::{UNREADABLE, unreadable},
    step::{Step, except, is_a},
};
use crate::gateway::rules::{
    HermesError, Rule,
    live::Live,
    values::{Record, is_true},
};

pub(super) const RULES: &[Rule] = &[
    command!(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._handle_compress_command",
        in_profile
    ),
    command!(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._handle_compress_command_inner",
        compress
    ),
    function!(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._compress_codex_app_server_session",
        |call| {
            let gateway = Live::argument(&call, "self");
            let (key, id) = (call.get("session_key")?, call.get("session_id")?);
            let done = on_the_server(&gateway, key, id, call.get("trigger")?).await;
            done.map(|outcome| outcome.text)
        }
    )
    .in_step(),
    function!(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._run_manual_compression",
        |call| {
            let gateway = Live::argument(&call, "self");
            let args = ["source", "session_entry", "history", "request"].map(|arg| gateway.given(arg));
            let named = json!({
                "trigger": gateway.given("trigger"), "session_agent": gateway.given("session_agent"),
            });
            let run = "_run_manual_compression_outcome";
            match gateway.part_of_named(run, args, named).await {
                Ok(outcome) => outcome.field::<Value>("text").await,
                Err(error) => Err(error),
            }
        }
    )
    .in_step(),
    function!(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._run_manual_compression_outcome",
        |call| {
            let work = Work {
                gateway: Live::argument(&call, "self"),
                source: Live::argument(&call, "source"),
                chat: Live::argument(&call, "session_entry"),
                request: Live::argument(&call, "request"),
                trigger: call.get("trigger")?,
            };
            let history = Live::argument(&call, "history");
            work.run(&history).await.map(Outcome::record)
        }
    )
    .in_step(),
    function!(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._build_manual_compression_agent",
        |call| {
            let gateway = Live::argument(&call, "self");
            let mut settings: Map<String, Value> = call.get("runtime_kwargs")?;
            settings.insert("model".to_owned(), call.get("model")?);
            let agent = helper(&gateway, call.get("session_id")?, settings).await;
            agent.map(|agent| json!(agent))
        }
    )
    .in_step(),
    function!(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._persist_manual_compression",
        |call| {
            let gateway = Live::argument(&call, "self");
            let is_active: Value = call.get("touch_activity")?;
            keep(&gateway, is_active).await
        }
    )
    .in_step(),
];

/// What a run gives: the answer, how it ended, and the number of messages after it.
#[derive(Serialize)]
struct Outcome {
    text: String,
    status: &'static str,
    message_count: Option<usize>,
}

impl Outcome {
    fn new(text: String, status: &'static str) -> Self {
        Self {
            text,
            status,
            message_count: None,
        }
    }

    fn record(self) -> Value {
        json!(Record {
            class: "gateway.slash_commands_session:ManualCompressionOutcome".to_owned(),
            fields: self,
        })
    }
}

/// The work needs the keys of the profile that this chat belongs to.
async fn in_profile(place: &Place<'_>) -> Step<Value> {
    let gateway = &place.gateway;
    let has_many: Option<Value> = gateway.known_field("config.multiplex_profiles").await?;
    let compress = gateway.call("_handle_compress_command_inner", [place.event()]);
    if !has_many.as_ref().is_some_and(is_true) {
        return compress.await;
    }
    let home = "_resolve_profile_home_for_source";
    let home = gateway.make(home, [&place.source]).await?;
    let profile = gateway.other("gateway.run:_profile_runtime_scope");
    profile.within("", [home], compress).await
}

async fn compress(place: &Place<'_>) -> Step<String> {
    let gateway = &place.gateway;
    let chat = place.chat().await?;
    let load = "async_session_store.load_transcript";
    let history = match gateway.make(load, [&chat.id]).await {
        Err(error) if is_a(gateway, &error, &[UNREADABLE]).await? => {
            return unreadable(gateway).await;
        }
        history => history?,
    };
    let fewest = "agent.conversation_compression_manual:MIN_MESSAGES";
    let fewest: usize = gateway.other(fewest).field("").await?;
    let history = match history {
        Some(history) if history.length().await? >= fewest => history,
        _ => return place.text("gateway.compress.not_enough", json!({})).await,
    };
    let args: Value = place.event().call("get_command_args", ()).await?;
    let read = "agent.conversation_compression_manual:parse_compress_args";
    let request = gateway.other(read).part_of("", [text_of(&args)]).await?;
    let is_preview = is_true(&request.field("preview").await?);
    let mut note = String::new();
    if is_true(&request.field("aggressive").await?) {
        let key = "gateway.compress.aggressive_unsupported";
        note = place.text(key, json!({})).await?;
        if !is_preview {
            return Ok(note);
        }
    }
    if is_preview {
        return preview(&history, &request, note).await;
    }
    let args = (&place.source, &chat.entry, &history, &request);
    match except(gateway.call("_run_manual_compression", args).await)? {
        Err(error) => {
            tracing::warn!("Manual compress failed: {}", error.text());
            let values = json!({"error": error});
            place.text("gateway.compress.failed", values).await
        }
        answer => answer,
    }
}

/// What a run would do. It changes nothing and asks no model.
async fn preview(history: &Live<'_>, request: &Live<'_>, note: String) -> Step<String> {
    let messages: Vec<Value> = history.function("builtins:list", [history]).await?;
    let is_shown = |message: &&Value| {
        (message["role"] == "user" || message["role"] == "assistant")
            && message.get("content").is_some_and(is_true)
    };
    let shown = messages.iter().filter(is_shown);
    let shown: Vec<_> = shown
        .map(|message| json!({"role": message["role"], "content": message["content"]}))
        .collect();
    let size = "agent.model_metadata:estimate_request_tokens_rough";
    let size: Value = history.function(size, [&shown]).await?;
    let args = (
        shown,
        request.field::<Value>("partial").await?,
        request.field::<Value>("keep_last").await?,
        request.field::<Value>("focus_topic").await?,
        size,
    );
    let report = "hermes_cli.partial_compress:summarize_compress_preview";
    let report: Value = history.function(report, args).await?;
    let lines = report["lines"].as_array().into_iter().flatten();
    let mut lines: Vec<_> = lines.map(|line| format!("🗜️ {}", to_text(line))).collect();
    if !note.is_empty() {
        lines.push(note);
    }
    Ok(lines.join("\n"))
}

/// Codex keeps the chat on its own server. So only the agent that runs there can make it shorter.
async fn on_the_server(gateway: &Live<'_>, key: Value, id: Value, trigger: Value) -> Step<Outcome> {
    let answer = async |key: &str, values| text(gateway, key, values).await;
    let agent = cached(gateway, &key).await?;
    let agent = match agent {
        Some(agent)
            if !super::agents::is_starting(&agent).await?
                && agent.child("_codex_session").await?.is_some() =>
        {
            agent
        }
        _ => {
            let nothing = answer("gateway.compress.codex_nothing", json!({})).await?;
            return Ok(Outcome::new(nothing, "noop"));
        }
    };
    let count = async || {
        let count: Option<i64> = agent
            .known_field("context_compressor.compression_count")
            .await?;
        Ok::<_, HermesError>(count.unwrap_or(0))
    };
    let before = count().await?;
    let named = json!({"force": true, "task_id": task(id), "trigger": trigger});
    let none: [Value; 0] = [];
    let work = agent.child("_compress_context").await?;
    let work = gateway
        .other("functools:partial")
        .make_named("", (work, none, ""), named)
        .await?;
    let run = gateway.call::<Value>("_run_in_executor_with_context", [work]);
    if let Err(error) = except(run.await)? {
        tracing::warn!("Codex app-server /compress failed: {}", error.text());
        let failed = answer("gateway.compress.failed", json!({"error": error})).await?;
        return Ok(Outcome::new(failed, "failed"));
    }
    let (key, status) = if count().await? > before {
        ("gateway.compress.codex_compacted", "compressed")
    } else {
        ("gateway.compress.codex_incomplete", "noop")
    };
    Ok(Outcome::new(answer(key, json!({})).await?, status))
}

/// The agent of the chat that is in memory between two messages.
async fn cached<'a>(gateway: &Live<'a>, key: &Value) -> Step<Option<Live<'a>>> {
    let named = json!({"lockless_fallback": true});
    gateway.make_named("_cached_agent_for", [key], named).await
}

/// The name of the work for the tools: the id of the chat.
fn task(id: Value) -> Value {
    Some(id).filter(is_true).unwrap_or_else(|| "default".into())
}

/// Which messages are of a person, of the model or of a tool.
async fn spoken(messages: &Live<'_>) -> Step<Vec<bool>> {
    let role = messages.made_by("operator:methodcaller", ("get", "role"));
    let roles = messages.made_by("builtins:map", (role.await?, messages));
    let roles: Vec<Value> = messages.function("builtins:list", [roles.await?]).await?;
    let is_spoken = |role: &Value| matches!(role.as_str(), Some("user" | "assistant" | "tool"));
    Ok(roles.iter().map(is_spoken).collect())
}

/// One run: a helper agent makes the summary, and the chat goes on with it.
struct Work<'a> {
    gateway: Live<'a>,
    source: Live<'a>,
    chat: Live<'a>,
    request: Live<'a>,
    trigger: Value,
}

impl<'a> Work<'a> {
    async fn run(&self, history: &Live<'a>) -> Step<Outcome> {
        let gateway = &self.gateway;
        let key: Value = gateway
            .call("_session_key_for_source", [&self.source])
            .await?;
        let app = match self.source.child("platform").await? {
            Some(app) if app.is_true().await? => {
                let name = "gateway.run:_platform_config_key";
                gateway.function(name, [app]).await?
            }
            _ => Value::Null,
        };
        let named = json!({"source": self.source, "session_key": key});
        let find = "_resolve_session_agent_runtime";
        let found = gateway.part_of_named(find, (), named).await?;
        let model: Value = found.value(0).await?;
        let settings = found.child("__getitem__").await?;
        let settings = match settings {
            Some(get) => get.part_of("", [1]).await?,
            None => return Err(HermesError::new("builtins:TypeError", "there is no model")),
        };
        let setting = async |name: &str| settings.call::<Value>("get", [name]).await;
        let id: Value = self.chat.field("session_id").await?;
        if text_of(&setting("api_mode").await?).to_lowercase() == "codex_app_server" {
            return on_the_server(gateway, key, id, self.trigger.clone()).await;
        }
        if !is_true(&setting("api_key").await?) {
            let none = text(gateway, "gateway.compress.no_provider", json!({}));
            return Ok(Outcome::new(none.await?, "no_provider"));
        }
        let messages = (history, spoken(history).await?);
        let messages = gateway.made_by("itertools:compress", messages).await?;
        let messages = gateway.made_by("builtins:list", [messages]).await?;
        // The agent must work like the one of the chat: the same app, the same chat and the same reasoning.
        let named = json!({"source": self.source, "model": model});
        let effort = "_resolve_session_reasoning_config";
        let effort: Value = gateway.call_named(effort, (), named).await?;
        let change = [
            ("platform", app),
            ("gateway_session_key", key.clone()),
            ("reasoning_config", effort),
        ];
        for (name, value) in change {
            if name != "platform" || !value.is_null() {
                settings.call::<Value>("__setitem__", (name, value)).await?;
            }
        }
        let build = "_build_manual_compression_agent";
        let helper = gateway.part_of(build, (&id, model, &settings)).await?;
        // The agent of the chat can have a summary ready. Then nobody has to pay for a second one.
        if let Some(agent) = cached(gateway, &key).await?
            && agent.known_field::<Value>("session_id").await?.as_ref() == Some(&id)
        {
            let give = "agent.prepared_compaction:hand_over";
            gateway.function::<Value>(give, (agent, &helper)).await?;
        }
        let mut tell = None;
        let done = self.shorten(&helper, messages, &key, &mut tell).await;
        self.end(&helper, &key, id, tell).await?;
        done
    }

    /// Makes the summary and saves the shorter chat. `tell` gets the function that shows the new size to the clients.
    async fn shorten(
        &self,
        helper: &Live<'a>,
        messages: Option<Live<'a>>,
        key: &Value,
        tell: &mut Option<Live<'a>>,
    ) -> Step<Outcome> {
        let gateway = &self.gateway;
        let id: Value = self.chat.field("session_id").await?;
        let named = json!({
            "system_message": "", "skip_without_window": true, "task_id": task(id),
            "trigger": self.trigger,
        });
        let work = "agent.conversation_compression_manual:compress_now";
        let work = (gateway.other(work), helper, messages, &self.request);
        let work = gateway
            .other("functools:partial")
            .make_named("", work, named)
            .await?;
        let run = "_run_in_executor_with_context";
        let result = gateway.part_of(run, [work]).await?;
        let status: Value = result.field("status").await?;
        if status == "nothing_to_do" {
            let nothing = text(gateway, "gateway.compress.nothing_to_do", json!({}));
            return Ok(Outcome::new(nothing.await?, "noop"));
        }
        if status != "compressed" {
            let show = "agent.conversation_compression_manual:render_compress_result";
            let lines: Vec<String> = gateway.function(show, [&result]).await?;
            return Ok(Outcome::new(lines.join("\n"), "noop"));
        }
        let summary: Value = result.field("summary").await?;
        let answer = self.answer(helper, &summary).await?;
        if !is_true(&result.field("committed").await?) {
            let is_aborted = summary.get("aborted").is_some_and(is_true);
            let status = if is_aborted { "failed" } else { "noop" };
            return Ok(Outcome::new(answer, status));
        }
        // When it is saved, the chat can have a new id.
        let old: Value = self.chat.field("session_id").await?;
        let messages = result.part("after_messages").await?;
        let is_active = "agent.session_activity:compaction_persists_session_activity";
        let is_active: Value = gateway.function(is_active, (helper, &self.trigger)).await?;
        let is_kept: Value = gateway
            .call_named(
                "_persist_manual_compression",
                (helper, &self.chat, &self.source, &messages),
                json!({"touch_activity": is_active}),
            )
            .await?;
        if !is_true(&is_kept) {
            return Ok(Outcome::new(answer, "noop"));
        }
        tell_plugins(helper, true).await?;
        // Without this, a client would show the old size until the next message.
        let publish = "gateway.slash_commands_session:publish_compacted_context";
        let agent = gateway.given("session_agent");
        let args = (
            gateway.other(publish),
            gateway,
            key,
            old,
            helper,
            &messages,
            agent,
        );
        *tell = gateway.made_by("asyncio:to_thread", args).await?;
        let count = spoken(&messages).await?;
        let mut outcome = Outcome::new(answer, "compressed");
        outcome.message_count = Some(count.into_iter().filter(|&is_spoken| is_spoken).count());
        Ok(outcome)
    }

    /// The answer after a run. It also tells about trouble with the model that makes the summary.
    async fn answer(&self, helper: &Live<'_>, summary: &Value) -> Step<String> {
        let gateway = &self.gateway;
        let mut lines = vec![format!("🗜️ {}", to_text(&summary["headline"]))];
        let topic: Value = self.request.field("focus_topic").await?;
        if is_true(&topic) {
            let line = text(
                gateway,
                "gateway.compress.focus_line",
                json!({"topic": topic}),
            );
            lines.push(line.await?);
        }
        lines.push(to_text(&summary["token_line"]));
        if is_true(&summary["note"]) {
            lines.push(to_text(&summary["note"]));
        }
        let engine = helper.part("context_compressor").await?;
        let field = async |name: &str| {
            let value: Option<Value> = engine.known_field(name).await?;
            Ok::<_, HermesError>(value.filter(is_true))
        };
        let mut error = field("_last_summary_error").await?;
        if let Some(text) = error {
            // The text of a provider can have a key in it.
            let hide = gateway.other("agent.redact:redact_sensitive_text");
            let named = json!({"force": true});
            error = Some(hide.call_named("", [text], named).await?);
        }
        let model = field("_last_aux_model_failure_model").await?;
        let unknown = text(gateway, "gateway.shared.unknown_error", json!({}));
        if field("_last_compress_aborted").await?.is_some() {
            let error = match error.filter(is_true) {
                Some(error) => error,
                None => unknown.await?.into(),
            };
            let line = text(gateway, "gateway.compress.aborted", json!({"error": error}));
            lines.push(line.await?);
        } else if let Some(model) = model {
            let error = match field("_last_aux_model_failure_error").await? {
                Some(error) => error,
                None => unknown.await?.into(),
            };
            let values = json!({"model": model, "error": error});
            let line = text(gateway, "gateway.compress.aux_failed", values);
            lines.push(line.await?);
        }
        Ok(lines.join("\n"))
    }

    /// Ends the helper agent, also after an error.
    async fn end(
        &self,
        helper: &Live<'a>,
        key: &Value,
        old: Value,
        tell: Option<Live<'a>>,
    ) -> Step<()> {
        let gateway = &self.gateway;
        tell_plugins(helper, false).await?;
        let is_old = match cached(gateway, key).await? {
            None => true,
            Some(agent) => {
                let id: Option<Value> = agent.known_field("session_id").await?;
                let id = id.unwrap_or_default();
                id == old || id == helper.field::<Value>("session_id").await?
            }
        };
        // Otherwise the person went to another chat in the meantime, and the agent belongs to that one.
        if is_old {
            gateway.call::<Value>("_evict_cached_agent", [key]).await?;
        }
        if let Some(tell) = tell {
            tell.call::<Value>("", ()).await?;
        }
        let named = json!({"context": "manual compression", "session_key": key});
        let close = "_cleanup_agent_resources_off_loop";
        gateway.call_named::<Value>(close, [helper], named).await?;
        Ok(())
    }
}

/// Tells a plugin that keeps the context if the shorter chat is saved.
async fn tell_plugins(helper: &Live<'_>, is_saved: bool) -> Step<()> {
    let tell = "agent.conversation_compression:finalize_context_engine_compression_notification";
    let named = json!({"committed": is_saved});
    let tell = helper.other(tell);
    tell.call_named::<Value>("", [helper], named).await?;
    Ok(())
}

/// Makes the agent that writes the summary. It lives only for one run.
async fn helper<'a>(
    gateway: &Live<'a>,
    id: Value,
    mut settings: Map<String, Value>,
) -> Step<Live<'a>> {
    // The chat must keep its exact prompt, so that the provider does not have to read all again.
    let mut row = Value::Null;
    let store = gateway.child("persistence").await?;
    if let Some(store) = store {
        let read = async {
            let chat = store.make("aio.sessions.get", [&id]).await?;
            Ok(match chat {
                Some(chat) => {
                    let prompt: Value = chat.field("system_prompt").await?;
                    json!({"system_prompt": prompt})
                }
                None => Value::Null,
            })
        };
        match except(read.await)? {
            Ok(found) => row = found,
            Err(error) => tracing::warn!(
                "Manual compression could not restore the system prompt for session {}: {}. Preserving an empty \
                 prompt so the live turn rebuilds it with its configured providers.",
                to_text(&id),
                error.text()
            ),
        }
    }
    // The memory is slow to load. It is there only when the user wants a copy of the chat in it before each run.
    let config: Value = gateway
        .function("hermes_cli.config:load_config", ())
        .await?;
    let keeps_copy = config
        .get("compression")
        .and_then(|part| part.get("checkpoint_required"));
    let is_true = gateway.other("utils:is_truthy_value");
    let named = json!({"default": false});
    let keeps_copy: bool = is_true.call_named("", [keeps_copy], named).await?;
    let own = json!({
        "max_iterations": 4, "quiet_mode": true, "skip_memory": !keeps_copy,
        "enabled_toolsets": ["memory"], "session_id": id,
        "persistence": gateway.child("persistence").await?,
    });
    if let Value::Object(own) = own {
        settings.extend(own);
    }
    let agent = gateway
        .other("run_agent:AIAgent")
        .part_of_named("", (), settings.into())
        .await?;
    let seed = "gateway.run:_seed_hygiene_system_prompt";
    gateway.function::<Value>(seed, (&agent, row)).await?;
    // This name comes only now, so that the plugins saw the real app.
    let app = gateway.other("gateway.run:_GATEWAY_HYGIENE_PLATFORM");
    agent.set("platform", app).await?;
    let refresh = "agent.prompt_caching:refresh_auto_cache_ttl";
    gateway.function::<Value>(refresh, [&agent]).await?;
    // It prints nothing: `"".format` takes all arguments and does no more.
    let quiet = (gateway.other("builtins:str.format"), "");
    let quiet = gateway.made_by("functools:partial", quiet).await?;
    agent.set("_print_fn", quiet).await?;
    // The chat goes on after this agent closes.
    agent.set("_end_session_on_close", false).await?;
    Ok(agent)
}

/// Saves the shorter chat. It gives `false` when the person went to another chat in the meantime.
async fn keep(gateway: &Live<'_>, is_active: Value) -> Step<bool> {
    let [helper, chat, source, messages] =
        ["tmp_agent", "session_entry", "source", "compressed"].map(|name| gateway.given(name));
    let find = "gateway.session_detached:detached_route_of";
    let is_apart = gateway.made_by(find, [&source]).await?.is_some();
    let new: Value = helper.field("session_id").await?;
    let old: Value = chat.field("session_id").await?;
    let key: Value = chat.field("session_key").await?;
    let sessions = gateway.part("async_session_store").await?;
    if new != old {
        if is_apart {
            // Each step after this one has to find the database of the right profile by the new id.
            let owners = ("_session_owner_hints", gateway.other("builtins:dict"));
            let owners = gateway.part_of("session_store._lazy", owners).await?;
            owners.call::<Value>("__setitem__", (&new, &key)).await?;
        }
        let save = "persist_rotated_compression_child";
        let is_saved: Value = sessions.call(save, (&old, &new, messages)).await?;
        if !is_true(&is_saved) {
            let error = format!(
                "failed to persist compressed transcript for session {}",
                to_text(&new)
            );
            return Err(HermesError::new("builtins:RuntimeError", error));
        }
        if is_apart {
            chat.set("session_id", &new).await?;
        } else {
            let adopt = "adopt_compression_child";
            let is_used: Value = sessions.call(adopt, (&key, &old, &new)).await?;
            if !is_true(&is_used) {
                tracing::info!(
                    "Manual /compress: route {} moved off {} during compaction; child {} not adopted",
                    to_text(&key),
                    to_text(&old),
                    to_text(&new)
                );
                return Ok(false);
            }
            chat.set("session_id", &new).await?;
            let follow = gateway.part("_sync_telegram_topic_binding").await?;
            let named = json!({"reason": "compress-command"});
            gateway
                .other("asyncio:to_thread")
                .call_named::<Value>("", (follow, &source, &chat), named)
                .await?;
        }
    } else if !helper
        .known_field("_last_compaction_in_place")
        .await?
        .as_ref()
        .is_some_and(is_true)
    {
        tracing::warn!(
            "Manual /compress: session rotation did not occur (session_id unchanged) and in-place mode is off — \
             preserving original transcript instead of overwriting it (#44794)."
        );
    }
    if !is_apart {
        let named = json!({
            "last_prompt_tokens": 0, "touch_activity": is_active,
            "expected_session_id": chat.field::<Value>("session_id").await?,
        });
        sessions
            .call_named::<Value>("update_session", [key], named)
            .await?;
    }
    Ok(true)
}
