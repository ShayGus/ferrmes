//! The state of each bot, for a person who changed its settings.

use serde_json::{Map, Value, json};

use super::{HOME_SCOPE, apps_in, gateway, get, keys, name_of, of_profile, own};
use crate::gateway::{
    profiles::{
        http::ask,
        served::{SERVED, dict_or_new, is_set},
    },
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth},
    },
};

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(gateway!("_secondary_running_platforms"), &[], |call| {
        Box::pin(async move {
            let profile: String = call.get("profile_name")?;
            let apps = running(&own(&call), &profile).await;
            Some(Answer::result(
                apps.map(|apps| json!({"$set": apps, "frozen": false})),
            ))
        })
    }),
    Rule::flow(gateway!("_primary_platform_states"), &[], |call| {
        Box::pin(async move { Some(Answer::result(first(&call).await)) })
    }),
    Rule::flow(gateway!("_secondary_platform_states"), &[], |call| {
        Box::pin(async move { Some(Answer::result(other(&call).await)) })
    }),
];

/// The apps of a profile that have a bot, or one that connects again.
pub(super) async fn running(own: &Live<'_>, profile: &str) -> Result<Vec<Value>, HermesError> {
    let mut all = Vec::new();
    for field in ["_profile_adapters", "_profile_failed_platforms"] {
        if let Some(bots) = of_profile(own, field, profile).await? {
            for app in keys(&bots).await? {
                if !all.contains(&app) {
                    all.push(app);
                }
            }
        }
    }
    Ok(all)
}

/// `unavailable` means that the person wants the bot and that it cannot run: a missing plugin, a token that another
/// profile has, or a login that failed. A restart helps only then.
async fn first(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let live = apps_in(&own, "adapters").await?;
    let waiting = apps_in(&own, "_failed_platforms").await?;
    let settings = own.part("config.platforms").await?;
    let mut states = Map::new();
    for app in keys(&settings).await? {
        let state = if live.contains(&app) {
            "connected"
        } else if waiting.contains(&app) {
            "retrying"
        } else {
            let config = settings.part_of("__getitem__", [&app]).await?;
            if is_set(&config, "enabled").await? {
                let args = json!([app, config]);
                let Truth(is_wanted) = own.call("_primary_platform_wanted", args).await?;
                if is_wanted {
                    "unavailable"
                } else {
                    "not_configured"
                }
            } else {
                "disabled"
            }
        };
        states.insert(name_of(&app).to_owned(), json!(state));
    }
    let blocked = dict_or_new(&own, "_primary_blocked_platforms").await?;
    for name in keys(&blocked).await? {
        let name = name.as_str().unwrap_or_default();
        states.entry(name).or_insert_with(|| json!("unavailable"));
    }
    Ok(Value::Object(states))
}

async fn other(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let profile: String = call.get("profile_name").unwrap_or_default();
    let config = of_profile(&own, "_profile_configs", &profile).await?;
    let home = dict_or_new(&own, SERVED).await?;
    let home: Value = home.call("get", [&profile]).await?;
    let Some(config) = config.filter(|_| !home.is_null()) else {
        return Ok(json!({}));
    };
    let apps = async |field| match of_profile(&own, field, &profile).await? {
        Some(bots) => keys(&bots).await,
        None => Ok(Vec::new()),
    };
    let live = apps("_profile_adapters").await?;
    let waiting = apps("_profile_failed_platforms").await?;
    let settings = config.part("platforms").await?;
    let work = async {
        let mut states = Map::new();
        for app in keys(&settings).await? {
            let state = if live.contains(&app) {
                "connected"
            } else if waiting.contains(&app) {
                "retrying"
            } else {
                let Some(config) = get(&settings, &app).await? else {
                    continue;
                };
                unused(call, &app, &config).await?
            };
            states.insert(name_of(&app).to_owned(), json!(state));
        }
        Ok(Value::Object(states))
    };
    let scope = Live::name(call, HOME_SCOPE);
    let no_secrets = json!({"hydrate_secrets": false});
    scope.within_named("", [home], no_secrets, work).await
}

/// Why an app of another profile has no bot.
async fn unused(call: &Call, app: &Value, config: &Live<'_>) -> Result<&'static str, HermesError> {
    if !is_set(config, "enabled").await? {
        return Ok("disabled");
    }
    // The bot of the first profile gets the messages of these apps for all profiles.
    let shared = Object::name("gateway.config:SHARED_LISTENER_MIRROR_PLATFORMS");
    let name = name_of(app);
    if name == "relay" || ask(call, "operator:contains", json!([shared, name])).await? {
        return Ok("shared");
    }
    let has_token = "gateway.run:_platform_has_bot_credential";
    let Truth(has_token) = ask(call, has_token, json!([app, config])).await?;
    Ok(if has_token {
        "unavailable"
    } else {
        "not_configured"
    })
}
