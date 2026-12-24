//! The settings of the app, the start and the end of the bot, and what Hermes must know about LINE.

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::HERE;
use crate::{
    apps::{
        kit::{Fields, Settings, constructor, new, platform, registers, set_of},
        text::text_of,
    },
    commands::step::{self, Step, except, is_a},
    python::{str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Object, Set, Truth, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    constructor!(
        "plugins.platforms.line.adapter:LineAdapter.__init__",
        platform("line"),
        |call| fields(Live::argument(call, "self"))
    ),
    flow!(
        "plugins.platforms.line.adapter:_truthy_env",
        |call, name: String, default: Value| async {
            let read = Live::name(call, READ);
            let value: Value = read.call("", [name]).await?;
            if value.is_null() {
                return Ok(default);
            }
            let word = str_of(&value);
            Ok(json!(
                ["1", "true", "yes", "on"].contains(&strip(&word).to_lowercase().as_str())
            ))
        }
    ),
    flow!(
        "plugins.platforms.line.adapter:_credentials",
        |call| async {
            let [token, secret] = keys(&Live::argument(call, "config")).await?;
            Ok(Tuple {
                items: (token, secret),
            })
        }
    ),
    flow!(
        "plugins.platforms.line.adapter:_coerce",
        |call, value: Value, default: Value| async {
            let cast = Live::argument(call, "cast");
            match except(cast.make("", [value]).await)? {
                Ok(value) => Ok(json!(value)),
                Err(error) if is_a(&cast, &error, NO_NUMBER).await? => Ok(default),
                Err(error) => Err(error),
            }
        }
    ),
    flow!(
        "plugins.platforms.line.adapter:LineAdapter._fail",
        |call, code: Value, detail: Value, retryable: Value| async {
            let me = Live::argument(call, "self");
            let named = json!({"retryable": retryable});
            me.call_named::<Value>("_set_fatal_error", (code, detail), named)
                .await?;
            Ok(false)
        }
    ),
    flow!(
        "plugins.platforms.line.adapter:LineAdapter.connect",
        |call| async { connect(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.line.adapter:LineAdapter.disconnect",
        |call| async { disconnect(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.line.adapter:LineAdapter._handle_health",
        |call| async {
            let answer = Live::name(call, "aiohttp.web:json_response");
            let state = json!({"status": "ok", "platform": "line"});
            answer.part_of("", [state]).await
        }
    ),
    flow!(
        "plugins.platforms.line.adapter:_unlink_quietly",
        |call, path: Value| async {
            let remove = Live::name(call, "plugins.platforms.line.adapter:os.unlink");
            match except(remove.call::<Value>("", [path]).await)? {
                Err(error) if !is_a(&remove, &error, &["builtins:OSError"]).await? => Err(error),
                _ => Ok(()),
            }
        }
    ),
    flow!(
        "plugins.platforms.line.adapter:_env_credentials_present",
        |call| async { has_keys(&Live::name(call, READ)).await }
    ),
    flow!(
        "plugins.platforms.line.adapter:check_requirements",
        |call| async {
            let check = Live::name(call, HAS_KEYS);
            Ok(check.call::<Truth>("", ()).await?.0)
        }
    ),
    flow!(
        "plugins.platforms.line.adapter:validate_config",
        |call| async {
            let config = Live::argument(call, "config");
            let read = format!("{HERE}_credentials");
            let keys: Tuple<Vec<Value>> = config.function(&read, [&config]).await?;
            Ok(keys.items.iter().all(is_true))
        }
    ),
    flow!(
        "plugins.platforms.line.adapter:is_connected",
        |call| async {
            let config = Live::argument(call, "config");
            let check = format!("{HERE}validate_config");
            config.function::<Value>(&check, [&config]).await
        }
    ),
    flow!(
        "plugins.platforms.line.adapter:_env_enablement",
        |call| async {
            let any = Live::name(call, HAS_KEYS);
            if !any.call::<Truth>("", ()).await?.0 {
                return Ok(None);
            }
            let rows = any.other(&format!("{HERE}_ENV_SEED_KEYS"));
            let named = json!({"home_env": "LINE_HOME_CHANNEL"});
            let seed = any.other(&format!("{HERE}_seed_extra_from_env"));
            seed.make_named("", [rows], named).await
        }
    ),
    registers!("plugins.platforms.line.adapter", &[], |own| {
        "name": "line",
        "label": "LINE",
        "adapter_factory": own("LineAdapter"),
        "check_fn": own("check_requirements"),
        "dashboard_description": "Use Hermes from LINE via the LINE Messaging API webhook.",
        "docs_url": "https://hermes-agent.nousresearch.com/docs/user-guide/messaging/line",
        "validate_config": own("validate_config"),
        "is_connected": own("is_connected"),
        "required_env": ["LINE_CHANNEL_ACCESS_TOKEN", "LINE_CHANNEL_SECRET"],
        "install_hint": "pip install aiohttp",
        "setup_fn": own("interactive_setup"),
        "env_enablement_fn": own("_env_enablement"),
        "cron_deliver_env_var": "LINE_HOME_CHANNEL",
        "standalone_sender_fn": own("_standalone_send"),
        "allowed_users_env": "LINE_ALLOWED_USERS",
        "allow_all_env": "LINE_ALLOW_ALL_USERS",
        "max_message_length": own("LINE_SAFE_BUBBLE_CHARS"),
        "emoji": "💚",
        "pii_safe": false,
        "allow_update_command": true,
        "platform_hint": "You are chatting via LINE Messaging API. LINE does NOT render Markdown — text bubbles show ** \
             and # literally. Bare URLs are auto-linked, but \\[label\\](url) syntax is not. Each text bubble is \
             capped at 5000 characters and at most 5 bubbles are sent per reply, so keep responses concise. \
             Image/audio/video sending requires LINE_PUBLIC_URL configured to a publicly reachable HTTPS host. Slow \
             responses surface a 'Get answer' button the user taps to fetch the reply via a fresh free token.",
    }),
];

/// Reads a variable of the profile that this bot belongs to.
const READ: &str = "plugins.platforms.line.adapter:_get_scoped_secret";
const HAS_KEYS: &str = "plugins.platforms.line.adapter:_env_credentials_present";
const NO_NUMBER: &[&str] = &["builtins:TypeError", "builtins:ValueError"];
/// The names of the token and of the secret of the channel.
const KEYS: [(&str, &str); 2] = [
    ("LINE_CHANNEL_ACCESS_TOKEN", "channel_access_token"),
    ("LINE_CHANNEL_SECRET", "channel_secret"),
];
/// The most bytes in a call of LINE.
const MOST_BYTES: u64 = 1_048_576;
/// How long another computer can load a file of the bot. LINE keeps the address for a long time.
const FILE_SECONDS: u64 = 1800;

/// The token and the secret of the channel. A value that is no text, such as `true`, counts as no value: its text would
/// be a secret that others can guess.
async fn keys(config: &Live<'_>) -> Step<[String; 2]> {
    let settings = Settings::of(config, READ).await?;
    let mut found = [String::new(), String::new()];
    for (found, (variable, key)) in found.iter_mut().zip(KEYS) {
        let value = settings.get(variable, key, Value::Null).await?;
        *found = strip(value.as_str().unwrap_or_default()).to_owned();
    }
    Ok(found)
}

async fn has_keys(read: &Live<'_>) -> Step<bool> {
    for (variable, _) in KEYS {
        let value: Value = read.call("", [variable]).await?;
        if strip(&text_of(Some(&value))).is_empty() {
            return Ok(false);
        }
    }
    Ok(true)
}

async fn fields(me: Live<'_>) -> Step<Fields> {
    let config = me.given("config");
    let settings = Settings::of(&config, READ).await?;
    let mut all = Fields::default();
    let read = format!("{HERE}_credentials");
    let Tuple {
        items: (token, secret),
    }: Tuple<(Value, Value)> = me.function(&read, [&config]).await?;
    all.set("channel_access_token", token);
    all.set("channel_secret", secret);
    // No address means all addresses of the computer.
    let host = settings.get("LINE_HOST", "host", Value::Null).await?;
    all.set("webhook_host", Some(host).filter(is_true));
    let number = async |cast: &str, value: Value, usual: Value| {
        let args = (Object::name(cast), value, usual);
        me.function::<Value>(&format!("{HERE}_coerce"), args).await
    };
    let port = settings.get("LINE_PORT", "port", 8646).await?;
    all.set(
        "webhook_port",
        number("builtins:int", port, json!(8646)).await?,
    );
    let path = settings.extra.get("webhook_path").cloned();
    all.set(
        "webhook_path",
        path.unwrap_or_else(|| "/line/webhook".into()),
    );
    let public = settings.get("LINE_PUBLIC_URL", "public_url", "").await?;
    all.set(
        "public_base_url",
        text_of(Some(&public)).trim_end_matches('/'),
    );

    let is_open = settings.extra.get("allow_all_users").is_some_and(is_true);
    let args = ("LINE_ALLOW_ALL_USERS", is_open);
    let is_open: Value = me.function(&format!("{HERE}_truthy_env"), args).await?;
    all.set("allow_all", is_open);
    for (field, variable) in [
        ("allowed_users", "LINE_ALLOWED_USERS"),
        ("allowed_groups", "LINE_ALLOWED_GROUPS"),
        ("allowed_rooms", "LINE_ALLOWED_ROOMS"),
    ] {
        let list: Value = me.function(READ, (variable, "")).await?;
        let list: Set<Value> = me.function(&format!("{HERE}_csv_set"), [list]).await?;
        let own = settings.extra.get(field).cloned();
        let own = own.unwrap_or_else(|| json!([]));
        let own: Vec<Value> = me.function("builtins:list", [own]).await?;
        all.set(field, set_of(list.items.into_iter().chain(own)));
    }

    let wait = ("LINE_SLOW_RESPONSE_THRESHOLD", "slow_response_threshold");
    let wait = settings.get(wait.0, wait.1, 45.0).await?;
    all.set(
        "slow_response_threshold",
        number("builtins:float", wait, json!(45.0)).await?,
    );
    for (field, variable, usual) in [
        ("pending_text", "LINE_PENDING_TEXT", "still_thinking"),
        ("button_label", "LINE_BUTTON_LABEL", "button_label"),
        ("delivered_text", "LINE_DELIVERED_TEXT", "delivered"),
        ("interrupted_text", "LINE_INTERRUPTED_TEXT", "interrupted"),
        ("expired_text", "LINE_EXPIRED_TEXT", "expired"),
    ] {
        let usual = format!("platform.line.pending.{usual}");
        let usual: Value = me.function(&format!("{HERE}t"), [usual]).await?;
        all.set(field, settings.get(variable, field, usual).await?);
    }

    let none = ["_client", "_app", "_runner", "_site", "_bot_user_id"];
    all.all(none, &Value::Null);
    all.all(
        ["_reply_tokens", "_media_tokens", "_pending_buttons"],
        &json!({}),
    );
    all.set("_cache", new("plugins.platforms.line.adapter:RequestCache"));
    // LINE sends an event again for up to a day, so only the number of the kept events has a limit.
    let forever = step::new("builtins:float", ["inf"], json!({}));
    let named = json!({"max_size": 1000, "ttl_seconds": forever});
    let known = step::new(&format!("{HERE}MessageDeduplicator"), (), named);
    all.set("_dedup", known);
    all.set("_media_temp_paths", set_of([]));
    all.set("_media_ttl", FILE_SECONDS);
    Ok(all)
}

async fn fail(me: &Live<'_>, code: &str, detail: &str, can_retry: bool) -> Step<bool> {
    let named = json!({"retryable": can_retry});
    let answer: Truth = me.call_named("_fail", (code, detail), named).await?;
    Ok(answer.0)
}

/// Starts the web server that gets the events of LINE.
async fn connect(me: &Live<'_>) -> Step<bool> {
    let field = async |name: &str| me.field::<Value>(name).await;
    let token = field("channel_access_token").await?;
    if !is_true(&token) || !is_true(&field("channel_secret").await?) {
        let why = "LINE_CHANNEL_ACCESS_TOKEN and LINE_CHANNEL_SECRET must be set";
        return fail(me, "config_missing", why, false).await;
    }
    // Two profiles must not use the same channel. The lock has a hash, so the token is never on the disk.
    let hash = base16ct::lower::encode_string(&Sha256::digest(str_of(&token))[..8]);
    let lock = ("line", hash, "LINE channel");
    if !me.call::<Truth>("_acquire_platform_lock", lock).await?.0 {
        return Ok(false);
    }
    let client = me.other(&format!("{HERE}_LineClient"));
    let client = client.part_of("", [token]).await?;
    me.set("_client", &client).await?;
    let own = match except(client.call::<Value>("get_bot_user_id", ()).await)? {
        Ok(own) => own,
        Err(error) => {
            tracing::debug!("LINE: get_bot_user_id failed: {}", error.text());
            Value::Null
        }
    };
    me.set("_bot_user_id", own).await?;

    let app = me.other("aiohttp.web:Application");
    let app = app
        .part_of_named("", (), json!({"client_max_size": MOST_BYTES}))
        .await?;
    me.set("_app", &app).await?;
    let path = field("webhook_path").await?;
    for (add, path, answer) in [
        ("add_post", path.clone(), "_handle_webhook"),
        (
            "add_get",
            format!("{}/health", str_of(&path)).into(),
            "_handle_health",
        ),
        (
            "add_get",
            "/line/media/{token}/{filename}".into(),
            "_handle_media",
        ),
    ] {
        let answer = me.part(answer).await?;
        app.make(&format!("router.{add}"), (path, answer)).await?;
    }
    // The server takes no new address after its start.
    me.call::<Value>("_wire_plugin_handlers", [&app]).await?;
    let (host, port) = (field("webhook_host").await?, field("webhook_port").await?);
    let listen = me.other("gateway.platforms.shared_ingress:bind_listener");
    // On macOS two servers could share one port without a word.
    let again = if cfg!(target_os = "macos") {
        json!(false)
    } else {
        Value::Null
    };
    let args = (me, app, &host, &port, &path);
    let server = listen.make_named("", args, json!({"reuse_address": again}));
    let server = match except(server.await)? {
        Ok(server) => server,
        Err(error) if is_a(me, &error, &["builtins:OSError"]).await? => {
            let place = Some(&host).filter(|host| is_true(host));
            let place = place.map_or_else(|| "all IPv4+IPv6 interfaces".to_owned(), str_of);
            let why = format!(
                "Could not bind LINE webhook on {place}:{}: {}",
                str_of(&port),
                error.text()
            );
            return fail(me, "bind_failed", &why, true).await;
        }
        Err(error) => return Err(error),
    };
    let is_own = server.is_some();
    me.set("_runner", server).await?;
    me.call::<Value>("_mark_connected", ()).await?;
    if is_own {
        let place = Some(&host).filter(|host| is_true(host));
        let place = place.map_or_else(|| "* (all interfaces, IPv4+IPv6)".to_owned(), str_of);
        let public = text_of(Some(&field("public_base_url").await?));
        let public = match public.as_str() {
            "" => public,
            public => format!(" (public: {public})"),
        };
        tracing::info!(
            "LINE: webhook listening on {place}:{}{}{public}",
            str_of(&port),
            str_of(&path)
        );
    }
    Ok(true)
}

async fn disconnect(me: &Live<'_>) -> Step<()> {
    me.call::<Value>("_mark_disconnected", ()).await?;
    for (field, close) in [("_site", "stop"), ("_runner", "cleanup")] {
        if let Some(part) = me.child(field).await? {
            except(part.call::<Value>(close, ()).await)?.ok();
            me.set(field, Value::Null).await?;
        }
    }
    me.set("_app", Value::Null).await?;
    let files = me.part("_media_temp_paths").await?;
    let paths: Vec<Value> = me.function("builtins:list", [&files]).await?;
    for path in paths {
        me.function::<Value>(&format!("{HERE}_unlink_quietly"), [path])
            .await?;
    }
    files.call::<Value>("clear", ()).await?;
    me.call::<Value>("_media_tokens.clear", ()).await?;
    let free: Result<Value, HermesError> = me.call("_release_platform_lock", ()).await;
    except(free)?.ok();
    Ok(())
}
