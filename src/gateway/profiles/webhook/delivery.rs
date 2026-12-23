//! Where the answer to an event goes. The gateway saves it together with the event, so that an answer after a restart
//! goes to the same place.

use base16ct::lower;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::{
    identity::route_of_chat,
    routes::{OLD_PLATFORMS, is_known_platform},
};
use crate::gateway::{
    profiles::http::{Halt, ask, finish, result_of, tell, within},
    python::{is_true, json_dumps_compact, sorted, str_of},
    rules::{
        Call, HermesError, Rule,
        values::{Object, Plain},
    },
};

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.platforms.webhook_delivery:route_digest",
        &[],
        |call| Box::pin(async move { finish(digest(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.webhook_delivery:validate_destination",
        &[OLD_PLATFORMS],
        |call| {
            Box::pin(async move { finish(target(&call).await.map(|target| Plain(target.into()))) })
        },
    ),
    Rule::flow(
        "gateway.platforms.webhook_delivery:snapshot_destination",
        &[OLD_PLATFORMS],
        |call| {
            Box::pin(async move {
                finish(
                    target_with_chat(&call)
                        .await
                        .map(|target| Plain(target.into())),
                )
            })
        },
    ),
];

/// The state of Hermes refuses the work. The reason is a short code.
fn refusal(reason: &str, field: Option<&str>, detail: Option<&str>) -> Halt {
    let error = HermesError::new("persistence.core.errors:AuthorityRefusal", reason)
        .with("reason", reason)
        .with("field", field)
        .with("detail", detail);
    error.into()
}

/// A check sum of the settings of a route. An answer goes out only if they are the same as when the event came.
async fn digest(call: &Call) -> Result<String, Halt> {
    tell::<Value>(call, "adapter", "_reload_dynamic_routes", json!([])).await?;
    let unknown = || refusal("not_found", None, None);
    let Plain(chat) = call.get("chat_id").ok_or(Halt::ForPython)?;
    let route = chat.as_str().and_then(route_of_chat).ok_or_else(unknown)?;
    let settings: Option<Plain> = tell(call, "adapter._routes", "get", json!([route])).await?;
    let Plain(settings) = settings.ok_or_else(unknown)?;
    let text = json_dumps_compact(&sorted(settings)).map_err(|_| Halt::ForPython)?;
    Ok(lower::encode_string(&Sha256::digest(text)))
}

/// Checks a target. The result has only the fields that the sender needs, because the others can have secrets.
async fn target(call: &Call) -> Result<Map<String, Value>, Halt> {
    let Plain(delivery) = call.get("delivery").ok_or(Halt::ForPython)?;
    let wrong = || refusal("invalid_params", None, None);
    let delivery = delivery.as_object().ok_or_else(wrong)?;
    let text = |name: &str| match delivery.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text)),
        Some(_) => Err(wrong()),
    };
    let mirror = match delivery.get("mirror") {
        None => false,
        Some(Value::Bool(mirror)) => *mirror,
        Some(_) => return Err(wrong()),
    };
    let names = ["deliver", "deliver_extra", "profile", "mirror", "route"];
    let (profile, route) = (text("profile")?, text("route")?);
    let (Some(app), Some(extra), true) = (
        delivery.get("deliver").and_then(Value::as_str),
        delivery.get("deliver_extra").and_then(Value::as_object),
        delivery.keys().all(|name| names.contains(&name.as_str())),
    ) else {
        return Err(wrong());
    };
    let fields: &[&str] = match app {
        "log" => &[],
        "github_comment" => {
            let repository = extra.get("repo").and_then(Value::as_str);
            let number = extra.get("pr_number").map_or_default(str_of);
            if !number.is_ascii() {
                return Err(Halt::ForPython);
            }
            let is_number = number.bytes().all(|digit| digit.is_ascii_digit())
                && number.bytes().any(|digit| digit != b'0');
            if !is_number || !repository.is_some_and(is_repository) {
                return Err(wrong());
            }
            &["repo", "pr_number"]
        }
        app => {
            let is_known = is_known_platform(call, app).await;
            if !is_known.ok_or(Halt::ForPython)? {
                return Err(wrong());
            }
            &["chat_id", "message_thread_id", "thread_id"]
        }
    };
    let extra = fields.iter().filter_map(|name| extra.get_key_value(*name));
    let extra: Map<_, _> = extra
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();
    let mut result = Map::new();
    let mut add = |name: &str, value: Value| result.insert(name.to_owned(), value);
    add("deliver", app.into());
    add("deliver_extra", extra.into());
    // An earlier version did not have these fields, and the check sum of the whole must stay the same.
    if let Some(profile) = profile.filter(|profile| !profile.is_empty()) {
        add("profile", profile.as_str().into());
    }
    if mirror {
        add("mirror", true.into());
        if let Some(route) = route.filter(|route| !route.is_empty()) {
            add("route", route.as_str().into());
        }
    }
    Ok(result)
}

/// Whether the name has the form `owner/name`. It goes into the address of a request to GitHub.
pub(super) fn is_repository(name: &str) -> bool {
    let is_part = |part: &str| {
        let is_right = |letter: char| letter.is_ascii_alphanumeric() || "._-".contains(letter);
        !part.is_empty() && part.chars().all(is_right)
    };
    name.split_once('/')
        .is_some_and(|(owner, name)| is_part(owner) && is_part(name))
}

/// The target, with the home chat of the app if the route does not name a chat.
async fn target_with_chat(call: &Call) -> Result<Map<String, Value>, Halt> {
    let mut target = target(call).await?;
    let app = str_of(target.get("deliver").unwrap_or_default());
    let chat = target
        .get("deliver_extra")
        .and_then(|extra| extra.get("chat_id"));
    if app == "log" || app == "github_comment" || chat.is_some_and(is_true) {
        return Ok(target);
    }
    let platform: Value = match ask(call, "gateway.config:Platform", json!([app])).await {
        Ok(platform) => platform,
        Err(error) if error.is("builtins:ValueError") => {
            // The app is a plugin that is not there. The answer names the command that installs it.
            let command = "hermes_cli.left_core_migration:platform_install_command";
            let command: Option<String> = ask(call, command, json!([app])).await?;
            let detail = command
                .filter(|command| !command.is_empty())
                .map(|command| {
                    format!("run `{command}`: the '{app}' platform moved out of core into a plugin")
                });
            let detail = detail.map(|detail| detail.chars().take(160).collect::<String>());
            return Err(refusal("not_found", Some("deliver"), detail.as_deref()));
        }
        Err(error) => return Err(error.into()),
    };
    let profile = target.get("profile").cloned();
    let scope: Object = tell(call, "adapter", "_profile_scope", json!([profile])).await?;
    let home = async {
        let config = result_of(
            Object::argument("adapter"),
            "_delivery_config",
            json!([profile]),
        );
        let home = result_of(config, "get_home_channel", json!([platform]));
        ask::<Value>(call, "builtins:getattr", json!([home, "chat_id", null])).await
    };
    let chat = within(call, &scope, home).await??;
    if chat.is_null() {
        return Err(refusal("not_found", None, None));
    }
    target["deliver_extra"]["chat_id"] = chat;
    Ok(target)
}
