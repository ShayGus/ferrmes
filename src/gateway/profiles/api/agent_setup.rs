//! The model, the provider and the settings of the agent that answers a request.

use serde_json::{Map, Value, json};

use super::options::{reasoning, text, tier};
use crate::gateway::{
    profiles::http::{Halt, Made, ask, finish, is_a, later, or_python, part_of, text_of},
    python::is_true,
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Plain, Truth, Tuple},
    },
};

/// The settings of a provider that go to the agent.
const SETTINGS: [&str; 9] = [
    "api_key",
    "base_url",
    "provider",
    "api_mode",
    "command",
    "args",
    "credential_pool",
    "capabilities",
    "request_overrides",
];
const LAST_MODELS: &str = "_last_resolved_model";
const SHOW: &str = "gateway.platforms.api_server:resolve_display_setting";
const NO_LOGIN: &str = "gateway.platforms.api_server:_ProviderAuthResolutionError";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.platforms.api_server:_apply_runtime_agent_overrides",
        &[],
        |call| {
            Box::pin(async move {
                let settings = Live::argument(&call, "runtime_kwargs");
                let more = call.get("overrides")?;
                let done = change(&settings, &more).await;
                Some(Answer::result(done.map(|()| json!(settings))))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:_resolve_request_runtime_agent_kwargs",
        &[],
        |call| Box::pin(async move { Some(Answer::result(of_provider(&call).await)) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._resolve_provider_runtime",
        &[],
        |call| Box::pin(async move { finish(provider_or_nothing(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._apply_provider_runtime",
        &[],
        |call| {
            Box::pin(async move {
                let own = Live::argument(&call, "self");
                let given = |name| call.get::<Value>(name).unwrap_or_default();
                let settings = Live::argument(&call, "runtime_kwargs");
                let wish = Wish {
                    provider: given("provider"),
                    model: given("target_model"),
                    is_needed: is_true(&given("required")),
                };
                Some(Answer::result(wish.apply(&own, &settings).await))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._recover_or_record_model",
        &[],
        |call| Box::pin(async move { Some(Answer::result(known_model(&call).await)) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._resolve_route",
        &[],
        |call| {
            Box::pin(async move {
                let name: Value = call.get("model_alias").unwrap_or_default();
                if !name.is_string() {
                    return Some(Value::Null.into());
                }
                let routes = part_of(Object::argument("self"), "_model_routes");
                Some(later(routes, "get", json!([name]), json!({})).into())
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._session_model_override_for",
        &[],
        |call| {
            Box::pin(async move {
                let key: Value = call.get("session_key").unwrap_or_default();
                if !is_true(&key) {
                    return Some(Value::Null.into());
                }
                Some(chosen_in_chat(&call, &key).await.unwrap_or_default().into())
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._select_agent_runtime",
        &[],
        |call| Box::pin(async move { finish(select(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server_request_options:resolve_agent_runtime",
        &[],
        |call| Box::pin(async move { finish(resolve(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._create_agent",
        &[],
        |call| Box::pin(async move { finish(create(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:_ProviderAuthResolutionError.is_rate_limited",
        &[],
        |call| Box::pin(async move { Some(Answer::result(is_too_much(&call).await)) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:_ProviderAuthResolutionError.user_text",
        &[],
        |call| Box::pin(async move { Some(Answer::result(problem_text(&call).await)) }),
    ),
];

/// A tuple as a list, because the agent takes only a list.
fn as_list(mut value: Value) -> Value {
    match value.get_mut("$tuple") {
        Some(items) => items.take(),
        None => value,
    }
}

/// Puts the settings of a provider into the ones of the agent. A setting without a value changes nothing.
async fn change(settings: &Live<'_>, more: &Value) -> Result<(), HermesError> {
    let Value::Object(more) = more else {
        return Ok(());
    };
    let known = |name: &&str| Some(more.get(*name)?).filter(|value| !value.is_null());
    let new: Map<_, _> = SETTINGS
        .iter()
        .filter_map(|name| Some(((*name).to_owned(), as_list(known(name)?.clone()))))
        .collect();
    if !new.is_empty() {
        settings.call::<Value>("update", [new]).await?;
    }
    Ok(())
}

/// The settings of a provider that the request names. The settings file does not change.
async fn of_provider(call: &Call) -> Result<Value, HermesError> {
    let find = Live::name(call, "hermes_cli.runtime_provider:resolve_runtime_provider");
    let named = json!({
        "requested": Object::argument("provider"), "target_model": Object::argument("target_model"),
    });
    let found: Map<String, Value> = match find.call_named("", (), named).await {
        Err(error) if !error.is_cancel() => {
            let show = "hermes_cli.runtime_provider:format_runtime_provider_error";
            let text: Value = ask(call, show, json!([error])).await?;
            return Err(HermesError::new("builtins:RuntimeError", text).because(&error));
        }
        found => found?,
    };
    let get = |name: &str| found.get(name).cloned().unwrap_or_default();
    let or = |name: &str, empty: Value| Some(get(name)).filter(is_true).unwrap_or(empty);
    let settings = SETTINGS.iter().map(|name| {
        let value = match *name {
            "args" => as_list(or(name, json!([]))),
            "capabilities" | "request_overrides" => or(name, json!({})),
            name => get(name),
        };
        ((*name).to_owned(), value)
    });
    Ok(Value::Object(settings.collect()))
}

/// The settings of a provider, or nothing. When the request needs this provider, a problem is an error.
async fn provider_or_nothing(call: &Call) -> Result<Value, Halt> {
    let provider: Value = call.get("provider").unwrap_or_default();
    let Some(provider) = text(Some(&provider)) else {
        return Ok(Value::Null);
    };
    let model: Value = call.get("target_model").unwrap_or_default();
    let model = Some(model).filter(is_true).unwrap_or_default();
    let is_needed: bool = or_python(call.get("required"))?;
    let find = async |name| {
        let find = Live::name(call, name);
        let named = json!({"target_model": model});
        find.call_named::<Value>("", [provider], named).await
    };
    let first = "gateway.platforms.api_server:_resolve_request_runtime_agent_kwargs";
    let error = match find(first).await {
        Err(error) if !error.is_cancel() => error,
        found => return Ok(found?),
    };
    match find("gateway.run:_resolve_runtime_agent_kwargs_for_provider").await {
        Err(error) if !error.is_cancel() => {}
        found => return Ok(found?),
    }
    if is_needed {
        let text = text_of(call, &error).await;
        return Err(HermesError::new(NO_LOGIN, text).because(&error).into());
    }
    let kind = error.class_name();
    tracing::debug!(
        "api_server provider-runtime refresh failed for provider={provider} model={}: {kind}",
        text(Some(&model)).unwrap_or_default(),
    );
    Ok(Value::Null)
}

/// A provider that the agent is to use.
struct Wish {
    provider: Value,
    model: Value,
    /// No other provider may do the work.
    is_needed: bool,
}

impl Wish {
    /// Puts the settings of the provider into the ones of the agent. The result says if there are any.
    async fn apply(&self, own: &Live<'_>, settings: &Live<'_>) -> Result<bool, HermesError> {
        let named = json!({"target_model": self.model, "required": self.is_needed});
        let found: Value = own
            .call_named("_resolve_provider_runtime", [&self.provider], named)
            .await?;
        if !is_true(&found) {
            return Ok(false);
        }
        change(settings, &found).await?;
        Ok(true)
    }
}

/// The model of the turn. Without one, it is the usual one of the provider or the last one that worked in this chat.
async fn known_model(call: &Call) -> Result<Value, HermesError> {
    let own = Live::argument(call, "self");
    let mut model: Value = call.get("model").unwrap_or_default();
    let settings: Map<String, Value> = call.get("runtime_kwargs").unwrap_or_default();
    let provider = settings
        .get("provider")
        .filter(|provider| is_true(provider));
    if let (false, Some(provider)) = (is_true(&model), provider) {
        let find = "hermes_cli.models:get_default_model_for_provider";
        match ask(call, find, json!([provider])).await {
            Err(error) if error.is_cancel() => return Err(error),
            Err(_) => {}
            Ok(found) => model = found,
        }
        if let Some(model) = text(Some(&model)) {
            tracing::info!("No model configured — defaulting to {model} for provider {provider}");
        }
    }
    let key: Value = call.get("gateway_session_key").unwrap_or_default();
    let key = Some(key).filter(is_true).unwrap_or_else(|| "".into());
    let virtual_model: Value = own.field("_model_name").await?;
    let find = format!("{LAST_MODELS}.get");
    let get = async |key: &Value| {
        let found = own.call::<Value>(&find, [key]);
        Ok::<_, HermesError>(Some(found.await?).filter(is_true))
    };
    if !is_true(&model) {
        let last = match get(&key).await? {
            Some(last) => Some(last),
            None => get(&"*".into()).await?,
        };
        if let Some(last) = last.filter(|last| *last != virtual_model) {
            tracing::warn!(
                "Empty model resolved for session={} — recovering last-known-good model {last} (config read likely \
                 returned empty; see #35314)",
                text(Some(&key)).unwrap_or_default(),
            );
            return Ok(last);
        }
    } else if model != virtual_model {
        // Only a name that the client gave: each request has another id, so the table would grow without an end.
        let mut new = json!({"*": model});
        if let Some(key) = key.as_str().filter(|key| !key.is_empty()) {
            new[key] = model.clone();
        }
        own.call::<Value>(&format!("{LAST_MODELS}.update"), [new])
            .await?;
    }
    Ok(model)
}

/// The model that a person chose in this chat with `/model`.
async fn chosen_in_chat(call: &Call, key: &Value) -> Result<Value, HermesError> {
    let runner = Live::name(call, "gateway.run:_gateway_runner_ref");
    let Some(runner) = runner.make("", ()).await? else {
        return Ok(Value::Null);
    };
    let load = runner.make("_rehydrate_session_model_override", [key]);
    if let Err(error) = load.await {
        let kind = error.class_name();
        tracing::debug!("api_server failed to rehydrate session /model override: {kind}");
    }
    let found = runner.make("_session_model_overrides.get", [key]).await?;
    let Some(found) = found else {
        return Ok(Value::Null);
    };
    if !found.is_one_of(&["builtins:dict"]).await? {
        return Ok(Value::Null);
    }
    found.call("copy", ()).await
}

fn or(first: Value, second: &Value) -> Value {
    if is_true(&first) {
        first
    } else {
        second.clone()
    }
}

/// What the request itself asks for.
struct Asked<'a> {
    /// The settings that the name of the model stands for, if there are any.
    route: &'a Value,
    model: &'a Value,
    provider: &'a Value,
    is_strict: bool,
}

impl Asked<'_> {
    /// Puts the wishes into the settings. The result is the model.
    async fn apply(
        &self,
        own: &Live<'_>,
        settings: &Live<'_>,
        usual: Value,
        current: &Value,
    ) -> Result<Value, HermesError> {
        let of_route = |name| Value::from(text(self.route.get(name)));
        // With a route, the model of the request is only the name of the route.
        let model = if self.route.is_null() {
            self.model.clone()
        } else {
            of_route("model")
        };
        let model = or(model, &usual);
        let chosen = or(self.provider.clone(), &of_route("provider"));
        let provider = or(chosen.clone(), current);
        let mut is_applied = false;
        if is_true(&provider) && (is_true(&chosen) || model != usual) {
            let wish = Wish {
                provider: provider.clone(),
                model: model.clone(),
                is_needed: is_true(self.provider) || self.is_strict,
            };
            is_applied = wish.apply(own, settings).await?;
        }
        let mut new = Map::new();
        if !is_applied && is_true(&provider) && provider != *current {
            new.insert("provider".to_owned(), provider.clone());
        }
        for name in ["api_key", "base_url"] {
            let value = of_route(name);
            if is_true(&value) {
                new.insert(name.to_owned(), value);
            }
        }
        if !new.is_empty() {
            settings.call::<Value>("update", [new]).await?;
        }
        if is_true(self.route) {
            tracing::debug!(
                "api_server request selection applied: model={model} provider={provider}"
            );
        }
        Ok(model)
    }
}

/// Which model and which provider answer: the locked one, the one that a person chose in the chat, the saved one of the
/// chat, the one of the request, or the usual one.
async fn select(call: &Call) -> Result<Value, Halt> {
    let own = Live::argument(call, "self");
    let settings = Live::argument(call, "runtime_kwargs");
    let given = |name| call.get::<Value>(name).unwrap_or_default();
    let clean = |value: &Value| Value::from(text(Some(value)));
    let (asked_model, asked_provider) = (
        clean(&given("requested_model")),
        clean(&given("requested_provider")),
    );
    let route = given("route");
    let is_locked = is_true(&given("confirmed_runtime_lock"));
    let is_strict = is_true(&given("require_selected_provider"));
    let key = or(given("gateway_session_key"), &given("session_id"));
    let saved = clean(&given("session_model"));
    let current: Map<String, Value> = or_python(call.get("runtime_kwargs"))?;
    let current = clean(current.get("provider").unwrap_or_default());
    let chosen: Value = if is_locked {
        Value::Null
    } else {
        own.call("_session_model_override_for", [&key]).await?
    };
    let find = "hermes_cli.model_switch:resolve_effective_model";
    let mut model = given("model");
    let is_asked = is_true(&route) || is_true(&asked_model) || is_true(&asked_provider);
    let skipped = |winner: &str| {
        if is_asked {
            tracing::debug!("api_server request selection skipped: {winner} wins");
        }
    };
    if is_true(&chosen) {
        model = ask(call, find, json!([chosen, null, model])).await?;
        let has = |name| chosen.get(name).is_some_and(is_true);
        let wish = Wish {
            provider: or(clean(chosen.get("provider").unwrap_or_default()), &current),
            model: model.clone(),
            is_needed: is_strict && !(has("api_key") && has("base_url")),
        };
        wish.apply(&own, &settings).await?;
        change(&settings, &chosen).await?;
        skipped("session /model override");
    } else if is_true(&saved) && !is_locked {
        let wish = Wish {
            provider: current,
            model: saved.clone(),
            is_needed: false,
        };
        wish.apply(&own, &settings).await?;
        model = ask(call, find, json!([null, saved, model])).await?;
        skipped("session-persisted model");
    } else {
        let asked = Asked {
            route: &route,
            model: &asked_model,
            provider: &asked_provider,
            // A locked chat never goes on with the login of another provider.
            is_strict: is_locked || is_strict,
        };
        model = asked.apply(&own, &settings, model, &current).await?;
    }
    let args = json!([model, settings, given("gateway_session_key")]);
    let model: Value = own.call("_recover_or_record_model", args).await?;
    Ok(json!(Tuple {
        items: (model, chosen, asked_model, asked_provider)
    }))
}

/// The settings of the agent for a request. A check before the turn uses them too, so both see the same ones.
async fn resolve(call: &Call) -> Result<Value, Halt> {
    let adapter = Live::argument(call, "adapter");
    let given = |name| call.get::<Value>(name).unwrap_or_default();
    let is_locked = is_true(&given("confirmed_runtime_lock"));
    let name = given("gateway_session_key");
    let key = if is_true(&name) {
        name
    } else {
        given("session_id")
    };
    let chosen: Value = if is_locked {
        Value::Null
    } else {
        adapter.call("_session_model_override_for", [key]).await?
    };
    // The login of the usual provider can be missing, so the choice comes first.
    let (route, asked, saved) = (
        given("route"),
        given("requested_provider"),
        given("session_model"),
    );
    let provider = if is_true(&chosen) {
        text(chosen.get("provider"))
    } else if is_true(&saved) && !is_locked {
        None
    } else {
        text(Some(&asked)).or_else(|| text(route.get("provider")))
    };
    let runtime = "gateway.run:_resolve_runtime_agent_kwargs";
    let settings = if provider.is_some() {
        let usual = Made::by(
            "hermes_cli.runtime_provider:_get_model_config",
            json!([]),
            json!({}),
        );
        let usual = json!({"provider": later(usual, "get", json!(["provider"]), json!({}))});
        Live::name(call, "builtins:dict").part_of("", [usual]).await
    } else {
        Live::name(call, runtime).part_of("", ()).await
    };
    let settings = match settings {
        Ok(settings) => settings,
        Err(error) if is_a(call, &error, Object::name("builtins:RuntimeError")).await => {
            let text = text_of(call, &error).await;
            return Err(HermesError::new(NO_LOGIN, text).because(&error).into());
        }
        Err(error) => return Err(error.into()),
    };
    // Another provider that stands in for the usual one brings its own model.
    let model: Value = settings.call("pop", json!(["model", null])).await?;
    let model: Value = if is_true(&model) {
        model
    } else {
        ask(call, "gateway.run:_resolve_gateway_model", json!([])).await?
    };
    settings
        .call::<Value>("pop", json!(["_fallback_notice", null]))
        .await?;
    let failure = json!([
        Object::name("agent.primary_auth_fallback:RUNTIME_KEY"),
        null
    ]);
    let failure = settings.make("pop", failure).await?;
    let shot = Live::name(call, "agent.primary_auth_fallback:route_snapshot");
    let shot = shot.make("", [&settings]).await?;
    let named = json!({
        "requested_model": given("requested_model"), "requested_provider": asked, "route": route,
        "session_model": saved, "confirmed_runtime_lock": is_locked,
        "gateway_session_key": given("gateway_session_key"), "session_id": given("session_id"),
        "require_selected_provider": provider.is_some(),
    });
    let Tuple {
        items: (model, chosen, asked_model, asked_provider),
    } = adapter
        .call_named::<Tuple<(Value, Value, Value, Value)>>(
            "_select_agent_runtime",
            json!([settings, model]),
            named,
        )
        .await?;
    Ok(json!(Tuple {
        items: (
            model,
            settings,
            chosen,
            asked_model,
            asked_provider,
            failure,
            shot
        )
    }))
}

/// Makes the agent with the settings, the tools and the callbacks of the request.
async fn create(call: &Call) -> Result<Value, Halt> {
    let own = Live::argument(call, "self");
    let given = |name| call.get::<Value>(name).unwrap_or_default();
    let is_locked = is_true(&given("confirmed_runtime_lock"));
    let same = [
        "session_id",
        "gateway_session_key",
        "requested_model",
        "requested_provider",
        "route",
        "session_model",
        "confirmed_runtime_lock",
    ];
    let same = same.map(|name| (name.to_owned(), given(name)));
    let find = Live::name(
        call,
        "gateway.platforms.api_server_request_options:resolve_agent_runtime",
    );
    let found = find
        .part_of_named("", [&own], Value::Object(same.into_iter().collect()))
        .await?;
    let [model, chosen, asked_model, asked_provider] = [
        found.value::<Value>(0).await?,
        found.value(2).await?,
        found.value(3).await?,
        found.value(4).await?,
    ];
    let settings: Map<String, Value> = found.value(1).await?;
    let runtime = found.item(1).await?;
    let (failure, shot) = (found.item(5).await?, found.item(6).await?);
    let provider = settings.get("provider").cloned().unwrap_or_default();
    let mut agent = Map::new();
    agent.insert("model".to_owned(), model.clone());
    agent.extend(settings);
    agent.extend(kwargs(call, &own, &model, is_locked).await?);
    let agent = Live::name(call, "run_agent:AIAgent")
        .part_of_named("", (), agent.into())
        .await?;
    let failed = "agent.primary_auth_fallback:failure_for_route";
    let failed = Made::by(
        "operator:call",
        json!([Object::name(failed), failure, shot, runtime]),
        json!({}),
    );
    let attach = "agent.primary_auth_fallback:attach_primary_auth_failure";
    ask::<Value>(call, attach, json!([agent, failed])).await?;
    let source = if is_locked {
        "session_model_lock"
    } else if is_true(&chosen) {
        "session_model_override"
    } else if [&given("route"), &asked_model, &asked_provider]
        .into_iter()
        .any(is_true)
    {
        "raw_request"
    } else {
        "global"
    };
    let real = async |name: &str, or: Value| {
        let found = agent.known_field::<Value>(name).await?;
        Ok::<_, HermesError>(found.filter(is_true).unwrap_or(or))
    };
    let provider = if is_true(&provider) {
        provider
    } else {
        real("provider", "".into()).await?
    };
    let state = json!({
        "provider": provider, "model": real("model", model).await?, "route_source": source,
    });
    agent.set("_hermes_api_runtime", state).await?;
    Ok(json!(agent))
}

/// All arguments of the agent besides the ones of its provider.
async fn kwargs(
    call: &Call,
    own: &Live<'_>,
    model: &Value,
    is_locked: bool,
) -> Result<Map<String, Value>, Halt> {
    let Plain(options) = call.get("model_options").unwrap_or(Plain(Value::Null));
    let config = Live::name(call, "gateway.run:_load_gateway_config");
    let config = config.make("", ()).await?;
    let tools = Live::name(call, "tools.toolsets:_get_platform_tools");
    let tools = later(tools, "__call__", json!([config, "api_server"]), json!({}));
    let mut tools: Value = ask(call, "builtins:sorted", json!([tools])).await?;
    let show = json!([config, "api_server", "interim_assistant_messages", true]);
    let Truth(has_remarks) = ask(call, SHOW, show).await?;
    let mut most: Value = ask(call, "gateway.run:_current_max_iterations", json!([])).await?;
    if !call
        .get::<Value>("room_dispatch")
        .unwrap_or_default()
        .is_null()
    {
        let policy: Value = call.get("room_execution_policy").unwrap_or_default();
        let policy = if is_true(&policy) { policy } else { json!({}) };
        let read = "gateway.hosted_room_execution_policy:RoomExecutionPolicy.from_mapping";
        let policy = Live::name(call, read).part_of("", [policy]).await?;
        let list = [part_of(&policy, "enabled_toolsets")];
        tools = ask(call, "builtins:list", json!(list)).await?;
        most = policy.field("max_iterations").await?;
    }
    // Each model can have its own setting, so the model must be known before.
    let thinking = match reasoning(&options) {
        Some(thinking) => thinking,
        None => {
            ask(
                call,
                "gateway.run:GatewayRunner._load_reasoning_config",
                json!([model]),
            )
            .await?
        }
    };
    let mut named = Map::new();
    let more: Value = ask(
        call,
        "gateway.run:_checkpoint_agent_kwargs",
        json!([config]),
    )
    .await?;
    if let Value::Object(more) = more {
        named.extend(more);
    }
    let callbacks = [
        "stream_delta_callback",
        "tool_progress_callback",
        "tool_start_callback",
        "tool_complete_callback",
        "interim_assistant_callback",
        "reasoning_callback",
        "status_callback",
    ];
    for name in callbacks {
        let is_there = name != "interim_assistant_callback" || has_remarks;
        let callback = call.get::<Value>(name).filter(|_| is_there);
        named.insert(name.to_owned(), callback.unwrap_or_default());
    }
    let prompt: Value = call.get("ephemeral_system_prompt").unwrap_or_default();
    let store = own.make("_ensure_store", ()).await?;
    let persistence = "gateway.platforms.api_server_store:adapter_persistence";
    let persistence = Live::name(call, persistence).make("", [own]).await?;
    let spare: Value = if is_locked {
        Value::Null
    } else {
        ask(
            call,
            "gateway.run:GatewayRunner._load_fallback_model",
            json!([]),
        )
        .await?
    };
    let chat = Object::argument("session_id");
    let memory = own.make("_memory_sessions.checkout", [&chat]).await?;
    let all = json!({
        "max_iterations": most, "quiet_mode": true, "verbose_logging": false,
        "ephemeral_system_prompt": Some(prompt).filter(is_true), "enabled_toolsets": tools, "session_id": chat,
        "platform": "api_server", "session_db": store, "persistence": persistence, "fallback_model": spare,
        "reasoning_config": thinking, "gateway_session_key": Object::argument("gateway_session_key"),
        "memory_manager": memory,
    });
    if let Value::Object(all) = all {
        named.extend(all);
    }
    if let Some(tier) = tier(&options) {
        named.insert("service_tier".to_owned(), tier);
    }
    Ok(named)
}

/// Whether the login is good, but the provider got too many requests. The cause of the error says it.
async fn is_too_much(call: &Call) -> Result<bool, HermesError> {
    let error = Live::argument(call, "self");
    let mut cause = error.child("__cause__").await?;
    if let Some(first) = &cause
        && Live::name(call, "builtins:isinstance")
            .call("", json!([first, Object::name("builtins:RuntimeError")]))
            .await?
    {
        cause = first.child("__cause__").await?;
    }
    let find = "hermes_cli.auth:is_rate_limited_auth_error";
    let Truth(is_too_much) = ask(call, find, json!([cause])).await?;
    Ok(is_too_much)
}

/// What a person reads in the chat instead of an answer.
async fn problem_text(call: &Call) -> Result<Value, HermesError> {
    let own = Live::argument(call, "self");
    let label = if own.call("is_rate_limited", ()).await? {
        "platform.api_server.provider_rate_limited"
    } else {
        "platform.api_server.provider_auth_failed"
    };
    let show = Live::name(call, "gateway.platforms.api_server:t");
    let label: Value = show.call("", [label]).await?;
    let named = json!({"label": label, "error": own});
    show.call_named("", ["platform.api_server.provider_error_line"], named)
        .await
}
