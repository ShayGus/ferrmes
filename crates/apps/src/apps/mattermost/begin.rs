//! The settings of the server when the gateway starts, and the entry of this app in the list of the chat apps.

use serde_json::{Value, json};

use super::{app, own};
use crate::{
    apps::kit::{begin, fill, plug_in, text_for},
    commands::step::new,
    python::is_true,
    rules::{HermesError, Rule, live::Live, macros::flow, values::Tuple},
};

const FOLDER: &str = "plugins.platforms.mattermost";

pub const RULES: &[Rule] = &[
    app!("__init__", |bot| async {
        begin(bot, bot.other("gateway.config:Platform.MATTERMOST")).await?;
        let config = bot.given("config");
        let place: Tuple<(String, Value)> = own(bot, "_url_and_token").call("", [&config]).await?;
        let (address, token) = place.items;
        // "thread" puts each answer below the message of the person.
        let mode: Value = config.call("extra.get", ("reply_mode", "")).await?;
        let mode: Value = if is_true(&mode) {
            mode
        } else {
            let usual = ("MATTERMOST_REPLY_MODE", "off");
            own(bot, "_get_scoped_secret").call("", usual).await?
        };
        let fields = json!({
            "_base_url": address.trim_end_matches('/'),
            "_token": token,
            "_bot_user_id": "",
            "_bot_username": "",
            "_session": null,
            "_ws": null,
            "_ws_task": null,
            "_reconnect_task": null,
            "_closing": false,
            "_reply_mode": text_for(&mode, "lower")?.to_lowercase(),
            "_last_post_status": null,
            "_last_post_error": "",
            "_user_is_bot_cache": {},
            "_dedup": new("plugins.platforms.mattermost.adapter:MessageDeduplicator", (), json!({})),
        });
        fill(bot, fields).await
    }),
    flow!(
        "plugins.platforms.mattermost.adapter:_apply_yaml_config",
        |call| async {
            let settings = Live::argument(call, "mattermost_cfg");
            let apply = own(&settings, "_apply_yaml_bridge");
            let names = own(&settings, "_YAML_BRIDGE");
            Ok::<_, HermesError>(apply.make("", (settings, names)).await?)
        }
    ),
    flow!(
        "plugins.platforms.mattermost.adapter:register",
        |call| async {
            let context = Live::argument(call, "ctx");
            let name = |name: &str| own(&context, name);
            let places = [
                "MATTERMOST_URL",
                "MATTERMOST_TOKEN",
                "MATTERMOST_ALLOWED_USERS",
            ];
            let about = json!({
                "name": "mattermost",
                "label": "Mattermost",
                "adapter_factory": name("MattermostAdapter"),
                "dashboard_description": "Connect Hermes to Mattermost channels and direct messages.",
                "docs_url": "https://mattermost.com/deploy/",
                "dashboard_env_vars": Tuple { items: places },
                "check_fn": name("check_mattermost_requirements"),
                "validate_config": name("validate_mattermost_config"),
                "is_connected": name("_is_connected"),
                "required_env": ["MATTERMOST_URL", "MATTERMOST_TOKEN"],
                "install_hint": "pip install aiohttp",
                "setup_fn": name("interactive_setup"),
                "apply_yaml_config_fn": name("_apply_yaml_config"),
                "cron_deliver_env_var": "MATTERMOST_HOME_CHANNEL",
                "standalone_sender_fn": name("_standalone_send"),
                "max_message_length": name("MAX_POST_LENGTH"),
                "emoji": "💬",
                "allow_update_command": true,
                "platform_hint": name("_PLATFORM_HINT"),
                "display_tier": "medium",
            });
            plug_in(&context, FOLDER, about).await
        }
    ),
];
