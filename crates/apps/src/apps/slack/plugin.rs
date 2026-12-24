//! What Hermes learns about this app when it loads it, and the first state of a bot.

use serde_json::{Map, Value, json};

use super::HERE;
use crate::{
    commands::step::{Step, new},
    rules::{Answer, Rule, live::Live, macros::inner, values::Set},
};

const IMPORT: &str = "plugins.platforms.slack.adapter:check_slack_requirements.<locals>._import";
const FLAG: &str =
    "plugins.platforms.slack.adapter_config_readers:_extra_or_env_flag_getter.<locals>.getter";
const CHANNELS: &str = "plugins.platforms.slack.adapter_config_readers:_extra_or_env_channel_set_getter.<locals>.getter";

/// What the module takes from the libraries, and the module of each one.
const FROM_LIBRARIES: [(&str, &str); 3] = [
    ("AsyncApp", "slack_bolt.async_app"),
    (
        "AsyncSocketModeHandler",
        "slack_bolt.adapter.socket_mode.async_handler",
    ),
    ("AsyncWebClient", "slack_sdk.web.async_client"),
];

/// Letters of one message. Slack takes 40,000.
const LONGEST_MESSAGE: usize = 39_000;

/// The fields of a new bot without a value.
const NOTHING: [&str; 9] = [
    "_app",
    "_handler",
    "_socket_mode_task",
    "_bot_user_id",
    "_bot_display_name",
    "_app_token",
    "_proxy_url",
    "_socket_watchdog_task",
    "_socket_handler_started_monotonic",
];
/// The fields that are empty dictionaries. Slack gives the same number to persons and channels of two workspaces, so
/// the keys of most have the workspace too.
const DICTIONARIES: [&str; 21] = [
    "_team_clients",
    "_team_bot_user_ids",
    "_team_bot_names",
    "_user_name_cache",
    "_channel_name_cache",
    "_user_is_bot_cache",
    "_channel_team",
    "_channel_teams",
    "_dm_conversation_cache",
    "_processed_message_ts",
    "_approval_resolved",
    "_approval_request_ids",
    "_clarify_resolved",
    "_clarify_messages",
    "_model_picker_state",
    "_assistant_threads",
    "_agent_view_contexts",
    "_status_message_ids",
    "_thread_context_cache",
    "_active_status_threads",
    "_native_task_card_streams",
];
const SETS: [&str; 5] = [
    "_bot_message_ts",
    "_mentioned_threads",
    "_thread_rehydration_checked",
    "_reacting_message_ids",
    "_titled_assistant_threads",
];

pub(super) const RULES: &[Rule] = &[
    Rule::flow(
        "plugins.platforms.slack.adapter:SlackAdapter.__init__",
        &[],
        |call| {
            Box::pin(async move {
                Some(
                    first_state(&Live::argument(&call, "self"))
                        .await
                        .unwrap_or_else(Answer::raises),
                )
            })
        },
    ),
    inner!(
        "plugins.platforms.slack.adapter:_sdk_supports_agent_sessions",
        |call| async {
            let known: Option<bool> = Live::name(
                call,
                "plugins.platforms.slack.adapter:_AGENT_SESSIONS_SUPPORTED",
            )
            .field("")
            .await?;
            if let Some(known) = known {
                return Ok(known);
            }
            // The class says it, and not a client: a test double of a client has each method.
            let class = Live::name(call, "slack_sdk.web.async_client:AsyncWebClient");
            Step::Ok(matches!(
                class.method("agents_sessions_setStatus").await,
                Ok(Some(_))
            ))
        }
    ),
    inner!(
        "plugins.platforms.slack.adapter:slack_deps_present",
        |call| async {
            Live::name(call, "plugins.platforms.slack.adapter:SLACK_AVAILABLE")
                .field::<Value>("")
                .await
        }
    ),
    inner!(
        "plugins.platforms.slack.adapter:check_slack_requirements",
        |call| async {
            let is_there = Live::name(call, "plugins.platforms.slack.adapter:SLACK_AVAILABLE");
            if is_there.is_true().await? {
                return Ok(true.into());
            }
            let load = is_there.callback(IMPORT, json!({}), &[]).await?;
            let names = is_there.other(&format!("{HERE}slack_deps_present.__globals__"));
            let install = is_there.other("pm.extras:ensure_and_bind");
            install.call::<Value>("", ("slack", load, names)).await
        }
    ),
    inner!(IMPORT, |call| async {
        let import = Live::name(call, "importlib:import_module");
        let mut names = json!({"SLACK_AVAILABLE": true});
        for (name, module) in FROM_LIBRARIES {
            names[name] = json!(import.part_of("", [module]).await?.part(name).await?);
        }
        names["aiohttp"] = json!(import.part_of("", ["aiohttp"]).await?);
        Step::Ok(names)
    }),
    inner!(
        "plugins.platforms.slack.adapter_config_readers:_extra_or_env_flag_getter",
        |call, key: String| async {
            let given = Live::argument(call, "key");
            let known = json!({"key": given, "env_var": given.given("env_var"), "strip": given.given("strip")});
            with_name(&given, FLAG, known, &key).await
        }
    ),
    inner!(FLAG, |call| async {
        let me = Live::argument(call, "self");
        let args = (me.given("key"), me.given("env_var"));
        me.call_named::<Value>(
            "_extra_or_env_flag",
            args,
            json!({"strip": me.given("strip")}),
        )
        .await
    }),
    inner!(
        "plugins.platforms.slack.adapter_config_readers:_extra_or_env_channel_set_getter",
        |call, key: String| async {
            let given = Live::argument(call, "key");
            let known = json!({
                "key": given, "env_var": given.given("env_var"), "coerce_scalar": given.given("coerce_scalar"),
            });
            with_name(&given, CHANNELS, known, &key).await
        }
    ),
    inner!(CHANNELS, |call| async {
        let me = Live::argument(call, "self");
        let args = (me.given("key"), me.given("env_var"));
        let named = json!({"coerce_scalar": me.given("coerce_scalar")});
        me.call_named::<Value>("_extra_or_env_channel_set", args, named)
            .await
    }),
    inner!(
        "plugins.platforms.slack.adapter:_apply_yaml_config",
        |call| async {
            let bridge = Live::name(call, "plugins.platforms.slack.adapter:_apply_yaml_bridge");
            let table = bridge.other(&format!("{HERE}_YAML_BRIDGE"));
            bridge.make("", (bridge.given("slack_cfg"), table)).await
        }
    ),
    inner!("plugins.platforms.slack.adapter:register", |call| async {
        register(&Live::argument(call, "ctx")).await
    }),
];

/// A function of the class with the name that Hermes gives it.
async fn with_name<'a>(
    any: &Live<'a>,
    function: &str,
    known: Value,
    key: &str,
) -> Step<Option<Live<'a>>> {
    let getter = any.callback(function, known, &["self"]).await?;
    if let Some(getter) = &getter {
        getter.set("__name__", format!("_slack_{key}")).await?;
    }
    Ok(getter)
}

async fn first_state(me: &Live<'_>) -> Step<Answer> {
    let platform = me.other(&format!("{HERE}Platform.SLACK"));
    let base = me.other("gateway.platforms.base:BasePlatformAdapter.__init__");
    base.run("", (me, me.given("config"), platform)).await?;
    // Slack sends a message again after a new connection, sometimes minutes later.
    let time: Value = me
        .function(&format!("{HERE}_slack_dedup_ttl_seconds"), ())
        .await?;
    let seen = new(
        &format!("{HERE}MessageDeduplicator"),
        (),
        json!({"ttl_seconds": time}),
    );
    let lanes = new(&format!("{HERE}SlashHandoffLanes"), (), json!({}));
    let turn = new("asyncio:Lock", (), json!({}));
    let mut state: Map<String, Value> = Map::new();
    state.extend(NOTHING.map(|name| (name.to_owned(), Value::Null)));
    state.extend(DICTIONARIES.map(|name| (name.to_owned(), json!({}))));
    let empty = Set::<Value> {
        items: Vec::new(),
        is_frozen: false,
    };
    state.extend(SETS.map(|name| (name.to_owned(), json!(empty))));
    state.insert("_active_streams".into(), json!({}));
    state.insert("_native_stream_unsupported".into(), false.into());
    state.insert("_dedup".into(), seen);
    state.insert("_slash_lanes".into(), lanes);
    state.insert("_socket_reconnect_lock".into(), turn);
    let answer = Answer::result(Ok(Value::Null));
    Ok(state.into_iter().fold(answer, |answer, (name, value)| {
        answer.changes(&format!("self.{name}"), value)
    }))
}

/// Tells Hermes about the app.
async fn register(ctx: &Live<'_>) -> Step<()> {
    let mut entry = Map::new();
    // The ways to name a receiver, the card on the web page, and who may write to the bot.
    for table in [
        "plugins.platforms.slack.send_targets:SEND_ENTRY_KWARGS",
        "plugins.platforms.slack.dashboard_card:DASHBOARD_CARD",
        "plugins.platforms.slack.gateway_env:AUTHZ",
    ] {
        let table = ctx.other(table);
        let names: Vec<String> = ctx.function("builtins:list", [&table]).await?;
        for name in names {
            let value = table.make("__getitem__", [&name]).await?;
            entry.insert(name, json!(value));
        }
    }
    let of = |name: &str| ctx.other(&format!("{HERE}{name}"));
    let env = |name: &str| ctx.other(&format!("plugins.platforms.slack.gateway_env:{name}"));
    let own = json!({
        "name": "slack",
        "label": "Slack",
        "adapter_factory": of("SlackAdapter"),
        "check_fn": of("slack_deps_present"),
        "ensure_deps_fn": of("check_slack_requirements"),
        "is_connected": of("_is_connected"),
        "required_env": ["SLACK_BOT_TOKEN", "SLACK_APP_TOKEN"],
        "install_hint": "Run `hermes setup` to install Slack support.",
        "setup_fn": of("interactive_setup"),
        "apply_yaml_config_fn": of("_apply_yaml_config"),
        "cron_deliver_env_var": "SLACK_HOME_CHANNEL",
        "standalone_sender_fn": of("_standalone_send"),
        "max_message_length": LONGEST_MESSAGE,
        "emoji": "💼",
        "allow_update_command": true,
        "platform_hint": ctx.other("plugins.platforms.slack.adapter_hint:PLATFORM_HINT"),
        "display_tier": "medium",
        // Slack shows each step as a message that stays.
        "display_overrides": {
            "tool_progress": "off", "long_running_notifications": false, "busy_ack_detail": false,
        },
        "env_overrides": env("ENV_OVERRIDES"),
        "env_enable_credentials": env("ENV_ENABLE_CREDENTIALS"),
    });
    if let Value::Object(own) = own {
        entry.extend(own);
    }
    ctx.run_named("register_platform", (), entry.into()).await
}
