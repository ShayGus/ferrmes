//! Where a chat goes when the user hands it over to another app: the home chat of that app.

use super::Result;
use crate::gateway::rules::{HermesError, Rule, live::Live};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.handoff_target:HandoffTargetError.__init__",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let start = this.other("builtins:ValueError.__init__");
            start.run("", (&this, this.given("reason"))).await?;
            this.set("reason", this.given("reason")).await?;
            this.set("platform", this.given("platform")).await
        }
    ),
    flow!(
        "gateway.handoff_target:_relay_fronts",
        &[],
        |call, platform_name: String| async {
            let config = Live::argument(call, "config");
            is_behind_relay(&config, &platform_name).await
        }
    ),
    flow!(
        "gateway.handoff_target:resolve_handoff_home",
        &[],
        |call, platform_name: String| async {
            let any = Live::argument(call, "platform_name");
            let no = |reason: &str| {
                let class = "gateway.handoff_target:HandoffTargetError";
                let error = HermesError::new(class, reason).with("reason", reason);
                Err(error.with("platform", platform_name.clone()))
            };
            let app = any.other("gateway.config:Platform");
            let app = match app.part_of("", [&platform_name]).await {
                Err(error) if error.is("builtins:ValueError") => return no("unknown_platform"),
                app => app?,
            };
            let config = any.other("gateway.handoff_target:gateway_config.load_gateway_config");
            let config = config.part_of("", ()).await?;
            let is_on = is_on(&config, &app).await?;
            if !is_on && !is_behind_relay(&config, &platform_name).await? {
                return no("platform_not_enabled");
            }
            let home = config.make("get_home_channel", [&app]).await?;
            match home {
                Some(home) if home.is_true().await? && home.is_on("chat_id").await? => Ok(home),
                _ => no("no_home_channel"),
            }
        }
    ),
];

async fn is_on(config: &Live<'_>, app: &Live<'_>) -> Result<bool> {
    match config.make("platforms.get", [app]).await? {
        Some(settings) => settings.is_on("enabled").await,
        None => Ok(false),
    }
}

/// Whether messages for this app go through a relay. Then only the relay is in the settings.
async fn is_behind_relay(config: &Live<'_>, name: &str) -> Result<bool> {
    let relay = config.other("gateway.config:Platform.RELAY");
    if !is_on(config, &relay).await? {
        return Ok(false);
    }
    let apps = config.other("gateway.relay:relay_platform_identities");
    for app in apps.part_of("", ()).await?.items().await? {
        if app.value::<String>(0).await? == name {
            return Ok(true);
        }
    }
    Ok(false)
}
