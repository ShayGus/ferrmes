//! What the owner of the bot chose for Google Chat.

use serde_json::{Value, json};

use super::HERE;
use crate::gateway::{
    apps::text::text_of,
    commands::{function, step::Step},
    pattern::{Pattern, group},
    python::{is_true, str_of, strip, whole_number},
    rules::{HermesError, Rule, live::Live, values::Tuple},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.google_chat.adapter:_adc_would_borrow_foreign_credentials",
        |call| {
            let any = Live::name(
                &call,
                "plugins.platforms.google_chat.adapter:is_multiplex_active",
            );
            async {
                if !any.call::<bool>("", ()).await? {
                    return Ok(false);
                }
                for name in [
                    "GOOGLE_CHAT_SERVICE_ACCOUNT_JSON",
                    "GOOGLE_APPLICATION_CREDENTIALS",
                ] {
                    let key = any
                        .other(&format!("{HERE}os.environ.get"))
                        .make("", [name])
                        .await?;
                    if has(key.as_ref()).await? {
                        return Ok(true);
                    }
                }
                Step::Ok(false)
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._int_setting",
        |call| {
            let (key, name, default): (String, String, Value) = (
                call.get("key")?,
                call.get("env_name")?,
                call.get("default")?,
            );
            let extra = Live::argument(&call, "extra");
            async {
                let mut value: Value = extra.call("get", [key]).await?;
                if !is_true(&value) {
                    value = variable(&extra, &name, Some(str_of(&default))).await?;
                }
                Step::Ok(whole_number(&value).map_or(default, Value::from))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._str_setting",
        |call| {
            let (key, name, other): (String, String, String) = (
                call.get("key")?,
                call.get("env_name")?,
                call.get("fallback")?,
            );
            let extra = Live::argument(&call, "extra");
            async {
                let mut value: Value = extra.call("get", [key]).await?;
                if !is_true(&value) {
                    value = variable(&extra, &name, Some(String::new())).await?;
                }
                let value = if is_true(&value) {
                    str_of(&value)
                } else {
                    other
                };
                Step::Ok(strip(&value).to_owned())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._validate_config",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let mut words = Vec::new();
                for name in ["project_id", "subscription_name", "http_events_url"] {
                    let value: Value = me.call("config.extra.get", [name]).await?;
                    words.push(strip(&text_of(Some(&value))).to_owned());
                }
                place(&words[0], &words[1], &words[2])
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:_validate_config",
        |call| {
            let config = Live::argument(&call, "config");
            async {
                let Some(extra) = config.child("extra").await? else {
                    return Ok(false);
                };
                if !extra.is_true().await? {
                    return Ok(false);
                }
                let has = async |name: &str| {
                    let value: Value = extra.call("get", [name]).await?;
                    Step::Ok(is_true(&value))
                };
                Step::Ok(
                    has("http_events_url").await?
                        || has("project_id").await? && has("subscription_name").await?,
                )
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:_env_inbound_settings",
        |call| {
            let read = Live::name(
                &call,
                "plugins.platforms.google_chat.adapter:_get_scoped_secret",
            );
            async {
                let either = async |one: &str, other: &str| match variable(&read, one, None).await?
                {
                    value if is_true(&value) => Ok(value),
                    _ => variable(&read, other, None).await,
                };
                let project = either("GOOGLE_CHAT_PROJECT_ID", "GOOGLE_CLOUD_PROJECT").await?;
                let list = either("GOOGLE_CHAT_SUBSCRIPTION_NAME", "GOOGLE_CHAT_SUBSCRIPTION");
                let list = list.await?;
                let address = variable(&read, "GOOGLE_CHAT_HTTP_EVENTS_URL", None).await?;
                Step::Ok(json!({"$tuple": [project, list, address]}))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:_env_inbound_configured",
        |call| {
            let read = Live::name(
                &call,
                "plugins.platforms.google_chat.adapter:_env_inbound_settings",
            );
            read.call::<Place>("", ())
                .await
                .map(|place| is_complete(&place))
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:_check_for_registry",
        |call| {
            let check = Live::name(
                &call,
                "plugins.platforms.google_chat.adapter:check_google_chat_requirements",
            );
            async {
                Step::Ok(
                    check.call::<bool>("", ()).await?
                        && check
                            .function(&format!("{HERE}_env_inbound_configured"), ())
                            .await?,
                )
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:_is_connected",
        |call| {
            let config = Live::argument(&call, "config");
            async {
                let is_on: Option<Value> = config.known_field("enabled").await?;
                Step::Ok(
                    is_on.as_ref().is_some_and(is_true)
                        && config
                            .function(&format!("{HERE}_validate_config"), [&config])
                            .await?,
                )
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:_env_enablement",
        |call| {
            first_settings(&Live::name(
                &call,
                "plugins.platforms.google_chat.adapter:_get_scoped_secret",
            ))
            .await
        }
    ),
];

/// The project, the list of new messages, and the address for messages that Google sends itself.
type Place = Tuple<(Value, Value, Value)>;

async fn has(value: Option<&Live<'_>>) -> Step<bool> {
    match value {
        Some(value) => value.is_true().await,
        None => Ok(false),
    }
}

/// A variable of the profile.
async fn variable(any: &Live<'_>, name: &str, default: Option<String>) -> Step<Value> {
    let read = any.other(&format!("{HERE}_get_scoped_secret"));
    match default {
        Some(default) => read.call("", (name, default)).await,
        None => read.call("", [name]).await,
    }
}

fn is_complete(place: &Place) -> bool {
    let (project, list, address) = &place.items;
    is_true(address) || is_true(project) && is_true(list)
}

/// Checks where the bot gets its messages. `None` in place of a list is an address that Google calls.
fn place(project: &str, list: &str, address: &str) -> Step<Value> {
    static NAME: Pattern = Pattern::new(
        r"^projects/(?P<project>[^/]+)/subscriptions/(?P<sub>[^/]+)$",
        "",
    );
    let wrong = |text: &str| Err(HermesError::new("builtins:ValueError", text));
    if !list.is_empty() {
        let found = NAME.fits_at(list, 0);
        let Some(own) = found.as_ref().and_then(|found| group(found, 1)) else {
            return wrong(
                "GOOGLE_CHAT_SUBSCRIPTION_NAME must match 'projects/<project>/subscriptions/<sub>'.",
            );
        };
        if !project.is_empty() && own != project {
            return wrong(
                "project_id in GOOGLE_CHAT_PROJECT_ID does not match the project embedded in GOOGLE_CHAT_SUBSCRIPTION_NAME.",
            );
        }
        return Ok(json!({"$tuple": [own, list]}));
    }
    if !address.is_empty() {
        return Ok(json!({"$tuple": [project, null]}));
    }
    if project.is_empty() {
        return wrong("GOOGLE_CHAT_PROJECT_ID (or GOOGLE_CLOUD_PROJECT) is not set.");
    }
    wrong(
        "GOOGLE_CHAT_SUBSCRIPTION_NAME (or GOOGLE_CHAT_SUBSCRIPTION) is not set. Set GOOGLE_CHAT_HTTP_EVENTS_URL for HTTP callback mode.",
    )
}

/// The settings that come only from variables. The key of the account stays in Python.
async fn first_settings(read: &Live<'_>) -> Step<Value> {
    if !read
        .function::<bool>(&format!("{HERE}_env_inbound_configured"), ())
        .await?
    {
        return Ok(Value::Null);
    }
    let Tuple { items: place } = read
        .function::<Place>(&format!("{HERE}_env_inbound_settings"), ())
        .await?;
    let settings = read.other("builtins:dict").part_of("", ()).await?;
    let rows = [
        ("project_id", place.0),
        ("subscription_name", place.1),
        ("http_events_url", place.2),
    ];
    for (name, value) in rows {
        if is_true(&value) {
            settings.put("", name, value).await?;
        }
    }
    for name in [
        "GOOGLE_CHAT_SERVICE_ACCOUNT_JSON",
        "GOOGLE_APPLICATION_CREDENTIALS",
    ] {
        let key = read.make("", [name]).await?;
        if has(key.as_ref()).await? {
            settings.put("", "service_account_json", key).await?;
            break;
        }
    }
    let names = json!({"$tuple": [
        {"$tuple": ["GOOGLE_CHAT_HTTP_EVENTS_AUDIENCE", "http_events_audience", null]},
        {"$tuple": ["GOOGLE_CHAT_HTTP_EVENTS_SERVICE_ACCOUNT_EMAIL", "http_events_service_account_email", null]},
        {"$tuple": ["GOOGLE_CHAT_MAX_MESSAGES", "max_messages", null]},
        {"$tuple": ["GOOGLE_CHAT_MAX_BYTES", "max_bytes", null]},
        {"$tuple": ["GOOGLE_CHAT_BOOTSTRAP_SPACES", "bootstrap_spaces", null]},
        {"$tuple": ["GOOGLE_CHAT_DEBUG_RAW", "debug_raw", null]},
    ]});
    let more = read
        .other(&format!("{HERE}_seed_extra_from_env"))
        .part_of_named("", [names], json!({"home_env": "GOOGLE_CHAT_HOME_CHANNEL"}))
        .await?;
    settings.call::<Value>("update", [more]).await?;
    Ok(json!(settings))
}
