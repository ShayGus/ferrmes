//! The settings of the business account when the gateway starts, and the entry of this app in the list of the chat apps.

use serde_json::{Map, Value, json};

use super::MODULE;
use crate::{
    apps::kit::{begin, fill, plug_in, settings_of, word_of},
    commands::step::{Step, new},
    python::{is_true, str_of, strip},
    rules::{Rule, live::Live, macros::flow, values::Tuple},
};

const FOLDER: &str = "plugins.platforms.whatsapp_cloud";

pub const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.whatsapp_cloud.adapter:WhatsAppCloudAdapter.__init__",
        |call| async { begin_adapter(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.whatsapp_cloud.adapter:register",
        |call| async {
            let context = Live::argument(call, "ctx");
            let name = |name: &str| own(&context, name);
            let is_ready = "plugins.platforms.whatsapp_cloud.adapter:config_connected_extra";
            let about = json!({
                "name": "whatsapp_cloud",
                "label": "WhatsApp Business (Cloud)",
                "adapter_factory": name("WhatsAppCloudAdapter"),
                "dashboard_label": "WhatsApp Cloud API",
                "dashboard_description": "Use Hermes via Meta's hosted WhatsApp Cloud API (no local bridge).",
                "docs_url": "https://hermes-agent.nousresearch.com/docs/user-guide/messaging/whatsapp-cloud",
                "check_fn": name("check_whatsapp_cloud_requirements"),
                "is_connected": name("_is_connected"),
                "config_connected_fn": new(is_ready, ("phone_number_id", "access_token"), json!({})),
                "required_env": ["WHATSAPP_CLOUD_PHONE_NUMBER_ID", "WHATSAPP_CLOUD_ACCESS_TOKEN"],
                "install_hint": "aiohttp/httpx missing — reinstall hermes-agent",
                "setup_fn": name("_interactive_setup"),
                "cron_deliver_env_var": "WHATSAPP_CLOUD_HOME_CHANNEL",
                "emoji": "📱",
                "allow_update_command": false,
                "platform_hint": name("_PLATFORM_HINT"),
                "display_tier": "low",
            });
            plug_in(&context, FOLDER, about).await
        }
    ),
];

fn own<'a>(near: &Live<'a>, name: &str) -> Live<'a> {
    near.other(&format!("{MODULE}:{name}"))
}

/// The value of a key, or the usual one of the module.
async fn or_usual(
    near: &Live<'_>,
    extra: &Map<String, Value>,
    key: &str,
    usual: &str,
) -> Step<Value> {
    match extra.get(key) {
        Some(value) => Ok(value.clone()),
        None => own(near, usual).field("").await,
    }
}

/// The first of these that says something: the setting, the variables and the usual word.
async fn policy(
    bot: &Live<'_>,
    setting: Option<&Value>,
    variables: [&str; 2],
    usual: &str,
) -> Step<String> {
    let mut found = setting.cloned().unwrap_or_default();
    for variable in variables {
        if !is_true(&found) {
            found = own(bot, "_get_wsecret").call("", [variable]).await?;
        }
    }
    let found = if is_true(&found) {
        str_of(&found)
    } else {
        usual.to_owned()
    };
    Ok(strip(&found).to_lowercase())
}

/// The people or the groups that can write, in the form that the messages have.
async fn allowed<'a>(bot: &Live<'a>, given: Value) -> Step<Live<'a>> {
    let all = bot.part_of("_coerce_allow_list", [given]).await?;
    bot.part_of("_normalize_allow_ids", [all]).await
}

async fn begin_adapter(bot: &Live<'_>) -> Step<()> {
    begin(bot, bot.other("gateway.config:Platform.WHATSAPP_CLOUD")).await?;
    let (settings, extra) = settings_of(bot).await?;
    let mut fields = json!({});
    for key in [
        "phone_number_id",
        "access_token",
        "app_id",
        "app_secret",
        "waba_id",
        "verify_token",
    ] {
        // An empty setting is not the word "None", because everybody can guess that password.
        fields[format!("_{key}")] = word_of(&extra, key).into();
    }
    let host = extra
        .get("webhook_host")
        .filter(|host| is_true(host))
        .cloned();
    let host = match host {
        Some(host) => host,
        None => own(bot, "DEFAULT_WEBHOOK_HOST").field("").await?,
    };
    let port = or_usual(bot, &extra, "webhook_port", "DEFAULT_WEBHOOK_PORT").await?;
    let path = or_usual(bot, &extra, "webhook_path", "DEFAULT_WEBHOOK_PATH").await?;
    let health = extra
        .get("health_path")
        .cloned()
        .unwrap_or_else(|| "/health".into());
    let version = or_usual(bot, &extra, "api_version", "DEFAULT_API_VERSION").await?;
    let read = own(bot, "_get_wsecret");
    let variables = Tuple {
        items: ("WHATSAPP_CLOUD_ALLOW_FROM", "WHATSAPP_CLOUD_ALLOWED_USERS"),
    };
    let people = bot
        .call("_select_dm_allowlist", (&settings, variables, &read))
        .await?;
    let people = allowed(bot, people).await?;
    let is_limited = people.is_true().await?
        && !is_true(&own(bot, "_cloud_allow_all_opted_in").call("", ()).await?);
    let usual = if is_limited { "allowlist" } else { "open" };
    let keys = Tuple {
        items: ("group_allow_from", "groupAllowFrom"),
    };
    let variables = Tuple {
        items: ("WHATSAPP_CLOUD_GROUP_ALLOW_FROM",),
    };
    let groups = bot
        .part_of("_select_allowlist", (&settings, keys, variables, &read))
        .await?;
    let more = json!({
        "_webhook_host": is_true(&host).then(|| str_of(&host)),
        "_webhook_port": bot.function::<Value>("builtins:int", [port]).await?,
        "_webhook_path": bot.call::<Value>("_normalize_path", [path]).await?,
        "_health_path": bot.call::<Value>("_normalize_path", [health]).await?,
        "_api_version": str_of(&version),
        "_reply_prefix": extra.get("reply_prefix"),
        "_allow_from": people,
        "_dm_policy": policy(
            bot, extra.get("dm_policy"), ["WHATSAPP_CLOUD_DM_POLICY", "WHATSAPP_DM_POLICY"], usual,
        ).await?,
        "_group_policy": policy(
            bot, extra.get("group_policy"), ["WHATSAPP_CLOUD_GROUP_POLICY", "WHATSAPP_GROUP_POLICY"], "open",
        ).await?,
        "_group_allow_from": allowed(bot, groups.value(1).await?).await?,
        "_mention_patterns": bot.part_of("_compile_mention_patterns", ()).await?,
        "_duplicate_count": 0,
        "_accepted_count": 0,
        "_rejected_signature_count": 0,
        "_warned_no_ffmpeg": false,
        "_runner": null,
        "_http_client": null,
    });
    if let (Some(fields), Value::Object(more)) = (fields.as_object_mut(), more) {
        fields.extend(more);
    }
    // The oldest entry of these goes when there are too many.
    for name in [
        "_seen_wamids",
        "_last_inbound_wamid_by_chat",
        "_clarify_state",
        "_exec_approval_state",
        "_slash_confirm_state",
    ] {
        fields[name] = new("collections:OrderedDict", (), json!({}));
    }
    fill(bot, fields).await
}
