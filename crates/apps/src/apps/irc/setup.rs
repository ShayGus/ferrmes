//! The settings of the app, and what Hermes must know about IRC.

use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value, json};

use super::HERE;
use crate::{
    apps::kit::{Fields, Settings, constructor, new, platform, registers, set_of},
    commands::step::{Step, except},
    python::{str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{Bytes, Truth, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    plain!("plugins.platforms.irc.adapter:_ms_id", &[], || {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        now.unwrap_or_default().as_millis().to_string()
    }),
    plain!(
        "plugins.platforms.irc.adapter:_encode_line",
        &[],
        |call, line: String| Bytes(format!("{line}\r\n").into_bytes())
    ),
    flow!(
        "plugins.platforms.irc.adapter:_env_or_extra",
        |call, extra: Map<String, Value>, env: String, key: String, default: Value| async {
            let near = Live::name(call, READ);
            let read = READ;
            Settings { near, read, extra }
                .get(&env, &key, default)
                .await
        }
    ),
    flow!(
        "plugins.platforms.irc.adapter:_server_channel",
        |call| async {
            let settings = Settings::of(&Live::argument(call, "config"), READ).await?;
            Ok(Tuple {
                items: (
                    settings.get("IRC_SERVER", "server", "").await?,
                    settings.get("IRC_CHANNEL", "channel", "").await?,
                ),
            })
        }
    ),
    flow!(
        "plugins.platforms.irc.adapter:_ssl_ctx",
        |call, use_tls: Truth| async {
            if !use_tls.0 {
                return Ok(None);
            }
            let make = Live::name(call, "ssl:create_default_context");
            make.part_of("", ()).await.map(Some)
        }
    ),
    constructor!(
        "plugins.platforms.irc.adapter:IRCAdapter.__init__",
        platform("irc"),
        |me| fields(me)
    ),
    plain!("plugins.platforms.irc.adapter:IRCAdapter.name", &[], || {
        "IRC"
    }),
    flow!(
        "plugins.platforms.irc.adapter:check_requirements",
        |call| async {
            let read = Live::name(call, READ);
            for name in ["IRC_SERVER", "IRC_CHANNEL"] {
                let value: Value = read.call("", (name, "")).await?;
                if !is_true(&value) {
                    return Ok(false);
                }
            }
            Ok(true)
        }
    ),
    flow!(
        "plugins.platforms.irc.adapter:validate_config",
        |call| async {
            let config = Live::argument(call, "config");
            let read = format!("{HERE}_server_channel");
            let place: Tuple<Vec<Value>> = config.function(&read, [&config]).await?;
            Ok(place.items.iter().all(is_true))
        }
    ),
    flow!("plugins.platforms.irc.adapter:is_connected", |call| async {
        let config = Live::argument(call, "config");
        let check = format!("{HERE}validate_config");
        config.function::<Value>(&check, [&config]).await
    }),
    flow!(
        "plugins.platforms.irc.adapter:_env_enablement",
        |call| async { known(&Live::name(call, READ)).await }
    ),
    registers!("plugins.platforms.irc.adapter", &[], |own| {
        "name": "irc",
        "dashboard_description": "Relay messages between an IRC channel (or DMs) and Hermes.",
        "docs_url": "https://hermes-agent.nousresearch.com/docs/user-guide/messaging/irc",
        "label": "IRC",
        "adapter_factory": own("IRCAdapter"),
        "check_fn": own("check_requirements"),
        "validate_config": own("validate_config"),
        "is_connected": own("is_connected"),
        "required_env": ["IRC_SERVER", "IRC_CHANNEL", "IRC_NICKNAME"],
        "install_hint": "No extra packages needed (stdlib only)",
        "setup_fn": own("interactive_setup"),
        "env_enablement_fn": own("_env_enablement"),
        "cron_deliver_env_var": "IRC_HOME_CHANNEL",
        "standalone_sender_fn": own("_standalone_send"),
        "allowed_users_env": "IRC_ALLOWED_USERS",
        "allow_all_env": "IRC_ALLOW_ALL_USERS",
        "max_message_length": 450,
        "emoji": "💬",
        "pii_safe": false,
        "allow_update_command": true,
        "platform_hint": "You are chatting via IRC. IRC does not support markdown formatting — use plain text only. \
             Messages are limited to ~450 characters per line (long messages are automatically split). In channels, \
             users address you by prefixing your nick. Keep responses concise and conversational.",
    }),
];

/// Reads a variable of the profile that this bot belongs to.
const READ: &str = "plugins.platforms.irc.adapter:_get_scoped_secret";
/// How Hermes writes a yes in a variable.
const YES: [&str; 3] = ["1", "true", "yes"];

fn is_yes(word: &str) -> bool {
    YES.contains(&word.to_lowercase().as_str())
}

async fn fields(me: &Live<'_>) -> Step<Fields> {
    let settings = Settings::of(&me.given("config"), READ).await?;
    let mut all = Fields::default();
    for (field, variable, usual) in [
        ("server", "IRC_SERVER", ""),
        ("nickname", "IRC_NICKNAME", "hermes-bot"),
        ("channel", "IRC_CHANNEL", ""),
        ("server_password", "IRC_SERVER_PASSWORD", ""),
        ("nickserv_password", "IRC_NICKSERV_PASSWORD", ""),
    ] {
        let value = settings.get(variable, field, usual).await?;
        if field == "nickname" {
            all.set("_current_nick", value.clone());
        }
        all.set(field, value);
    }
    let port = settings.get("IRC_PORT", "port", 6697).await?;
    let port: Value = me
        .function(&format!("{HERE}coerce_port"), (port, 6697))
        .await?;
    all.set("port", port);
    let word = settings.variable("IRC_USE_TLS").await?;
    let own = |name: &str, usual: Value| settings.extra.get(name).cloned().unwrap_or(usual);
    let is_secret = match word.as_str().filter(|word| !word.is_empty()) {
        Some(word) => is_yes(word).into(),
        None => own("use_tls", true.into()),
    };
    all.set("use_tls", is_secret);
    // A name in capital letters is the same person.
    let people = own("allowed_users", json!([]));
    let names = people.as_array().into_iter().flatten();
    let names = names.filter_map(|name| Some(name.as_str()?.to_lowercase().into()));
    all.set("_allowed_users_lower", set_of(names));
    all.set("allowed_users", people);
    let mut most = own("max_message_length", Value::Null);
    if most.is_null() {
        let apps = me.other("gateway.platform_registry:platform_registry");
        let work = async {
            let entry = apps.part_of("get", ["irc"]).await?;
            entry.field("max_message_length").await
        };
        most = except(work.await)?.unwrap_or_default();
    }
    if !is_true(&most) {
        most = 450.into();
    }
    let most: Value = me.function("builtins:int", [most]).await?;
    all.set("max_message_length", most);
    all.all(["_reader", "_writer", "_recv_task"], &Value::Null);
    all.set("_registered", false);
    all.set("_registration_event", new("asyncio:Event"));
    Ok(all)
}

/// The settings that are only in the environment. The bot writes to its channel when there is no other place.
async fn known(read: &Live<'_>) -> Step<Value> {
    let mut place = [String::new(), String::new()];
    for (value, name) in place.iter_mut().zip(["IRC_SERVER", "IRC_CHANNEL"]) {
        let found: Value = read.call("", (name, "")).await?;
        *value = strip(&str_of(&found)).to_owned();
    }
    let [server, channel] = place;
    if server.is_empty() || channel.is_empty() {
        return Ok(Value::Null);
    }
    let row = |variable: &str, key: &str, cast: Value| Tuple {
        items: (variable.to_owned(), key.to_owned(), cast),
    };
    let rows = Tuple {
        items: (
            row("IRC_PORT", "port", json!(read.other("builtins:int"))),
            row("IRC_NICKNAME", "nickname", Value::Null),
            row("IRC_USE_TLS", "use_tls", Value::Null),
            row("IRC_SERVER_PASSWORD", "server_password", Value::Null),
            row("IRC_NICKSERV_PASSWORD", "nickserv_password", Value::Null),
        ),
    };
    let named = json!({"home_env": "IRC_HOME_CHANNEL", "home_default": channel});
    let seed = read.other(&format!("{HERE}_seed_extra_from_env"));
    let seed: Map<String, Value> = seed.call_named("", [rows], named).await?;
    let mut all = Map::from_iter([
        ("server".to_owned(), server.into()),
        ("channel".to_owned(), channel.into()),
    ]);
    all.extend(seed);
    if let Some(word) = all.get("use_tls").and_then(Value::as_str) {
        let is_secret = is_yes(word);
        all.insert("use_tls".to_owned(), is_secret.into());
    }
    Ok(all.into())
}
