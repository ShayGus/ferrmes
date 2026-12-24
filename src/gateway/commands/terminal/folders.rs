//! The folders of a chat: the copies of a project in which the agent worked, and the names of files that a person starts
//! to type.

use serde_json::{Map, Value, json};
use tokio::fs;

use super::{
    super::{
        discard::storage,
        step::{Step, refusal},
    },
    Params, authorize, bound, chat_id, check_names, in_profile, in_thread,
};
use crate::gateway::rules::{
    Rule,
    live::Live,
    values::{Plain, is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_worktrees:handlers", |call| {
        let client = Live::argument(&call, "connection");
        Ok(bound(&client, &[("session.worktrees", WORKTREES)]))
    }),
    function!(WORKTREES, |call| {
        let client = Live::argument(&call, "connection");
        let chat = Live::argument(&call, "ref");
        worktrees(&client, &chat, &call.get("params")?).await
    })
    .in_step(),
    function!(READ, |call| {
        let authority = Live::argument(&call, "authority");
        read(&authority, call.get("target")?).await
    }),
    function!("gateway.session_complete_path:complete_path", |call| {
        let client = Live::argument(&call, "connection");
        let chat = Live::argument(&call, "ref");
        complete(&client, &chat, &call.get("params")?).await
    })
    .in_step(),
    function!(LISTING, |call| {
        let authority = Live::argument(&call, "authority");
        let list = authority.other("tui_gateway.server:_path_completion_items");
        let args = (
            call.get::<Value>("word")?,
            call.get::<Value>("cwd")?,
            Value::Null,
            true,
        );
        in_profile(&authority, list.call::<Value>("", args)).await
    }),
];

const WORKTREES: &str = "gateway.session_worktrees:session_worktrees";
const READ: &str = "gateway.session_worktrees:_read";
const LISTING: &str = "gateway.session_complete_path:complete_path.<locals>.listing";

async fn worktrees(client: &Live<'_>, chat: &Live<'_>, params: &Params) -> Step<Value> {
    check_names(params, &["session_id", "profile"])?;
    chat_id(chat).await?;
    // A stored chat that is not open has folders too.
    let find = "gateway.session_stored_reads:_readable_target";
    let target: Value = client.function(find, (client, chat, params)).await?;
    let authority = client.part("authority").await?;
    in_thread(client, (client.other(READ), authority, target)).await
}

/// The folders that still exist. One that is gone was finished work.
async fn read(authority: &Live<'_>, id: Value) -> Step<Value> {
    let store = storage(authority).await?;
    let last: Value = store.call("lineage.tip", [id]).await?;
    let key = authority.other("persistence.workers.vocabulary:WORKTREES_MODEL_CONFIG_KEY");
    let stored: Value = store
        .call("sessions.get_model_config_value", (last, key))
        .await?;
    let of_agent = |name: &str| authority.other(&format!("agent.session_worktrees:{name}"));
    let stored: Vec<Map<String, Value>> = of_agent("stored_entries").call("", [stored]).await?;
    let mut rows = Vec::new();
    for entry in stored {
        let path = &entry["path"];
        let folder = fs::metadata(path.as_str().unwrap_or_default()).await;
        if !folder.is_ok_and(|folder| folder.is_dir()) {
            continue;
        }
        let word = |name| {
            let word = entry.get(name).and_then(Value::as_str);
            word.filter(|word| !word.is_empty())
        };
        let branch: Value = of_agent("head_branch").call("", [path]).await?;
        let project: Value = of_agent("main_checkout").call("", [path]).await?;
        rows.push(json!({
            "path": path, "branch": branch, "repo": project, "subagent_id": word("subagent_id"), "goal": word("goal"),
        }));
    }
    Ok(json!({"worktrees": rows}))
}

/// The names that fit to the start of a path, in the folder of the chat. The client cannot choose another folder.
async fn complete(client: &Live<'_>, chat: &Live<'_>, params: &Params) -> Step<Value> {
    check_names(params, &["session_id", "profile", "word", "cwd"])?;
    if !params.values().all(Value::is_string) {
        return Err(refusal("invalid_params"));
    }
    let none = json!({"items": []});
    let word = params
        .get("word")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let id: Value = chat.field("session_id").await?;
    if word.is_empty() || !is_true(&id) {
        return Ok(none);
    }
    let authority = client.part("authority").await?;
    let Some(live) = authority.make("sessions.get", [id]).await? else {
        return Err(refusal("not_found"));
    };
    authorize(client, chat, params, "session:read").await?;
    let policy = client.other("gateway.session_policy:policy_for_source");
    let args = (
        authority.child("runner").await?,
        live.child("source").await?,
    );
    let Some(policy) = policy.make("", args).await? else {
        return Ok(none);
    };
    let terminal: String = policy.field("terminal_json").await?;
    let terminal = super::super::local::parse(&terminal)?;
    let is_here = "gateway.session_policy:terminal_uses_host_cwd";
    if !is_true(&client.function(is_here, [Plain(terminal)]).await?) {
        // The files are on another computer.
        return Ok(none);
    }
    let known = json!({
        "authority": authority, "word": word, "cwd": policy.field::<Value>("cwd").await?,
    });
    let list = client.callback(LISTING, known, &[]).await?;
    let items: Value = in_thread(client, [list]).await?;
    Ok(json!({"items": items}))
}
