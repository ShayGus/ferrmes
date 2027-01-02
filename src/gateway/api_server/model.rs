//! Which model answers a request: the one that the request names, the fixed one of its chat, or the one of the settings.

use axum::http::StatusCode;
use ferrmes_channels::python_text;
use serde_json::{Map, Value, json};
use tracing::{debug, warn};

use super::{
    Api, LOG,
    reply::{Kind, Refused},
    request::{breaks_a_header, field, filled, is_on},
    turns::{ApiResult, TurnSettings, now},
};
use crate::gateway::{
    chat_apps::has_own_model,
    config::{ApiKey, Config, Route},
    dialect::{LEVELS, Thinking},
    is_python_truthy,
    servers::is_vendor,
    text::strip,
};

const LONGEST_MODEL: usize = 200;
const LONGEST_PROVIDER: usize = 80;
const LONGEST_SOURCE: usize = 64;

/// `_clean_runtime_id`: an id that is too long or could end a header counts as none.
fn clean(value: &Value, longest: usize) -> String {
    if value.is_null() {
        return String::new();
    }
    let text = python_text(value);
    let text = strip(&text);
    if text.chars().count() > longest || breaks_a_header(text) {
        String::new()
    } else {
        text.to_owned()
    }
}

/// The first of these fields that Python calls true, or the last one.
fn either<'v>(body: &'v Map<String, Value>, names: &[&str]) -> &'v Value {
    let values = names.iter().map(|name| field(body, name));
    values
        .reduce(|first, next| if is_python_truthy(first) { first } else { next })
        .unwrap_or(&Value::Null)
}

/// `provider::model` (`_split_provider_prefixed_model`).
fn split(name: &str) -> (&str, &str) {
    if let Some((provider, model)) = name.split_once("::")
        && (2..=64).contains(&provider.len())
        && provider
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-'))
        && !strip(model).is_empty()
    {
        (provider, strip(model))
    } else {
        ("", name)
    }
}

/// The model that one request of a chat asks for. Hermes: `_session_runtime_request_from_body`.
#[derive(Clone, Debug, Default)]
pub(super) struct ModelRequest {
    pub(super) provider: String,
    /// Empty: the model of the settings.
    pub(super) model: String,
    /// What the request named, as the turn keeps it.
    pub(super) requested: Value,
    pub(super) route: Option<Map<String, Value>>,
    pub(super) route_source: &'static str,
    /// No other model may answer.
    pub(super) is_fixed: bool,
    pub(super) model_options: Map<String, Value>,
    /// The chat had this fixed model before the request.
    pub(super) is_from_chat: bool,
}

impl ModelRequest {
    /// The model that the request names, for the row of the chat (`RuntimeLock`).
    pub(super) fn lock(&self) -> Value {
        json!({
            "provider": self.provider,
            "model": self.model,
            "model_options": self.model_options,
            "route_source": self.route_source,
            "confirmed": self.is_fixed,
            "updated_at": now(),
        })
    }

    /// The model that now stands for the chat, before a turn used it.
    pub(super) fn accepted(&self) -> Value {
        let of_route = |name: &str| self.route.as_ref()?.get(name).cloned();
        let runtime = json!({
            "provider": of_route("provider").unwrap_or_else(|| self.provider.clone().into()),
            "model": of_route("model").unwrap_or_else(|| self.model.clone().into()),
        });
        metadata(&runtime, &self.requested, self.route_source, "accepted")
    }

    /// The model of a turn that ended, as its answer names it (`_effective_turn_runtime`).
    pub(super) fn of_turn(&self, turn: &ApiResult) -> Value {
        let of_result = field(&turn.result, "runtime");
        let runtime = if is_python_truthy(of_result) {
            of_result
        } else {
            field(&turn.usage, "runtime")
        };
        let lock = match (self.is_fixed, is_python_truthy(runtime)) {
            (false, _) => "",
            (true, false) => "accepted",
            (true, true) => "confirmed",
        };
        metadata(runtime, &self.requested, self.route_source, lock)
    }
}

/// `_sanitize_runtime_metadata`
pub(super) fn metadata(runtime: &Value, requested: &Value, source: &str, lock: &str) -> Value {
    const LONGEST_LOCK: usize = 32;
    let nothing = Map::new();
    let runtime = runtime.as_object().unwrap_or(&nothing);
    let given = Value::from(source);
    let source = match field(runtime, "route_source") {
        of_turn if is_python_truthy(of_turn) => clean(of_turn, LONGEST_SOURCE),
        _ => clean(&given, LONGEST_SOURCE),
    };
    let provider = ["provider", "provider_id", "effective_provider"];
    let model = ["model", "model_id", "effective_model"];
    let mut metadata = json!({
        "provider": clean(either(runtime, &provider), LONGEST_PROVIDER),
        "model": clean(either(runtime, &model), LONGEST_MODEL),
        "route_source": if source.is_empty() { "global" } else { &source },
    });
    let requested = if is_python_truthy(requested) {
        requested
    } else {
        field(runtime, "requested")
    };
    if is_python_truthy(requested) {
        metadata["requested"] = json!({
            "provider": clean(&requested["provider"], LONGEST_PROVIDER),
            "model": clean(&requested["model"], LONGEST_MODEL),
        });
    }
    let given = Value::from(lock);
    let lock = if lock.is_empty() {
        field(runtime, "model_lock")
    } else {
        &given
    };
    if is_python_truthy(lock) {
        metadata["model_lock"] = clean(lock, LONGEST_LOCK).into();
    }
    metadata
}

/// What a request of an `OpenAI` route says about the model (`_request_agent_overrides`).
#[derive(Clone, Debug, Default)]
pub(super) struct Overrides {
    pub(super) model: Option<String>,
    pub(super) provider: Option<String>,
    pub(super) model_options: Option<Value>,
}

/// `_request_reasoning_config`: how long the model thinks for this request. `None`: the request does not say it.
fn thinking_of(options: &Value) -> Option<Thinking> {
    let options = options.as_object()?;
    let reasoning = field(options, "reasoning");
    let enabled = reasoning.get("enabled");
    let effort = options
        .get("reasoning_effort")
        .or_else(|| reasoning.get("effort"))
        .filter(|effort| !effort.is_null())
        .map_or_default(|effort| strip(&python_text(effort)).to_lowercase());
    if enabled == Some(&Value::Bool(false)) || effort == "none" {
        Some(Thinking::Off)
    } else if LEVELS.contains(&&*effort) {
        Some(Thinking::Level(effort))
    } else if enabled == Some(&Value::Bool(true)) {
        // Hermes names no level here, and its requests then have the usual one.
        Some(Thinking::Level("medium".to_owned()))
    } else {
        None
    }
}

impl Api {
    /// The name of the agent in the model lists. It stands for the model of the settings.
    pub(super) fn own_name(&self) -> &str {
        self.settings.model()
    }

    /// The model that the settings have behind a name (`_resolve_route`).
    pub(super) fn alias(&self, name: &str) -> Option<Map<String, Value>> {
        let route = self.settings.model_routes().get(name)?;
        let mut fields = Map::from_iter([("model".to_owned(), route.model.clone().into())]);
        let others = [
            ("provider", &route.provider),
            ("api_key", &route.api_key),
            ("base_url", &route.base_url),
        ];
        for (name, value) in others {
            if let Some(value) = value {
                fields.insert(name.to_owned(), value.clone().into());
            }
        }
        Some(fields)
    }

    /// `_request_agent_overrides`. `takes_any_model`: a model counts also without a provider.
    pub(super) fn overrides(&self, body: &Map<String, Value>, takes_any_model: bool) -> Overrides {
        let provider = filled(field(body, "provider"));
        let model = filled(field(body, "model"))
            .filter(|model| model != self.own_name() && (provider.is_some() || takes_any_model));
        Overrides {
            model,
            provider,
            model_options: body
                .get("model_options")
                .filter(|options| options.is_object())
                .cloned(),
        }
    }

    /// The route of a request and what it says beside it (`_select_request_route`).
    /// `chat` is the key that the request names, or the chat without one.
    pub(super) async fn select_route(
        &self,
        body: &Map<String, Value>,
        alias: &Value,
        takes_any_model: bool,
        chat: Option<&str>,
    ) -> Result<(Option<Map<String, Value>>, Overrides), Refused> {
        let route = alias.as_str().and_then(|name| self.alias(name));
        let overrides = self.overrides(body, takes_any_model);
        self.check_route(&overrides, route.as_ref(), chat).await?;
        Ok((route, overrides))
    }

    /// Refuses a provider that does not fit the route (`_request_route_conflict_error`).
    pub(super) async fn check_route(
        &self,
        asked: &Overrides,
        route: Option<&Map<String, Value>>,
        chat: Option<&str>,
    ) -> Result<(), Refused> {
        let Some(problem) = conflict(asked, route) else {
            return Ok(());
        };
        // The choice of a person counts more than both.
        match chat.filter(|chat| !chat.is_empty()) {
            Some(chat) if has_own_model(&self.gateway, chat).await => Ok(()),
            _ => Err(self.bad_request(&problem, "")),
        }
    }

    fn model_of_body(&self, body: &Map<String, Value>) -> ModelRequest {
        let raw_model = clean(either(body, &["model", "model_id"]), LONGEST_MODEL);
        let provider = clean(either(body, &["provider", "provider_id"]), LONGEST_PROVIDER);
        let (prefix, model) = split(&raw_model);
        let provider = if provider.is_empty() {
            prefix.to_owned()
        } else {
            provider
        };
        let alias = self.alias(&raw_model).or_else(|| self.alias(model));
        let is_own_name = model == self.own_name();
        let model = if is_own_name { "" } else { model };
        let (route, route_source) = match alias {
            Some(alias) => (Some(alias), "model_routes"),
            None if model.is_empty() => (None, "global"),
            None => {
                let mut route = Map::from_iter([("model".to_owned(), model.into())]);
                if !provider.is_empty() {
                    route.insert("provider".to_owned(), provider.clone().into());
                }
                (Some(route), "raw_request")
            }
        };
        ModelRequest {
            requested: json!({
                "provider": provider,
                "model": (!is_own_name).then_some(model),
                "raw_model": raw_model,
            }),
            model: model.to_owned(),
            provider,
            route,
            route_source,
            is_fixed: is_on(field(body, "require_model_lock"), false),
            model_options: options_of(body).cloned().unwrap_or_default(),
            is_from_chat: false,
        }
    }

    /// The model that was fixed for a chat (`_runtime_request_from_persisted_session_lock`). `config` is what its row
    /// has in `model_config`.
    fn model_of_chat(&self, config: &Value, body: &Map<String, Value>) -> Option<ModelRequest> {
        let lock = config.get("browser_model_lock")?.as_object()?;
        if !is_on(field(lock, "confirmed"), false) {
            return None;
        }
        let model = clean(field(lock, "model"), LONGEST_MODEL);
        let provider = clean(field(lock, "provider"), LONGEST_PROVIDER);
        if model.is_empty() && provider.is_empty() {
            return None;
        }
        let source = clean(field(lock, "route_source"), LONGEST_SOURCE);
        let route = if source.to_lowercase() == "model_routes" {
            self.alias(&model)
        } else {
            let mut route = Map::new();
            if !model.is_empty() {
                route.insert("model".to_owned(), model.clone().into());
            }
            if !provider.is_empty() {
                route.insert("provider".to_owned(), provider.clone().into());
            }
            Some(route)
        };
        let options = options_of(body).or_else(|| field(lock, "model_options").as_object());
        Some(ModelRequest {
            requested: json!({"provider": provider, "model": model, "raw_model": model}),
            provider,
            model,
            route: route.filter(|route| !route.is_empty()),
            route_source: "session_model_lock",
            is_fixed: true,
            model_options: options.cloned().unwrap_or_default(),
            is_from_chat: true,
        })
    }

    /// The model for a request in a chat (`_effective_session_runtime_request`).
    pub(super) fn model_for(&self, config: &Value, body: &Map<String, Value>) -> ModelRequest {
        let asked = self.model_of_body(body);
        if !asked.model.is_empty() || !asked.provider.is_empty() {
            return asked;
        }
        self.model_of_chat(config, body).unwrap_or(asked)
    }

    /// The same for a request that makes its chat.
    pub(super) fn model_for_new(&self, body: &Map<String, Value>) -> ModelRequest {
        self.model_of_body(body)
    }

    /// Why the model cannot be fixed (`_runtime_lock_error`).
    pub(super) fn check_fixed(&self, asked: &ModelRequest) -> Result<(), Refused> {
        if !asked.is_fixed {
            return Ok(());
        }
        if asked.model.is_empty() && asked.provider.is_empty() {
            return Err(self.bad_request(
                "require_model_lock was set but no model/provider was provided",
                "missing_model",
            ));
        }
        if asked.route.is_none() || asked.route_source == "global" {
            return Err(self.refuse(
                StatusCode::CONFLICT,
                "Requested Browser model lock cannot be routed; refusing silent global fallback",
                Kind::code("model_lock_unavailable"),
            ));
        }
        Ok(())
    }

    /// The server and the model for a turn. Hermes: `prepare_api_runtime` with `_select_agent_runtime`.
    /// `chat` is the route of the chat.
    pub(super) async fn route_for(
        &self,
        chat: &str,
        settings: &TurnSettings,
    ) -> Result<Route, String> {
        let config = self.gateway.read_settings().await;
        let config = config.map_err(|problem| problem.to_string())?;
        let mut route = self.pick_route(&config, chat, settings)?;
        let options = settings.model_options.as_ref();
        if let Some(thinking) = options.and_then(thinking_of) {
            route.thinking = thinking;
        }
        // Hermes sends the field only to a server of a provider that it knows.
        if route.provider != "custom" && !is_vendor(&route.provider) {
            route.thinking = Thinking::Unsaid;
        }
        Ok(route)
    }

    fn pick_route(
        &self,
        config: &Config,
        chat: &str,
        settings: &TurnSettings,
    ) -> Result<Route, String> {
        let models = &self.gateway.last_models;
        let named = config.usual_model().0;
        let usual = named.clone().or_else(|| models.recover(chat));
        let note = || {
            if let Some(named) = &named {
                models.note(chat, named);
            }
        };
        let message = |problem: crate::gateway::config::RouteError| problem.to_string();
        if let Some(model) = &settings.session_model
            && !settings.has_fixed_model
        {
            let route = config.route_to(Some(model), None, None).map_err(message)?;
            note();
            return Ok(route);
        }
        let alias = settings
            .requested_model
            .as_deref()
            .and_then(|name| self.alias(name));
        // The queue keeps the route without its key.
        let with_key = alias.filter(|alias| {
            let mut shown = alias.clone();
            shown.remove("api_key");
            settings.route.as_ref() == Some(&shown)
        });
        let route = with_key.as_ref().or(settings.route.as_ref());
        let of_route = |name: &str| route.and_then(|route| filled(field(route, name)));
        let model = match route {
            Some(_) => of_route("model"),
            None => settings.requested_model.clone(),
        };
        let model = self.recover_model(model.or(usual).unwrap_or_default());
        // The server of the settings has to work also if the request names another one.
        let usual = config.route_to(
            Some(&model).filter(|model| !model.is_empty()).map(|m| &**m),
            None,
            None,
        );
        let usual = usual.map_err(message)?;
        note();
        let asked = settings.requested_provider.clone();
        let provider = asked.clone().or_else(|| of_route("provider"));
        let mut chosen = match &provider {
            None => usual,
            Some(provider) => match config.route_to(Some(&model), Some(provider), None) {
                Ok(route) => route,
                Err(problem) if asked.is_some() || settings.has_fixed_model => {
                    return Err(problem.to_string());
                }
                Err(problem) => {
                    debug!(
                        target: LOG,
                        "api_server provider-runtime refresh failed for provider={provider} model={model}: {problem}"
                    );
                    usual.named(provider)
                }
            },
        };
        let key = of_route("api_key").map(ApiKey::of);
        if let Some(base_url) = of_route("base_url") {
            let key = key.unwrap_or_else(|| chosen.key.clone());
            let body = chosen.extras.body.clone();
            let route = config.route_kept(&model, &chosen.provider, &base_url, key, body);
            return route.map_err(message);
        }
        if let Some(key) = key {
            chosen.key = key;
        }
        Ok(chosen)
    }

    /// The last model that worked, if the settings name none now (`_recover_or_record_model`).
    fn recover_model(&self, model: String) -> String {
        let mut last = super::lock(&self.turns().last_model);
        if !model.is_empty() {
            if model != self.own_name() {
                last.clone_from(&model);
            }
            return model;
        }
        if !last.is_empty() {
            warn!(
                target: LOG,
                "Empty model resolved for session= — recovering last-known-good model {last} (config read likely \
                 returned empty; see #35314)"
            );
        }
        last.clone()
    }

    /// The fixed model of a turn as its usage names it. An error says that the turn has another one
    /// (`_turn_runtime_metadata`).
    pub(super) fn runtime_of(
        settings: &TurnSettings,
        route: &Route,
    ) -> Option<Result<Value, String>> {
        const NO_NAME: &str = "<unspecified>";
        if !settings.has_fixed_model {
            return None;
        }
        let requested = settings.requested_runtime.as_ref().unwrap_or(&Value::Null);
        let wanted = |name: &str, longest| {
            let of_route = settings.route.as_ref().map(|route| field(route, name));
            let value = of_route.filter(|value| is_python_truthy(value));
            clean(value.unwrap_or(&requested[name]), longest)
        };
        let expected = wanted("model", LONGEST_MODEL);
        let actual = clean(&route.model.as_str().into(), LONGEST_MODEL);
        if !expected.is_empty() && expected != actual {
            let provider = [wanted("provider", LONGEST_PROVIDER), route.provider.clone()];
            let provider = provider.into_iter().find(|name| !name.is_empty());
            return Some(Err(format!(
                "confirmed model lock runtime mismatch: expected provider={} model={expected}; actual provider={} \
                 model={actual}",
                provider.unwrap_or_else(|| NO_NAME.to_owned()),
                route.provider,
            )));
        }
        Some(Ok(metadata(
            &json!({"provider": route.provider, "model": route.model}),
            requested,
            settings.route_source.as_deref().unwrap_or_default(),
            "confirmed",
        )))
    }
}

fn options_of(body: &Map<String, Value>) -> Option<&Map<String, Value>> {
    field(body, "model_options").as_object()
}

fn conflict(asked: &Overrides, route: Option<&Map<String, Value>>) -> Option<String> {
    let (provider, route) = (asked.provider.as_deref()?, route?);
    let of_route = |name: &str| filled(field(route, name));
    let alias = asked.model.as_deref().unwrap_or("requested model");
    match of_route("provider") {
        Some(pinned) if pinned != provider => Some(format!(
            "Model route '{alias}' is pinned to provider '{pinned}'. Remove 'provider' or use '{pinned}'."
        )),
        None if of_route("api_key").is_some() || of_route("base_url").is_some() => Some(format!(
            "Model route '{alias}' pins route credentials/base_url. Do not combine it with an explicit 'provider'."
        )),
        _ => None,
    }
}
