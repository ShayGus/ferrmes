//! Where the screen is: on the computer of the gateway, or in the place where the commands of the bot run:
//! `bots.desktop.placement`.

use ferrmes_commands::function;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::settings;
use crate::{
    loose::to_text,
    python::strip,
    rules::{
        Call, Rule,
        live::Live,
        values::{Record, is_true},
    },
    step::{Step, new},
};

pub(super) const GATEWAY: &str = "gateway";
pub(super) const TERMINAL: &str = "terminal";
const REFUSED: &str = "refused";

#[derive(Deserialize, Serialize)]
pub(super) struct Place {
    #[serde(rename = "where")]
    pub kind: String,
    pub backend: String,
    pub reason: String,
}

pub const RULES: &[Rule] = &[
    function!("bots.desktop.placement:_setting", |call| {
        settings(&near(&call)).await.map(|settings| {
            let kind = settings.get("placement").filter(|kind| is_true(kind));
            let kind = kind.map(to_text).unwrap_or_default();
            let kind = strip(&kind).to_lowercase();
            match kind.as_str() {
                TERMINAL | GATEWAY => kind,
                _ => "auto".into(),
            }
        })
    }),
    function!("bots.desktop.placement:_terminal_backend", |call| {
        let read = near(&call).other("tools.terminal_tool:_get_env_config");
        async {
            let config = read.part_of("", ()).await?;
            let kind: Value = config.call("get", ["env_type"]).await?;
            Ok(if is_true(&kind) {
                to_text(&kind)
            } else {
                "local".into()
            })
        }
        .await
    }),
    function!("bots.desktop.placement:resolve", |call| {
        find(&near(&call))
            .await
            .map(|place| new("bots.desktop.placement:Placement", (), place))
    }),
    function!("bots.desktop.placement:terminal_environment", |call| {
        let can_make: bool = call.get("create")?;
        shell(&near(&call), can_make)
            .await
            .map(|shell| json!(shell))
    }),
];

fn near(call: &Call) -> Live<'_> {
    Live::name(call, "tools.terminal_tool:_env_lock")
}

/// The place, as another function sees it.
pub(super) async fn place(near: &Live<'_>) -> Step<Place> {
    let place: Record<Place> = near.function("bots.desktop.placement:resolve", ()).await?;
    Ok(place.fields)
}

async fn find(near: &Live<'_>) -> Step<Place> {
    let backend: String = near
        .function("bots.desktop.placement:_terminal_backend", ())
        .await?;
    let place = |kind: &str, reason: String| Place {
        kind: kind.into(),
        backend: backend.clone(),
        reason,
    };
    if backend == "local" {
        let reason = "terminal.backend is local, so the terminal IS the gateway host";
        return Ok(place(GATEWAY, reason.into()));
    }
    let setting: String = near.function("bots.desktop.placement:_setting", ()).await?;
    if setting == GATEWAY {
        return Ok(place(GATEWAY, String::new()));
    }
    if matches!(backend.as_str(), "docker" | "ssh") {
        return Ok(place(TERMINAL, String::new()));
    }
    let flag = "terminal_backends.config:_plugin_env_flag";
    let has_streams: Value = near.function(flag, (&backend, "supports_streams")).await?;
    if has_streams == true {
        let mode: Value = near
            .function("hermes_cli.plugin_isolation:isolation_mode", ())
            .await?;
        let host: Value = near
            .other("hermes_cli.plugin_isolation:ISOLATION_HOST")
            .field("")
            .await?;
        if mode != host {
            return Ok(place(TERMINAL, String::new()));
        }
        return Ok(place(
            REFUSED,
            format!(
                "terminal.backend is {backend}, a plugin that runs in the plugin host (plugins.isolation: host), and \
                 the host cannot hand its sandbox's exec channel to Hermes, so the screen cannot follow it. Set \
                 plugins.isolation: in_process, or bot_desktop.placement: gateway to run the desktop on the gateway \
                 host."
            ),
        ));
    }
    // The person chose a safe place for the work of the bot. So its screen must not quietly be outside of it.
    Ok(place(
        REFUSED,
        format!(
            "terminal.backend is {backend}, which cannot host a screen yet, and running the desktop on the gateway \
             host would put the agent's screen, browser and computer_use outside the sandbox you chose for it. Set \
             bot_desktop.placement: gateway to allow that explicitly."
        ),
    ))
}

/// The place where the commands of this profile run. It makes it when there is none and `can_make` allows it.
async fn shell<'a>(near: &Live<'a>, can_make: bool) -> Step<Option<Live<'a>>> {
    let tool = |name: &str| near.other(&format!("tools.terminal_tool:{name}"));
    let nothing = [Value::Null];
    let task: Value = tool("_resolve_container_task_id")
        .call("", &nothing)
        .await?;
    let kinds = tool("_planned_backends").make("", &nothing).await?;
    let look = tool("_lookup_active_env");
    let find = || near.hold("", look.make("", (&task, Value::Null, &kinds)));
    if let Some(shell) = find().await? {
        return Ok(Some(shell));
    }
    if !can_make {
        return Ok(None);
    }
    // The tool makes it with the same folders and limits as for the commands of the bot.
    let run = tool("terminal_tool");
    run.call_named::<Value>("", ["true"], json!({"task_id": null}))
        .await?;
    find().await
}
