//! How often the agent asks before it does something, as the profile has it. Many programs can change the setting, so
//! the gateway looks for a change and tells the clients.

use serde_json::{Value, json};

use super::{
    super::{
        loose::to_text,
        step::{Step, except, new},
    },
    file,
};
use crate::gateway::rules::{
    Rule,
    live::Live,
    values::{Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!(MODE, |call| {
        mode(&Live::argument(&call, "authority")).await
    }),
    function!("gateway.session_approval_mode:note_approval_mode", |call| {
        let authority = Live::argument(&call, "authority");
        note(&authority, call.get("mode")?).await
    }),
    function!(PUBLISH, |call| {
        let authority = Live::argument(&call, "authority");
        let scope = authority.other(SCOPE);
        scope.within("", [&authority], publish(&authority)).await
    }),
    function!(
        "gateway.session_approval_mode:poll_approval_modes",
        |call| { poll(&Live::argument(&call, "runner")).await }
    ),
];

const MODE: &str = "gateway.session_approval_mode:profile_approval_mode";
const PUBLISH: &str = "gateway.session_approval_mode:publish_approval_mode";
const SCOPE: &str = "gateway.session_authorities:owner_scope";
/// For each profile the state of its file at the last look, and the setting in it.
const SEEN: &str = "gateway.session_approval_mode:_seen";
const LOCK: &str = "gateway.session_approval_mode:_lock";
/// The state of a file that nobody looked at, because the gateway wrote the setting itself.
const UNREAD: &str = "gateway.session_approval_mode:_UNREAD";

/// `manual`, `smart` or `off`.
async fn mode(authority: &Live<'_>) -> Step<Value> {
    let read = async {
        let settings = "approval.context:_get_approval_config";
        let settings = authority.other(settings).part_of("", ()).await?;
        let mode: Value = settings.call("get", ("mode", "manual")).await?;
        let clean = "approval.context:_normalize_approval_mode";
        authority.function(clean, [mode]).await
    };
    authority.other(SCOPE).within("", [authority], read).await
}

/// The gateway changed the setting and tells the clients itself. The next look must not do it again.
async fn note(authority: &Live<'_>, mode: Value) -> Step<Value> {
    let profile = to_text(&authority.field("profile_id").await?);
    let seen = authority.other(SEEN);
    let items = (authority.other(UNREAD), mode);
    let write = seen.call("__setitem__", (profile, Tuple { items }));
    authority.other(LOCK).hold("", write).await
}

/// Tells each client of a chat of this profile what is true now.
async fn publish(authority: &Live<'_>) -> Step<Value> {
    let profile: Value = authority.field("profile_id").await?;
    let sessions = authority.part("sessions").await?;
    let ids: Vec<Value> = sessions.function("builtins:list", [&sessions]).await?;
    let show = authority.other("gateway.session_local:publish_local_session_info");
    for id in ids {
        let Some(live) = sessions.make("get", [&id]).await? else {
            continue;
        };
        // A client that comes later reads it then.
        if !live.part("subscribers").await?.is_true().await? {
            continue;
        }
        let chat = new(
            "gateway.session_contract:SessionRef",
            (&profile, &id),
            json!({}),
        );
        let shown = show.call_named::<Value>("", (authority, chat), json!({"live": live}));
        if let Err(error) = except(shown.await)? {
            tracing::warn!(
                "Approval mode repaint failed for {}: {}",
                to_text(&id),
                error.text()
            );
        }
    }
    Ok(Value::Null)
}

/// Looks at the file of each profile, and reads the setting only when the file changed.
async fn poll(runner: &Live<'_>) -> Step<Value> {
    let all = runner.other("gateway.session_authorities:serving_authorities");
    let all = all.part_of("", [runner]).await?;
    let all = runner.other("builtins:list").part_of("", [all]).await?;
    let mut served = Vec::new();
    for index in 0..all.length().await? {
        let authority = all.part_of("__getitem__", [index]).await?;
        let profile = to_text(&authority.field("profile_id").await?);
        if let Err(error) = except(look(runner, &authority, &profile).await)? {
            tracing::debug!("Approval mode poll failed for {profile}: {}", error.text());
        }
        served.push(profile);
    }
    let seen = runner.other(SEEN);
    let forget = async {
        let known: Vec<String> = seen.function("builtins:list", [&seen]).await?;
        for profile in known.iter().filter(|profile| !served.contains(profile)) {
            seen.call::<Value>("__delitem__", [profile]).await?;
        }
        Ok(Value::Null)
    };
    runner.other(LOCK).hold("", forget).await
}

async fn look(runner: &Live<'_>, authority: &Live<'_>, profile: &String) -> Step<()> {
    let version = authority.other("hermes_cli.config_backend:config_cache_version_or_none");
    let path = file(authority, "config.yaml").await?;
    let version = version.make("", [path]).await?;
    let (seen, lock) = (authority.other(SEEN), authority.other(LOCK));
    let before = lock.hold("", seen.make("get", [profile])).await?;
    if let Some(before) = before {
        let was = before.make("__getitem__", [0]).await?;
        if authority.function("operator:eq", (was, &version)).await? {
            return Ok(());
        }
    }
    let now: Value = authority.function(MODE, [authority]).await?;
    let swap = async {
        let before = seen.make("get", [profile]).await?;
        let items = (version, &now);
        seen.call::<Value>("__setitem__", (profile, Tuple { items }))
            .await?;
        Ok(before)
    };
    let Some(before) = lock.hold("", swap).await? else {
        return Ok(());
    };
    if before.value::<Value>(1).await? == now {
        return Ok(());
    }
    let events = match authority.child("_loop").await? {
        Some(events) => Some(events),
        None => runner.child("_gateway_loop").await?,
    };
    if let Some(events) = events
        && !is_true(&events.call("is_closed", ()).await?)
    {
        let args = (authority.other(PUBLISH), authority);
        events.call::<Value>("call_soon_threadsafe", args).await?;
    }
    Ok(())
}
