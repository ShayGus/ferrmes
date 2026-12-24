//! The routes: which services can send events, with which secret, and what happens with the events.
//!
//! Some routes are in the settings. The agent can add others while the gateway runs. They are in a file, and the
//! gateway reads it again when it changes.

use std::{fs, io::ErrorKind};

use serde_json::{Map, Value, json};

use super::signature::{SCHEMES, is_usable_secret};
use crate::{
    profiles::http::{ask, tell},
    python::{is_true, repr, str_of, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        values::{HermesPath, Object, Plain, Record, Tuple},
    },
};

pub(in crate::profiles) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.platforms.webhook:WebhookAdapter._validate_route",
        &[HOST, SECRET],
        |call| {
            let Plain(Value::Object(route)) = call.get("route")? else {
                return None;
            };
            let name: String = call.get("name")?;
            Some(Answer::result(
                Listener::of(call)?
                    .check(&name, &route)
                    .map(|()| Value::Null)
                    .map_err(|problem| HermesError::new("builtins:ValueError", problem)),
            ))
        },
    ),
    Rule::flow(
        "gateway.platforms.webhook:WebhookAdapter._dynamic_route_allowed",
        &[HOST, SECRET, OLD_PLATFORMS],
        |call| {
            Box::pin(async move {
                let Plain(Value::Object(route)) = call.get("route")? else {
                    return None;
                };
                let name: String = call.get("name")?;
                let is_allowed = is_allowed(&call, &name, &route).await?;
                Some(Answer::from(is_allowed))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.webhook:WebhookAdapter._reload_dynamic_routes",
        &[FILE, VERSION, HOST, SECRET, OLD_PLATFORMS],
        |call| Box::pin(async move { reload(&call).await }),
    ),
    Rule::plain(
        "gateway.platforms.webhook:WebhookAdapter._route_allows_profile",
        &[],
        |call| {
            let Plain(Value::Object(route)) = call.get("route_config")? else {
                return None;
            };
            let profile: Option<String> = call.get("request_profile")?;
            Some(allows_profile(&route, profile.as_deref()).into())
        },
    ),
    Rule::flow(
        "gateway.platforms.webhook:WebhookAdapter.toolsets_for_source",
        &[USER],
        |call| Box::pin(async move { toolsets(&call).await }),
    ),
    Rule::plain(
        "gateway.platforms.webhook:_signature_pin_error",
        &[],
        |call| {
            let Plain(Value::Object(route)) = call.get("route")? else {
                return None;
            };
            Some(pin_problem(&call.get::<String>("name")?, &route).into())
        },
    ),
    Rule::plain("gateway.platforms.webhook:_is_usable_secret", &[], |call| {
        // Something that is no value of JSON is no secret either.
        let Plain(secret) = call.get("secret").unwrap_or_default();
        Some(is_usable_secret(&secret).into())
    }),
    Rule::plain(
        "gateway.platforms.webhook_batch:validate_batch_config",
        &[],
        |call| check_with(call, check_batch),
    ),
    Rule::plain(
        "gateway.platforms.webhook_coalesce:validate_coalesce_config",
        &[],
        |call| check_with(call, check_coalesce),
    ),
    Rule::flow(
        "gateway.webhook_targets:is_known_platform",
        &[OLD_PLATFORMS],
        |call| {
            Box::pin(async move {
                let name: String = call.get("name")?;
                Some(is_known_platform(&call, &name).await?.into())
            })
        },
    ),
    Rule::flow(
        "gateway.webhook_targets:is_dispatchable_target",
        &[OLD_PLATFORMS],
        |call| {
            Box::pin(async move {
                // Something that is no value of JSON is no name either.
                let Plain(target) = call.get("target").unwrap_or_default();
                Some(is_target(&call, &target).await?.into())
            })
        },
    ),
];

const HOST: &str = "_host";
const SECRET: &str = "_global_secret";
const FILE: &str = "_subscriptions_path";
const VERSION: &str = "_dynamic_routes_stat";
const USER: &str = ".source.user_id";
/// The chat apps that are plugins now. A saved route to one of them stays.
pub(super) const OLD_PLATFORMS: &str = "hermes_cli.left_core_migration:LEFT_CORE";

/// A route with this secret takes events from everybody. It is only for tests on the same computer.
pub(super) const NO_CHECK: &str = "INSECURE_NO_AUTH";

/// What all routes share.
struct Listener {
    /// The secret of a route that has none.
    secret: Value,
    /// Where the gateway listens. `None` is every address.
    host: Option<String>,
}

impl Listener {
    fn of(call: &Call) -> Option<Self> {
        let Plain(secret) = call.need(SECRET)?;
        let host = call.need(HOST)?;
        Some(Self { secret, host })
    }

    fn is_public(&self) -> bool {
        const LOCAL: [&str; 5] = [
            "127.0.0.1",
            "localhost",
            "::1",
            "ip6-localhost",
            "ip6-loopback",
        ];
        let host = self.host.as_deref().map(|host| strip(host).to_lowercase());
        !host.is_some_and(|host| LOCAL.contains(&host.as_str()))
    }

    fn host(&self) -> &str {
        self.host.as_deref().unwrap_or("None")
    }

    /// Checks a route of the settings. The gateway does not start with a wrong one.
    fn check(&self, name: &str, route: &Map<String, Value>) -> Result<(), String> {
        let secret = route.get("secret").unwrap_or(&self.secret);
        if !is_usable_secret(secret) {
            return Err(format!(
                "[webhook] Route '{name}' HMAC secret is missing, blank, or not a string. Set 'secret' on the route \
                 or globally. For testing without auth, set secret to '{NO_CHECK}'."
            ));
        }
        if secret == NO_CHECK && self.is_public() {
            return Err(format!(
                "[webhook] Route '{name}' uses INSECURE_NO_AUTH secret but is bound to non-loopback host '{}'. \
                 INSECURE_NO_AUTH is for local testing only. Refusing to start to prevent accidental exposure.",
                self.host()
            ));
        }
        if let Some(problem) = pin_problem(name, route) {
            return Err(problem);
        }
        let is_set = |name: &str| route.get(name).is_some_and(is_true);
        if is_set("deliver_only") {
            let log = json!("log");
            let target = route.get("deliver").unwrap_or(&log);
            if !is_true(target) || *target == log {
                return Err(format!(
                    "[webhook] Route '{name}' has deliver_only=true but deliver is '{}'. Direct delivery requires a \
                     real target (telegram, discord, slack, github_comment, etc.).",
                    str_of(target)
                ));
            }
            if is_set("cron_job") {
                return Err(format!(
                    "[webhook] Route '{name}' sets both deliver_only and cron_job. They are mutually exclusive: \
                     deliver_only pushes the rendered template as a message, cron_job fires an existing cron job \
                     (which handles its own delivery)."
                ));
            }
        }
        check_coalesce(name, route)?;
        check_batch(name, route)
    }
}

/// A mistake in `signature` must not make the route take every kind of signature.
pub(super) fn pin_problem(name: &str, route: &Map<String, Value>) -> Option<String> {
    let pin = route.get("signature").filter(|pin| !pin.is_null())?;
    let is_known = pin.as_str().is_some_and(|pin| SCHEMES.contains(&pin));
    (!is_known).then(|| {
        format!(
            "[webhook] Route '{name}' has signature {}; expected one of {} (or omit it to accept every supported \
             scheme).",
            repr(pin),
            SCHEMES.join(", ")
        )
    })
}

type Check = fn(&str, &Map<String, Value>) -> Result<(), String>;

fn check_with(call: &Call, check: Check) -> Option<Answer> {
    let name: String = call.get("route_name")?;
    // A number such as `.inf` of a settings file is no JSON.
    let plain = call.get::<Plain>("route").map(|Plain(route)| route);
    let Value::Object(route) = plain.or_else(|| call.get("route"))? else {
        return None;
    };
    let result = check(&name, &route).map(|()| Value::Null);
    Some(Answer::result(result.map_err(|problem| {
        HermesError::new("builtins:ValueError", problem)
    })))
}

/// Checks the block `coalesce`: of many events for one thing, the agent gets only the last one.
fn check_coalesce(name: &str, route: &Map<String, Value>) -> Result<(), String> {
    let Some(coalesce) = route.get("coalesce").filter(|block| !block.is_null()) else {
        return Ok(());
    };
    for other in ["deliver_only", "cron_job"] {
        if route.get(other).is_some_and(is_true) {
            return Err(format!(
                "[webhook] Route '{name}' combines {other} with coalesce. Coalescing only applies to agent-mode \
                 routes."
            ));
        }
    }
    let key = coalesce.get("key").and_then(Value::as_str);
    if key.is_none_or(|key| strip(key).is_empty()) {
        return Err(format!(
            "[webhook] Route '{name}' has a coalesce block without a non-empty string 'key'. Set coalesce.key to a \
             payload field (e.g. 'pull_request.number') or a template (e.g. '{{repository.full_name}}#{{number}}')."
        ));
    }
    check_times(name, "coalesce", coalesce)
}

/// Checks the block `batch`: one run of a timed job gets many events.
fn check_batch(name: &str, route: &Map<String, Value>) -> Result<(), String> {
    const MOST_EVENTS: i64 = 200;
    let Some(batch) = route.get("batch").filter(|block| !block.is_null()) else {
        return Ok(());
    };
    if !batch.is_object() {
        return Err(format!(
            "[webhook] Route '{name}' batch must be a mapping (window_seconds, max_wait_seconds, max_events)."
        ));
    }
    if !route.get("cron_job").is_some_and(is_true) {
        return Err(format!(
            "[webhook] Route '{name}' sets batch without cron_job. Batching queues events for one cron job run; \
             agent routes use coalesce instead."
        ));
    }
    check_times(name, "batch", batch)?;
    let Some(count) = batch.get("max_events").filter(|count| !count.is_null()) else {
        return Ok(());
    };
    let is_right = count
        .as_i64()
        .is_some_and(|count| (1..=MOST_EVENTS).contains(&count));
    is_right.then_some(()).ok_or_else(|| {
        format!(
            "[webhook] Route '{name}' batch.max_events must be an integer from 1 to {MOST_EVENTS}, got {}.",
            repr(count)
        )
    })
}

fn check_times(name: &str, block: &str, settings: &Value) -> Result<(), String> {
    for field in ["window_seconds", "max_wait_seconds"] {
        let Some(value) = settings.get(field).filter(|value| !value.is_null()) else {
            continue;
        };
        if !value.as_f64().is_some_and(|seconds| seconds > 0.0) {
            return Err(format!(
                "[webhook] Route '{name}' {block}.{field} must be a positive number, got {}.",
                repr(value)
            ));
        }
    }
    Ok(())
}

/// Whether a route of the file can be used. A wrong one is left out, and the others stay.
async fn is_allowed(call: &Call, name: &str, route: &Map<String, Value>) -> Option<bool> {
    let listener = Listener::of(call)?;
    let secret = route.get("secret").unwrap_or(&listener.secret);
    if !is_usable_secret(secret) {
        tracing::warn!(
            "[webhook] Dynamic route '{name}' skipped: 'secret' is missing, blank, or not a string. Set a valid HMAC \
             secret, or use '{NO_CHECK}' to explicitly disable auth (testing only)."
        );
        return Some(false);
    }
    if secret == NO_CHECK && listener.is_public() {
        tracing::warn!(
            "[webhook] Dynamic route '{name}' skipped: INSECURE_NO_AUTH is only allowed on loopback hosts. Current \
             host: '{}'.",
            listener.host()
        );
        return Some(false);
    }
    if let Some(problem) = pin_problem(name, route) {
        tracing::warn!("{problem} Dynamic route skipped.");
        return Some(false);
    }
    let target = route.get("deliver").cloned().unwrap_or("log".into());
    if !is_target(call, &target).await? {
        tracing::warn!(
            "[webhook] Dynamic route '{name}' skipped: unknown delivery target {}. Run `hermes webhook list` for a \
             repair command that keeps its settings.",
            repr(&target)
        );
        return Some(false);
    }
    if let Err(problem) = check_coalesce(name, route).and_then(|()| check_batch(name, route)) {
        tracing::warn!("[webhook] Dynamic route '{name}' skipped: {problem}");
        return Some(false);
    }
    Some(true)
}

/// Whether the gateway can send an answer to this target.
async fn is_target(call: &Call, target: &Value) -> Option<bool> {
    match target.as_str() {
        Some("log" | "github_comment") => Some(true),
        Some(name) => is_known_platform(call, name).await,
        None => Some(false),
    }
}

/// Whether this is a chat app of Hermes or of a plugin.
pub(super) async fn is_known_platform(call: &Call, name: &str) -> Option<bool> {
    const OF_HERMES: [&str; 11] = [
        "telegram",
        "discord",
        "slack",
        "signal",
        "sms",
        "whatsapp",
        "matrix",
        "mattermost",
        "email",
        "bluebubbles",
        // It is a plugin now.
        "qqbot",
    ];
    #[derive(serde::Deserialize)]
    struct Platform {
        platform: Option<String>,
    }
    if OF_HERMES.contains(&name) {
        return Some(true);
    }
    let Tuple { items } = call.need::<Tuple<Vec<Record<Platform>>>>(OLD_PLATFORMS)?;
    if items
        .iter()
        .any(|old| old.fields.platform.as_deref() == Some(name))
    {
        return Some(true);
    }
    let registry = Object::name("gateway.platform_registry:platform_registry");
    let is_known = call.python(&registry, "is_registered", json!([name]), json!({}));
    Some(is_known.await.unwrap_or_default())
}

/// Reads the routes of the file again, if it changed. A route of the settings wins over one of the file.
///
/// Each request does this before anything else. A file that is broken changes nothing.
async fn reload(call: &Call) -> Option<Answer> {
    let HermesPath { path } = call.need(FILE)?;
    let known: Value = call.need(VERSION)?;
    let nothing = || Answer::from(Value::Null);
    let set = |answer: Answer, name: &str, value: &Value| {
        answer.changes(&format!("self.{name}"), Plain(value.clone()))
    };
    let copy = async |name: &str| {
        let Plain(Value::Object(routes)) = tell(call, name, "copy", json!([])).await.ok()? else {
            return None;
        };
        Some(routes)
    };
    let version: Value = match ask(
        call,
        "utils:file_cache_version",
        json!([HermesPath { path: path.clone() }]),
    )
    .await
    {
        Ok(version) => version,
        Err(error) if error.is("builtins:FileNotFoundError") => {
            let answer = nothing().changes(&format!("self.{VERSION}"), Value::Null);
            if copy("self._dynamic_routes").await?.is_empty() {
                return Some(answer);
            }
            tracing::debug!("[webhook] Dynamic subscriptions file removed, cleared dynamic routes");
            let answer = set(answer, "_dynamic_routes", &json!({}));
            let routes = copy("self._static_routes").await?.into();
            return Some(set(answer, "_routes", &routes));
        }
        Err(error) => {
            tracing::error!("[webhook] Failed to read dynamic routes: {}", error.text());
            return Some(nothing());
        }
    };
    if version == known {
        return Some(nothing());
    }
    let answer = nothing().changes(&format!("self.{VERSION}"), version);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::InvalidData => {
            tracing::error!("[webhook] Failed to parse dynamic routes: {error}");
            return Some(answer);
        }
        Err(error) => {
            tracing::error!("[webhook] Failed to read dynamic routes: {error}");
            return Some(nothing());
        }
    };
    let file = match serde_json::from_str(text.trim_start_matches('\u{feff}')) {
        Ok(Value::Object(file)) => file,
        Ok(_) => return Some(answer),
        Err(error) => {
            tracing::error!("[webhook] Failed to parse dynamic routes: {error}");
            return Some(answer);
        }
    };
    let fixed = copy("self._static_routes").await?;
    let mut added = Map::new();
    for (name, route) in file {
        if let Value::Object(settings) = &route
            && !fixed.contains_key(&name)
            && is_allowed(call, &name, settings).await?
        {
            added.insert(name, route);
        }
    }
    let names: Vec<_> = added.keys().map(String::as_str).collect();
    let names = if names.is_empty() {
        "(none)".to_owned()
    } else {
        names.join(", ")
    };
    tracing::info!(
        "[webhook] Reloaded {} dynamic route(s): {names}",
        added.len()
    );
    let mut all = added.clone();
    all.extend(fixed);
    let answer = set(answer, "_dynamic_routes", &added.into());
    Some(set(answer, "_routes", &all.into()))
}

/// A route belongs to one profile. Without `profile` it is the first one, and a wrong value is no profile.
pub(super) fn allows_profile(route: &Map<String, Value>, profile: Option<&str>) -> bool {
    let profile = profile
        .filter(|profile| !profile.is_empty())
        .unwrap_or("default");
    match route.get("profile") {
        None => profile == "default",
        Some(bound) => bound
            .as_str()
            .map(strip)
            .is_some_and(|bound| !bound.is_empty() && bound == profile),
    }
}

/// The tools that a route gives to the agent. The name of the user says the route, because the sender cannot choose it.
async fn toolsets(call: &Call) -> Option<Answer> {
    let nothing = Some(Value::Null.into());
    let Some(user) = call.need::<Option<String>>(USER).flatten() else {
        return nothing;
    };
    let Some(name) = user.strip_prefix("webhook:") else {
        return nothing;
    };
    let Plain(route) = tell(call, "self._routes", "get", json!([name]))
        .await
        .ok()?;
    let Some(tools) = route.get("toolsets").and_then(Value::as_array) else {
        return nothing;
    };
    let tools: Vec<_> = tools
        .iter()
        .map(|tool| strip(&str_of(tool)).to_owned())
        .filter(|tool| !tool.is_empty())
        .collect();
    Some(tools.into())
}
