//! Which model answers a chat, and with which provider and key. It is the first part of `gateway/run_turn_prepare.py`
//! of Hermes.
//!
//! The first one counts: the model that the person chose for the chat with `/model`, the model of the channel, and the
//! model of the settings.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::tools::{attributes, or_nothing, plain_name, some, tell};
use crate::gateway::{
    access::{
        ask::{Done, except, is_a, must},
        dictionary::{Dictionary, field},
    },
    python::{equal, str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{Object, Truth, Tuple, is_true, members},
    },
};

/// The keys of the values that the resolver of Hermes adds only for its caller.
const FAILED_LOGIN: &str = "_primary_auth_failure";
const NOTICE: &str = "_fallback_notice";

const SET_NOTICE: &str = "agent.primary_auth_fallback:set_pending_fallback";
const SET_FAILED_LOGIN: &str = "agent.primary_auth_fallback:set_pending_primary_auth_failure";
const NOTICE_TEXT: &str = "hermes_cli.fallback_config:pre_agent_fallback_notice";
const FOR_PROVIDER: &str = "gateway.run:_resolve_runtime_agent_kwargs_for_provider";
const FOR_CHOICE: &str = "gateway.run_turn_prepare:resolve_override_runtime_kwargs";
const WITH_CHANNEL: &str = "gateway.run_turn_prepare:_resolve_channel_runtime";
const PROVIDERS: &str = "hermes_cli.auth:PROVIDER_REGISTRY";
const SECRET: &str = "agent.secret_scope:get_secret_str";
const MANAGED_LOGINS: [&str; 3] = ["oauth_external", "oauth_device_code", "oauth_minimax"];
const XAI: &str = "xai-oauth";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_turn_prepare:_resolve_policy_agent_runtime",
        |call, fallback: Value, record_notice: Truth| async {
            let [run, policy] = ["runner", "policy"].map(|name| Live::argument(call, name));
            by_policy(&run, &policy, &fallback, record_notice.0)
                .await
                .map(pair)
        }
    )
    .keeps(&["policy", "runner"]),
    flow!(
        "gateway.run_turn_prepare:_default_model_if_unset",
        |call, model: Value, runtime_kwargs: Dictionary| async {
            model_or_first(&Live::argument(call, "model"), model, &runtime_kwargs).await
        }
    ),
    turn!(
        "gateway.run_turn_prepare:_recover_or_remember_model",
        |call, skey: Value, model: Value| async {
            keep_model(&Live::argument(call, "runner"), &skey, model).await
        }
    ),
    flow!(
        "gateway.run_turn_prepare:_oauth_registry_row",
        |call, provider: Value| async {
            row_of(&Live::argument(call, "provider"), &provider).await
        }
    ),
    flow!(
        "gateway.run_turn_prepare:_managed_oauth_env_host",
        |call, provider: String, base_url_env_var: Value| async {
            own_host(
                &Live::argument(call, "provider"),
                &provider,
                &base_url_env_var,
            )
            .await
        }
    ),
    flow!(
        "gateway.run_turn_prepare:_session_override_uses_managed_oauth",
        |call| async {
            let chosen: Option<Value> = call.get("override");
            let chosen = Dictionary::or_empty(chosen.as_ref());
            uses_login(&Live::argument(call, "override"), &chosen).await
        }
    ),
    flow!(FOR_CHOICE, |call,
                       provider: Value,
                       model: Value,
                       base_url: Value| async {
        let near = Live::argument(call, "provider");
        for_choice(&near, &provider, &model, &base_url).await
    }),
    flow!(
        "gateway.run_turn_prepare:_resolve_session_override_runtime",
        |call, managed_oauth: Truth| async {
            let choice = Choice::of(Live::argument(call, "override")).await?;
            choice.runtime(managed_oauth.0).await
        }
    )
    .keeps(&["override"]),
    turn!(
        "gateway.run_turn_prepare:_log_missing_session_override",
        |call, skey: Value, model: Value| async {
            log_no_choice(&Live::argument(call, "runner"), &skey, &model).await
        }
    ),
    plain!(
        "gateway.run_turn_prepare:_session_override_snapshot",
        &[],
        |call| { picture(&call.get("override")?) }
    ),
    turn!("gateway.run_turn_prepare:_channel_override", |call| async {
        of_channel(
            &Live::argument(call, "runner"),
            Live::optional(call, "source").as_ref(),
        )
        .await
    }),
    turn!(WITH_CHANNEL, |call,
                         model: Value,
                         runtime_kwargs: Dictionary,
                         keep_model: Truth| async {
        let run = Live::argument(call, "runner");
        let source = Live::optional(call, "source");
        let route = (model, runtime_kwargs);
        with_channel(&run, source.as_ref(), route, keep_model.0)
            .await
            .map(pair)
    }),
    turn!(
        "gateway.run_turn_prepare:GatewayTurnPrepareMixin._resolve_session_agent_runtime",
        |call, record_notice: Truth| async {
            let wish = Wish {
                run: Live::argument(call, "self"),
                source: Live::optional(call, "source"),
                is_for_turn: record_notice.0,
            };
            wish.resolve().await.map(pair)
        }
    ),
    turn!(
        "gateway.run_turn_prepare:GatewayTurnPrepareMixin._resolve_turn_agent_config",
        |call, model: Value, runtime_kwargs: Dictionary, tier: Value| async {
            let run = Live::argument(call, "self");
            // The normal value of Hermes is an object, and then the speed of the gateway counts.
            let tier = if tier.is_object() {
                attributes(&run, ["_service_tier"]).await?[0].clone()
            } else {
                tier
            };
            route_of_turn(&run, &model, &runtime_kwargs, &tier).await
        }
    ),
    turn!(
        "gateway.run_turn_prepare:GatewayTurnPrepareMixin._sync_session_model_from_agent",
        |call, session_id: Value| async {
            let agent = Live::optional(call, "agent");
            save_route(&Live::argument(call, "self"), &session_id, agent.as_ref()).await
        }
    ),
];

/// A model, and the values with which Hermes makes an agent for it.
type Route = (Value, Dictionary);

fn pair(route: Route) -> Tuple<Route> {
    Tuple { items: route }
}

/// The route of a chat with its own frozen settings, for example a chat of the `hermes` command. It has its own backup
/// models.
async fn by_policy(
    run: &Live<'_>,
    policy: &Live<'_>,
    fallback: &Value,
    is_for_turn: bool,
) -> Done<Route> {
    let find = "gateway.session_authorities:active_authority";
    let authority = run.made_by(find, [run]).await?;
    let settings = policy.part_of("effective", [&authority]).await?;
    let (frozen, model) = (settings.item(0).await?, settings.value(1).await?);
    let frozen = must(frozen)?;
    let chosen: Value = frozen.call("get", ["model"]).await?;
    let provider = field(&chosen, "provider").cloned().unwrap_or_default();
    let key = "gateway.session_policy:route_launch_key";
    let key = run.made_by(key, (&authority, policy, &frozen)).await?;
    let find = run.other("gateway.session_worker_construct:route_runtime");
    let args = (policy, &frozen, &model, key);
    let found: Tuple<(Dictionary, Option<Dictionary>)> = find
        .call_named("", args, json!({"fallback": fallback}))
        .await?;
    let (runtime, backup) = found.items;
    let kwargs = "gateway.run:_runtime_agent_kwargs";
    let Some(backup) = backup else {
        let kwargs: Dictionary = run.function(kwargs, [&runtime]).await?;
        let model = model_or_first(run, model, &kwargs).await?;
        return Ok((model, kwargs));
    };
    run.function::<()>(SET_FAILED_LOGIN, [runtime.value(FAILED_LOGIN)])
        .await?;
    let first = |values: [Option<&Value>; 2], other: &str| {
        let known = values.into_iter().flatten().next();
        known.cloned().unwrap_or_else(|| other.into())
    };
    let args = [
        first([some(&provider), None], ""),
        first([some(&model), None], ""),
        first(
            [runtime.some("provider"), backup.some("provider")],
            "unknown",
        ),
        first([backup.some("model"), None], "default"),
    ];
    let notice: Value = run.function(NOTICE_TEXT, args).await?;
    if is_for_turn {
        let route = json!({"provider": provider, "model": model});
        run.function::<()>(SET_NOTICE, (notice, route)).await?;
    }
    let kwargs: Dictionary = run.function(kwargs, [&runtime]).await?;
    Ok((backup.value("model"), kwargs))
}

/// The settings can have a provider without a model. Then Hermes takes the first model of the provider.
async fn model_or_first(near: &Live<'_>, model: Value, runtime: &Dictionary) -> Done<Value> {
    let provider = runtime.value("provider");
    if is_true(&model) || !is_true(&provider) {
        return Ok(model);
    }
    let find = "hermes_cli.models:get_default_model_for_provider";
    let first = except(near.function::<Value>(find, [&provider]).await)?;
    Ok(match first {
        Ok(first) if is_true(&first) => {
            let [first_model, provider] = [&first, &provider].map(str_of);
            tracing::info!(
                "No model configured — defaulting to {first_model} for provider {provider}"
            );
            first
        }
        _ => model,
    })
}

/// Remembers a good model. Sometimes the settings are not readable for a moment, and then the last good model of the
/// chat, or of any chat, answers.
async fn keep_model(run: &Live<'_>, key: &Value, model: Value) -> Done<Value> {
    const LAST: &str = "conversation.last_resolved_model";
    if is_true(&model) {
        for key in some(key).into_iter().chain([&"*".into()]) {
            let state = run.part_of("_session_state", [key]).await?;
            let conversation = state.part("conversation").await?;
            conversation.set("last_resolved_model", &model).await?;
        }
        return Ok(model);
    }
    for key in some(key).into_iter().chain([&"*".into()]) {
        let Some(state) = run.make("_peek_session_state", [key]).await? else {
            continue;
        };
        let last: Value = state.field(LAST).await?;
        if is_true(&last) {
            let (key, last_model) = (or_nothing(key), str_of(&last));
            tracing::warn!(
                "Empty model resolved for session={key} — recovering last-known-good model {last_model} (config read \
                 likely returned empty; see #35314)"
            );
            return Ok(last);
        }
    }
    Ok(model)
}

/// What Hermes knows about a provider, also for another name of it.
async fn row_of<'a>(near: &Live<'a>, provider: &Value) -> Done<Option<Live<'a>>> {
    let name = plain_name(provider);
    if name.is_empty() {
        return Ok(None);
    }
    let rows = near.other(PROVIDERS);
    if let Some(row) = rows.make("get", [&name]).await? {
        return Ok(Some(row));
    }
    let find = "providers:get_provider_profile";
    let Some(profile) = near.made_by(find, [&name]).await? else {
        return Ok(None);
    };
    rows.make("get", [profile.field::<Value>("name").await?])
        .await
}

/// The other address of a provider with a login, which the owner wrote into the variables of the profile.
async fn own_host(near: &Live<'_>, provider: &str, variable: &Value) -> Done<String> {
    let secret = async |name: Value| -> Done<String> {
        let secret: String = near.function(SECRET, (name, "")).await?;
        Ok(strip(&secret).to_owned())
    };
    if provider == XAI {
        let mut host = secret("HERMES_XAI_BASE_URL".into()).await?;
        if host.is_empty() {
            host = secret("XAI_BASE_URL".into()).await?;
        }
        let check = near.other("hermes_cli.auth_xai:_xai_validate_inference_base_url");
        let normal = Object::name("hermes_cli.auth_xai:DEFAULT_XAI_OAUTH_BASE_URL");
        return check
            .call_named("", [host], json!({"fallback": normal}))
            .await;
    }
    let variable = if is_true(variable) {
        variable.clone()
    } else {
        let names = near.other("hermes_cli.auth_constants:OAUTH_BASE_URL_ENV_VARS");
        names.call("get", [provider]).await?
    };
    if is_true(&variable) {
        secret(variable).await
    } else {
        Ok(String::new())
    }
}

/// An address without the `/` at its end.
fn address(value: &Value) -> &str {
    value.as_str().unwrap_or_default().trim_end_matches('/')
}

/// Whether the chosen model uses the login of the profile at the real address of the provider. A key for another
/// address must never come from the login, and the key of the login must never go to another address.
async fn uses_login(near: &Live<'_>, chosen: &Dictionary) -> Done<bool> {
    if chosen.0.is_empty() || chosen.some("owns_credentials").is_some() {
        return Ok(false);
    }
    let (provider, host) = (
        plain_name(&chosen.value("provider")),
        chosen.value("base_url"),
    );
    let host = address(&host);
    if provider.is_empty() || host.is_empty() {
        return Ok(false);
    }
    if provider == "anthropic" {
        let is_native = "agent.anthropic_credentials:is_native_anthropic_host";
        return near.function(is_native, [host]).await;
    }
    let Some(row) = row_of(near, &provider.into()).await? else {
        return Ok(false);
    };
    let names = [
        "auth_type",
        "inference_base_url",
        "extra",
        "id",
        "base_url_env_var",
    ];
    let [login, normal, extra, id, variable] = attributes(&row, names).await?;
    if !MANAGED_LOGINS.iter().any(|known| login == *known) {
        return Ok(false);
    }
    let china = field(&extra, "cn_inference_base_url");
    let own = own_host(near, id.as_str().unwrap_or_default(), &variable).await?;
    let own = own.trim_end_matches('/');
    Ok([address(&normal), china.map_or("", address), own].contains(&host))
}

/// The provider, the address and the key for a chosen model. A chosen address of its own gets its own key, and never
/// the key of the profile.
async fn for_choice(
    near: &Live<'_>,
    provider: &Value,
    model: &Value,
    host: &Value,
) -> Done<Dictionary> {
    let key_of = "hermes_cli.runtime_provider_custom:_route_key";
    let resolve = near.other(FOR_PROVIDER);
    let target = json!({"target_model": some(model)});
    let is_custom = plain_name(&str_of(provider).into()) == "custom";
    let own_key: Value = if is_custom {
        near.function(key_of, [host]).await?
    } else {
        Value::Null
    };
    let is_own = is_true(&own_key);
    let mut runtime: Dictionary = match resolve.call_named("", [provider], target).await {
        Err(error) if is_own && is_a(near, &error, &["builtins:RuntimeError"]).await? => {
            // The profile has no key, but the chosen address can have its own.
            Dictionary::default()
        }
        runtime => runtime?,
    };
    if is_own {
        let known: Value = near.function(key_of, [runtime.value("base_url")]).await?;
        if known == own_key {
            return Ok(runtime);
        }
        let named = json!({"target_model": some(model), "base_url": host});
        return resolve.call_named("", [provider], named).await;
    }
    let known = or_nothing(&runtime.value("base_url"));
    if !is_true(host) || known.is_empty() {
        return Ok(runtime);
    }
    let local = near.other("hermes_cli.local_runtime.endpoint:LLAMACPP_ALIASES");
    let name = plain_name(&str_of(provider).into());
    if local.call("__contains__", [name]).await? {
        return Ok(runtime);
    }
    let is_same = "utils:same_base_url_origin";
    if !near.function(is_same, (str_of(host), known)).await? {
        // The key of the provider stays at its own address.
        let no_key = Object::name("hermes_cli.runtime_provider_missing_key:NO_KEY_PLACEHOLDER");
        runtime.put("api_key", no_key);
        runtime.put("credential_pool", Value::Null);
    }
    Ok(runtime)
}

/// The model that the person chose for the chat.
struct Choice<'a> {
    /// The dictionary in Python. A new key of a login goes into it.
    object: Live<'a>,
    content: Dictionary,
}

impl<'a> Choice<'a> {
    async fn of(object: Live<'a>) -> Done<Self> {
        let content = object.field("").await?;
        Ok(Self { object, content })
    }

    /// The address and the key for the choice. With a login, they must still be the ones of the choice.
    async fn runtime(&self, uses_login: bool) -> Done<Dictionary> {
        let near = &self.object;
        let [provider, model, host] =
            ["provider", "model", "base_url"].map(|name| self.content.value(name));
        let runtime: Dictionary = near.function(FOR_CHOICE, (&provider, model, &host)).await?;
        if !uses_login {
            return Ok(runtime);
        }
        let mut names = BTreeSet::from([str_of(&provider), plain_name(&provider)]);
        if let Some(row) = row_of(near, &provider).await? {
            let id: Value = row.field("id").await?;
            names.extend(some(&id).map(str_of));
        }
        let is_known = names.contains(&str_of(&runtime.value("provider")));
        if !is_known
            || address(&runtime.value("base_url")) != address(&host)
            || runtime.some("api_key").is_none()
        {
            return Err(crate::gateway::rules::HermesError::new(
                "builtins:RuntimeError",
                "Managed OAuth resolution no longer matches the session route",
            ));
        }
        // Hermes reads the choice again later, and it must have the new key then.
        let new = json!({
            "api_key": runtime.value("api_key"), "credential_pool": runtime.value("credential_pool"),
        });
        near.call_named::<()>("update", (), new).await?;
        Ok(runtime)
    }
}

/// A line of the log for a chat without a chosen model. It names some chats that have one.
async fn log_no_choice(run: &Live<'_>, key: &Value, model: &Value) -> Done<()> {
    let log = run.other("gateway.run_turn_prepare:logger");
    if !log.call("isEnabledFor", [10]).await? {
        return Ok(());
    }
    let mut others = Vec::new();
    if let Some(sessions) = run.make("_sessions_map", ()).await? {
        for chat in must(sessions.make("items", ()).await?)?.items().await? {
            let state = must(chat.item(1).await?)?;
            let choice = state.child("conversation.model_override").await?;
            if choice.is_some() && others.len() < 5 {
                others.push(chat.value::<Value>(0).await?);
            }
        }
    }
    let (key, model, others) = (or_nothing(key), str_of(model), str_of(&others.into()));
    tracing::debug!(
        "No session model override: session={key} config_model={model} override_keys={others}"
    );
    Ok(())
}

/// The values of a choice that an agent needs.
fn picture(chosen: &Dictionary) -> Dictionary {
    let mut picture = Dictionary::default();
    for name in [
        "provider",
        "requested_provider",
        "api_key",
        "base_url",
        "api_mode",
        "max_tokens",
        "credential_pool",
        "request_overrides",
    ] {
        picture.put(name, chosen.value(name));
    }
    picture.put("capabilities", chosen.part("capabilities"));
    picture
}

/// The model that the settings give to a channel.
async fn of_channel<'a>(run: &Live<'a>, source: Option<&Live<'_>>) -> Done<Option<Live<'a>>> {
    let Some(source) = source else {
        return Ok(None);
    };
    let find = "_serving_channel_config";
    let Some(settings) = run.make(find, [source]).await? else {
        return Ok(None);
    };
    let names = ["platform", "chat_id", "thread_id", "parent_chat_id"];
    let [app, chat, thread, parent] = attributes(source, names).await?;
    let place = json!({
        "thread_id": some(&thread).map(str_of), "parent_id": some(&parent).map(str_of),
    });
    let find = run.other("gateway.run:_get_channel_override");
    find.make_named("", (settings, app, or_nothing(&chat)), place)
        .await
}

/// The same route, or the one of the channel. `keeps_model` is for a backup: its model wins over a channel that names
/// only a model.
async fn with_channel(
    run: &Live<'_>,
    source: Option<&Live<'_>>,
    (mut model, mut runtime): Route,
    keeps_model: bool,
) -> Done<Route> {
    let Some(channel) = of_channel(run, source).await? else {
        return Ok((model, runtime));
    };
    let [own_model, provider] = attributes(&channel, ["model", "provider"]).await?;
    if is_true(&own_model) && (is_true(&provider) || !keeps_model) {
        model = own_model.clone();
    }
    if is_true(&provider) {
        let named = json!({"target_model": some(&model)});
        let resolve = run.other(FOR_PROVIDER);
        runtime = resolve.call_named("", [&provider], named).await?;
        let first = runtime.take("model");
        if is_true(&first) && !is_true(&own_model) {
            model = first;
        }
    }
    Ok((model, runtime))
}

/// The question for the model of a chat.
struct Wish<'a> {
    run: Live<'a>,
    source: Option<Live<'a>>,
    /// The turn tells the person when a backup answers. A command such as `/status` must not take this note away.
    is_for_turn: bool,
}

/// What the steps of a [`Wish`] know about the chat.
struct Known<'a> {
    key: Value,
    /// The model of the settings.
    model: Value,
    choice: Option<Choice<'a>>,
    uses_login: bool,
}

/// The answer of a step.
enum Next<'a> {
    /// The chosen model answers.
    Done(Route),
    /// The address and the key are known, but the channel and the choice still count.
    Runtime(Option<Choice<'a>>, Dictionary),
    /// The settings and their backups come next. The second value is a choice that does not work now.
    Settings(Option<Choice<'a>>, Option<Dictionary>),
}

impl<'a> Wish<'a> {
    async fn resolve(&self) -> Done<Route> {
        let run = &self.run;
        if self.is_for_turn {
            run.function::<()>(SET_NOTICE, [Value::Null]).await?;
        }
        run.function::<()>(SET_FAILED_LOGIN, [Value::Null]).await?;
        if let Some(source) = &self.source {
            let find = "gateway.session_policy:policy_for_source";
            if let Some(policy) = run.made_by(find, (run, source)).await? {
                let find = run.other("gateway.run_turn_prepare:_resolve_policy_agent_runtime");
                let named = json!({
                    "fallback": Object::argument("fallback"), "record_notice": self.is_for_turn,
                });
                let route: Tuple<Route> = find.call_named("", (run, policy), named).await?;
                return Ok(route.items);
            }
        }
        let known = self.known().await?;
        let (key, first_model) = (known.key.clone(), known.model.clone());
        match self.chosen_route(known).await? {
            Next::Done((model, runtime)) => Ok((model, runtime)),
            Next::Runtime(choice, runtime) => {
                let route = (first_model, runtime);
                self.finish(&key, choice, None, Value::Null, route, None)
                    .await
            }
            Next::Settings(choice, refused) => {
                self.normal_route(&key, first_model, choice, refused).await
            }
        }
    }

    async fn known(&self) -> Done<Known<'a>> {
        let run = &self.run;
        let given = Object::argument;
        let find = "_resolve_session_key_or_none";
        let key: Value = run
            .call(find, (given("source"), given("session_key")))
            .await?;
        let model = "gateway.run:_resolve_gateway_model";
        let model = run.function(model, [given("user_config")]).await?;
        let mut choice = None;
        if is_true(&key) {
            tell(run, "_rehydrate_session_model_override", [&key]).await?;
            if let Some(state) = run.make("_peek_session_state", [&key]).await?
                && let Some(chosen) = state.child("conversation.model_override").await?
            {
                choice =
                    Some(Choice::of(chosen).await?).filter(|choice| !choice.content.0.is_empty());
            }
        }
        let uses_login = match &choice {
            Some(choice) => uses_login(run, &choice.content).await?,
            None => false,
        };
        Ok(Known {
            key,
            model,
            choice,
            uses_login,
        })
    }

    /// Gives the values of a choice the keys of its provider, if they are not there.
    async fn with_keys(
        &self,
        choice: &Choice<'_>,
        model: &Value,
        runtime: &mut Dictionary,
    ) -> Done<()> {
        if !runtime.value("credential_pool").is_null() {
            return Ok(());
        }
        let find = "gateway.run:_credential_pool_for_provider";
        let [provider, host] = ["provider", "base_url"].map(|name| choice.content.value(name));
        let keys: Value = self.run.function(find, (provider, model, host)).await?;
        runtime.put("credential_pool", keys);
        Ok(())
    }

    /// The model that the person chose with `/model`.
    async fn chosen_route(&self, known: Known<'a>) -> Done<Next<'a>> {
        let run = &self.run;
        let (key, uses_login) = (&known.key, known.uses_login);
        let Some(choice) = known.choice else {
            log_no_choice(run, key, &known.model).await?;
            return Ok(Next::Settings(None, None));
        };
        let own_model = choice.content.named("model").cloned();
        let model = own_model.unwrap_or_else(|| known.model.clone());
        let mut runtime = picture(&choice.content);
        let has_key = runtime.some("api_key").is_some();
        let shown = [&or_nothing(key).into(), &known.model, &model].map(str_of);
        let [chat, first_model, own_model] = shown;
        if has_key && !uses_login {
            self.with_keys(&choice, &model, &mut runtime).await?;
            let provider = str_of(&runtime.value("provider"));
            tracing::debug!(
                "Session model override (fast): session={chat} config_model={first_model} -> \
                 override_model={own_model} provider={provider}"
            );
            return Ok(Next::Done((model, runtime)));
        }
        tracing::debug!(
            "Session model override (provider resolution): session={chat} config_model={first_model} \
             override_model={own_model}"
        );
        if choice.content.some("provider").is_none() {
            return Ok(Next::Settings(Some(choice), None));
        }
        let provider = str_of(&choice.content.value("provider"));
        match except(choice.runtime(uses_login).await)? {
            Ok(new) if uses_login => {
                // Only the key is new. All other things stay as the person chose them.
                runtime.put("api_key", new.value("api_key"));
                runtime.put("credential_pool", new.value("credential_pool"));
            }
            Ok(new) => return Ok(Next::Runtime(Some(choice), new)),
            Err(error) if uses_login && has_key => {
                let error = error.text();
                tracing::warn!(
                    "Session /model override {provider}: auth store did not resolve ({error}); keeping the session's \
                     last-known credential"
                );
                self.with_keys(&choice, &model, &mut runtime).await?;
            }
            Err(error) => {
                // The model must not go to the address of another provider. So this turn runs with the settings, and
                // the next one tries the choice again.
                let error = error.text();
                tracing::warn!("Session /model override provider {provider} unavailable: {error}");
                return Ok(Next::Settings(None, Some(choice.content)));
            }
        }
        let model = keep_model(run, key, model).await?;
        Ok(Next::Done((model, runtime)))
    }

    /// The provider of the settings, or a backup of it.
    async fn normal_route(
        &self,
        key: &Value,
        model: Value,
        choice: Option<Choice<'a>>,
        refused: Option<Dictionary>,
    ) -> Done<Route> {
        let run = &self.run;
        let channel = match of_channel(run, self.source.as_ref()).await? {
            Some(channel) => Some(attributes(&channel, ["model", "provider"]).await?),
            None => None,
        };
        // A model without a provider goes to the provider of the settings.
        let own_model = choice
            .as_ref()
            .and_then(|choice| choice.content.some("model"));
        let own_model = own_model.or_else(|| {
            let [model, provider] = channel.as_ref()?;
            (!is_true(provider)).then_some(model)
        });
        let own_model = own_model.filter(|model| is_true(model)).cloned();
        let args = Vec::from_iter(&own_model);
        let find = "gateway.run:_resolve_runtime_agent_kwargs";
        let runtime = run.function(find, &args).await?;
        let model = own_model.unwrap_or(model);
        let first_route = if let Some(refused) = &refused {
            json!(refused)
        } else {
            let settings = "hermes_cli.runtime_provider:_get_model_config";
            let settings: Dictionary = run.function(settings, ()).await?;
            json!({"provider": settings.value("provider"), "model": model})
        };
        let is_replaced = channel.is_some_and(|[_, provider]| is_true(&provider));
        let route = (model, runtime);
        self.finish(key, choice, refused, first_route, route, Some(is_replaced))
            .await
    }

    /// The channel and the choice change the route, and the person gets a note when a backup answers. `is_replaced`
    /// says that the channel has its own provider, and it is `None` for the route of a choice.
    async fn finish(
        &self,
        key: &Value,
        choice: Option<Choice<'a>>,
        refused: Option<Dictionary>,
        first_route: Value,
        (mut model, mut runtime): Route,
        is_replaced: Option<bool>,
    ) -> Done<Route> {
        let run = &self.run;
        let mut notice = runtime.take(NOTICE);
        let is_backup = is_true(&notice);
        let failure = runtime.take(FAILED_LOGIN);
        let account = |runtime: &Dictionary| {
            ["provider", "base_url", "api_key"].map(|name| runtime.value(name))
        };
        let first_account = account(&runtime);
        let own_model = runtime.take("model");
        if is_true(&own_model) {
            let [old, new] = [&model, &own_model].map(str_of);
            tracing::info!("Runtime provider supplied explicit model override: {old} -> {new}");
            model = own_model;
        }
        if let Some(refused) = refused
            && !is_backup
        {
            let args = (
                refused.value("provider"),
                refused.value("model"),
                runtime.value("provider"),
                &model,
            );
            notice = run.function(NOTICE_TEXT, args).await?;
        }
        let is_replaced = is_replaced.unwrap_or_default();
        let channel = run.other(WITH_CHANNEL);
        let args = (run, &self.source, model, runtime);
        let route: Tuple<Route> = channel
            .call_named("", args, json!({"keep_model": is_backup}))
            .await?;
        (model, runtime) = route.items;
        if choice.is_some() && is_true(key) && (is_replaced || !is_backup) {
            let choose = "_apply_session_model_override";
            let route: Tuple<Route> = run.call(choose, (key, model, runtime)).await?;
            (model, runtime) = route.items;
        }
        let is_first = account(&runtime) == first_account;
        let failure = if is_first { failure } else { Value::Null };
        run.function::<()>(SET_FAILED_LOGIN, [failure]).await?;
        if self.is_for_turn {
            let note = if is_replaced {
                Vec::new()
            } else {
                vec![notice, first_route]
            };
            run.function::<()>(SET_NOTICE, note).await?;
        }
        let model = model_or_first(run, model, &runtime).await?;
        Ok((keep_model(run, key, model).await?, runtime))
    }
}

/// The model and the way to it for one turn. A chat that pays for speed sends more with each request.
async fn route_of_turn(
    run: &Live<'_>,
    model: &Value,
    given: &Dictionary,
    tier: &Value,
) -> Done<Value> {
    let mut runtime = Dictionary::default();
    for name in [
        "api_key",
        "base_url",
        "provider",
        "requested_provider",
        "api_mode",
        "command",
        "args",
        "credential_pool",
        "max_tokens",
        "capabilities",
    ] {
        runtime.put(name, given.value(name));
    }
    let args = match runtime.some("args") {
        None => Vec::new(),
        Some(args) => members(args).cloned().unwrap_or_default(),
    };
    runtime.put("args", args.clone());
    runtime.put("capabilities", runtime.part("capabilities"));
    let [provider, requested, host, mode, command] = [
        "provider",
        "requested_provider",
        "base_url",
        "api_mode",
        "command",
    ]
    .map(|name| runtime.value(name));
    let mut extra = json!(given.part("request_overrides"));
    if ["priority", "ultrafast"].iter().any(|fast| tier == *fast) {
        let find = run.other("hermes_cli.models:resolve_fast_mode_overrides");
        let named = json!({"provider": provider, "base_url": host, "tier": tier});
        let fast = find.call_named::<Value>("", [model], named).await;
        let fast = except(fast)?.ok().filter(is_true);
        let fast = fast.unwrap_or_else(|| json!({}));
        let join = "gateway.run:_deep_merge_request_overrides";
        extra = run.function(join, (extra, fast)).await?;
    }
    let args = Tuple { items: args };
    let items = (model, provider, requested, host, mode, command, args);
    Ok(json!({
        "model": model, "runtime": runtime, "signature": Tuple { items },
        "service_tier": tier, "request_overrides": extra,
    }))
}

/// Saves which model answered, because a backup can answer after the start of the turn. The backup is only for this
/// turn, so the saved provider stays the first one.
async fn save_route(run: &Live<'_>, id: &Value, agent: Option<&Live<'_>>) -> Done<()> {
    let store = run.child("persistence").await?;
    let (Some(store), Some(agent)) = (store, agent) else {
        return Ok(());
    };
    if !is_true(id) {
        return Ok(());
    }
    let names = [
        "model",
        "_pre_agent_fallback",
        "_pre_agent_primary_route",
        "_primary_runtime",
        "_provider_fallback_active",
        "_fallback_activated",
        "provider",
        "requested_provider",
        "base_url",
        "api_mode",
    ];
    let known = attributes(agent, names).await?;
    let [
        model,
        was_backup,
        first,
        first_of_agent,
        is_backup,
        was_active,
        ..,
    ] = &known;
    if !is_true(model) {
        return Ok(());
    }
    let was_backup = *was_backup == true;
    let first = Dictionary::or_empty(Some(if was_backup { first } else { first_of_agent }));
    let uses_first = (was_backup || *is_backup == true)
        && first.some("provider").is_some()
        && first.some("model").is_some();
    let of_route = |name: &str| {
        if uses_first {
            return first.value(name);
        }
        let place = names.iter().position(|known| *known == name);
        place.map_or_default(|place| known[place].clone())
    };
    let [provider, requested, host, model_of_route, mode] = [
        "provider",
        "requested_provider",
        "base_url",
        "model",
        "api_mode",
    ]
    .map(of_route);
    let name = "hermes_cli.runtime_provider_custom:session_provider_identity";
    let args = (provider, requested, &host, &model_of_route);
    let provider: Value = run.function(name, args).await?;
    let mut runtime = Dictionary::default();
    for (name, value) in [
        ("provider", provider),
        ("base_url", host),
        ("api_mode", mode),
        ("model", model_of_route),
        (
            "fallback_active",
            (was_backup || is_true(was_active)).into(),
        ),
    ] {
        if !value.is_null() && value != "" {
            runtime.put(name, value);
        }
    }
    let written = write_route(&store, id, model, runtime, was_backup).await;
    if except(written)?.is_err() {
        tracing::debug!("Failed to sync gateway session model metadata");
    }
    Ok(())
}

async fn write_route(
    store: &Live<'_>,
    id: &Value,
    model: &Value,
    mut runtime: Dictionary,
    was_backup: bool,
) -> Done<()> {
    let Some(row) = store.make("sessions.get", [id]).await? else {
        return Ok(());
    };
    let mut settings: Dictionary = row.field("model_config").await?;
    let old = settings.part("gateway_runtime");
    if was_backup && old.some("provider").is_some() {
        runtime = old.clone();
        runtime.put("fallback_active", true);
    }
    let is_same =
        |(name, value): &(Value, Value)| equal(old.get(name).unwrap_or(&Value::Null), value);
    if row.field::<Value>("model").await? == *model && runtime.0.iter().all(is_same) {
        return Ok(());
    }
    settings.put("gateway_runtime", runtime);
    let change = store.other("persistence.conversation.sessions:ReplaceSessionConfig");
    let named = json!({"model_config": settings, "model": model});
    let change = change.part_of_named("", (), named).await?;
    tell(store, "sessions.replace_session_config", (id, change)).await
}
