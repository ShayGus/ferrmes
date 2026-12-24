//! `/reload` of a terminal reads the keys and passwords of the profile again, and `/agents pause` stops new helpers of
//! the agents.

use std::collections::HashSet;

use serde_json::{Value, json};

use super::{
    super::{
        picker::has,
        step::{Step, new, refusal},
    },
    Params, authorize, check_names, home, in_thread,
    keep::{Request, profile_home},
};
use crate::gateway::rules::{Rule, live::Live, values::is_true};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_tui_ops:_multiplexed", |call| {
        has_many_profiles(&Live::argument(&call, "authority")).await
    }),
    function!(RELOAD, |call| {
        let request = Request {
            client: Live::argument(&call, "connection"),
            chat: Live::argument(&call, "ref"),
            params: call.get("params")?,
        };
        reload(&request).await
    })
    .in_step(),
    function!(READ, |call| {
        read_again(&Live::argument(&call, "authority")).await
    }),
    function!(PAUSE, |call| {
        let client = Live::argument(&call, "connection");
        let chat = Live::argument(&call, "ref");
        pause(&client, &chat, &call.get("params")?).await
    })
    .in_step(),
];

pub(super) const RELOAD: &str = "gateway.session_tui_ops:reload_env";
const READ: &str = "gateway.session_tui_ops:reload_env.<locals>.reload";
pub(super) const PAUSE: &str = "gateway.session_tui_ops:pause_delegation";

/// Whether each turn has the keys of its own profile only.
async fn has_many_profiles(authority: &Live<'_>) -> Step<bool> {
    let many = "runner.config.multiplex_profiles";
    let many: Option<Value> = authority.known_field(many).await?;
    Ok(many.as_ref().is_some_and(is_true))
}

async fn reload(request: &Request<'_>) -> Step<Value> {
    let names = ["session_id", "profile"];
    request.live(&names, "session:control").await?;
    let client = &request.client;
    let known = json!({"authority": client.part("authority").await?});
    let read = client.callback(READ, known, &[]).await?;
    let count: i64 = in_thread(client, [read]).await?;
    Ok(json!({"updated": count}))
}

/// The number of the keys that have another value now.
async fn read_again(authority: &Live<'_>) -> Step<Value> {
    if !has_many_profiles(authority).await? {
        let read = "hermes_cli.config:reload_env";
        return authority.function(read, ()).await;
    }
    // The program has the keys of all profiles, so only those of this profile are read again.
    let home = profile_home(authority).await?;
    let keys = async || -> Step<Params> {
        let keys = new(
            "agent.secret_scope:build_profile_secret_scope",
            [&home],
            json!({}),
        );
        authority.function("builtins:dict", [keys]).await
    };
    let before = keys().await?;
    let file = new("operator:truediv", (&home, ".env"), json!({}));
    let forget = "hermes_cli.profile_env:invalidate_env_file_cache";
    authority.function::<Value>(forget, [file]).await?;
    for name in [
        "reset_secret_source_cache",
        "hydrate_profile_secret_sources",
    ] {
        let name = format!("hermes_cli.env_loader:{name}");
        authority.function::<Value>(&name, [&home]).await?;
    }
    let after = keys().await?;
    let names: HashSet<_> = before.keys().chain(after.keys()).collect();
    let changed = names
        .into_iter()
        .filter(|name| before.get(*name) != after.get(*name));
    Ok(changed.count().into())
}

/// No agent of this gateway starts a new helper until a person allows it again. The helpers that work now go on.
async fn pause(client: &Live<'_>, chat: &Live<'_>, params: &Params) -> Step<Value> {
    check_names(params, &["paused", "profile", "session_id"])?;
    let is_paused = match params.get("paused") {
        None => true,
        Some(Value::Bool(is_paused)) => *is_paused,
        Some(_) => return Err(refusal("invalid_params")),
    };
    if is_true(&chat.field("session_id").await?) {
        authorize(client, chat, params, "session:control").await?;
    } else {
        if !has(&client.part("actor").await?, "session:control").await? {
            return Err(refusal("permission_denied"));
        }
        let profile = params.get("profile").filter(|profile| !profile.is_null());
        if profile.is_some_and(|profile| !profile.is_string()) {
            return Err(refusal("invalid_params"));
        }
        if let Some(profile) = profile.filter(|profile| is_true(profile)) {
            let own = home(&client.part("authority").await?).await?;
            let matches = "hermes_cli.profiles:profile_matches_home";
            if !is_true(&client.function(matches, (profile, own)).await?) {
                return Err(refusal("profile_mismatch"));
            }
        }
    }
    let set = "agent.subagents.registry:set_spawn_paused";
    let is_paused: Value = client.function(set, [is_paused]).await?;
    Ok(json!({"paused": is_paused}))
}
