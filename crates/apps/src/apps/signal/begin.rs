//! The settings of the Signal program when the gateway starts, and the entry of this app in the list of the chat apps.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use crate::{
    apps::kit::{begin, fill, plug_in, say, settings_of, text_for},
    commands::step::{Step, is_a, new},
    python::{is_true, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Set, Tuple},
    },
};

const FOLDER: &str = "plugins.platforms.signal";
const LIMITS: &str = "plugins.platforms.signal.signal_rate_limit";

pub const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.signal.adapter:SignalAdapter.__init__",
        |call| async { begin_adapter(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.signal.signal_rate_limit:SignalRateLimitError.__init__",
        |call| async {
            let this = Live::argument(call, "self");
            let base = this.other("builtins:Exception.__init__");
            base.call::<IgnoredAny>("", (&this, this.given("message")))
                .await?;
            this.set("retry_after", this.given("retry_after")).await
        }
    ),
    // At first, Signal takes `capacity` files at once.
    flow!(
        "plugins.platforms.signal.signal_rate_limit:SignalAttachmentScheduler.__init__",
        |call, capacity: f64, default_retry_after: f64| async {
            let this = Live::argument(call, "self");
            let now: Value = this
                .function(&format!("{LIMITS}:time.monotonic"), ())
                .await?;
            let fields = json!({
                "capacity": capacity,
                "tokens": capacity,
                "refill_rate": 1.0 / default_retry_after,
                "last_refill": now,
                "_lock": new("asyncio:Lock", (), json!({})),
            });
            fill(&this, fields).await
        }
    ),
    flow!(
        "plugins.platforms.signal.signal_rate_limit:_reset_scheduler",
        |call| async {
            let names = Live::name(
                call,
                "plugins.platforms.signal.signal_rate_limit:_reset_scheduler.__globals__",
            );
            names.put("", "_scheduler", ()).await
        }
    ),
    flow!("plugins.platforms.signal.setup:_gw", |call| async {
        let load = Live::name(call, "importlib:import_module");
        load.part_of("", ["hermes_cli.gateway"]).await
    }),
    flow!(
        "plugins.platforms.signal.setup:_signal_line_input",
        |call, prompt_text: Value| async {
            let near = Live::name(call, "plugins.platforms.signal.setup:_gw");
            let ask = async {
                let questions = near.part_of("", ()).await?;
                questions.call::<String>("line_input", [prompt_text]).await
            };
            match ask.await {
                Ok(answer) => Ok(Some(strip(&answer).to_owned())),
                Err(error) => {
                    // The person ended it with Ctrl+C or Ctrl+D.
                    let ends = ["builtins:EOFError", "builtins:KeyboardInterrupt"];
                    if !is_a(&near, &error, &ends).await? {
                        return Err(error);
                    }
                    say(&near, "\n  Setup cancelled.").await?;
                    Ok(None)
                }
            }
        }
    ),
    flow!("plugins.platforms.signal.register:register", |call| async {
        let context = Live::argument(call, "ctx");
        let name = |name: &str| context.other(&format!("plugins.platforms.signal.register:{name}"));
        let places = ["SIGNAL_HTTP_URL", "SIGNAL_ACCOUNT", "SIGNAL_ALLOWED_USERS"];
        let way = json!({
            "label": "Signal", "media": true, "empty_list_between_chunks": true, "text_direct": true,
        });
        let is_ready = "plugins.platforms.signal.register:config_connected_extra";
        let about = json!({
            "target_ref_syntax_fn": name("_parse_send_target"),
            "standalone_send": new("plugins.platforms.signal.register:StandaloneSendPolicy", (), way),
            "name": "signal",
            "label": "Signal",
            "adapter_factory": name("SignalAdapter"),
            "dashboard_description": "Connect through a signal-cli REST bridge.",
            "docs_url": "https://github.com/bbernhard/signal-cli-rest-api",
            "dashboard_env_vars": Tuple { items: places },
            "check_fn": name("check_signal_requirements"),
            "validate_config": name("_validate_config"),
            "is_connected": name("_is_connected"),
            "required_env": ["SIGNAL_HTTP_URL", "SIGNAL_ACCOUNT"],
            "config_connected_fn": new(is_ready, ["http_url"], json!({})),
            "install_hint": "Signal: runtime requirements not met",
            "setup_fn": name("interactive_setup"),
            "cron_deliver_env_var": "SIGNAL_HOME_CHANNEL",
            "standalone_sender_fn": name("standalone_send"),
            "max_message_length": name("MAX_MESSAGE_LENGTH"),
            "emoji": "📡",
            "pii_safe": true,
            "allow_update_command": true,
            "platform_hint": name("_PLATFORM_HINT"),
            "display_tier": "low",
        });
        plug_in(&context, FOLDER, about).await
    }),
];

async fn begin_adapter(bot: &Live<'_>) -> Step<()> {
    begin(bot, bot.other("gateway.config:Platform.SIGNAL")).await?;
    let own = |name: &str| bot.other(&format!("plugins.platforms.signal.adapter:{name}"));
    let (_, extra) = settings_of(bot).await?;
    let setting = |key: &str, usual: Value| extra.get(key).cloned().unwrap_or(usual);
    let people = async |variable: &str, usual: &str| {
        let names: Value = own("_sig_secret").call("", (variable, usual)).await?;
        let items: Vec<String> = own("_parse_comma_list").call("", [names]).await?;
        Ok::<_, HermesError>(Set {
            items,
            is_frozen: false,
        })
    };
    let address = setting("http_url", "http://127.0.0.1:8080".into());
    let address = text_for(&address, "rstrip")?.trim_end_matches('/');
    let account = setting("account", "".into());
    let groups = people("SIGNAL_GROUP_ALLOWED_USERS", "").await?;
    let needs_name = match extra
        .get("require_mention")
        .filter(|needs| !needs.is_null())
    {
        Some(needs) => is_true(needs),
        None => {
            let usual = ("SIGNAL_REQUIRE_MENTION", "false");
            let needs: Option<String> = own("_sig_secret").call("", usual).await?;
            let needs = needs.unwrap_or_default().to_lowercase();
            matches!(needs.as_str(), "1" | "true" | "yes" | "on")
        }
    };
    let hidden: Value = own("redact_phone").call("", [&account]).await?;
    let state = if groups.items.is_empty() {
        "disabled"
    } else {
        "enabled"
    };
    let line = "Signal adapter initialized: url=%s account=%s groups=%s";
    let known = || new("collections:OrderedDict", (), json!({}));
    let fields = json!({
        "http_url": address,
        "account": account,
        "ignore_stories": setting("ignore_stories", true.into()),
        "group_allow_from": groups,
        "require_mention": needs_name,
        // The gateway asks for the right of a person only after a reaction, so the adapter knows these people too.
        "dm_allow_from": people("SIGNAL_ALLOWED_USERS", "*").await?,
        "client": null,
        "_sse_task": null,
        "_health_monitor_task": null,
        "_typing_tasks": {},
        "_typing_failures": {},
        "_typing_skip_until": {},
        "_running": false,
        "_last_sse_activity": 0.0,
        "_sse_response": null,
        "_account_normalized": strip(text_for(&account, "strip")?),
        // Signal sends the own messages back. The times of the last ones say which messages these are.
        "_recent_sent_timestamps": known(),
        "_max_recent_timestamps": 512,
        "_recent_sent_ttl_seconds": 300.0,
        // An answer of a person names the time of the message that it answers.
        "_sent_message_timestamps": known(),
        "_max_sent_message_timestamps": 500,
        "_recipient_uuid_by_number": {},
        "_recipient_number_by_uuid": {},
        "_recipient_cache_lock": new("asyncio:Lock", (), json!({})),
    });
    fill(bot, fields).await?;
    own("logger")
        .call("info", (line, address, hidden, state))
        .await
}
