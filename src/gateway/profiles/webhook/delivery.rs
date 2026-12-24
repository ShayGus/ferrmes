//! Where the answer to an event goes. The gateway saves it together with the event, so that an answer after a restart
//! goes to the same place.

use base16ct::lower;
use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::{
    identity::route_of_chat,
    routes::{OLD_PLATFORMS, is_known_platform},
};
use crate::gateway::{
    profiles::http::{Halt, ask, finish, later, made, part_of, refusal, tell},
    python::{is_true, json_dumps_compact, sorted, str_of},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Plain, Truth},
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
    Rule::flow(
        "gateway.platforms.webhook_delivery:retained_destination",
        &[],
        |call| Box::pin(async move { Some(Answer::result(saved_target(&call).await)) }),
    ),
];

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
        Some(_) => Err(Halt::from(wrong())),
    };
    let mirror = match delivery.get("mirror") {
        None => false,
        Some(Value::Bool(mirror)) => *mirror,
        Some(_) => return Err(wrong().into()),
    };
    let names = ["deliver", "deliver_extra", "profile", "mirror", "route"];
    let (profile, route) = (text("profile")?, text("route")?);
    let (Some(app), Some(extra), true) = (
        delivery.get("deliver").and_then(Value::as_str),
        delivery.get("deliver_extra").and_then(Value::as_object),
        delivery.keys().all(|name| names.contains(&name.as_str())),
    ) else {
        return Err(wrong().into());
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
                return Err(wrong().into());
            }
            &["repo", "pr_number"]
        }
        app => {
            let is_known = is_known_platform(call, app).await;
            if !is_known.ok_or(Halt::ForPython)? {
                return Err(wrong().into());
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
            return Err(refusal("not_found", Some("deliver"), detail.as_deref()).into());
        }
        Err(error) => return Err(error.into()),
    };
    let adapter = Live::argument(call, "adapter");
    let profile = [target.get("profile").cloned()];
    let chat = adapter.within("_profile_scope", &profile, async {
        let Some(config) = adapter.make("_delivery_config", &profile).await? else {
            return Ok(None);
        };
        match config.make("get_home_channel", [platform]).await? {
            Some(home) => home.field("chat_id").await.map(Some),
            None => Ok(None),
        }
    });
    let chat: Option<Value> = chat.await?;
    target["deliver_extra"]["chat_id"] = chat.ok_or_else(|| refusal("not_found", None, None))?;
    Ok(target)
}

/// The target that was saved with the event. The settings of today must still allow it.
async fn saved_target(call: &Call) -> Result<Value, HermesError> {
    let (adapter, chat) = (Live::argument(call, "adapter"), Object::argument("chat_id"));
    let runner = match adapter.child("gateway_runner").await? {
        Some(runner) => Some(runner),
        None => adapter.child("_message_handler.__self__").await?,
    };
    let check = "gateway.platforms.webhook_delivery:validate_destination";
    let all = made(
        "gateway.session_authorities:all_authorities",
        json!([runner]),
    );
    let Truth(has_owners) = ask(call, "builtins:bool", json!([all])).await?;
    if !has_owners {
        let delivery = later(&adapter, "_delivery_info.get", json!([chat]), json!({}));
        return ask(call, check, json!([delivery])).await;
    }
    // The answer goes out for one profile, and its own data has the target. Without a profile each one that this
    // gateway serves can have it, because no other delivery has the same name.
    let active = "gateway.session_authorities:active_authority";
    let owners = if let Some(owner) = Live::name(call, active).make("", [&runner]).await? {
        vec![owner]
    } else {
        let serving = "gateway.session_authorities:serving_authorities";
        all_in(call, made(serving, json!([runner]))).await?
    };
    let mut found = Vec::new();
    for owner in owners {
        let store = "gateway.platforms.api_server_store:authority_store";
        let store = Live::name(call, store).part_of("", [owner]).await?;
        let find = "admissions.webhook_ingress_payloads";
        let saved = later(&store, find, json!([]), json!({"chat_id": chat}));
        found.extend(all_in(call, saved).await?);
    }
    let refuse = |reason| Err(refusal(reason, None, None));
    let [saved] = found.as_slice() else {
        return refuse("not_found");
    };
    let event = Live::name(call, "gateway.session_envelope:restore_native")
        .part_of("", json!([saved, runner]))
        .await?;
    let content = saved.part_of("__getitem__", ["native_text_v1"]).await?;
    let get = |name: &str| later(&content, "get", json!([name]), json!({}));
    let args = json!([runner, event, get("provenance")]);
    let () = ask::<IgnoredAny>(call, "gateway.session_envelope:_validate_native", args)
        .await
        .map(drop)?;
    let source = [part_of(&event, "source")];
    let runner = runner.ok_or_else(|| refusal("not_found", None, None))?;
    let bot = runner.make("_adapter_for_source", source).await?;
    let is_same = match &bot {
        Some(bot) => bot.same(&adapter).await?,
        None => false,
    };
    if !is_same {
        return refuse("permission_denied");
    }
    let digest = "gateway.platforms.webhook_delivery:route_digest";
    let digest: Value = ask(call, digest, json!([adapter, chat])).await?;
    if content.call::<Value>("get", ["webhook_route"]).await? != digest {
        return refuse("admission_conflict");
    }
    ask(call, check, json!([get("webhook_delivery")])).await
}

async fn all_in(call: &Call, items: Value) -> Result<Vec<Live<'_>>, HermesError> {
    let items = Live::name(call, "builtins:list")
        .part_of("", [items])
        .await?;
    let mut all = Vec::new();
    for place in 0..items.length().await? {
        all.extend(items.item(place).await?);
    }
    Ok(all)
}
