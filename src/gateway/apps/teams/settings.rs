//! What the owner of the bot chose for Teams, and which addresses are of Microsoft.

use serde_json::{Value, json};

use super::HERE;
use crate::gateway::{
    commands::{
        function,
        step::{Step, except, read},
    },
    python::{is_true, str_of, strip},
    rules::{Rule, live::Live, values::Tuple},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.teams.adapter:_is_allowed_https_host",
        |call| {
            let has_port_rule: bool = call.get("check_port")?;
            is_of_microsoft(&Live::argument(&call, "url"), has_port_rule).await
        }
    ),
    function!(
        "plugins.platforms.teams.adapter:_is_botframework_attachment_url",
        |call| { is_of_microsoft(&Live::argument(&call, "url"), true).await }
    ),
    function!(
        "plugins.platforms.teams.adapter:_validate_teams_service_url",
        |call| {
            let raw: Value = call.get("raw")?;
            let address = Live::argument(&call, "raw");
            async {
                if !is_true(&raw) || !is_of_microsoft(&address, false).await? {
                    return Ok(None);
                }
                let raw = str_of(&raw);
                Step::Ok(Some(format!("{}/", raw.strip_suffix('/').unwrap_or(&raw))))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.teams.adapter:check_requirements",
        |call| {
            let library = Live::name(&call, "plugins.platforms.teams.adapter:TEAMS_SDK_AVAILABLE");
            async {
                let has_library: Value = library.field("").await?;
                if !is_true(&has_library) {
                    return Ok(has_library);
                }
                library
                    .other(&format!("{HERE}AIOHTTP_AVAILABLE"))
                    .field("")
                    .await
            }
            .await
        }
    ),
    function!("plugins.platforms.teams.adapter:validate_config", |call| {
        is_complete(&Live::argument(&call, "config")).await
    }),
    function!("plugins.platforms.teams.adapter:is_connected", |call| {
        let config = Live::argument(&call, "config");
        config
            .function::<Value>(&format!("{HERE}validate_config"), [&config])
            .await
    }),
    function!("plugins.platforms.teams.adapter:_env_enablement", |call| {
        first_settings(&Live::name(
            &call,
            "plugins.platforms.teams.adapter:_seed_extra_from_env",
        ))
        .await
    }),
    function!(
        "plugins.platforms.teams.adapter:TeamsAdapter._parse_require_mention",
        |call| {
            let config = Live::argument(&call, "config");
            async {
                let args = (
                    config.given("config.extra"),
                    "require_mention",
                    "TEAMS_REQUIRE_MENTION",
                    false,
                );
                let value: Value = config
                    .function(&format!("{HERE}_extra_or_secret"), args)
                    .await?;
                Step::Ok(match value {
                    Value::Bool(value) => value,
                    value => {
                        let value = strip(&str_of(&value)).to_lowercase();
                        !["false", "0", "no", "off"].contains(&value.as_str())
                    }
                })
            }
            .await
        }
    ),
];

/// Whether an address is one of the servers of Microsoft that may get the key of the bot. Each customer of Microsoft can
/// have an address with the same end, so the whole name counts.
pub(super) async fn is_of_microsoft(address: &Live<'_>, has_port_rule: bool) -> Step<bool> {
    const HOSTS: [&str; 2] = [
        "smba.trafficmanager.net",
        "smba.infra.gov.teams.microsoft.us",
    ];
    let work = async {
        let parts = address
            .other(&format!("{HERE}urlparse"))
            .part_of("", [address])
            .await?;
        let names = ["scheme", "hostname"];
        let kind_and_host: Tuple<(String, Option<String>)> = read(&parts, &names).await?;
        let (kind, host) = kind_and_host.items;
        if kind != "https" {
            return Ok(false);
        }
        if has_port_rule {
            let port: Option<u16> = parts.field("port").await?;
            if port.is_some_and(|port| port != 443) {
                return Ok(false);
            }
        }
        Step::Ok(host.is_some_and(|host| HOSTS.contains(&host.as_str())))
    };
    Ok(except(work.await)?.unwrap_or(false))
}

/// Whether the login has all of its parts. The parts stay in Python.
async fn is_complete(config: &Live<'_>) -> Step<bool> {
    let login = config
        .other(&format!("{HERE}_credentials"))
        .part_of("", [config])
        .await?;
    config.function("builtins:all", [login]).await
}

/// The settings that come only from variables, for a gateway without the library.
async fn first_settings(read: &Live<'_>) -> Step<Value> {
    let number = read.other("builtins:int");
    let names = json!({"$tuple": [
        {"$tuple": ["TEAMS_CLIENT_ID", "client_id", null]},
        {"$tuple": ["TEAMS_CLIENT_SECRET", "client_secret", null]},
        {"$tuple": ["TEAMS_TENANT_ID", "tenant_id", null]},
        {"$tuple": ["TEAMS_PORT", "port", number]},
        {"$tuple": ["TEAMS_SERVICE_URL", "service_url", null]},
    ]});
    let settings = read
        .part_of_named("", [names], json!({"home_env": "TEAMS_HOME_CHANNEL"}))
        .await?;
    for part in ["client_id", "client_secret", "tenant_id"] {
        let Some(part) = settings.make("get", [part]).await? else {
            return Ok(Value::Null);
        };
        if !part.is_true().await? {
            return Ok(Value::Null);
        }
    }
    Ok(json!(settings))
}
