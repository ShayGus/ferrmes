//! What more than one command needs: the agent of a chat, the bot that answers, and the settings.

use serde_json::{Value, json};

use super::{
    command::Place,
    step::{Step, except},
};
use crate::gateway::rules::{
    Rule,
    live::Live,
    values::{Object, is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._cached_agent_for",
        |call| {
            let gateway = Live::argument(&call, "self");
            let key = call.get("session_key")?;
            let agent = cached(&gateway, key, call.get("lockless_fallback")?).await;
            agent.map(|agent| json!(agent))
        }
    ),
    function!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._resident_agent_for",
        |call| {
            let gateway = Live::argument(&call, "self");
            let agent = resident(&gateway, call.get("session_key")?).await;
            agent.map(|agent| json!(agent))
        }
    ),
    function!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._session_db_unavailable_reply",
        |call| {
            let any = Live::name(&call, "agent.i18n:t");
            no_database(&any).await
        }
    ),
    function!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._reply_metadata",
        |call| {
            let gateway = Live::argument(&call, "self");
            let event = Live::argument(&call, "event");
            reply_metadata(&gateway, &event).await
        }
    ),
    function!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._adapter_and_key_for",
        |call| {
            let gateway = Live::argument(&call, "self");
            let event = Live::argument(&call, "event");
            app_and_key(&gateway, &event).await
        }
    ),
    function!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._checkpoint_manager",
        |call| {
            let gateway = Live::argument(&call, "self");
            let manager = checkpoints(&gateway, Live::optional(&call, "source")).await;
            manager.map(|manager| json!(manager))
        }
    ),
    function!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._typed_command_prefix_for",
        |call| {
            let gateway = Live::argument(&call, "self");
            let app = Live::argument(&call, "platform");
            typed_prefix(&gateway, &app).await
        }
    ),
    function!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._terminal_cwd",
        |call| {
            let any = Live::name(&call, "pathlib:Path");
            working_folder(&any).await
        }
    ),
    function!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._track_background_task",
        |call| {
            let gateway = Live::argument(&call, "self");
            let tracked = track(&gateway, &Object::argument("coro")).await;
            tracked.map(|()| Value::Null)
        }
    ),
];

/// The agent of a chat that is in memory between two messages. It stays there.
///
/// Some tests make a gateway without the lock. Then there is no agent, or with `is_free` it is read without one.
async fn cached<'a>(gateway: &Live<'a>, key: Value, is_free: bool) -> Step<Option<Live<'a>>> {
    let Some(cache) = gateway.child("_agent_cache").await? else {
        return Ok(None);
    };
    let read = cache.make("get", [&key]);
    let entry = match gateway.child("_agent_cache_lock").await? {
        Some(lock) => lock.hold("", read).await,
        None if is_free => read.await,
        None => return Ok(None),
    };
    let Some(entry) = except(entry)?.unwrap_or_default() else {
        return Ok(None);
    };
    if !entry
        .is_one_of(&["builtins:tuple", "builtins:list"])
        .await?
    {
        return Ok(Some(entry));
    }
    match entry.length().await? {
        0 => Ok(None),
        _ => entry.item(0).await,
    }
}

/// The agent that works for a chat now, or else the one in memory. One that only starts cannot be used yet.
async fn resident<'a>(gateway: &Live<'a>, key: Value) -> Step<Option<Live<'a>>> {
    if let Some(agent) = gateway.make("_running_agents.get", [&key]).await?
        && !is_starting(&agent).await?
    {
        return Ok(Some(agent));
    }
    gateway.make("_cached_agent_for", [&key]).await
}

/// Whether it only holds the place of an agent that starts.
pub(super) async fn is_starting(agent: &Live<'_>) -> Step<bool> {
    let place = agent.other("gateway.run:_AGENT_PENDING_SENTINEL");
    agent.same(&place).await
}

async fn no_database(any: &Live<'_>) -> Step<String> {
    let prefix = super::command::text(
        any,
        "gateway.shared.session_db_unavailable_prefix",
        json!({}),
    );
    let named = json!({"prefix": prefix.await?});
    any.other("storage_user_copy:format_session_db_unavailable")
        .call_named("", (), named)
        .await
}

/// Where the answer goes: the thread, and the message that it answers.
async fn reply_metadata(gateway: &Live<'_>, event: &Live<'_>) -> Step<Value> {
    let source = event.child("source").await?;
    let anchor: Value = gateway.call("_reply_anchor_for_event", [event]).await?;
    gateway
        .call("_thread_metadata_for_source", (&source, anchor))
        .await
}

/// The bot that got the message, and the key of its chat.
async fn app_and_key(gateway: &Live<'_>, event: &Live<'_>) -> Step<Value> {
    let Some(source) = event.child("source").await? else {
        return Ok(json!({"$tuple": [null, null]}));
    };
    let app = gateway.make("_delivery_adapter_for", [&source]).await?;
    let key: Value = gateway.call("_session_key_for_source", [&source]).await?;
    Ok(json!({"$tuple": [app, key]}))
}

/// What keeps old states of the files. It is `None` when the user switched it off. A chat in the terminal can have
/// its own settings.
async fn checkpoints<'a>(gateway: &Live<'a>, source: Option<Live<'a>>) -> Step<Option<Live<'a>>> {
    let policy = match &source {
        Some(source) => {
            let find = "gateway.session_policy:policy_for_source";
            gateway.made_by(find, (gateway, source)).await?
        }
        None => None,
    };
    let settings = match &policy {
        Some(policy) => {
            let active = "gateway.session_authorities:active_authority";
            let active = gateway.made_by(active, [gateway]).await?;
            let named = json!({"secrets": false});
            policy.make_named("config", [active], named).await?
        }
        None => {
            gateway
                .made_by("gateway.run:_load_gateway_config", ())
                .await?
        }
    };
    let settings: serde_json::Map<String, Value> = gateway
        .function("gateway.run:_checkpoint_agent_kwargs", [settings])
        .await?;
    if !settings.get("checkpoints_enabled").is_some_and(is_true) {
        return Ok(None);
    }
    let mut named = json!({"enabled": true});
    for (name, value) in settings {
        if let Some(name) = name.strip_prefix("checkpoint_") {
            named[name] = value;
        }
    }
    let class = "agent.checkpoints.manager:CheckpointManager";
    gateway.other(class).make_named("", (), named).await
}

/// The sign before a command that a person can always write. Slack and Matrix keep `/` for themselves.
async fn typed_prefix(gateway: &Live<'_>, app: &Live<'_>) -> Step<Value> {
    let default = Value::from("/");
    let app = match gateway.child("adapters").await? {
        Some(apps) if apps.is_true().await? => apps.make("get", [app]).await?,
        _ => None,
    };
    let Some(app) = app else {
        return Ok(default);
    };
    let class = "builtins:getattr";
    app.function(class, (&app, "typed_command_prefix", default))
        .await
}

async fn working_folder(any: &Live<'_>) -> Step<Value> {
    let home: Value = any.other("pathlib:Path").call("home", ()).await?;
    let home: String = any.function("builtins:str", [home]).await?;
    any.function(
        "terminal_backends.terminal_scope:terminal_env",
        ("TERMINAL_CWD", home),
    )
    .await
}

/// Starts work that goes on after the answer.
async fn track(gateway: &Live<'_>, work: &Object) -> Step<()> {
    let task = gateway
        .other("asyncio:create_task")
        .later("", [work])
        .await?;
    keep(gateway, task.as_ref()).await
}

/// Python drops a task that nobody holds, so its owner holds it until it ends.
pub(super) async fn keep(owner: &Live<'_>, task: Option<&Live<'_>>) -> Step<()> {
    owner.call::<Value>("_background_tasks.add", [task]).await?;
    let forget = owner.child("_background_tasks.discard").await?;
    if let Some(task) = task {
        task.call::<Value>("add_done_callback", [forget]).await?;
    }
    Ok(())
}

/// The settings of the user, as the object of Python.
pub(super) async fn settings<'a>(place: &Place<'a>) -> Step<Live<'a>> {
    place
        .gateway
        .other("gateway.run:_load_gateway_config")
        .part_of("", ())
        .await
}

/// The file with the settings of the user.
pub(super) async fn settings_file(any: &Live<'_>) -> Step<Value> {
    let home = any.other("gateway.run:_gateway_config_home");
    let home = home.part_of("", ()).await?;
    home.call("joinpath", ["config.yaml"]).await
}

/// Changes one value in the file with the settings. The file is read as it is, so that `${NAME}` stays, and an
/// error ends the change. Else a file that cannot be read now would lose all that is in it.
pub(super) async fn change_setting(
    any: &Live<'_>,
    file: &Value,
    path: &[&str],
    value: impl Into<Value>,
) -> Step<()> {
    let read = any.other("hermes_cli.config:read_user_config_raw");
    let settings = read.part_of("", [file]).await?;
    let Some((last, groups)) = path.split_last() else {
        return Ok(());
    };
    group(&settings, groups)
        .await?
        .call::<Value>("__setitem__", (last, value.into()))
        .await?;
    any.function::<Value>("hermes_cli.config:atomic_config_write", (file, &settings))
        .await?;
    Ok(())
}

/// The group of settings at the end of the path. It makes the missing ones, also in place of another kind of value.
pub(super) async fn group<'a>(settings: &Live<'a>, path: &[&str]) -> Step<Live<'a>> {
    let mut group = settings.clone();
    for name in path {
        let next = match group.make("get", [name]).await? {
            Some(next) if next.is_one_of(&["builtins:dict"]).await? => next,
            _ => {
                let next = group.other("builtins:dict").part_of("", ()).await?;
                group.call::<Value>("__setitem__", (name, &next)).await?;
                next
            }
        };
        group = next;
    }
    Ok(group)
}
