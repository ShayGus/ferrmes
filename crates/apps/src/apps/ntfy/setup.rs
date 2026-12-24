//! The settings of the app, its key, and what Hermes must know about ntfy.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Map, Value, json};

use super::{HERE, SERVER};
use crate::{
    apps::{
        kit::{Fields, constructor, extra_of, platform, registers},
        text::text_of,
    },
    commands::step::{Step, new},
    python::{str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{Truth, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    plain!(
        "plugins.platforms.ntfy.adapter:_build_auth_header",
        &[],
        |call, token: Option<String>| {
            let token = token.unwrap_or_default();
            login(strip(&token))
        }
    ),
    flow!(
        "plugins.platforms.ntfy.adapter:_publish_headers",
        |call, markdown: Truth, auth_first: Truth| async {
            let make = Live::name(call, "plugins.platforms.ntfy.adapter:_build_auth_header");
            let key: Map<String, Value> = make.call("", [Live::argument(call, "token")]).await?;
            let mut first = key;
            let mut last = Map::from_iter([
                (
                    "Content-Type".to_owned(),
                    "text/plain; charset=utf-8".into(),
                ),
                ("X-Tags".to_owned(), super::OWN.into()),
            ]);
            if !auth_first.0 {
                std::mem::swap(&mut first, &mut last);
            }
            first.extend(last);
            if markdown.0 {
                first.insert("X-Markdown".to_owned(), "true".into());
            }
            Ok(first)
        }
    ),
    flow!(
        "plugins.platforms.ntfy.adapter:check_requirements",
        |call| async {
            let read = Live::name(call, READ);
            let topic: Value = read.call("", ("NTFY_TOPIC", "")).await?;
            Ok(!strip(&text_of(Some(&topic))).is_empty())
        }
    ),
    flow!(
        "plugins.platforms.ntfy.adapter:validate_config",
        |call| async {
            let config = Live::argument(call, "config");
            let extra = extra_of(&config).await?;
            let topic = setting(&config, &extra, "topic", "NTFY_TOPIC").await?;
            Ok(is_true(&topic))
        }
    ),
    flow!(
        "plugins.platforms.ntfy.adapter:is_connected",
        |call| async {
            let config = Live::argument(call, "config");
            let topic: Value = config.function(READ, ["NTFY_TOPIC"]).await?;
            Ok(is_true(&topic) || extra_of(&config).await?.get("topic").is_some_and(is_true))
        }
    ),
    constructor!(
        "plugins.platforms.ntfy.adapter:NtfyAdapter.__init__",
        platform("ntfy"),
        |me| fields(me)
    ),
    flow!(
        "plugins.platforms.ntfy.adapter:NtfyAdapter._auth_headers",
        |call| async {
            let me = Live::argument(call, "self");
            let make = me.other(&format!("{HERE}_build_auth_header"));
            make.call::<Value>("", [me.given("self._token")]).await
        }
    ),
    flow!(
        "plugins.platforms.ntfy.adapter:_env_enablement",
        |call| async { known(&Live::name(call, READ)).await }
    ),
    registers!("plugins.platforms.ntfy.adapter", &[], |own| {
        "target_ref_syntax_fn": own("parse_nonempty"),
        "name": "ntfy",
        "label": "ntfy",
        "adapter_factory": own("NtfyAdapter"),
        "dashboard_description": "Chat with Hermes over ntfy push topics (ntfy.sh or self-hosted).",
        "docs_url": "https://hermes-agent.nousresearch.com/docs/user-guide/messaging/ntfy",
        "check_fn": own("check_requirements"),
        "validate_config": own("validate_config"),
        "is_connected": own("is_connected"),
        "required_env": ["NTFY_TOPIC"],
        "install_hint": "pip install httpx   # already a Hermes dependency",
        "env_enablement_fn": own("_env_enablement"),
        "cron_deliver_env_var": "NTFY_HOME_CHANNEL",
        "standalone_sender_fn": own("_standalone_send"),
        "allowed_users_env": "NTFY_ALLOWED_USERS",
        "allow_all_env": "NTFY_ALLOW_ALL_USERS",
        "max_message_length": super::MOST,
        "emoji": "🔔",
        "pii_safe": true,
        "allow_update_command": true,
        "platform_hint": "You are communicating via ntfy push notifications. Use plain text by default — ntfy \
             supports optional markdown (set markdown: true in config or NTFY_MARKDOWN=true). Keep responses \
             concise; ntfy is a push notification service with a 4096-character per-message limit.",
    }),
];

/// Reads a variable of the profile that this bot belongs to.
const READ: &str = "plugins.platforms.ntfy.adapter:_get_scoped_secret";

/// The header with the key. A key with a colon is a name and a password.
fn login(token: &str) -> Value {
    match token {
        "" => json!({}),
        token if token.contains(':') => {
            json!({"Authorization": format!("Basic {}", STANDARD.encode(token))})
        }
        token => json!({"Authorization": format!("Bearer {token}")}),
    }
}

/// A setting from the environment of the profile, or from its file.
async fn setting(
    any: &Live<'_>,
    extra: &Map<String, Value>,
    key: &str,
    variable: &str,
) -> Step<Value> {
    let read = format!("{HERE}_extra_or_secret");
    any.function(&read, (extra, key, variable)).await
}

async fn fields(me: &Live<'_>) -> Step<Fields> {
    let extra = extra_of(&me.given("config")).await?;
    let mut all = Fields::default();
    let server: Value = me.function(&format!("{HERE}_server_url"), [&extra]).await?;
    all.set("_server", server);
    let topic = setting(me, &extra, "topic", "NTFY_TOPIC").await?;
    let other = setting(me, &extra, "publish_topic", "NTFY_PUBLISH_TOPIC").await?;
    let other = Some(other).filter(is_true);
    all.set("_publish_topic", other.unwrap_or_else(|| topic.clone()));
    all.set("_topic", topic);
    all.set("_token", setting(me, &extra, "token", "NTFY_TOKEN").await?);
    all.all(["_stream_task", "_http_client"], &Value::Null);
    let seen = json!({"max_size": 1000, "ttl_seconds": 300});
    let seen = new(&format!("{HERE}MessageDeduplicator"), (), seen);
    all.set("_dedup", seen);
    Ok(all)
}

/// The settings that are only in the environment. The bot writes to its topic when there is no other place.
async fn known(read: &Live<'_>) -> Step<Value> {
    let topic: Value = read.call("", ("NTFY_TOPIC", "")).await?;
    let topic = strip(&str_of(&topic)).to_owned();
    if topic.is_empty() {
        return Ok(Value::Null);
    }
    let rows = Tuple {
        items: [
            ("NTFY_SERVER_URL", "server"),
            ("NTFY_PUBLISH_TOPIC", "publish_topic"),
            ("NTFY_TOKEN", "token"),
            ("NTFY_MARKDOWN", "markdown"),
        ]
        .map(|(variable, key)| Tuple {
            items: (variable, key, Value::Null),
        }),
    };
    let named = json!({"home_env": "NTFY_HOME_CHANNEL", "home_default": topic});
    let seed = read.other(&format!("{HERE}_seed_extra_from_env"));
    let seed: Map<String, Value> = seed.call_named("", [rows], named).await?;
    let server = seed.get("server").and_then(Value::as_str);
    let server = server.map_or(SERVER, |server| server.trim_end_matches('/'));
    let mut all = json!({"topic": topic, "server": server});
    for (key, value) in &seed {
        all[key] = match key.as_str() {
            "server" => continue,
            "markdown" => {
                let word = str_of(value).to_lowercase();
                ["1", "true", "yes"].contains(&word.as_str()).into()
            }
            _ => value.clone(),
        };
    }
    Ok(all)
}
