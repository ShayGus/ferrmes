//! To which chats this gateway may send over the relay. The model can name any chat, so the gateway must know the chat
//! from its settings, from its list of channels or from an earlier conversation. The connector also checks it.

use std::collections::HashSet;

use serde_json::{Value, json};

use crate::gateway::{
    apps::kit::text_of,
    commands::step::{Step, except, is_a, log_error, new},
    python::{is_true, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Dict, Object, Set, Truth, is_word},
    },
};

const FILE: &str = "gateway.relay.egress";
const UNKNOWN: &str = "gateway.relay.egress:RelayRouteUnknown";
/// The connector writes this in its answer when it refuses a chat.
const REFUSED: &str = "egress declined:";

macro_rules! egress {
    ($name:literal, |$any:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        flow!(
            concat!("gateway.relay.egress:", $name),
            |call $(, $param: $type)*| async move {
                let $any = &Live::name(call, "gateway.relay.egress:logger");
                $work.await
            }
        )
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    plain!(
        "gateway.relay.egress:is_egress_decline",
        &[],
        |call, result: Value| is_refused(&result)
    ),
    egress!("declined_send", |any| async {
        let result = any.given("result");
        let raw: Option<Value> = result.known_field("raw_response").await?;
        if let Some(raw) = raw.filter(Value::is_object) {
            return Ok(is_refused(&raw));
        }
        let error: Option<Value> = result.known_field("error").await?;
        let error = text_of(error.as_ref()).to_lowercase();
        // Without a sign that the message came, nobody knows whether the connector refused it.
        Ok(!error.contains("ack lost") && error.contains(REFUSED))
    }),
    plain!(
        "gateway.relay.egress:decline_error",
        &[],
        |call, result: Value| why(&result)
    ),
    plain!(
        "gateway.relay.egress:log_decline",
        &[],
        |call, op: String, chat_id: Value, result: Value| {
            let chat = str_of(&chat_id);
            tracing::warn!("relay {op} DECLINED for {chat}: {}", why(&result));
        }
    ),
    egress!("_is_missing_gateway_relay", |any| async {
        let error = any.given("exc");
        if !error.is_one_of(&["builtins:ModuleNotFoundError"]).await? {
            return Ok(false);
        }
        let name: Value = error.field("name").await?;
        let name = str_of(&name);
        Ok(FILE == name || FILE.starts_with(&format!("{name}.")))
    }),
    egress!("_live_relay_fronted", |any| async {
        match except(behind_the_relay(any).await)? {
            Ok(apps) => Ok(apps.map(set)),
            Err(error) => {
                let text = "could not determine the live relay adapter's fronted set";
                log_error(any, FILE, "error", text, &error).await?;
                let why = "the connected relay adapter could not report which platforms it fronts, so this \
                           destination's routing could not be determined";
                Err(HermesError::new(UNKNOWN, why).because(&error))
            }
        }
    }),
    egress!("_relay_fronted", |any| async {
        let list = any.other("gateway.relay:relay_fronted_platforms");
        // The import of the relay can fail, and that is not the same as an error in the function.
        match list.field::<Value>("__name__").await {
            Err(error) if is_a(any, &error, &["builtins:ImportError"]).await? => {
                if is_not_there(any, &error).await? {
                    return Ok(set(Vec::new()));
                }
                let why = format!("relay module failed to import: {}", error.text());
                return Err(HermesError::new(UNKNOWN, why).because(&error));
            }
            _ => {}
        }
        let live: Option<Set<String>> = own(any, "_live_relay_fronted").call("", ()).await?;
        if let Some(live) = live {
            return Ok(live);
        }
        match except(list.call::<Set<Value>>("", ()).await)? {
            Ok(apps) => Ok(set(apps.items.iter().map(small).collect())),
            Err(error) => {
                let why = format!("relay route discovery failed: {}", error.text());
                Err(HermesError::new(UNKNOWN, why).because(&error))
            }
        }
    }),
    egress!(
        "_has_live_native_adapter",
        |any, platform_name: Value| async {
            match except(is_connected(any, &platform_name).await)? {
                Err(error) if error.class_name() == "RelayRouteUnknown" => Err(error),
                known => Ok(known.unwrap_or(false)),
            }
        }
    ),
    egress!("relay_routed_platform", |any, platform_name: Value| async {
        let name = small(&json!(text_of(Some(&platform_name))));
        if name.is_empty() || name == "relay" {
            return Ok(!name.is_empty());
        }
        let apps: Set<String> = own(any, "_relay_fronted").call("", ()).await?;
        if !apps.items.contains(&name) {
            return Ok(false);
        }
        let is_direct = own(any, "_has_live_native_adapter").call::<Truth>("", [name]);
        Ok(!is_direct.await?.0)
    }),
    egress!("_home_channel_id", |any, platform_name: Value| async {
        let work = async {
            let settings = any.other(SETTINGS).part_of("", ()).await?;
            let platform = new("gateway.config:Platform", [platform_name], json!({}));
            let Some(home) = settings.make("get_home_channel", [platform]).await? else {
                return Ok(None);
            };
            home.field::<Option<Value>>("chat_id").await
        };
        let chat = except(work.await)?.ok().flatten();
        Ok(chat.filter(is_true).as_ref().map(str_of))
    }),
    egress!("_directory_ids", |any, platform_name: String| async {
        let list: Step<Dict> = any
            .function("gateway.channel_directory:load_directory", ())
            .await;
        let list = except(list)?.unwrap_or_default();
        let chats = list
            .0
            .get("platforms")
            .and_then(|apps| apps.get(&platform_name));
        let chats = chats.and_then(Value::as_array);
        Ok(set(ids(chats.map_or_default(Vec::as_slice))))
    }),
    egress!("_session_ids", |any, platform_name: Value| async {
        let build = "gateway.channel_directory:_build_from_sessions";
        let chats: Step<Option<Vec<Value>>> = any.function(build, [platform_name]).await;
        let chats = except(chats)?.ok().flatten().unwrap_or_default();
        let mut known = ids(&chats);
        for chat in &chats {
            let word = |key: &str| chat.get(key).filter(|word| is_true(word)).map(str_of);
            if let (Some(id), Some(topic)) = (word("id"), word("thread_id"))
                && let Some(chat) = id.strip_suffix(&format!(":{topic}"))
            {
                known.push(chat.to_owned());
            }
        }
        Ok(set(known))
    }),
    egress!(
        "attested_relay_targets",
        |any, platform_name: Value| async {
            let name = small(&json!(text_of(Some(&platform_name))));
            let mut names = vec![name.clone()];
            if name == "relay" {
                // A conversation over the relay has the name of its real chat app.
                let apps: Set<String> = own(any, "_relay_fronted").call("", ()).await?;
                names.extend(apps.items.into_iter().filter(|app| *app != name));
            }
            let mut known = Vec::new();
            for name in names {
                let home: Option<String> = own(any, "_home_channel_id").call("", [&name]).await?;
                known.extend(home.filter(|home| !home.is_empty()));
                for list in ["_directory_ids", "_session_ids"] {
                    let ids: Set<String> = own(any, list).call("", [&name]).await?;
                    known.extend(ids.items);
                }
            }
            Ok(set(known))
        }
    ),
    egress!(
        "_has_native_credential",
        |any, platform_name: Value| async {
            let work = async {
                let settings = any.other(SETTINGS).part_of("", ()).await?;
                let platform = any.other("gateway.config:Platform");
                let platform = platform.part_of("", [platform_name]).await?;
                let Some(app) = settings.make("platforms.get", [platform]).await? else {
                    return Ok(false);
                };
                if !app.field::<Truth>("enabled").await?.0 {
                    return Ok(false);
                }
                match app.child("token").await? {
                    Some(token) => token.is_true().await,
                    None => Ok(false),
                }
            };
            match except(work.await)? {
                Ok(has_token) => Ok(has_token),
                Err(error) => {
                    let text = "native-credential probe failed; withdrawing the exemption";
                    log_error(any, FILE, "debug", text, &error).await?;
                    Ok(true)
                }
            }
        }
    ),
    // The login of a chat app stays in Python.
    egress!(
        "_is_unresolved_handle",
        |any, platform_name: Value, target: String| async {
            if platform_name != "telegram" || !target.starts_with('@') {
                return Ok(false);
            }
            let has_token = match any.given_or_none("native_token") {
                None => false,
                Some(token) if token.same(&own(any, "_UNSET")).await? => {
                    let ask = own(any, "_has_native_credential");
                    ask.call::<Truth>("", [platform_name]).await?.0
                }
                Some(token) => token.is_true().await?,
            };
            Ok(!has_token)
        }
    )
    .keeps(&["native_token"]),
    egress!(
        "authorize_relay_target",
        |any, platform_name: Value, chat_id: Value, thread_id: Value| async {
            may_send(any, &platform_name, &chat_id, &thread_id).await
        }
    )
    .keeps(&["native_token"]),
];

const SETTINGS: &str = "gateway.config:load_gateway_config";

fn own<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("{FILE}:{name}"))
}

/// A new set of Python.
fn set(mut items: Vec<String>) -> Set<String> {
    let mut known = HashSet::new();
    items.retain(|item| known.insert(item.clone()));
    Set {
        items,
        is_frozen: false,
    }
}

/// `str(value).strip().lower()`
fn small(value: &Value) -> String {
    strip(&str_of(value)).to_lowercase()
}

/// The numbers of these chats.
fn ids(chats: &[Value]) -> Vec<String> {
    let ids = chats.iter().filter_map(|chat| chat.get("id"));
    ids.filter(|id| is_true(id)).map(str_of).collect()
}

/// Whether the answer of the connector refuses the chat. It is not so when the answer is not sure.
pub(super) fn is_refused(result: &Value) -> bool {
    let is = |name| result.get(name).is_some_and(is_true);
    result.is_object()
        && !is("success")
        && !is("ambiguous")
        && (text_of(result.get("code")) == "egress_declined"
            || text_of(result.get("error"))
                .to_lowercase()
                .contains(REFUSED))
}

/// The words of the connector, without a change.
pub(super) fn why(result: &Value) -> String {
    let error = text_of(result.get("error"));
    if error.is_empty() {
        "relay egress declined".to_owned()
    } else {
        error
    }
}

async fn is_not_there(any: &Live<'_>, error: &HermesError) -> Step<bool> {
    let check = own(any, "_is_missing_gateway_relay");
    let is_missing: Truth = check.call("", [error]).await?;
    Ok(is_missing.0)
}

/// The chat apps that the relay adapter serves now. It is `None` without a relay adapter.
async fn behind_the_relay(any: &Live<'_>) -> Step<Option<Vec<String>>> {
    let class = any.other("gateway.config:Platform");
    let gateway = async {
        class.field::<Value>("__name__").await?;
        let gateway = any.other("gateway.run:_gateway_runner_ref");
        gateway.field::<Value>("__class__.__name__").await
    };
    match gateway.await {
        Err(error) if is_a(any, &error, &["builtins:ImportError"]).await? => {
            return if is_not_there(any, &error).await? {
                Ok(None)
            } else {
                Err(error)
            };
        }
        _ => {}
    }
    let gateway = any
        .other("gateway.run:_gateway_runner_ref")
        .make("", ())
        .await?;
    let Some(gateway) = gateway else {
        return Ok(None);
    };
    let Some(adapters) = gateway.child("adapters").await? else {
        return Ok(None);
    };
    if !adapters.is_true().await? {
        return Ok(None);
    }
    let name = Object::name("gateway.config:Platform.RELAY");
    let Some(relay) = adapters.make("get", [name]).await? else {
        return Ok(None);
    };
    let serves = relay.part("fronts_platform").await?;
    let apps: Vec<Value> = any.function("builtins:list", [&class]).await?;
    let answers = new("builtins:map", (serves, &class), json!({}));
    let answers: Vec<Truth> = any.function("builtins:list", [answers]).await?;
    let pairs = apps.iter().zip(answers);
    let behind = pairs.filter(|(app, answer)| answer.0 && !is_word(app, "relay"));
    let names = behind.map(|(app, _)| small(app.get("v").unwrap_or(app)));
    Ok(Some(names.collect()))
}

/// Whether this gateway has its own line to the chat app. Then nothing goes over the relay.
async fn is_connected(any: &Live<'_>, platform: &Value) -> Step<bool> {
    let gateway = any
        .other("gateway.run:_gateway_runner_ref")
        .make("", ())
        .await?;
    let Some(gateway) = gateway else {
        return Ok(false);
    };
    let name = any
        .other("gateway.config:Platform")
        .part_of("", [platform])
        .await?;
    let Some(adapters) = gateway.child("adapters").await? else {
        return Ok(false);
    };
    if !adapters.is_true().await? || adapters.make("get", [&name]).await?.is_none() {
        return Ok(false);
    }
    let settings = async {
        let settings = any.other(SETTINGS).part_of("", ()).await?;
        settings.make("platforms.get", [&name]).await
    };
    match except(settings.await)? {
        Ok(None) => Ok(true),
        Ok(Some(app)) => {
            let is_on = app.known_field::<Truth>("enabled").await?;
            Ok(is_on.is_none_or(|is_on| is_on.0))
        }
        Err(error) => {
            let app = str_of(platform);
            let why = format!(
                "native-adapter config lookup failed for {app}: {}",
                error.text()
            );
            Err(HermesError::new(UNKNOWN, why).because(&error))
        }
    }
}

/// Why the model may not send to this chat, or `None`. The topic is a part of the address: in Discord it is the place
/// where the message goes.
async fn may_send(
    any: &Live<'_>,
    platform: &Value,
    chat: &Value,
    topic: &Value,
) -> Step<Option<String>> {
    let app = str_of(platform);
    let is_ours = own(any, "relay_routed_platform").call::<Truth>("", [platform]);
    match is_ours.await {
        Ok(Truth(true)) => {}
        Ok(_) => return Ok(None),
        Err(error) if is_a(any, &error, &[UNKNOWN]).await? => {
            let why = error.text();
            tracing::warn!("relay routing unknown for {app} — refusing the send: {why}");
            return Ok(Some(format!(
                "Refusing to send to '{app}': relay routing could not be determined, so this destination could not \
                 be verified."
            )));
        }
        Err(error) => return Err(error),
    }
    let chat = strip(&text_of(Some(chat))).to_owned();
    if chat.is_empty() {
        return Ok(None);
    }
    let name = small(platform);
    let known: Set<String> = own(any, "attested_relay_targets").call("", [&name]).await?;
    let known = known.items;
    if known.contains(&chat) {
        let topic = strip(&text_of(Some(topic))).to_owned();
        if topic.is_empty() || topic == chat || known.contains(&format!("{chat}:{topic}")) {
            return Ok(None);
        }
        return Ok(Some(format!(
            "Refusing to send to relay target '{name}:{chat}:{topic}': the parent chat is attested but this gateway \
             has no record of the thread, and on this platform the thread IS the delivery destination."
        )));
    }
    let check = own(any, "_is_unresolved_handle");
    let is_name = check.call::<Truth>("", (&name, &chat, any.given_or_none("native_token")));
    if is_name.await?.0 {
        tracing::debug!(
            "relay target '{name}:{chat}' is an unresolved handle — deferring authorization to the connector's \
             egress floor"
        );
        return Ok(None);
    }
    Ok(Some(format!(
        "Refusing to send to unattested relay target '{name}:{chat}': this gateway has no record of that destination. \
         Use `hermes send --list` to see the targets it can reach."
    )))
}
