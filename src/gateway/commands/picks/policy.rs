//! Changes of the settings that a chat of this computer keeps: how much the model thinks, the folder, and when an editor
//! asks before an edit. The next answer works with them.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::super::{
    discard::storage,
    local::parse,
    step::{Explain, Step, except, is_a, new, read, reason, refusal, wrong},
};
use crate::gateway::rules::{
    HermesError, Rule,
    live::Live,
    values::{Plain, Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!(BIND, |call| {
        let authority = Live::argument(&call, "authority");
        let old = Live::argument(&call, "old");
        let prepared: Value = call.get("prepared")?;
        bind(&authority, &old, id_of(&prepared), call.get("extra")?).await
    }),
    function!(
        "gateway.session_mutation_policy:prepare_reasoning",
        |call| {
            let authority = Live::argument(&call, "authority");
            let live = Live::argument(&call, "live");
            let payload: Value = call.get("payload")?;
            let old: Value = call.get("prepared")?;
            effort(&authority, &live, &payload["effort"], &old).await
        }
    )
    .in_step(),
    function!(
        "gateway.session_mutation_policy:prepare_workspace",
        |call| {
            let authority = Live::argument(&call, "authority");
            let payload: Value = call.get("payload")?;
            let old: Value = call.get("prepared")?;
            folder(&authority, &payload["cwd"], &old).await
        }
    )
    .in_step(),
    function!(PROBE, |call| {
        let any = Live::name(&call, "tui_gateway.git_probe:branch");
        probe(&any, call.get("path")?).await
    }),
    function!(
        "gateway.session_mutation_policy:apply_pending_workspace",
        |call| {
            let authority = Live::argument(&call, "authority");
            let chat = Live::argument(&call, "ref");
            let live = Live::argument(&call, "live");
            move_later(&authority, &chat, &live)
                .await
                .map(|()| Value::Null)
        }
    )
    .in_step(),
    function!(
        "gateway.session_mutation_policy:prepare_edit_policy",
        |call| {
            let authority = Live::argument(&call, "authority");
            let payload: Value = call.get("payload")?;
            let old: Value = call.get("prepared")?;
            edits(&authority, &payload["policy"], &old).await
        }
    )
    .in_step(),
];

/// It puts the new settings into the prepared change of a chat.
pub(in crate::gateway::commands) const BIND: &str = "gateway.session_mutation_policy:_rebind";
const PROBE: &str = "gateway.session_mutation_policy:prepare_workspace.<locals>.probe";

pub(in crate::gateway::commands) fn of_policy<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("gateway.session_policy:{name}"))
}

/// The id of the chat for which a change is prepared.
pub(super) fn id_of(prepared: &Value) -> &Value {
    &prepared["snapshot"]["receipt"]["session_id"]
}

/// The settings that the chat has now.
pub(super) async fn settings<'a>(any: &Live<'a>, prepared: &Value) -> Step<Live<'a>> {
    let saved = &prepared["snapshot"]["receipt"]["policy"];
    of_policy(any, "restore_policy").part_of("", [saved]).await
}

/// The secrets of the configuration that the chat keeps. Their names are paths in the configuration.
pub(super) async fn secrets<'a>(authority: &Live<'a>, old: &Live<'a>) -> Step<Live<'a>> {
    if is_true(&old.field("config_secret_ref").await?) {
        let find = "gateway.session_policy_credentials:recover_config_secrets";
        return authority.other(find).part_of("", (authority, old)).await;
    }
    authority.other("builtins:dict").part_of("", ()).await
}

/// Puts the new settings into the prepared change. The secrets go with them.
async fn bind(
    authority: &Live<'_>,
    old: &Live<'_>,
    id: &Value,
    more: Map<String, Value>,
) -> Step<Value> {
    let secrets = secrets(authority, old).await?;
    let key = of_policy(authority, "launch_key");
    let key = key.make("", (authority, old)).await?;
    let args = (authority, id, authority.given("policy"), key);
    let named = json!({"config_secrets": secrets});
    let policy = of_policy(authority, "bind_launch_key");
    let policy = policy.part_of_named("", args, named).await?;
    let mut named = more;
    let policy = new("dataclasses:asdict", [policy], json!({}));
    named.insert("policy".to_owned(), policy);
    let prepared = [authority.given("prepared")];
    Ok(new("builtins:dict", prepared, named))
}

/// The prepared change with new values for these fields of the settings.
async fn with_fields(
    authority: &Live<'_>,
    old: &Live<'_>,
    fields: Value,
    more: Value,
) -> Step<Value> {
    let policy = new("gateway.session_mutation_policy:replace", [old], fields);
    let args = (authority, authority.given("prepared"), old, policy);
    let bind = authority.other(BIND);
    let bound = bind.part_of_named("", args, more).await?;
    Ok(json!(bound))
}

/// How much the model thinks. `None` takes the level of the profile again.
async fn effort(
    authority: &Live<'_>,
    live: &Live<'_>,
    level: &Value,
    prepared: &Value,
) -> Step<Value> {
    let old = settings(authority, prepared).await?;
    let thread = authority.other("asyncio:to_thread");
    let is_special = "hermes_cli.reasoning_persistent:is_persistent";
    if is_true(&authority.function(is_special, [level]).await?) {
        // Only some models have this level.
        let route = authority.other("gateway.session_mutation_model:_current_route");
        let found = thread.part_of("", (route, authority, live, &old)).await?;
        let Some(route) = found.item(1).await? else {
            return Err(HermesError::new(
                "builtins:IndexError",
                "tuple index out of range",
            ));
        };
        let names = ["provider", "model", "base_url", "api_mode"];
        let route: Tuple<Vec<Value>> = read(&route, &names).await?;
        let mut args = vec![level.clone()];
        args.extend(route.items);
        args.push("payload.effort".into());
        let check = "gateway.session_mutation_model:refuse_persistent";
        authority.function::<Value>(check, args).await?;
    }
    let config = old.part_of("config", ()).await?;
    if level.is_null() {
        let is_alone = is_true(&old.field("ignore_user_config").await?);
        let profile = if is_alone {
            authority.other("builtins:dict").part_of("", ()).await?
        } else {
            let read = of_policy(authority, "profile_config");
            thread.part_of("", (read, authority)).await?
        };
        let reset = of_policy(authority, "unpin_reasoning");
        reset.call::<Value>("", (&config, profile)).await?;
    } else {
        let pin = of_policy(authority, "pin_reasoning_effort");
        let named = json!({"session": true});
        pin.call_named::<Value>("", (&config, level), named).await?;
    }
    let text = new("json:dumps", [config], json!({}));
    with_fields(authority, &old, json!({"config_json": text}), json!({})).await
}

/// Another folder for the chat. The commands of the agent run there too.
async fn folder(authority: &Live<'_>, path: &Value, prepared: &Value) -> Step<Value> {
    let old = settings(authority, prepared).await?;
    let probe = authority
        .callback(PROBE, json!({"path": path}), &[])
        .await?;
    let found: Tuple<(String, Value, Value)> =
        authority.function("asyncio:to_thread", [probe]).await?;
    let (folder, branch, root) = found.items;
    let terminal: String = old.field("terminal_json").await?;
    let mut terminal: Value = parse(&terminal)?;
    terminal["TERMINAL_CWD"] = folder.clone().into();
    let fields =
        json!({"cwd": folder, "terminal_json": new("json:dumps", [Plain(terminal)], json!({}))});
    let git = json!({"git": {"branch": branch, "root": root}});
    with_fields(authority, &old, fields, git).await
}

/// The whole path of the folder, its branch and its repository.
async fn probe(any: &Live<'_>, path: Value) -> Step<Value> {
    let path = new(
        "hermes_constants:translate_cwd_for_wsl_backend",
        [path],
        json!({}),
    );
    let path = new("os.path:expanduser", [path], json!({}));
    let path: String = any.function("os.path:abspath", [path]).await?;
    if !Path::new(&path).is_dir() {
        return Err(refusal("invalid_params"));
    }
    let branch: Value = any.call("", [&path]).await?;
    let root = "tui_gateway.git_probe:common_repo_root";
    let root: Value = any.function(root, [&path]).await?;
    let items = (path, branch, root);
    Ok(json!(Tuple { items }))
}

/// The agent asked for another folder while it worked. The chat moves there before its next answer.
async fn move_later(authority: &Live<'_>, chat: &Live<'_>, live: &Live<'_>) -> Step<()> {
    let folder: Value = live.field("pending_workspace").await?;
    live.set("pending_workspace", Value::Null).await?;
    if folder.is_null() {
        return Ok(());
    }
    let store = storage(authority).await?;
    let id: Value = chat.field("session_id").await?;
    let write = async {
        let thread = authority.other("asyncio:to_thread");
        let owner = (store.part("bindings.receipt").await?, &id);
        let owner = thread.part_of("", owner).await?;
        let row = (store.part("sessions.get").await?, &id);
        let row = thread.part_of("", row).await?;
        let request = uuid::Uuid::new_v4().simple();
        let params = json!({
            "session_id": id, "request_id": format!("project-tool-move:{request}"),
            "expected_revision": row.field::<Value>("runtime_revision").await?,
            "expected_generation": row.field::<Value>("runtime_generation").await?, "operation": "workspace",
            "payload": {"cwd": folder},
        });
        let named = json!({"principal_id": owner.field::<Value>("principal_id").await?});
        let write = authority.other("gateway.session_mutations:write_mutation");
        let args = (authority, chat, params, Value::Null);
        write.make_named("", args, named).await
    };
    let Err(error) = except(write.await)? else {
        return Ok(());
    };
    let id = super::super::loose::text(&id);
    let guards = ["persistence.core.errors:MUTATION_GUARD_REFUSALS"];
    let why = match reason(&error) {
        Some(why) => why,
        None if is_a(authority, &error, &guards).await? => "session_busy",
        None => {
            tracing::error!("Project move of {id} failed to commit: {}", error.text());
            return Ok(());
        }
    };
    if matches!(why, "session_busy" | "unknown_execution") {
        // Something still works in the chat, so the next time. A newer wish of the agent stays.
        if !is_true(&live.field("pending_workspace").await?) {
            live.set("pending_workspace", folder).await?;
        }
    } else {
        tracing::warn!("Project move of {id} not committed: {why}");
    }
    Ok(())
}

/// Whether the editor asks the person before the agent changes a file. Only a chat of an editor has this.
async fn edits(authority: &Live<'_>, wanted: &Value, prepared: &Value) -> Step<Value> {
    let old = settings(authority, prepared).await?;
    if old.field::<Value>("source").await? != "acp" {
        let why = "only an ACP session has an editor edit approval policy";
        return Err(wrong("payload.policy").explain(why));
    }
    let now: Value = old.field("edit_approval_policy").await?;
    if now == *wanted {
        return Ok(json!({"status": "noop", "edit_approval_policy": now}));
    }
    let fields = json!({"edit_approval_policy": wanted});
    with_fields(authority, &old, fields, json!({})).await
}
