//! How much text the model of a sleeping chat can read, and at which address the next turn calls it. A client asks for
//! it each time it opens a chat, so nothing here asks a provider.

use serde_json::{Map, Value, json};

use super::super::{
    local::parse,
    loose::{text, to_text},
    step::{Step, except, new, read},
};
use crate::gateway::rules::{
    Rule,
    live::Live,
    values::{Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_tui_reads:_idle_context", |call| {
        let authority = Live::argument(&call, "authority");
        let live = Live::argument(&call, "live");
        let row = Live::optional(&call, "row");
        let found = idle(&authority, &live, row.as_ref()).await;
        found.map(|items| json!(Tuple { items }))
    }),
    function!("gateway.session_tui_reads:_resident_replay", |call| {
        let authority = Live::argument(&call, "authority");
        let live = Live::argument(&call, "live");
        let agent = Live::optional(&call, "agent");
        resident_replay(&authority, &live, agent.as_ref()).await
    }),
    function!("gateway.session_tui_reads:_idle_replay", |call| {
        let authority = Live::argument(&call, "authority");
        let policy = Live::argument(&call, "policy");
        let config = Live::argument(&call, "config");
        let row = Live::optional(&call, "row");
        let (model, launch) = (call.get("model")?, call.get("launch_url")?);
        let replay = async {
            let route = Route::of(config, row.as_ref(), launch).await?;
            route
                .replay(&authority, &policy, row.as_ref(), &model)
                .await
        };
        replay.await
    }),
    function!("gateway.session_tui_reads:_policy_replay", |call| {
        let authority = Live::argument(&call, "authority");
        let policy = Live::optional(&call, "policy");
        let route: Value = call.get("route")?;
        let config = Live::optional(&call, "config");
        replay_of(&authority, policy.as_ref(), &route, config).await
    }),
    function!("gateway.session_tui_reads:_idle_lookup", |call| {
        let config = Live::argument(&call, "config");
        let row = Live::optional(&call, "row");
        let model: Value = call.get("model")?;
        let launch = call.get("launch_url").unwrap_or_default();
        let look = async {
            let route = Route::of(config, row.as_ref(), launch).await?;
            route.window(&text(&model)).await
        };
        look.await
    }),
    function!("gateway.session_tui_reads:_saved_window", |call| {
        let row = Live::optional(&call, "row");
        let (model, url): (String, String) = (call.get("model")?, call.get("configured_url")?);
        let ran = last_route(row.as_ref()).await;
        ran.map(|ran| saved_window(&ran, &model, &url))
    }),
    function!("gateway.session_tui_reads:_configured_url", |call| {
        let config = Live::argument(&call, "config");
        let launch = call.get("launch_url").unwrap_or_default();
        let provider: String = call.get("provider")?;
        let find = async {
            let route = Route::of(config, None, launch).await?;
            route.next_url(&provider).await
        };
        find.await
    }),
    function!("gateway.session_tui_reads:_idle_route", |call| {
        let config = Live::argument(&call, "config");
        let row = Live::optional(&call, "row");
        let model: Value = call.get("model")?;
        let find = async {
            let route = Route::of(config, row.as_ref(), Value::Null).await?;
            let items = route.provider_and_url(&to_text(&model)).await?;
            Ok(json!(Tuple { items }))
        };
        find.await
    }),
    function!("gateway.session_tui_reads:_provider_url", |call| {
        let config = Live::argument(&call, "config");
        let provider: String = call.get("provider")?;
        url_of(&config, &provider).await
    }),
    function!("gateway.session_tui_reads:_named_entry_url", |call| {
        let config = Live::argument(&call, "config");
        let provider: String = call.get("provider")?;
        named_url(&config, &provider).await
    }),
];

/// The field of the settings of a stored chat with the address that its last turn called.
const LAST_ROUTE: &str = "_context_route";
const REGISTRY: &str = "hermes_cli.auth:PROVIDER_REGISTRY";
const OF_NAME: &str = "hermes_cli.runtime_provider_custom:_get_named_custom_provider";

/// What the last turn of a stored chat used.
type Ran = Map<String, Value>;

/// The settings of a stored chat for its agent. A chat without a row has none.
pub(super) async fn settings_of(row: Option<&Live<'_>>) -> Step<Ran> {
    match row {
        Some(row) => row.field("model_config").await,
        None => Ok(Ran::new()),
    }
}

async fn last_route(row: Option<&Live<'_>>) -> Step<Ran> {
    let mut settings = settings_of(row).await?;
    Ok(match settings.remove(LAST_ROUTE) {
        Some(Value::Object(ran)) => ran,
        _ => Ran::new(),
    })
}

fn get(fields: &Ran, name: &str) -> String {
    fields.get(name).map_or_else(String::new, text)
}

fn without_slash(url: &str) -> &str {
    url.trim_end_matches('/')
}

/// The size that the agent of the chat found for this model at this address, or 0.
fn saved_window(ran: &Ran, model: &str, next_url: &str) -> i64 {
    let is_same = ran.get("model").is_some_and(|ran| ran == model)
        && !next_url.is_empty()
        && without_slash(&get(ran, "base_url")) == without_slash(next_url);
    let size = ran.get("context_length").and_then(Value::as_i64);
    size.filter(|size| is_same && *size > 0).unwrap_or_default()
}

/// The entry with this name in the providers of the settings. It has no key or password.
async fn named_entry<'a>(config: &Live<'a>, provider: &str) -> Step<Option<Live<'a>>> {
    if provider.is_empty() {
        return Ok(None);
    }
    let named = json!({"config": config, "resolve_credentials": false});
    let find = config.other(OF_NAME);
    match find.make_named("", [provider], named).await? {
        Some(entry) if entry.is_true().await? => Ok(Some(entry)),
        _ => Ok(None),
    }
}

async fn named_url(config: &Live<'_>, provider: &str) -> Step<String> {
    let Some(entry) = named_entry(config, provider).await? else {
        return Ok(String::new());
    };
    let url = "hermes_cli.runtime_provider_custom:_entry_url";
    let url = text(&config.function(url, [entry]).await?);
    Ok(without_slash(&url).to_owned())
}

/// A field of a provider that Hermes knows.
async fn of_registry(any: &Live<'_>, provider: &str, field: &str) -> Step<String> {
    let name = crate::gateway::python::strip(provider).to_lowercase();
    let known = any.other(REGISTRY).make("get", [name]).await?;
    let value: Option<Value> = match known {
        Some(known) => known.known_field(field).await?,
        None => None,
    };
    Ok(value.as_ref().map_or_else(String::new, text))
}

/// The address of a provider, from the settings and from the list of Hermes.
async fn url_of(config: &Live<'_>, provider: &str) -> Step<String> {
    if provider.is_empty() {
        return Ok(String::new());
    }
    let named = named_url(config, provider).await?;
    if !named.is_empty() {
        return Ok(named);
    }
    // It is the only one that the list of Hermes does not have.
    if crate::gateway::python::strip(provider).to_lowercase() == "openrouter" {
        let url = config.other("hermes_constants:OPENROUTER_BASE_URL");
        return url.field("").await;
    }
    let url = of_registry(config, provider, "inference_base_url").await?;
    Ok(without_slash(&url).to_owned())
}

/// Where the next turn of a chat goes.
struct Route<'a> {
    config: Live<'a>,
    /// The part `model` of the settings, if it is a dictionary.
    block: Ran,
    ran: Ran,
    /// The address from the request that made the chat.
    launch: Value,
}

impl<'a> Route<'a> {
    async fn of(config: Live<'a>, row: Option<&Live<'_>>, launch: Value) -> Step<Self> {
        let block: Value = config.call("get", ["model"]).await?;
        let block = super::super::loose::dict(&block).cloned();
        let ran = last_route(row).await?;
        Ok(Self {
            config,
            block: block.unwrap_or_default(),
            ran,
            launch,
        })
    }

    /// The provider and the address of the next turn. They are those of the last turn, as long as the chat has the same
    /// model and provider: only that turn knows which address it chose. After a change they are those of the settings.
    async fn provider_and_url(&self, model: &str) -> Step<(String, String)> {
        let provider = get(&self.block, "provider");
        let (last, url) = (get(&self.ran, "provider"), get(&self.ran, "base_url"));
        let is_same = last.is_empty() || last.to_lowercase() == provider.to_lowercase();
        if !url.is_empty() && self.ran.get("model").is_some_and(|ran| ran == model) && is_same {
            let provider = if provider.is_empty() { last } else { provider };
            return Ok((provider, url));
        }
        let own = get(&self.block, "base_url");
        let url = if own.is_empty() {
            url_of(&self.config, &provider).await?
        } else {
            own
        };
        Ok((provider, url))
    }

    /// The address that the settings name for the next turn. It is empty when a variable of the program can have
    /// another one.
    async fn next_url(&self, provider: &str) -> Step<String> {
        let config = &self.config;
        let own = self.block.get("base_url").cloned().unwrap_or_default();
        if is_true(&self.launch) {
            let clean = "hermes_cli.route_identity:normalize_route_base_url";
            let launch: Value = config.function(clean, [&self.launch]).await?;
            if launch == config.function::<Value>(clean, [&own]).await? {
                return Ok(without_slash(&to_text(&self.launch)).to_owned());
            }
        }
        let named = named_url(config, provider).await?;
        if !named.is_empty() {
            return Ok(named);
        }
        let mut variables = vec![
            "CUSTOM_BASE_URL".to_owned(),
            "OPENROUTER_BASE_URL".to_owned(),
            "OPENAI_BASE_URL".to_owned(),
        ];
        let of_provider = of_registry(config, provider, "base_url_env_var").await?;
        variables.extend(Some(of_provider).filter(|name| !name.is_empty()));
        let empty = new("itertools:repeat", [""], json!({}));
        let read = config.other("agent.secret_scope:get_secret_str");
        let values = new("builtins:map", (read, variables, empty), json!({}));
        let values: Vec<Value> = config.function("builtins:list", [values]).await?;
        if values
            .iter()
            .any(|value| !super::super::loose::clean(value).is_empty())
        {
            return Ok(String::new());
        }
        let own = text(&own);
        if own.is_empty() {
            return url_of(config, provider).await;
        }
        Ok(own)
    }

    /// How much text the model can read, or 0 when only the provider knows it.
    async fn window(&self, model: &str) -> Step<i64> {
        if model.is_empty() {
            return Ok(0);
        }
        let config = &self.config;
        let (provider, url) = self.provider_and_url(model).await?;
        let own = "hermes_cli.config:get_compatible_custom_providers";
        let own = config.made_by(own, [config]).await?;
        let fixed = "gateway.session_mutation_compress:_configured_context_length";
        let fixed = config.function::<Value>(fixed, (config, model, &provider, &url, &own));
        let fixed = fixed.await?;
        let look = async {
            let named = json!({
                "base_url": url, "provider": provider, "custom_providers": own, "config_context_length": fixed,
            });
            let look = config.other("agent.model_metadata:get_model_context_length");
            let size: Value = look.call_named("", [model], named).await?;
            let guess = "agent.context_default_record:last_defaulted_context_length";
            let guess: Value = config.function(guess, ()).await?;
            Ok((size, !guess.is_null()))
        };
        let offline = config.other("agent.model_metadata_http:offline");
        let (size, is_guess) = offline.within("", [config], look).await?;
        if is_guess {
            let url = self.next_url(&provider).await?;
            return Ok(saved_window(&self.ran, model, &url));
        }
        Ok(super::super::loose::whole(&size))
    }

    /// The saved form of the answers that the next turn can send again, if the chat still has the same route.
    async fn replay(
        &self,
        authority: &Live<'_>,
        policy: &Live<'_>,
        row: Option<&Live<'_>>,
        model: &Value,
    ) -> Step<Value> {
        let Some(row) = row.filter(|_| is_true(model)) else {
            return Ok(Value::Null);
        };
        let config = &self.config;
        let settings = row.part("model_config").await?;
        let last = "persistence.gateway.routing:gateway_runtime";
        let last = config.other(last).part_of("", [settings]).await?;
        let wanted = ["api_mode", "provider", "base_url"];
        let last: Tuple<[Option<String>; 3]> = read(&last, &wanted).await?;
        let [Some(api_mode), last_provider, last_url] = last.items else {
            return Ok(Value::Null);
        };
        if api_mode != "codex_responses" {
            return Ok(Value::Null);
        }
        let (provider, url) = self.provider_and_url(&to_text(model)).await?;
        let last_url = last_url.unwrap_or_default();
        if last_provider.as_ref() != Some(&provider)
            || without_slash(&last_url) != without_slash(&url)
        {
            return Ok(Value::Null);
        }
        let mode = get(&self.block, "api_mode");
        let mut mode = if mode.is_empty() {
            api_mode.clone()
        } else {
            mode
        };
        let next_url = if provider == "openai-codex" {
            let find = "hermes_cli.runtime_provider:_pool_entry_mode_and_url";
            let args = (&provider, Value::Null, &self.block, model, "");
            let found: Tuple<(Value, Value)> = config.function(find, args).await?;
            text(&found.items.1)
        } else {
            let next_url = self.next_url(&provider).await?;
            // An entry of the settings has its own form of the requests.
            if let Some(entry) = named_entry(config, &provider).await? {
                mode = text(&entry.call("get", ["api_mode"]).await?);
                if mode.is_empty() {
                    let find = "hermes_cli.runtime_provider:_detect_api_mode_for_url";
                    mode = text(&config.function(find, [&next_url]).await?);
                }
                if mode.is_empty() {
                    "chat_completions".clone_into(&mut mode);
                }
            }
            next_url
        };
        if without_slash(&next_url) != without_slash(&url) || mode != api_mode {
            return Ok(Value::Null);
        }
        let named =
            json!({"provider": provider, "base_url": url, "model": model, "api_mode": api_mode});
        let route = new("types:SimpleNamespace", (), named);
        replay_of(authority, Some(policy), &route, Some(config.clone())).await
    }
}

/// What the agent of an open chat can send again.
pub(super) async fn resident_replay(
    authority: &Live<'_>,
    live: &Live<'_>,
    agent: Option<&Live<'_>>,
) -> Step<Value> {
    let Some(agent) = agent else {
        return Ok(Value::Null);
    };
    let mode: Option<Value> = agent.known_field("api_mode").await?;
    if mode.is_none_or(|mode| mode != "codex_responses") {
        return Ok(Value::Null);
    }
    let policy = "gateway.session_policy:policy_for_source";
    let args = (
        authority.child("runner").await?,
        live.child("source").await?,
    );
    let policy = authority.made_by(policy, args).await?;
    replay_of(authority, policy.as_ref(), &json!(agent), None).await
}

/// The same for any route. The settings of the profile decide about summaries, also in a chat with a fixed model.
async fn replay_of(
    authority: &Live<'_>,
    policy: Option<&Live<'_>>,
    route: &Value,
    mut config: Option<Live<'_>>,
) -> Step<Value> {
    if let Some(policy) = policy {
        let names = ["source", "ignore_user_config", "follows_profile"];
        let fields: Tuple<(Value, Value, Value)> = read(policy, &names).await?;
        let (source, is_bare, follows) = fields.items;
        let is_terminal = matches!(source.as_str(), Some("cli" | "tui" | "gui"));
        if is_terminal && !is_true(&is_bare) {
            config = if is_true(&follows) {
                policy.make("read_profile", [authority]).await?
            } else {
                let read = "gateway.session_policy:profile_config";
                authority.made_by(read, [authority]).await?
            };
        }
    }
    let of_route = "agent.context_breakdown:breakdown_replay_route";
    let Some(config) = config else {
        return Ok(json!(authority.made_by(of_route, [route]).await?));
    };
    let compression: Value = config
        .call("get", (json!("compression"), json!({})))
        .await?;
    if !compression.is_object() {
        return Ok(Value::Null);
    }
    let route = authority.other("copy:copy").part_of("", [route]).await?;
    let apply = "agent.native_compaction:apply_live_compaction_settings";
    authority
        .function::<Value>(apply, (&route, compression))
        .await?;
    Ok(json!(authority.made_by(of_route, [route]).await?))
}

/// The size and the saved answers of a sleeping chat. A route that Hermes cannot read gives none.
pub(super) async fn idle(
    authority: &Live<'_>,
    live: &Live<'_>,
    row: Option<&Live<'_>>,
) -> Step<(i64, Value)> {
    let find = async {
        let policy = "gateway.session_policy:policy_for_source";
        let args = (
            authority.child("runner").await?,
            live.child("source").await?,
        );
        let Some(policy) = authority.made_by(policy, args).await? else {
            return Ok((0, Value::Null));
        };
        let read = async {
            let named = json!({"secrets": false});
            let found = policy
                .part_of_named("effective", [authority], named)
                .await?;
            let config = found.part_of("__getitem__", [0]).await?;
            let model: Value = found.value(1).await?;
            let request: String = policy.field("request_json").await?;
            let request = parse(&request)?;
            let launch = request.get("base_url").cloned().unwrap_or_default();
            let route = Route::of(config, row, launch).await?;
            let size = route.window(&text(&model)).await?;
            Ok((size, route.replay(authority, &policy, row, &model).await?))
        };
        let scope = authority.other("gateway.session_policy:profile_read_scope");
        let named = json!({"for_turn": true});
        scope
            .within_named("", (&policy, authority), named, read)
            .await
    };
    Ok(except(find.await)?.unwrap_or_default())
}
