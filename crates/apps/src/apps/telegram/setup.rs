//! The first values of the adapter and of its helpers, and what the gateway must know about the app.

use serde_json::{Value, json};

use super::{ADAPTER, Done};
use crate::{
    apps::kit::{self, Fields, constructor, new, set_of, text_of},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{Dict, Object, is_true, to_text},
    },
};

/// The largest file that the bot can load from the public server, and from an own one.
const MOST_BYTES: [u64; 2] = [20 * 1024 * 1024, 2 * 1024 * 1024 * 1024];

/// Fields with other start values, and their settings.
const SWITCHES: [(&str, &str, bool); 7] = [
    (
        "_anchor_multipart_replies",
        "anchor_multipart_replies",
        true,
    ),
    ("_disable_link_previews", "disable_link_previews", false),
    ("_rich_messages_enabled", "rich_messages", false),
    ("_allow_cjk_rich_messages", "allow_cjk_rich_messages", false),
    ("_rich_drafts_enabled", "rich_drafts", false),
    ("DRAFT_STREAM_PREFIX_STABLE", "plain_drafts", false),
    (
        "_drop_pending_on_cold_boot",
        "drop_pending_on_cold_boot",
        false,
    ),
];

async fn fields(near: Live<'_>) -> Done<Fields> {
    let mut all = Fields::default();
    same_for_all(&mut all);
    let Dict(extra) = near.field("config.extra").await?;
    for (field, setting, usual) in SWITCHES {
        let is_on: Value = near.call("_coerce_bool_extra", (setting, usual)).await?;
        all.set(field, is_on);
    }
    for (field, setting, usual, least, most) in [
        (
            "_telegram_typing_cooldown_seconds",
            "typing_cooldown_seconds",
            30.0,
            1.0,
            300.0,
        ),
        (
            "_telegram_typing_retrigger_interval",
            "typing_retrigger_min_interval_seconds",
            2.0,
            0.0,
            30.0,
        ),
    ] {
        let limits = json!({"min_value": least, "max_value": most});
        let seconds: Value = near
            .call_named("_coerce_float_extra", (setting, usual), limits)
            .await?;
        all.set(field, seconds);
    }
    let delay = async |name: &str, usual: &str, least: Value, most: &str| {
        let usual: Value = near.field(usual).await?;
        let most: Value = near.field(most).await?;
        let limits = json!({"min_value": least, "max_value": most});
        let name = format!("HERMES_TELEGRAM_TEXT_BATCH_{name}");
        near.call_named::<Value>("_env_float_clamped", (name, usual), limits)
            .await
    };
    let (usual, most) = ("_TEXT_BATCH_DEFAULT_DELAY_S", "_TEXT_BATCH_MAX_DELAY_S");
    let first = delay("DELAY_SECONDS", usual, json!(0.08), most).await?;
    all.set("_text_batch_delay_seconds", first.clone());
    let (usual, most) = (
        "_TEXT_BATCH_DEFAULT_SPLIT_DELAY_S",
        "_TEXT_BATCH_MAX_SPLIT_DELAY_S",
    );
    let split = delay("SPLIT_DELAY_SECONDS", usual, first, most).await?;
    all.set("_text_batch_split_delay_seconds", split);
    let photos = ("HERMES_TELEGRAM_MEDIA_BATCH_DELAY_SECONDS", 0.8);
    let photos: Value = near
        .function(&format!("{ADAPTER}:env_float"), photos)
        .await?;
    all.set("_media_batch_delay_seconds", photos);

    // Secondary profiles make their adapter inside of their own home.
    let home = near.other("hermes_constants:get_hermes_home");
    all.set("_update_receipt_dir", home.call::<Value>("", ()).await?);
    let patterns = near.part_of("_compile_mention_patterns", ()).await?;
    all.set("_mention_patterns", json!(patterns));
    let mode: Option<Value> = near.known_field("config.reply_to_mode").await?;
    let mode = mode.filter(is_true).unwrap_or_else(|| json!("first"));
    all.set("_reply_to_mode", mode);

    let word = |name: &str, usual: &str| {
        let own = extra.get(name);
        own.map_or_else(|| Some(usual.to_owned()), to_text)
            .ok_or_else(crate::rules::macros::for_python)
    };
    let has_indicator = extra.get("status_indicator").is_some_and(is_true);
    all.set("_status_indicator_enabled", has_indicator);
    all.set("_status_online_text", word("status_online", "Online")?);
    all.set("_status_offline_text", word("status_offline", "Offline")?);
    let has_own_server = extra.get("base_url").is_some_and(is_true);
    all.set("_max_doc_bytes", MOST_BYTES[usize::from(has_own_server)]);

    // Hermes writes the numbers of new topics into this list.
    let topics = near.part("config.extra").await?;
    let topics = topics.part_of("get", ("dm_topics", json!([]))).await?;
    let known: Vec<Dict> = topics.field("").await?;
    let chats = known.iter().filter_map(|Dict(topic)| topic.get("chat_id"));
    let chats = chats.map(|chat| to_text(chat).unwrap_or_else(|| text_of(Some(chat))));
    all.set("_dm_topic_chat_ids", set_of(chats.map(Value::from)));
    all.set("_dm_topics_config", json!(topics));
    Ok(all)
}

/// The fields that no setting changes.
fn same_for_all(all: &mut Fields) {
    all.all(
        [
            "_app",
            "_update_admission",
            "_update_receipt_flush",
            "_bot",
            "_held_inbound_redispatch_task",
            "_polling_error_task",
            "_polling_progress_verifier_task",
            "_polling_heartbeat_task",
            "_bot_identity_refresh_task",
            "_post_connect_task",
            "_polling_conflict_quiet_since",
            "_polling_error_callback_ref",
            "_polling_generation_started_monotonic",
            "_polling_last_progress_monotonic",
            "_bot_username_observed",
            // Not 0: the clock of a computer that just started is near 0 too.
            "_bot_identity_checked_at",
        ],
        &Value::Null,
    );
    all.all(
        [
            "_webhook_mode",
            "_rich_send_disabled",
            "_rich_draft_disabled",
            "_drop_delayed_deliveries",
            "_polling_progress_accepting",
            "_polling_teardown_started",
            "_send_path_degraded",
        ],
        &json!(false),
    );
    all.all(
        [
            "_polling_conflict_count",
            "_polling_network_error_count",
            "_polling_generation",
            "_updates_received_total",
            "_updates_dispatched_total",
            "_ingress_dispatched_seen",
            "_ingress_stalled_heartbeats",
            "_polling_pending_stuck_count",
            "_polling_not_running_count",
        ],
        &json!(0),
    );
    all.all(
        [
            "_seen_update_ids",
            "_inflight_update_ids",
            "_telegram_typing_cooldown_until",
            "_telegram_typing_retrigger_tasks",
            "_telegram_typing_retrigger_at",
            "_pending_photo_batches",
            "_pending_photo_batch_tasks",
            "_media_group_events",
            "_media_group_tasks",
            "_committed_flush_tasks",
            "_dm_topics",
            "_pending_created_topics",
            "_model_picker_state",
            "_choice_picker_state",
            "_approval_state",
            "_approval_request_ids",
            "_slash_confirm_state",
            "_clarify_state",
            "_clarify_multi",
            "_status_message_ids",
            "_last_overflow_preview",
        ],
        &json!({}),
    );
    all.all(
        [
            "_update_receipts_loaded",
            "_update_receipts_dirty",
            "_forum_command_registered",
        ],
        &set_of([]),
    );
    all.all(
        ["_general_request_drain_lock", "_forum_lock"],
        &new("asyncio:Lock"),
    );
    all.set("_held_inbound_events", json!([]));
    all.set("_polling_progress_event", new("asyncio:Event"));
    all.set("_command_menu_fingerprint", "");
    all.set(
        "_dm_prompt_index",
        new("plugins.platforms.telegram.dm_topic_callbacks:DmPromptIndex"),
    );
    all.set("_notifications_mode", "important");
    all.set("_status_locks", new("weakref:WeakValueDictionary"));
}

/// What Hermes knows about the app before it starts.
async fn register(gateway: &Live<'_>) -> Done<()> {
    let own = |name: &str| Object::name(&format!("{ADAPTER}:{name}"));
    let part = |name: &str| Object::name(&format!("plugins.platforms.telegram.{name}"));
    let hint: String = gateway
        .function(&format!("{ADAPTER}:t"), ["platform.telegram.install_hint"])
        .await?;
    let named = json!({
        "name": "telegram", "label": "Telegram", "adapter_factory": own("_build_adapter"),
        "check_fn": own("telegram_deps_present"), "ensure_deps_fn": own("check_telegram_requirements"),
        "is_connected": own("_is_connected"), "required_env": ["TELEGRAM_BOT_TOKEN"], "install_hint": hint,
        "setup_fn": own("interactive_setup"), "apply_yaml_config_fn": own("_apply_yaml_config"),
        "cron_deliver_env_var": "TELEGRAM_HOME_CHANNEL", "standalone_sender_fn": part("standalone:standalone_send"),
        "max_message_length": 4096, "emoji": "✈️", "allow_update_command": true,
        "platform_hint": part("adapter_hint:PLATFORM_HINT"),
        "platform_hint_tool_notes": part("adapter_hint:PLATFORM_HINT_TOOL_NOTES"), "display_tier": "high",
        "display_overrides": {"tool_progress": "off", "busy_ack_detail": false},
        "target_ref_syntax_fn": own("parse_send_target"), "env_overrides": part("gateway_env:ENV_OVERRIDES"),
        "env_enable_credentials": part("gateway_env:ENV_ENABLE_CREDENTIALS"),
    });
    let tables = ["dashboard_card:DASHBOARD_CARD", "gateway_env:AUTHZ"];
    let tables = tables.map(|table| format!("plugins.platforms.telegram.{table}"));
    kit::register(gateway, named, &tables.each_ref().map(String::as_str)).await
}

pub(super) const RULES: &[Rule] = &[
    constructor!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.__init__",
        Object::name("plugins.platforms.telegram.adapter:Platform.TELEGRAM"),
        |call| fields(Live::argument(call, "self"))
    ),
    flow!(
        "plugins.platforms.telegram.adapter:register",
        |call| async { register(&Live::argument(call, "ctx")).await }
    ),
    // Rust has its own library, so nothing can be missing.
    plain!(
        "plugins.platforms.telegram.adapter:check_telegram_requirements",
        &[":TELEGRAM_AVAILABLE"],
        |call| call.need::<bool>(":TELEGRAM_AVAILABLE").filter(|is| *is)?
    ),
    plain!(
        "plugins.platforms.telegram.telegram_flood_cooldown:_bot_id",
        &[".adapter.config.token"],
        |call| {
            let token: Option<Value> = call.maybe(".adapter.config.token").ok()?;
            let token = token.as_ref().filter(|token| is_true(token));
            let token = token.map_or_else(String::new, |token| text_of(Some(token)));
            let number = token.split(':').next().unwrap_or_default().to_owned();
            let is_number = !number.is_empty() && number.chars().all(char::is_numeric);
            is_number.then_some(number)
        }
    ),
    flow!(
        "plugins.platforms.telegram.dm_topic_callbacks:DmPromptIndex.__init__",
        |call| async {
            let near = Live::argument(call, "self");
            near.set("_messages", new("collections:OrderedDict")).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.dm_topic_callbacks:TrackedCallbackQuery.__init__",
        |call| async {
            let near = Live::argument(call, "self");
            for (field, value) in [
                ("_query", "query"),
                ("message", "message"),
                ("_index", "index"),
                ("_bot", "bot"),
            ] {
                near.set(field, Object::argument(value)).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "plugins.platforms.telegram.dm_topic_callbacks:TrackedCallbackQuery.__getattr__",
        |call, name: String| async {
            let query = Live::argument(call, "self").part("_query").await?;
            query
                .other("builtins:getattr")
                .later("", (&query, name))
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_clarify_binding:ClarifyPrompt.from_sent",
        |call, session_key: String| async {
            let sent = Live::argument(call, "msg");
            let mut args = vec![json!(session_key)];
            for name in ["chat_id", "message_id", "message_thread_id"] {
                let number: Option<Value> = sent.known_field(name).await?;
                let number = number.filter(|number| !number.is_null());
                let number = number.map(|number| to_text(&number));
                args.push(json!(number));
            }
            Live::argument(call, "cls").part_of("", args).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_media_flood:_KnownFloodWindow.__init__",
        |call, wait: f64| async {
            let near = Live::argument(call, "self");
            let text = format!("Telegram flood window open; retry in {wait:.1} seconds");
            let base = near.other("builtins:Exception.__init__");
            base.call::<()>("", (&near, text)).await?;
            near.set("retry_after", wait).await
        }
    ),
];
