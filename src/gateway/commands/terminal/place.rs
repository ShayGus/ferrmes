//! The folder in which the commands of a chat run. A `cd` of the agent holds for the next answer, also after a restart
//! of the gateway. Only a folder of this computer is kept, because no other one can be checked here.

use std::path::Path;

use serde_json::{Value, json};

use super::super::{
    local::parse,
    loose::text,
    step::{Step, except},
};
use crate::gateway::rules::{Rule, live::Live, values::is_true};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_terminal_cwd:_local_backend", |call| {
        let any = Live::name(&call, "tools.terminal_tool:_ensure_terminal_env_bridged");
        is_here(&any, Live::optional(&call, "policy").as_ref()).await
    }),
    function!("gateway.session_terminal_cwd:_routing_entry", |call| {
        let runner = Live::argument(&call, "runner");
        let found = entry(&runner, &call.get("session_key")?).await;
        found.map(|found| json!(found))
    }),
    function!("gateway.session_terminal_cwd:restore_turn_cwd", |call| {
        let runner = Live::argument(&call, "runner");
        let policy = Live::optional(&call, "policy");
        let start = restore(&runner, &call.get("session_key")?, policy.as_ref()).await;
        start.map(|start| json!(start))
    }),
    function!("gateway.session_terminal_cwd:persist_turn_cwd", |call| {
        let runner = Live::argument(&call, "runner");
        let start = Live::optional(&call, "token");
        let saved = save(&runner, &call.get("session_key")?, start.as_ref()).await;
        saved.map(|()| Value::Null)
    }),
    function!(CHANGE, |call| {
        let entry = Live::argument(&call, "e");
        change(&entry, call.get("cwd")?).await
    }),
    function!("gateway.session_terminal_cwd:forget_turn_cwd", |call| {
        let runner = Live::argument(&call, "runner");
        let forgotten = forget(&runner, &call.get("session_key")?).await;
        forgotten.map(|()| Value::Null)
    }),
];

const CHANGE: &str = "gateway.session_terminal_cwd:persist_turn_cwd.<locals>.<lambda>";
/// The entry of the folder in what the gateway keeps about a chat.
const NAME: &str = "terminal_cwd";

fn of_tool<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("tools.terminal_tool:{name}"))
}

/// Whether the commands run on this computer. A chat of this computer has its own settings, and a chat of an app takes
/// those of the profile.
async fn is_here(any: &Live<'_>, policy: Option<&Live<'_>>) -> Step<bool> {
    let place: Value = if let Some(policy) = policy {
        let settings: String = policy.field("terminal_json").await?;
        parse(&settings)?["TERMINAL_ENV"].take()
    } else {
        of_tool(any, "_ensure_terminal_env_bridged")
            .call::<Value>("", ())
            .await?;
        let read = "terminal_backends.config:_tenv";
        any.function(read, ("TERMINAL_ENV", "local")).await?
    };
    Ok(!is_true(&place) || text(&place).trim().to_lowercase() == "local")
}

/// What the gateway keeps about the chat, when it keeps something.
async fn entry<'a>(runner: &Live<'a>, key: &Value) -> Step<Option<Live<'a>>> {
    let Some(entries) = runner.child("session_store._entries").await? else {
        return Ok(None);
    };
    let Some(entry) = entries.make("get", [key]).await? else {
        return Ok(None);
    };
    let Some(kept) = entry.child("metadata").await? else {
        return Ok(None);
    };
    let dictionary = runner.other("builtins:dict");
    let is_good: bool = runner
        .function("builtins:isinstance", (kept, dictionary))
        .await?;
    Ok(is_good.then_some(entry))
}

/// The folder that is saved for the chat.
async fn saved(entry: &Live<'_>) -> Step<Value> {
    entry.call("metadata.get", [NAME]).await
}

/// Takes the saved folder when this process knows none yet. The answer is the start of the conversation: the folder
/// of the turn is saved only for the same conversation.
async fn restore<'a>(
    runner: &Live<'a>,
    key: &Value,
    policy: Option<&Live<'_>>,
) -> Step<Option<Live<'a>>> {
    if !is_true(key) {
        return Ok(None);
    }
    let Some(entry) = entry(runner, key).await? else {
        return Ok(None);
    };
    if !is_here(runner, policy).await? {
        return Ok(None);
    }
    let owner: Value = of_tool(runner, "_qualify_task_key").call("", [key]).await?;
    let start = entry.part("created_at").await?;
    let owners = runner.other("gateway.session_terminal_cwd:_record_owner");
    let of_record = owners.part_of("get", (&owner, &start)).await?;
    if is_true(&runner.function("operator:ne", (of_record, &start)).await?) {
        // The folder is from the conversation before /new.
        let drop = of_tool(runner, "clear_session_cwd");
        drop.call::<Value>("", [key]).await?;
    }
    owners
        .call::<Value>("__setitem__", (&owner, &start))
        .await?;
    let now: Value = of_tool(runner, "get_session_cwd").call("", [key]).await?;
    if now.is_null()
        && let Value::String(folder) = saved(&entry).await?
        && Path::new(&folder).is_absolute()
        && Path::new(&folder).is_dir()
    {
        let record = of_tool(runner, "record_session_cwd");
        record.call::<Value>("", (key, folder)).await?;
    }
    Ok(Some(start))
}

/// Saves the folder after an answer, when it changed.
async fn save(runner: &Live<'_>, key: &Value, start: Option<&Live<'_>>) -> Step<()> {
    let Some(start) = start else {
        return Ok(());
    };
    let Some(entry) = entry(runner, key).await? else {
        return Ok(());
    };
    // After a /new during the answer there is another entry. It starts in the usual folder.
    if !is_start(&entry, start).await? {
        return Ok(());
    }
    let folder: Value = of_tool(runner, "get_session_cwd").call("", [key]).await?;
    if !is_true(&folder) || saved(&entry).await? == folder {
        return Ok(());
    }
    let write = async {
        let known = json!({"token": start, "cwd": folder});
        let change = runner.callback(CHANGE, known, &["e"]).await?;
        let write = "session_store._update_entry_metadata";
        runner.call::<Value>(write, (key, change)).await
    };
    if let Err(error) = except(write.await)? {
        let (key, why) = (text(key), error.text());
        tracing::warn!("Could not save the terminal cwd of {key}: {why}");
    }
    Ok(())
}

async fn is_start(entry: &Live<'_>, start: &Live<'_>) -> Step<bool> {
    let args = (entry.part("created_at").await?, start);
    let is_same: Value = entry.function("operator:eq", args).await?;
    Ok(is_true(&is_same))
}

/// Puts the folder into the entry while nothing else can change it. The answer says if it did.
async fn change(entry: &Live<'_>, folder: Value) -> Step<bool> {
    let is_same = is_start(entry, &entry.given("token")).await?;
    if is_same {
        entry
            .call::<Value>("metadata.__setitem__", (NAME, folder))
            .await?;
    }
    Ok(is_same)
}

/// The person moved the chat to another folder, so the saved one does not hold any more.
async fn forget(runner: &Live<'_>, key: &Value) -> Step<()> {
    let Some(entry) = entry(runner, key).await? else {
        return Ok(());
    };
    if saved(&entry).await?.is_null() {
        return Ok(());
    }
    let write = "session_store.set_session_metadata";
    let write = runner.call::<Value>(write, (key, NAME, Value::Null));
    if let Err(error) = except(write.await)? {
        let (key, why) = (text(key), error.text());
        tracing::warn!("Could not clear the saved terminal cwd of {key}: {why}");
    }
    Ok(())
}
