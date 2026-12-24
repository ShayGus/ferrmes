//! What a person set for the bot: its account, its addresses, and who may write to it.

use std::{collections::BTreeSet, sync::LazyLock};

use regex::Regex;
use serde_json::{Value, json};

use crate::gateway::{
    apps::kit::text_of,
    commands::step::{Step, except, log_error},
    python::{pattern, str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::{AnyText, Set, Truth, Tuple, is_true, members},
    },
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    plain!(
        "plugins.platforms.whatsapp_cloud.adapter:check_whatsapp_cloud_requirements",
        &[":AIOHTTP_AVAILABLE", ":HTTPX_AVAILABLE"],
        |call| is_true(&call.need::<Value>(":AIOHTTP_AVAILABLE")?)
            && is_true(&call.need::<Value>(":HTTPX_AVAILABLE")?)
    ),
    flow!(
        "plugins.platforms.whatsapp_cloud.adapter:_cloud_allow_all_opted_in",
        |call| async {
            let read = Live::name(
                call,
                "plugins.platforms.whatsapp_cloud.adapter:_get_wsecret",
            );
            let named = json!({"default": ""});
            let word: Value = read
                .call_named("", ["WHATSAPP_CLOUD_ALLOW_ALL_USERS"], named)
                .await?;
            let word = text_of(Some(&word)).to_lowercase();
            Ok(["true", "1", "yes"].contains(&strip(&word)))
        }
    ),
    plain!(
        "plugins.platforms.whatsapp_cloud.adapter:WhatsAppCloudAdapter._normalize_path",
        &[],
        |call, path: AnyText| {
            let path = strip(&path.0);
            if path.starts_with('/') {
                path.to_owned()
            } else {
                format!("/{path}")
            }
        }
    ),
    plain!(
        "plugins.platforms.whatsapp_cloud.adapter:WhatsAppCloudAdapter._graph_url",
        &[":GRAPH_API_BASE", "_api_version", "_phone_number_id"],
        |call, path: String| {
            let need = |name| call.need::<Value>(name).map(|value| str_of(&value));
            let path = path.strip_prefix('/').unwrap_or(&path);
            let (server, version) = (need(":GRAPH_API_BASE")?, need("_api_version")?);
            format!("{server}/{version}/{}/{path}", need("_phone_number_id")?)
        }
    ),
    plain!(
        "plugins.platforms.whatsapp_cloud.adapter:WhatsAppCloudAdapter._auth_headers",
        &["_access_token"],
        |call, json_body: Truth| {
            let key = str_of(&call.need::<Value>("_access_token")?);
            let mut headers = json!({"Authorization": format!("Bearer {key}")});
            if json_body.0 {
                headers["Content-Type"] = json!("application/json");
            }
            headers
        }
    ),
    plain!(
        "plugins.platforms.whatsapp_cloud.adapter:WhatsAppCloudAdapter._effective_reply_prefix",
        &["_reply_prefix"],
        |call| {
            let words: Option<String> = call.need("_reply_prefix")?;
            words.unwrap_or_default().replace("\\n", "\n")
        }
    ),
    plain!(
        "plugins.platforms.whatsapp_cloud.adapter:WhatsAppCloudAdapter._normalize_allow_id",
        &[],
        |call, entry: String| person(&entry)
    ),
    plain!(
        "plugins.platforms.whatsapp_cloud.adapter:WhatsAppCloudAdapter._normalize_allow_ids",
        &[],
        |call, ids: Value| {
            let names = names(&ids)?;
            let items: BTreeSet<_> = names.into_iter().map(person).collect();
            Set {
                items: Vec::from_iter(items),
                is_frozen: false,
            }
        }
    ),
    flow!(
        "plugins.platforms.whatsapp_cloud.adapter:WhatsAppCloudAdapter._entry_matches",
        |call, entries: Value, target: Value| async {
            let bot = Live::argument(call, "self");
            let name = str_of(&target);
            let name = strip(&name);
            let Some(known) = names(&entries) else {
                return Err(for_python());
            };
            let known: Vec<_> = known.into_iter().map(person).collect();
            let has = |name: &str| known.iter().any(|known| known == name);
            if ACCOUNT.is_match(name) {
                return Ok(json!(has(name) || has("*")));
            }
            if has(&person(name)) {
                return Ok(json!(true));
            }
            let ask = "gateway.platforms.whatsapp_common:WhatsAppBehaviorMixin._entry_matches";
            let known: Value = bot.function("builtins:set", [entries]).await?;
            bot.function(ask, (&bot, known, name)).await
        }
    ),
    plain!(
        "plugins.platforms.whatsapp_cloud.adapter:WhatsAppCloudAdapter._webhook_identity_matches",
        &["_phone_number_id", "_waba_id"],
        |call, entry_id: AnyText, metadata: Value| {
            let number = text_of(
                metadata
                    .as_object()
                    .and_then(|data| data.get("phone_number_id")),
            );
            let account: Value = call.need("_waba_id")?;
            call.need::<Value>("_phone_number_id")? == strip(&number)
                && (!is_true(&account) || account == strip(&entry_id.0))
        }
    ),
    flow!(
        "plugins.platforms.whatsapp_cloud.adapter:WhatsAppCloudAdapter._allow_all_env_names",
        |call| async {
            let bot = Live::argument(call, "self");
            let ask =
                "gateway.platforms.whatsapp_common:WhatsAppBehaviorMixin._allow_all_env_names";
            let names: Tuple<Vec<String>> = bot.function(ask, [&bot]).await?;
            let mut items = names.items;
            items.push("WHATSAPP_CLOUD_ALLOW_ALL_USERS".to_owned());
            Ok(Tuple { items })
        }
    ),
    flow!(
        "plugins.platforms.whatsapp_cloud.adapter:WhatsAppCloudAdapter.connect",
        |call| async { connect(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.whatsapp_cloud.adapter:WhatsAppCloudAdapter.disconnect",
        |call| async { disconnect(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.whatsapp_cloud.adapter:_is_connected",
        |call| async {
            let names = ["phone_number_id", "access_token"];
            if let Some(config) = Live::optional(call, "config")
                && let Some(extra) = config.child("extra").await?
                && extra.is_true().await?
                && is_true(&extra.call("get", [names[0]]).await?)
                && is_true(&extra.call("get", [names[1]]).await?)
            {
                return Ok(true);
            }
            let read = Live::name(call, "hermes_cli.gateway:get_env_value");
            for name in [
                "WHATSAPP_CLOUD_PHONE_NUMBER_ID",
                "WHATSAPP_CLOUD_ACCESS_TOKEN",
            ] {
                let value: Value = read.call("", [name]).await?;
                if strip(&text_of(Some(&value))).is_empty() {
                    return Ok(false);
                }
            }
            Ok(true)
        }
    ),
];

/// The digits of a phone number with the signs that people write between them.
static PHONE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\+?[\d\s().\-]+$"));
static DIGIT: LazyLock<Regex> = LazyLock::new(|| pattern(r"\d"));
static NUMBER: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[1-9][0-9]{5,14}$"));
/// The name of a person for this company. Its letters are a part of the name.
static ACCOUNT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Z]{2}\.[A-Za-z0-9]{1,128}$"));

/// The texts in a set, a list or a tuple.
fn names(entries: &Value) -> Option<Vec<&str>> {
    if !is_true(entries) {
        return Some(Vec::new());
    }
    members(entries)?.iter().map(Value::as_str).collect()
}

/// A phone number loses all signs that are no digits. All other names stay as they are.
fn person(name: &str) -> String {
    let bare = strip(name.split('@').next().unwrap_or_default());
    if PHONE.is_match(bare) {
        let digits: String = DIGIT.find_iter(bare).map(|digit| digit.as_str()).collect();
        if NUMBER.is_match(&digits) {
            return digits;
        }
    }
    let name = if ACCOUNT.is_match(bare) {
        bare
    } else {
        strip(name)
    };
    name.to_owned()
}

const PAGES: &str = "plugins.platforms.whatsapp_cloud.adapter:web";

/// Starts the server that gets the messages from Meta.
async fn connect(bot: &Live<'_>) -> Step<bool> {
    let refuse = async |code: &str, why: &str| {
        let named = json!({"retryable": false});
        bot.call_named::<Value>("_set_fatal_error", (code, why), named)
            .await
    };
    let check = "plugins.platforms.whatsapp_cloud.adapter:check_whatsapp_cloud_requirements";
    if !bot.function::<Truth>(check, ()).await?.0 {
        let why = "aiohttp and httpx are required for whatsapp_cloud — reinstall hermes-agent.";
        refuse("whatsapp_cloud_deps_missing", why).await?;
        return Ok(false);
    }
    let field = async |name: &str| bot.field::<Value>(name).await;
    let number = field("_phone_number_id").await?;
    if !is_true(&number) || !is_true(&field("_access_token").await?) {
        let why = "WHATSAPP_CLOUD_PHONE_NUMBER_ID and WHATSAPP_CLOUD_ACCESS_TOKEN are required.";
        refuse("whatsapp_cloud_unconfigured", why).await?;
        return Ok(false);
    }
    let limits = "gateway.platforms._http_client_limits:platform_httpx_limits";
    let limits = bot.other(limits).part_of("", ()).await?;
    let client = bot.other("plugins.platforms.whatsapp_cloud.adapter:httpx.AsyncClient");
    let named = json!({"timeout": 30.0, "limits": limits});
    let client = client.make_named("", (), named).await?;
    bot.set("_http_client", client).await?;
    let most = "plugins.platforms.whatsapp_cloud.adapter:WEBHOOK_MAX_BODY_BYTES";
    let most: u64 = bot.other(most).field("").await?;
    let named = json!({"client_max_size": most});
    let app = bot
        .other(PAGES)
        .part_of_named("Application", (), named)
        .await?;
    for (add, path, answer) in [
        ("add_get", "_health_path", "_handle_health"),
        ("add_get", "_webhook_path", "_handle_verify"),
        ("add_post", "_webhook_path", "_handle_webhook"),
    ] {
        let answer = bot.part(answer).await?;
        app.make(&format!("router.{add}"), (field(path).await?, answer))
            .await?;
    }
    // A second profile can use the server of the first one.
    let (host, port) = (field("_webhook_host").await?, field("_webhook_port").await?);
    let path = field("_webhook_path").await?;
    let listen = bot.other("gateway.platforms.shared_ingress:bind_listener");
    let server = listen.make("", (bot, app, &host, &port, &path)).await?;
    let is_own = server.is_some();
    bot.set("_runner", server).await?;
    bot.call::<Value>("_mark_connected", ()).await?;
    if is_own {
        tracing::info!(
            "[whatsapp_cloud] Listening on {}:{}{} (Graph {}, phone_id={})",
            str_of(&host),
            str_of(&port),
            str_of(&path),
            str_of(&field("_api_version").await?),
            str_of(&number),
        );
    }
    if !is_true(&field("_verify_token").await?) {
        tracing::warn!(
            "[whatsapp_cloud] WHATSAPP_CLOUD_VERIFY_TOKEN is not set — the GET subscription handshake will fail until \
             it is."
        );
    }
    if !is_true(&field("_app_secret").await?) {
        tracing::warn!(
            "[whatsapp_cloud] WHATSAPP_CLOUD_APP_SECRET is not set — incoming webhook POSTs will be refused with 503. \
             Set the app secret to enable inbound message delivery."
        );
    }
    bot.call::<Value>("_wire_plugin_handlers", [Value::Null])
        .await?;
    Ok(true)
}

async fn disconnect(bot: &Live<'_>) -> Step<()> {
    for (field, close, what) in [
        ("_runner", "cleanup", "webhook server cleanup"),
        ("_http_client", "aclose", "http client close"),
    ] {
        let Some(part) = bot.child(field).await? else {
            continue;
        };
        if let Err(error) = except(part.call::<Value>(close, ()).await)? {
            let line = format!("[whatsapp_cloud] {what} failed");
            log_error(bot, super::MODULE, "error", &line, &error).await?;
        }
        bot.set(field, Value::Null).await?;
    }
    bot.call::<Value>("_mark_disconnected", ()).await.map(drop)
}
