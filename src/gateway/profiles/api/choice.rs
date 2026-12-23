//! Which model answers. A client can name a model, a provider or a name from the settings (`model_routes`), and a
//! chat can keep its choice.

use serde_json::{Map, Value, json};

use super::{
    options::{as_bool, text},
    reply::refused,
};
use crate::gateway::{
    profiles::http::{Halt, finish, or_python, tell},
    python::{NoValue, is_true, parse, repr, str_of, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        values::{Object, Plain, Tuple},
    },
};

/// The model that the listener names if nobody chose one. It is no name of a provider.
const OWN_NAME: &str = "_model_name";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter._parse_model_routes",
        &[],
        |call| Some(Plain(routes(&call.get::<Plain>("raw")?.0).into()).into()),
    ),
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter._stored_session_model",
        &[OWN_NAME],
        |call| {
            let Plain(session) = call.get("session")?;
            let own: String = call.need(OWN_NAME)?;
            let model = session.get("model").filter(|model| is_true(model));
            Some(model.filter(|model| **model != own).cloned().into())
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter._clean_runtime_id",
        &[],
        |call| {
            let Plain(value) = call.get("value")?;
            Some(name(Some(&value), call.get("max_len")?).into())
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter._split_provider_prefixed_model",
        &[],
        |call| {
            let Plain(model) = call.get("model")?;
            Answer::of(&Tuple {
                items: split(&name(Some(&model), LONG)),
            })
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter._runtime_options_from_model_options",
        &[],
        |call| Some(options(&call.get::<Plain>("model_options")?.0).into()),
    ),
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter._requested_ids",
        &[],
        |call| {
            Answer::of(&Tuple {
                items: ids(&call.get::<Plain>("requested")?.0),
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._session_runtime_request_from_body",
        &[OWN_NAME],
        |call| {
            Box::pin(async move { finish(chosen(&call).await.map(|chosen| Plain(chosen.into()))) })
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter._runtime_lock_error",
        &[],
        |call| Some(lock_problem(&call.get::<Plain>("runtime_request")?.0).into()),
    ),
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter._parse_session_model_config",
        &[],
        |call| {
            let Plain(config) = call.get("raw")?;
            Some(Plain(settings(config)?.into()).into())
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._runtime_request_from_persisted_session_lock",
        &[],
        |call| {
            Box::pin(async move {
                let locked = locked(&call).await;
                finish(locked.map(|locked| locked.map(|locked| Plain(locked.into()))))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._effective_session_runtime_request",
        &[],
        |call| Box::pin(async move { Some(Answer::result(effective(&call).await.map(Plain))) }),
    ),
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter._sanitize_runtime_metadata",
        &[],
        |call| {
            let [Plain(runtime), Plain(wish)] =
                [call.get("runtime")?, call.get("requested_runtime")?];
            let [Plain(source), Plain(lock)] = [call.get("route_source")?, call.get("model_lock")?];
            Some(Plain(public(&runtime, &wish, &source, &lock).into()).into())
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter._effective_turn_runtime",
        &[],
        |call| {
            let Plain(request) = call.get("runtime_request")?;
            let (result, usage) = (runtime_in(call, "result")?, runtime_in(call, "usage")?);
            let runtime = result.or(usage).unwrap_or_else(|| json!({}));
            let get = |name| request.get(name).cloned().unwrap_or_default();
            let source = Some(get("route_source")).filter(is_true);
            let source = source.unwrap_or_else(|| "global".into());
            let lock = lock_state(&request, !runtime.as_object().is_some_and(Map::is_empty));
            Some(Plain(public(&runtime, &get("requested"), &source, &lock.into()).into()).into())
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter._model_lock_state",
        &[],
        |call| {
            let Plain(request) = call.get("runtime_request")?;
            Some(lock_state(&request, is_true(&call.get::<Plain>("runtime")?.0)).into())
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._request_route_conflict_error",
        &[],
        |call| Box::pin(async move { finish(conflict(&call).await) }),
    ),
];

/// The most signs of a name.
const LONG: usize = 200;
const PROVIDER: usize = 80;

/// A name in one line. A value that is too long or has more than one line is no name.
fn name(value: Option<&Value>, longest: usize) -> String {
    let value = value.filter(|value| !value.is_null());
    let text = value.map_or_default(str_of);
    let text = strip(&text);
    let is_wrong = text.contains(['\r', '\n', '\0']) || text.chars().count() > longest;
    if is_wrong {
        String::new()
    } else {
        text.to_owned()
    }
}

/// The provider and the model of `provider::model`.
fn split(model: &str) -> (String, String) {
    if let Some((provider, rest)) = model.split_once("::") {
        let is_right = |letter: char| letter.is_ascii_alphanumeric() || "_.-".contains(letter);
        let is_provider = (2..=64).contains(&provider.len()) && provider.chars().all(is_right);
        if is_provider && !strip(rest).is_empty() {
            return (provider.to_owned(), strip(rest).to_owned());
        }
    }
    (String::new(), model.to_owned())
}

/// The model and the provider of a choice.
fn ids(choice: &Value) -> (String, String) {
    (
        name(choice.get("model"), LONG),
        name(choice.get("provider"), PROVIDER),
    )
}

/// `body[a] or body[b]`.
fn either<'a>(body: &'a Value, names: [&str; 2]) -> Option<&'a Value> {
    let first = body.get(names[0]).filter(|value| is_true(value));
    first.or_else(|| body.get(names[1]))
}

/// The names of models from the settings. The key of a route is the secret of a provider, so it is never in the log.
fn routes(settings: &Value) -> Map<String, Value> {
    let mut routes = Map::new();
    let Value::Object(settings) = settings else {
        if is_true(settings) {
            let kind = class_name(settings);
            tracing::warn!("api_server model_routes ignored: expected a mapping, got {kind}");
        }
        return routes;
    };
    for (key, route) in settings {
        let alias = strip(key);
        let Some(route) = route.as_object().filter(|_| !alias.is_empty()) else {
            let alias = if alias.is_empty() { key } else { alias };
            let alias = repr(&alias.into());
            tracing::warn!("api_server model_routes: dropping invalid route entry {alias}");
            continue;
        };
        let fields = ["model", "provider", "api_key", "base_url"].into_iter();
        let fields = fields.filter_map(|name| {
            let value = str_of(route.get(name).filter(|value| !value.is_null())?);
            let value = strip(&value);
            (!value.is_empty()).then(|| (name.to_owned(), value.into()))
        });
        let route: Map<String, Value> = fields.collect();
        if route.contains_key("model") {
            routes.insert(alias.to_owned(), route.into());
        } else {
            let alias = repr(&alias.into());
            tracing::warn!("api_server model_routes: route {alias} has no 'model'; dropping");
        }
    }
    routes
}

/// The name of the class of a value in Python.
fn class_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(number) if number.is_f64() => "float",
        Value::Number(_) => "int",
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(_) => "dict",
    }
}

/// How much the model thinks, and the speed that the client pays for.
fn options(options: &Value) -> Map<String, Value> {
    let mut result = Map::new();
    let mut add = |name: &str, value| result.insert(name.to_owned(), value);
    if let Some(reasoning) = options.get("reasoning").filter(|value| value.is_object()) {
        let effort = name(reasoning.get("effort"), 32);
        match reasoning.get("enabled") {
            Some(Value::Bool(false)) => {
                add("reasoning_config", json!({"enabled": false}));
            }
            _ if !effort.is_empty() => {
                let config = json!({"enabled": true, "effort": effort});
                add("reasoning_config", config);
            }
            Some(Value::Bool(true)) => {
                add("reasoning_config", json!({"enabled": true}));
            }
            _ => {}
        }
    }
    let tier = name(options.get("service_tier"), 32);
    if !tier.is_empty() {
        add("service_tier", tier.into());
    } else if options.get("fast").is_some_and(|fast| as_bool(fast, false)) {
        add("service_tier", "priority".into());
    }
    result
}

/// The route of a name from the settings.
async fn route(call: &Call, model: &str) -> Result<Option<Map<String, Value>>, HermesError> {
    let route: Option<Plain> = tell(call, "self", "_resolve_route", json!([model])).await?;
    Ok(match route {
        Some(Plain(Value::Object(route))) if !route.is_empty() => Some(route),
        _ => None,
    })
}

/// What the client chose in the body of its request.
async fn chosen(call: &Call) -> Result<Map<String, Value>, Halt> {
    let Plain(body) = or_python(call.get("body"))?;
    let own: String = or_python(call.need(OWN_NAME))?;
    let raw = name(either(&body, ["model", "model_id"]), LONG);
    let provider = name(either(&body, ["provider", "provider_id"]), PROVIDER);
    let (prefix, model) = split(&raw);
    let provider = if provider.is_empty() {
        prefix
    } else {
        provider
    };
    let mut target = route(call, &raw).await?;
    if target.is_none() {
        target = route(call, &model).await?;
    }
    // The own name of the listener is no model of a provider, so nobody may save it or send it.
    let model = (model != own).then_some(model);
    let mut source = if target.is_some() {
        "model_routes"
    } else {
        "global"
    };
    if let (None, Some(model)) = (&target, model.as_deref().filter(|model| !model.is_empty())) {
        let mut raw = Map::new();
        raw.insert("model".to_owned(), model.into());
        if !provider.is_empty() {
            raw.insert("provider".to_owned(), provider.as_str().into());
        }
        target = Some(raw);
        source = "raw_request";
    }
    let wishes = body
        .get("model_options")
        .filter(|wishes| wishes.is_object());
    let wishes = wishes.cloned().unwrap_or_else(|| json!({}));
    let must_lock = body.get("require_model_lock");
    Ok(object(json!({
        "requested": {"provider": provider, "model": model, "raw_model": raw},
        "route": target,
        "route_source": source,
        "runtime_options": options(&wishes),
        "require_model_lock": must_lock.is_some_and(|must_lock| as_bool(must_lock, false)),
        "model_options": wishes,
    })))
}

fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(fields) => fields,
        _ => Map::new(),
    }
}

/// The refusal of a choice that must hold but cannot. Another model must never answer without a word.
fn lock_problem(request: &Value) -> Option<Value> {
    let get = |name| request.get(name).filter(|value| is_true(value));
    get("require_model_lock")?;
    let (model, provider) = ids(get("requested").unwrap_or_default());
    if model.is_empty() && provider.is_empty() {
        let message = "require_model_lock was set but no model/provider was provided";
        return Some(refused(400, message, json!({"code": "missing_model"})));
    }
    if get("route").is_none() || get("route_source").is_some_and(|source| source == "global") {
        let message =
            "Requested Browser model lock cannot be routed; refusing silent global fallback";
        let code = json!({"code": "model_lock_unavailable"});
        return Some(refused(409, message, code));
    }
    None
}

/// The settings that a chat keeps. In an older one, they are a text. `None` is a text that only Python can read.
fn settings(config: Value) -> Option<Map<String, Value>> {
    match config {
        Value::Object(config) => Some(config),
        Value::String(text) if !strip(&text).is_empty() => match parse(&text) {
            Ok(config) => Some(object(config)),
            Err(NoValue::Broken) => Some(Map::new()),
            Err(NoValue::OnlyPython) => None,
        },
        _ => Some(Map::new()),
    }
}

/// The choice that the chat keeps, or `None`.
async fn locked(call: &Call) -> Result<Option<Map<String, Value>>, Halt> {
    let Plain(session) = or_python(call.get("session"))?;
    let Plain(body) = or_python(call.get("body"))?;
    let config = session.get("model_config").cloned().unwrap_or_default();
    let config = or_python(settings(config))?;
    let is_confirmed = |lock: &&Value| {
        let is_confirmed = lock.get("confirmed");
        is_confirmed.is_some_and(|is_confirmed| as_bool(is_confirmed, false))
    };
    let lock = config.get("browser_model_lock").filter(is_confirmed);
    let Some(lock) = lock else {
        return Ok(None);
    };
    let (model, provider) = ids(lock);
    if model.is_empty() && provider.is_empty() {
        return Ok(None);
    }
    let target = if name(lock.get("route_source"), 64).to_lowercase() == "model_routes" {
        match model.as_str() {
            "" => None,
            model => route(call, model).await?,
        }
    } else {
        let fields = [("model", &model), ("provider", &provider)].into_iter();
        let fields = fields.filter(|(_, value)| !value.is_empty());
        let fields = fields.map(|(name, value)| (name.to_owned(), value.as_str().into()));
        Some(fields.collect())
    };
    let wishes = [body.get("model_options"), lock.get("model_options")];
    let wishes = wishes
        .into_iter()
        .flatten()
        .find(|wishes| wishes.is_object());
    let wishes = wishes.cloned().unwrap_or_else(|| json!({}));
    Ok(Some(object(json!({
        "requested": {"provider": provider, "model": model, "raw_model": model},
        "route": target,
        "route_source": "session_model_lock",
        "runtime_options": options(&wishes),
        "require_model_lock": true,
        "model_options": wishes,
        "persisted_lock": true,
    }))))
}

/// The choice of the request, or the one of the chat if the request has none.
async fn effective(call: &Call) -> Result<Value, HermesError> {
    let [session, body] = ["session", "body"].map(Object::argument);
    let read = "_session_runtime_request_from_body";
    let Plain(request) = tell(call, "self", read, json!([body])).await?;
    let choice = request.get("requested").unwrap_or_default();
    let has = |name| choice.get(name).is_some_and(is_true);
    if has("model") || has("provider") {
        return Ok(request);
    }
    let read = "_runtime_request_from_persisted_session_lock";
    let locked: Option<Plain> = tell(call, "self", read, json!([session, body])).await?;
    Ok(locked.map_or(request, |Plain(locked)| locked))
}

/// Whether a chat keeps its model: the turn showed the model, or it is only promised.
fn lock_state(request: &Value, is_known: bool) -> &'static str {
    match request.get("require_model_lock").is_some_and(is_true) {
        false => "",
        true if is_known => "confirmed",
        true => "accepted",
    }
}

/// The model in the result of a turn. The outer `None` is a result that only Python can read.
#[expect(
    clippy::option_option,
    reason = "no model and a value for Python are two things"
)]
fn runtime_in(call: &Call, name: &str) -> Option<Option<Value>> {
    let Plain(result) = call.get(name)?;
    let runtime = result.get("runtime").filter(|runtime| is_true(runtime));
    Some(runtime.cloned())
}

/// What a client may know of the model that answered. A key or an address of a provider is never in it.
fn public(runtime: &Value, wish: &Value, source: &Value, lock: &Value) -> Map<String, Value> {
    let get = |name| runtime.get(name).filter(|value| is_true(value));
    let provider =
        get("provider").or_else(|| either(runtime, ["provider_id", "effective_provider"]));
    let model = get("model").or_else(|| either(runtime, ["model_id", "effective_model"]));
    let source = name(get("route_source").or(Some(source)), 64);
    let mut result = object(json!({
        "provider": name(provider, PROVIDER),
        "model": name(model, LONG),
        "route_source": if source.is_empty() { "global" } else { &source },
    }));
    let wish = Some(wish).filter(|wish| is_true(wish));
    if let Some(wish) = wish.or_else(|| get("requested")) {
        let (model, provider) = ids(wish);
        let wish = json!({"provider": provider, "model": model});
        result.insert("requested".to_owned(), wish);
    }
    let lock = Some(lock).filter(|lock| is_true(lock));
    if let Some(lock) = lock.or_else(|| get("model_lock")) {
        result.insert("model_lock".to_owned(), name(Some(lock), 32).into());
    }
    result
}

/// Why the provider of a request does not go with its route. A key of one provider must not go to another one.
async fn conflict(call: &Call) -> Result<Option<String>, Halt> {
    let get = |name| or_python(call.get::<Option<String>>(name));
    let provider = get("requested_provider")?.map(Value::from);
    let Plain(route) = or_python(call.get("route"))?;
    let (Some(provider), true) = (text(provider.as_ref()), route.is_object()) else {
        return Ok(None);
    };
    let session = match get("gateway_session_key")?.filter(|key| !key.is_empty()) {
        Some(key) => Some(key),
        None => get("session_id")?,
    };
    // The choice of the person in the chat wins over both.
    let choice: Value = tell(
        call,
        "self",
        "_session_model_override_for",
        json!([session]),
    )
    .await?;
    if is_true(&choice) {
        return Ok(None);
    }
    let model = get("requested_model")?.map(Value::from);
    let alias = text(model.as_ref()).unwrap_or("requested model");
    let field = |name| text(route.get(name));
    Ok(match field("provider") {
        Some(pinned) if pinned != provider => Some(format!(
            "Model route '{alias}' is pinned to provider '{pinned}'. Remove 'provider' or use '{pinned}'."
        )),
        None if field("api_key").or_else(|| field("base_url")).is_some() => Some(format!(
            "Model route '{alias}' pins route credentials/base_url. Do not combine it with an explicit 'provider'."
        )),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_provider_can_be_a_prefix_of_the_model() {
        let split = |model| {
            let (provider, model) = split(model);
            format!("{provider}|{model}")
        };
        assert_eq!(split("openrouter::a/b"), "openrouter|a/b");
        assert_eq!(split("a::b"), "|a::b");
        assert_eq!(split("open router::b"), "|open router::b");
        assert_eq!(split("openrouter:: "), "|openrouter:: ");
    }

    #[test]
    fn a_client_does_not_see_the_key_of_a_route() {
        let runtime =
            json!({"provider": "p", "model_id": "m", "api_key": "secret", "base_url": "https://a"});
        let result = public(&runtime, &Value::Null, &"model_routes".into(), &"".into());
        let expected = json!({"provider": "p", "model": "m", "route_source": "model_routes"});
        assert_eq!(Value::from(result), expected);
    }

    #[test]
    fn a_route_needs_a_model() {
        let settings = json!({" fast ": {"model": " m ", "api_key": null}, "empty": {"provider": "p"}, "x": 5});
        assert_eq!(
            Value::from(routes(&settings)),
            json!({"fast": {"model": "m"}})
        );
        assert!(routes(&json!(["a"])).is_empty());
    }
}
