//! The start of the bot: its fields, its connection to Discord and what it does with each event.

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::{
    HERE, is_equal,
    tasks::{inner, is_done, log, set_all, start, start_method, wait},
};
use crate::{
    commands::{
        function,
        step::{Step, is_a, new},
    },
    python::is_true,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Object, Truth},
    },
};

const BASE: &str = "gateway.platforms.base:";
/// Where the functions for the events are in Hermes.
const EVENT: &str = "plugins.platforms.discord.adapter:DiscordAdapter.connect.<locals>.";

/// The events that the bot hears, and what Discord gives with each of them.
const EVENTS: [(&str, &[&str]); 9] = [
    ("on_ready", &[]),
    ("on_socket_event_type", &["event_type"]),
    ("on_message", &["message"]),
    ("on_message_edit", &["before", "after"]),
    ("on_message_delete", &["message"]),
    ("on_thread_create", &["thread"]),
    ("on_raw_thread_update", &["payload"]),
    ("on_thread_update", &["before", "after"]),
    ("on_voice_state_update", &["member", "before", "after"]),
];

/// An event that only a method of the bot handles.
macro_rules! event {
    ($name:literal, $method:literal, [$($given:literal),*]) => {
        flow!(
            concat!("plugins.platforms.discord.adapter:DiscordAdapter.connect.<locals>.", $name),
            |call| async {
                let me = Live::argument(call, "adapter_self");
                me.call::<IgnoredAny>($method, [$(me.given($given)),*]).await.map(drop)
            }
        )
    };
}

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.discord.adapter:_Snowflake.__init__",
        |call| {
            Live::argument(&call, "self")
                .set("id", Object::argument("id"))
                .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter.__init__",
        |call| set_up(&Live::argument(&call, "self")).await
    ),
    function!(
        "plugins.platforms.discord.adapter:discord_deps_present",
        |call| {
            Live::name(&call, "plugins.platforms.discord.adapter:DISCORD_AVAILABLE")
                .field::<Value>("")
                .await
        }
    ),
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter.connect",
        |call| async { connect(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.discord.adapter:_wait_for_ready_or_bot_exit",
        |call| wait_for_ready(call)
    ),
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter.connect.<locals>.on_ready",
        |call| async { on_ready(&Live::argument(call, "adapter_self")).await }
    ),
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter.connect.<locals>.on_socket_event_type",
        |call| async {
            let me = Live::argument(call, "adapter_self");
            let now = me.other(&format!("{HERE}time.perf_counter"));
            let now: Value = now.call("", ()).await?;
            me.set("_last_dispatched_event_monotonic", now).await
        }
    ),
    event!("on_message", "_dispatch_discord_message", ["message"]),
    event!(
        "on_message_edit",
        "_on_platform_message_edit",
        ["before", "after"]
    ),
    event!(
        "on_message_delete",
        "_on_platform_message_delete",
        ["message"]
    ),
    event!("on_thread_create", "_on_platform_thread_create", ["thread"]),
    event!(
        "on_raw_thread_update",
        "_on_platform_raw_thread_update",
        ["payload"]
    ),
    event!(
        "on_thread_update",
        "_on_platform_thread_update",
        ["before", "after"]
    ),
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter.connect.<locals>.on_voice_state_update",
        |call| async { on_voice(&Live::argument(call, "adapter_self")).await }
    ),
];

/// `DiscordAdapter(config)`.
async fn set_up(me: &Live<'_>) -> Step<()> {
    let config = me.given("config");
    let here = |name: &str| format!("{HERE}{name}");
    let app = me.other(&here("Platform.DISCORD"));
    me.function::<IgnoredAny>(
        &format!("{BASE}BasePlatformAdapter.__init__"),
        (me, &config, app),
    )
    .await?;
    let none = json!({});
    let made = |name: &str| new(&here(name), (), json!({}));
    let set = || new("builtins:set", (), json!({}));
    set_all(
        me,
        &[
            ("_client", Value::Null),
            // The answer of Discord about the app of this client.
            ("_app_info", Value::Null),
            ("_ready_event", made("asyncio.Event")),
            // Who may press the buttons.
            ("_allowed_user_ids", set()),
            ("_username_resolved_ids", set()),
            ("_username_to_id", none.clone()),
            ("_allowed_role_ids", set()),
            // The environment of the profile at the connect. Before it, each look reads the environment.
            ("_gate_env_snapshot", Value::Null),
            ("gateway_runner", Value::Null),
            ("_voice_clients", none.clone()),
            ("_voice_locks", none.clone()),
        ],
    )
    .await?;
    for (field, name, default) in [
        (
            "_text_batch_delay_seconds",
            "HERMES_DISCORD_TEXT_BATCH_DELAY_SECONDS",
            0.6,
        ),
        (
            "_text_batch_split_delay_seconds",
            "HERMES_DISCORD_TEXT_BATCH_SPLIT_DELAY_SECONDS",
            2.0,
        ),
    ] {
        let seconds: Value = me.function(&here("env_float"), (name, default)).await?;
        me.set(field, seconds).await?;
    }
    for field in [
        "_bot_tag_debounce_until",
        "_voice_text_channels",
        "_voice_sources",
        "_voice_timeout_tasks",
        "_voice_receivers",
        "_voice_listen_tasks",
        "_voice_mixers",
        "_typing_tasks",
        "_last_self_message_id",
        "_last_overflow_preview",
    ] {
        me.set(field, &none).await?;
    }
    for field in [
        "_voice_input_callback",
        "_on_voice_disconnect",
        "_voice_mode_getter",
        "_ambient_pcm_cache",
        "_voice_live_calls",
        "_bot_task",
        "_post_connect_task",
        "_liveness_task",
        "_liveness_notification_task",
        "_last_dispatched_event_monotonic",
        "_missed_message_backfill_task",
    ] {
        me.set(field, Value::Null).await?;
    }
    for (field, method) in [
        ("_voice_timeout_seconds", "_load_voice_timeout"),
        ("_playback_timeout_seconds", "_load_playback_timeout"),
        ("_voice_fx_cfg", "_load_voice_fx_config"),
    ] {
        let value: Value = me.call(method, ()).await?;
        me.set(field, value).await?;
    }
    set_all(
        me,
        &[
            (
                "voice_call_transport",
                new(&here("DiscordVoiceCallTransport"), [me], json!({})),
            ),
            // The threads where the bot already spoke. A person need not call it there.
            (
                "_threads",
                new(&here("ThreadParticipationTracker"), ["discord"], json!({})),
            ),
            ("_semantic_thread_renames", made("SemanticThreadRenames")),
        ],
    )
    .await?;
    limits(me).await?;
    me.set("_disconnecting", false).await?;
    let home = me
        .other("hermes_constants:get_hermes_home")
        .part_of("", ())
        .await?;
    let mode: Option<Value> = config.known_field("reply_to_mode").await?;
    let slash: Value = me
        .call("config.extra.get", ("slash_commands", true))
        .await?;
    set_all(
        me,
        &[
            (
                "_discord_recovery_store",
                new(
                    "plugins.platforms.discord.recovery:DiscordRecoveryStore",
                    [home],
                    json!({}),
                ),
            ),
            // Discord sends events again after a break.
            ("_dedup", made("MessageDeduplicator")),
            (
                "_reply_to_mode",
                mode.filter(is_true).unwrap_or_else(|| "first".into()),
            ),
            ("_slash_commands", slash),
            (
                "_nonconversational_messages",
                made("_DiscordNonConversationalMessageTracker"),
            ),
            ("_warned_fail_closed_default", false.into()),
        ],
    )
    .await
}

/// How the bot checks that its connection still works. An amount of 0 stops the check.
async fn limits(me: &Live<'_>) -> Step<()> {
    let rows = [
        (
            "_liveness_interval_seconds",
            "_finite_positive_config_float",
            "websocket_liveness_interval_seconds",
            json!(15.0),
            Some("HERMES_DISCORD_LIVENESS_INTERVAL_SECONDS"),
        ),
        (
            "_liveness_failure_threshold",
            "_config_int",
            "websocket_liveness_failure_threshold",
            json!(2),
            Some("HERMES_DISCORD_LIVENESS_FAILURE_THRESHOLD"),
        ),
        (
            "_heartbeat_ack_max_age_seconds",
            "_finite_positive_config_float",
            "websocket_heartbeat_ack_max_age_seconds",
            json!(60.0),
            None,
        ),
        (
            "_max_latency_seconds",
            "_finite_positive_config_float",
            "websocket_max_latency_seconds",
            json!(30.0),
            None,
        ),
        // A quiet server can have no event for hours.
        (
            "_event_max_silence_seconds",
            "_finite_positive_config_float",
            "websocket_event_max_silence_seconds",
            json!(14400.0),
            None,
        ),
    ];
    for (field, method, key, default, variable) in rows {
        let mut named = Map::new();
        if let Some(variable) = variable {
            named.insert("env_key".to_owned(), variable.into());
        }
        let value: Value = me.call_named(method, (key, default), named.into()).await?;
        me.set(field, value).await?;
    }
    Ok(())
}

/// Notes why the bot does not work.
async fn fail(me: &Live<'_>, code: &str, text: &str, retryable: bool) -> Step<()> {
    let named = json!({"retryable": retryable});
    me.call_named::<IgnoredAny>("_set_fatal_error", (code, text), named)
        .await
        .map(drop)
}

async fn connect(me: &Live<'_>) -> Step<bool> {
    let here = |name: &str| me.other(&format!("{HERE}{name}"));
    if !here("DISCORD_AVAILABLE").is_true().await? {
        let name: String = me.field("name").await?;
        tracing::error!("[{name}] discord.py not installed. Run: pip install discord.py");
        fail(me, "missing_dependency", "discord.py not installed", false).await?;
        return Ok(false);
    }
    // The codec for voice is slow to find.
    if !here("discord.opus.is_loaded")
        .call::<Truth>("", ())
        .await?
        .0
    {
        here("asyncio.to_thread")
            .call::<IgnoredAny>("", [here("load_opus_codec")])
            .await?;
    }
    if !is_true(&me.field::<Value>("config.token").await?) {
        let name: String = me.field("name").await?;
        tracing::error!("[{name}] No bot token configured");
        fail(me, "missing_credentials", "No bot token configured", false).await?;
        return Ok(false);
    }
    match try_to_connect(me).await {
        Err(error) if error.is_cancel() => Err(error),
        Err(error) => {
            after_a_failure(me, &error).await?;
            Ok(false)
        }
        done => done,
    }
}

async fn try_to_connect(me: &Live<'_>) -> Step<bool> {
    let here = |name: &str| me.other(&format!("{HERE}{name}"));
    let lock = (
        "discord-bot-token",
        me.given("self.config.token"),
        "Discord bot token",
    );
    if !me.call::<Truth>("_acquire_platform_lock", lock).await?.0 {
        return Ok(false);
    }
    me.call::<IgnoredAny>("_derive_connect_gates", ()).await?;
    let intents = here("Intents.default").part_of("", ()).await?;
    let gates = (
        me.given("self._allowed_user_ids"),
        me.given("self._allowed_role_ids"),
    );
    let needs_members: Value = here("_needs_server_members_intent").call("", gates).await?;
    set_all(
        &intents,
        &[
            ("message_content", true.into()),
            ("dm_messages", true.into()),
            ("guild_messages", true.into()),
            // Discord refuses the bot when its owner did not switch this on, so the bot asks only when it needs it.
            ("members", needs_members),
            ("voice_states", true.into()),
        ],
    )
    .await?;
    let base = |name: &str| me.other(&format!("{BASE}{name}"));
    let named = json!({"platform_env_var": "DISCORD_PROXY"});
    let proxy: Value = base("resolve_proxy_url").call_named("", (), named).await?;
    if is_true(&proxy) {
        let shown: String = base("safe_proxy_url_for_log").call("", [&proxy]).await?;
        let name: String = me.field("name").await?;
        tracing::info!("[{name}] Using proxy for Discord: {shown}");
    }
    close_the_old_one(me).await?;
    me.set("_app_info", Value::Null).await?;
    let extra: Option<Live<'_>> = me.child("config.extra").await?;
    let mentions = here("_build_allowed_mentions").make("", [extra]).await?;
    let mut named =
        json!({"command_prefix": "!", "intents": intents, "allowed_mentions": mentions});
    let through: Map<String, Value> = base("proxy_kwargs_for_bot").call("", [&proxy]).await?;
    if let Some(named) = named.as_object_mut() {
        named.extend(through);
    }
    let client = here("commands.Bot").part_of_named("", (), named).await?;
    me.set("_client", &client).await?;
    // No event came on the new connection yet. That is no silence.
    me.set("_last_dispatched_event_monotonic", Value::Null)
        .await?;
    for (name, parameters) in EVENTS {
        let known = json!({"adapter_self": me});
        let handler = inner(me, &format!("{EVENT}{name}"), known, parameters).await?;
        client.make("event", [handler]).await?;
    }
    if me.part("_slash_commands").await?.is_true().await? {
        here("asyncio.to_thread")
            .call::<IgnoredAny>("", [me.given("self._register_slash_commands")])
            .await?;
    }
    me.set("_disconnecting", false).await?;
    let token = me.given("self.config.token");
    let work = me.later("_client.start", [token]).await?;
    let task = start(me, work).await?;
    me.set("_bot_task", &task).await?;
    let ended = me.given("self._handle_bot_task_done");
    me.call::<IgnoredAny>("_bot_task.add_done_callback", [ended])
        .await?;
    let limit: f64 = here("_discord_ready_timeout_seconds").call("", ()).await?;
    let limit = Some(limit).filter(|limit| *limit > 0.0);
    let ready = me.given("self._ready_event");
    here("_wait_for_ready_or_bot_exit")
        .call_named::<IgnoredAny>("", (ready, task), json!({"timeout": limit}))
        .await?;
    me.call::<IgnoredAny>("_mark_connected", ()).await?;
    me.call::<IgnoredAny>("_start_liveness_probe", ()).await?;
    me.call::<IgnoredAny>("_wire_plugin_handlers", [me.given("self._client")])
        .await?;
    Ok(true)
}

/// Two open clients would answer each message two times.
async fn close_the_old_one(me: &Live<'_>) -> Step<()> {
    let Some(old) = me.child("_client").await? else {
        return Ok(());
    };
    let close = async {
        if !old.call::<Truth>("is_closed", ()).await?.0 {
            old.call::<IgnoredAny>("close", ()).await?;
        }
        Step::Ok(())
    };
    let closed = close.await;
    me.set("_client", Value::Null).await?;
    me.call::<IgnoredAny>("_ready_event.clear", ()).await?;
    match closed {
        Err(error) if error.is_cancel() => Err(error),
        Err(_) => {
            let name: String = me.field("name").await?;
            tracing::debug!("[{name}] Failed to close previous Discord client");
            Ok(())
        }
        Ok(()) => Ok(()),
    }
}

/// Stops what the start left behind, and notes why it failed.
async fn after_a_failure(me: &Live<'_>, error: &HermesError) -> Step<()> {
    let name: String = me.field("name").await?;
    let stop = async || {
        let stopped = me.call::<IgnoredAny>("_cancel_bot_task", ()).await;
        me.call::<IgnoredAny>("_release_platform_lock", ()).await?;
        stopped.map(drop)
    };
    if is_a(me, error, &["builtins:TimeoutError"]).await? {
        let text = format!("[{name}] Timeout waiting for connection to Discord");
        log(me, "error", &text, error).await?;
        stop().await?;
        let text = "Timed out waiting for the Discord gateway to become ready";
        return fail(me, "discord_connect_timeout", text, true).await;
    }
    let base = |name: &str| me.other(&format!("{BASE}{name}"));
    let named = json!({"platform_env_var": "DISCORD_PROXY"});
    let proxy: Value = base("resolve_proxy_url").call_named("", (), named).await?;
    let shown: Option<String> = base("describe_proxy_error")
        .call("", (error, proxy))
        .await?;
    match shown.as_deref().filter(|shown| !shown.is_empty()) {
        // The text of the library can have the password of the proxy.
        Some(shown) => tracing::error!("[{name}] Failed to connect to Discord: {shown}"),
        None => {
            let text = format!("[{name}] Failed to connect to Discord: {}", error.text());
            log(me, "error", &text, error).await?;
        }
    }
    stop().await?;
    let named = json!({"shown": shown});
    let why = me
        .part_of_named("_classify_connect_exception", [error], named)
        .await?;
    let (code, text) = (why.item(0).await?, why.item(1).await?);
    let named = json!({"retryable": why.item(2).await?});
    me.call_named::<IgnoredAny>("_set_fatal_error", (code, text), named)
        .await
        .map(drop)
}

/// Waits until the bot is ready. A bot that ends before gives its own error at once.
async fn wait_for_ready(call: &Call) -> Step<()> {
    let bot = Live::argument(call, "bot_task");
    let ready = start_method(&bot.given("ready_event"), "wait", ()).await?;
    let work = async {
        let named = json!({
            "timeout": Object::argument("timeout"),
            "return_when": Object::name("asyncio:FIRST_COMPLETED"),
        });
        bot.other(&format!("{HERE}asyncio.wait"))
            .make_named("", [[&ready, &bot]], named)
            .await?;
        let (is_ready, has_ended) = (is_done(&ready).await?, is_done(&bot).await?);
        if !is_ready && !has_ended {
            return Err(HermesError::new("builtins:TimeoutError", ""));
        }
        if has_ended {
            wait(&bot).await?;
            if !is_ready {
                let text = "Discord bot task exited before ready";
                return Err(HermesError::new("builtins:RuntimeError", text));
            }
        }
        wait(&ready).await
    };
    let done = work.await;
    let cancel = bot.other(&format!("{HERE}cancel_task"));
    cancel.call::<IgnoredAny>("", [ready]).await?;
    done
}

async fn on_ready(me: &Live<'_>) -> Step<()> {
    let name: String = me.field("name").await?;
    let user: String = me
        .function("builtins:str", [me.given("adapter_self._client.user")])
        .await?;
    tracing::info!("[{name}] Connected as {user}");
    me.call::<IgnoredAny>("_resolve_allowed_usernames", ())
        .await?;
    me.call::<IgnoredAny>("_ready_event.set", ()).await?;
    // Discord says "ready" again after a break.
    if let Some(old) = me.child("_post_connect_task").await?
        && !is_done(&old).await?
    {
        old.call::<IgnoredAny>("cancel", ()).await?;
    }
    let task = start_method(me, "_run_post_connect_initialization", ()).await?;
    me.set("_post_connect_task", task).await?;
    let looks_back = me
        .call::<Truth>("_missed_message_backfill_enabled", ())
        .await?;
    if looks_back.0 {
        me.later("_ensure_missed_message_backfill_task", ()).await?;
    }
    Ok(())
}

/// A person joins, leaves or changes a voice channel. The keys of the call change then.
async fn on_voice(me: &Live<'_>) -> Step<()> {
    let [member, before, after] = ["member", "before", "after"].map(|name| me.given(name));
    let servers: Vec<Value> = me
        .function("builtins:list", [me.given("adapter_self._voice_clients")])
        .await?;
    if servers.is_empty() {
        return Ok(());
    }
    let server: Value = member.field("guild.id").await?;
    if !servers.contains(&server) {
        return Ok(());
    }
    if is_equal(&member, me.given("adapter_self._client.user")).await? {
        return Ok(());
    }
    let (old, new) = (
        before.child("channel").await?,
        after.child("channel").await?,
    );
    let what = match (&old, &new) {
        (None, Some(new)) => format!("joined {}", new.field::<String>("name").await?),
        (Some(old), None) => format!("left {}", old.field::<String>("name").await?),
        (Some(old), Some(new)) if !is_equal(old, new.clone()).await? => {
            let (from, to): (String, String) = (old.field("name").await?, new.field("name").await?);
            format!("moved {from} -> {to}")
        }
        _ => return Ok(()),
    };
    let person: Value = member.field("id").await?;
    tracing::info!("Voice state: member {person} {what} (guild {server})");
    let voice = me.make("_voice_clients.get", [&server]).await?;
    let hears = me.make("_voice_receivers.get", [&server]).await?;
    let (Some(voice), Some(hears)) = (voice, hears) else {
        return Ok(());
    };
    let Some(own) = voice.child("channel").await? else {
        return Ok(());
    };
    for place in [old, new].into_iter().flatten() {
        if is_equal(&place, own.clone()).await? {
            return hears
                .call::<IgnoredAny>("refresh_credentials", ["membership change"])
                .await
                .map(drop);
        }
    }
    Ok(())
}
