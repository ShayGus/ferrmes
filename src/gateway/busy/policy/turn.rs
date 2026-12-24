//! What the settings of a chat mean for one turn: the hooks of the person, the folder, and the reason when a turn cannot
//! begin.

use std::path::Path;

use serde_json::{Value, json};

use super::{
    Config, NONE, Policy,
    create::works_here,
    own,
    read::{model_for, read_profile},
    refusal, said,
};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    busy::{Step, made},
    commands::step::{except, is_a},
    python::{is_true, parse},
    rules::{
        Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::is_word,
    },
};

const LOAD: &str = "gateway.run:_load_gateway_config";
const TREES: &str = "hermes_cli.tui_worktree_resume:";
const TERMINALS: &str = "tools.terminal_tool:";
/// The client of this chat runs on the computer of the gateway.
const ON_THIS_COMPUTER: &str = "desktop_local";

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_policy:accept_launch_hooks",
        |call, policy: Policy| async {
            let settings = &policy.fields;
            if settings
                .request_json
                .value
                .get("accept_hooks")
                .is_some_and(is_true)
                && !settings.ignore_user_config
            {
                let near = Live::argument(call, "policy");
                let config = made(LOAD, &NONE);
                near.function::<Value>("agent.shell_hooks:accept_for_launch", [config])
                    .await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_policy:refresh_profile_hooks",
        |call| async {
            let Some(policy) = Live::optional(call, "policy") else {
                return Ok(());
            };
            if policy.is_on("ignore_user_config").await? {
                return Ok(());
            }
            // It reads the settings of today. All chats of a profile share its hooks.
            let load = policy.other(LOAD);
            let done = policy
                .function::<Value>("agent.shell_hooks:sync_from_config", [load])
                .await;
            if let Err(error) = except(done)? {
                let error = error.text();
                tracing::warn!("shell-hook re-sync failed; keeping the registered hooks: {error}");
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_policy:register_worker_hooks",
        |call, policy: Policy| async {
            let settings = &policy.fields;
            if settings.ignore_user_config {
                return Ok(());
            }
            let near = Live::argument(call, "policy");
            let board = settings
                .kanban_json
                .as_deref()
                .filter(|text| !text.is_empty());
            let board = board.map_or(Ok(Value::Null), |text| {
                parse(text).map_err(|_| for_python())
            })?;
            let asked = settings.request_json.value.get("accept_hooks");
            let may = asked == Some(&json!(true)) || board["accept_hooks"] == true;
            let config = near.part_of("config", ()).await?;
            let hooks = near.other("agent.shell_hooks:register_from_config");
            hooks
                .call_named::<Value>("", [&config], json!({"accept_hooks": may}))
                .await?;
            near.function::<Value>("agent.outbound_webhooks:register_from_config", [&config])
                .await
                .map(drop)
        }
    ),
    flow!("gateway.session_policy:local_desktop_turn", |call| async {
        let scope = Live::argument(call, "scope");
        if is_on_this_computer(&scope).await? {
            return own(&scope, "_serving_local_desktop_within")
                .part_of("", [&scope])
                .await;
        }
        Ok(scope)
    }),
    flow!("gateway.session_policy:policy_for_source", |call| async {
        let gateway = Live::argument(call, "runner");
        // A look at an old chat has no place, and it runs nothing.
        let Some(place) = gateway.given_or_none("source") else {
            return Ok(None);
        };
        if !is_word(&place.field::<Value>("platform").await?, "local") {
            return Ok(None);
        }
        let Some(adapter) = gateway.make("_adapter_for_source", [&place]).await? else {
            return Ok(None);
        };
        let class = gateway.other("gateway.session_local:LocalSessionAdapter");
        if !gateway
            .function::<bool>("builtins:isinstance", (&adapter, class))
            .await?
            || !adapter
                .part_of("authorize_source", [&place])
                .await?
                .is_true()
                .await?
        {
            return Ok(None);
        }
        let id: Value = place.field("chat_id").await?;
        let policy = adapter.make("policies.get", [id]).await?;
        // The chat must not start with the settings of a new one.
        let detail =
            "the session has no restored policy (its receipt was refused or not yet recovered)";
        policy
            .map(Some)
            .ok_or_else(|| refusal("storage_unavailable", Some("policy"), Some(detail)))
    }),
    plain!(
        "gateway.session_policy:workspace_ready",
        &[".policy.cwd"],
        |call| { is_ready(&call.need::<String>(".policy.cwd")?) }
    ),
    flow!(
        "gateway.session_policy:recover_workspace",
        |call, session_id: Value| async {
            let Some(policy) = Live::optional(call, "policy") else {
                return Ok(None);
            };
            if !is_true(&session_id) {
                return Ok(None);
            }
            let folder: String = policy.field("cwd").await?;
            if is_ready(&folder) || !Path::new(&folder).is_absolute() {
                return Ok(None);
            }
            let Some(folder) = bring_back(&policy, &session_id, folder).await? else {
                return Ok(None);
            };
            tell(&policy, &session_id, &folder).await?;
            Ok(Some(folder))
        }
    ),
    flow!(
        "gateway.session_policy:_rebuild_workspace",
        |call, policy: Policy, session_id: Value| async {
            let near = Live::argument(call, "policy");
            let (settings, folder) = (&policy.fields, &policy.fields.cwd);
            if in_docker(&settings.terminal_json.value) {
                // The containers still have the old folder. The next command makes a new one.
                let key = made(&format!("{TERMINALS}workspace_key_for"), &[folder]);
                near.function::<Value>(
                    "terminal_backends.docker:remove_workspace_containers",
                    [key],
                )
                .await?;
            }
            let make = format!("{TREES}recreate_tui_worktree");
            let path: Option<String> = near.function(&make, (folder, &session_id)).await?;
            if let Some(path) = &path {
                let id = crate::gateway::python::str_of(&session_id);
                tracing::info!("recreated the removed worktree of session {id} at {path}");
            }
            Ok(path)
        }
    ),
    flow!(
        "gateway.session_policy:workspace_unavailable_result",
        |call| async { no_folder(&Live::argument(call, "policy")).await }
    ),
    flow!("gateway.session_policy:refused_turn_result", |call| async {
        let policy = Live::argument(call, "exc").given("policy");
        let error = Live::argument(call, "exc");
        let reason: Value = error.field("reason").await?;
        let result = match reason.as_str() {
            Some("workspace_unavailable") => {
                own(&policy, "workspace_unavailable_result")
                    .part_of("", [&policy])
                    .await?
            }
            Some(reason @ "launch_credentials_unavailable") => {
                let text: String = policy
                    .function("agent.turn_failure_copy:launch_credentials_copy", [&error])
                    .await?;
                failed(&policy, &text, reason).await?
            }
            _ => return Ok(None),
        };
        let card = made(
            "agent.error_surface:build_error_surface_from_result",
            &[&result],
        );
        result.put("", "error_surface", card).await?;
        Ok(Some(result))
    }),
    flow!(
        "gateway.session_policy:bind_turn_workspace",
        |call, task_id: Value| async {
            let Some(policy) = Live::optional(call, "policy") else {
                return Ok(());
            };
            if !is_true(&task_id) {
                return Ok(());
            }
            let terminal: String = policy.field("terminal_json").await?;
            let Ok(Value::Object(terminal)) = parse(&terminal) else {
                return Err(for_python());
            };
            if !in_docker(&terminal) {
                // The chat can have moved to another kind of terminal.
                return own(&policy, "unbind_turn_workspace")
                    .call("", [task_id])
                    .await;
            }
            let _folder: String = policy.field("cwd").await?;
            let terminals = |name: &str| policy.other(&format!("{TERMINALS}{name}"));
            let known: Config = terminals("resolve_task_overrides")
                .call("", [&task_id])
                .await?;
            let is_same =
                |name: &str, value: &str| known.get(name).and_then(Value::as_str) == Some(value);
            let folder: String = policy.field("cwd").await?;
            if is_same("cwd", &folder) && is_same("cwd_source", "session") {
                return Ok(()); // the agent can have changed to another folder, and that stays
            }
            let mut known = known;
            let key = made(&format!("{TERMINALS}workspace_key_for"), &[&folder]);
            known.extend([
                ("cwd".to_owned(), json!(folder)),
                ("cwd_source".to_owned(), json!("session")),
                ("workspace_key".to_owned(), key),
            ]);
            terminals("register_task_env_overrides")
                .call("", (&task_id, known))
                .await
        }
    ),
    flow!(
        "gateway.session_policy:unbind_turn_workspace",
        |call, task_id: Value| async {
            if !is_true(&task_id) {
                return Ok(());
            }
            let terminals = |name: &str| Live::name(call, &format!("{TERMINALS}{name}"));
            let known = terminals("_task_env_overrides");
            let key: Value = terminals("_qualify_task_key").call("", [&task_id]).await?;
            let Some(entry) = known.make("get", [&key]).await? else {
                return Ok(());
            };
            // Another part of Hermes can have written this entry.
            if !entry
                .call::<bool>("__contains__", ["workspace_key"])
                .await?
            {
                return Ok(());
            }
            let folder: Value = entry.call("get", ["cwd"]).await?;
            known.call::<Value>("pop", (key, Value::Null)).await?;
            if terminals("get_session_cwd")
                .call::<Value>("", [&task_id])
                .await?
                == folder
            {
                terminals("clear_session_cwd")
                    .call::<Value>("", [&task_id])
                    .await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_policy:release_session_workspaces",
        |call| async {
            let owner = Live::argument(call, "authority");
            let ids: Vec<Value> = owner
                .function("builtins:list", [owner.given("session_ids")])
                .await?;
            let work = async {
                for id in ids {
                    own(&owner, "unbind_turn_workspace")
                        .call::<()>("", [id])
                        .await?;
                }
                Ok(())
            };
            owner
                .other("gateway.session_authorities:owner_scope")
                .within("", [&owner], work)
                .await
        }
    ),
    flow!(
        "gateway.session_policy:turn_model",
        |call, policy: Policy| async {
            let near = Live::argument(call, "policy");
            let owner = near.given_or_none("authority");
            let live = read_profile(&near, &policy, owner.as_ref(), true).await?;
            model_for(&near, &policy, live).await
        }
    ),
    flow!("gateway.session_policy:active_policy", |call| async {
        Live::name(call, "gateway.session_policy:_ACTIVE_POLICY")
            .make("get", ())
            .await
    }),
];

/// Whether the window that made this chat runs on the computer of the gateway.
async fn is_on_this_computer(scope: &Live<'_>) -> Step<bool> {
    let place = scope.given("source");
    let app: Option<Value> = place.known_field("platform").await?;
    if !app.is_some_and(|app| is_word(&app, "local")) {
        return Ok(false);
    }
    let gateway = scope.given("runner");
    let Some(adapter) = gateway.make("_adapter_for_source", [&place]).await? else {
        return Ok(false);
    };
    let Some(policies) = adapter.child("policies").await? else {
        return Ok(false);
    };
    let id: Value = place.field("chat_id").await?;
    let Some(policy) = policies.make("get", [id]).await? else {
        return Ok(false);
    };
    let (source, config, request): (Value, String, String) =
        crate::gateway::busy::fields(&policy, &["source", "config_json", "request_json"]).await?;
    if source != "gui" {
        return Ok(false);
    }
    // An older gateway wrote it into the request.
    for text in [config, request] {
        if parse(&text).map_err(|_| for_python())?[ON_THIS_COMPUTER] == true {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether a turn can run in this folder.
fn is_ready(folder: &str) -> bool {
    let folder = Path::new(folder);
    folder.is_absolute() && folder.is_dir()
}

/// Whether the commands of this chat run in Docker, in a folder of this computer.
fn in_docker(terminal: &Config) -> bool {
    said(terminal.get("TERMINAL_ENV")).to_lowercase() == "docker" && works_here(terminal)
}

/// Makes the folder of a chat again: a second copy of a repository that Hermes made and that somebody deleted.
async fn bring_back(policy: &Live<'_>, id: &Value, folder: String) -> Step<Option<String>> {
    let entry: Value = policy
        .function(&format!("{TREES}recorded_tree_for"), [&folder])
        .await?;
    if entry.is_null() {
        return Ok(None);
    }
    let work = async {
        // Another program can have made it while this one waited.
        if is_ready(&folder) {
            return Ok(Some(folder.clone()));
        }
        own(policy, "_rebuild_workspace")
            .call("", (policy, id))
            .await
    };
    let lock = policy.other(&format!("{TREES}tree_rebuild_lock"));
    let made = match lock.within("", [&entry["path"]], work).await {
        Err(error) if !error.is_cancel() && is_a(policy, &error, &["builtins:OSError"]).await? => {
            let (id, error) = (crate::gateway::python::str_of(id), error.text());
            tracing::warn!("worktree recovery of session {id} not attempted: {error}");
            return Ok(None);
        }
        made => made?,
    };
    Ok(made.filter(|_| is_ready(&folder)))
}

/// Tells the clients of a chat that its folder is a new one.
async fn tell(policy: &Live<'_>, id: &Value, folder: &str) -> Step<()> {
    let Some(owner) = policy.given_or_none("authority") else {
        return Ok(());
    };
    let Some(live) = owner.make("sessions.get", [id]).await? else {
        return Ok(());
    };
    let text = json!({
        (NEW.as_str()): "agent.i18n:t", "args": ["gateway.errors.workspace_recreated"], "named": {"path": folder},
    });
    let notice = json!({
        "text": text, "level": "warn", "kind": "ttl", "ttl_ms": 15000, "key": "workspace.recreated",
        "id": format!("workspace.recreated.{}", crate::gateway::python::str_of(id)),
    });
    let named = json!({"event_type": "notification.show"});
    live.call_named::<Value>("event_stream.publish", (id, notice), named)
        .await
        .map(drop)
}

/// The answer of a turn that did not begin.
async fn failed<'a>(near: &Live<'a>, text: &str, reason: &str) -> Step<Live<'a>> {
    let result = json!({
        "final_response": text, "messages": [], "api_calls": 0, "tools": [], "failed": true, "completed": false,
        "error": text,
    });
    near.other("agent.turn_failure_copy:stamp_failure")
        .part_of("", (result, reason, false))
        .await
}

async fn no_folder<'a>(policy: &Live<'a>) -> Step<Live<'a>> {
    let folder: String = policy.field("cwd").await?;
    let translate = policy.other("agent.i18n:t");
    let name = "gateway.errors.workspace_unavailable";
    let text: String = translate
        .call_named("", [name], json!({"path": folder}))
        .await?;
    failed(policy, &text, "workspace_unavailable").await
}
