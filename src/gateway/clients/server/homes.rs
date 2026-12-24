//! The folder of a profile, its saved chats, and the chat for which a program runs.

use serde_json::{Value, json};

use super::own;
use crate::gateway::{
    busy::{NONE, made},
    clients::module,
    commands::step::{Step, except, is_a},
    python::{is_true, str_of, strip},
    rules::{HermesError, Rule, live::Live, macros::flow},
    turn::tools::set_all,
};

const NOT_THERE: &str = "tui_gateway.server:ProfileUnavailableError";

pub(super) const RULES: &[Rule] = &[
    flow!("tui_gateway.server:_launch_home", |call| async {
        let home = Live::name(call, "tui_gateway.server:_hermes_home");
        let first = own(&home, "_HERMES_HOME_AT_IMPORT");
        let path = home.other("pathlib:Path");
        if home.function::<bool>("operator:ne", (&home, first)).await? {
            return path.make("", [home]).await;
        }
        // The home of the process, and not the one of the profile that runs now.
        let now = made("tui_gateway.server:get_process_hermes_home", &NONE);
        path.make("", [now]).await
    }),
    flow!("tui_gateway.server:_get_db", |call| async {
        let server = Live::name(call, "tui_gateway.server:_sessions");
        let server = module(&server, "tui_gateway.server").await?;
        if let Some(store) = server.child("_db").await? {
            return Ok(Some(store));
        }
        let open = async {
            let home = server.part_of("_launch_home", NONE).await?;
            open_store(&server, &home).await
        };
        match except(open.await)? {
            Ok(store) => {
                set_all(
                    &server,
                    &[("_db", json!(store)), ("_db_error", Value::Null)],
                )
                .await?;
                Ok(Some(store))
            }
            Err(error) => {
                server.set("_db_error", error.text()).await?;
                let form =
                    "TUI session store unavailable — continuing without state.db features: %s";
                own(&server, "logger")
                    .call::<()>("warning", (form, error))
                    .await?;
                Ok(None)
            }
        }
    }),
    flow!(
        "tui_gateway.server:_canonical_profile_request",
        |call, name: String| async {
            // An older program sent the name of the folder of Hermes.
            if ![".hermes", "hermes"].contains(&name.to_lowercase().as_str()) {
                return Ok(name);
            }
            let any = Live::argument(call, "name");
            let root = any.other("hermes_cli.profiles:_get_profiles_root");
            let root = root.part_of("", NONE).await?;
            let folder = any.other("hermes_cli.profiles:normalize_profile_name");
            let folder: Value = folder.call("", [&name]).await?;
            let folder = root.part_of("__truediv__", [folder]).await?;
            Ok(if folder.call("is_dir", NONE).await? {
                name
            } else {
                "default".to_owned()
            })
        }
    ),
    flow!(
        "tui_gateway.server:_response_profile_name",
        |call, profile: Option<String>| async {
            let find = Live::name(call, "tui_gateway.server:_canonical_profile_request");
            let name = profile.unwrap_or_default();
            let name: String = find.call("", [strip(&name)]).await?;
            let main = own(&find, "_current_profile_name");
            if name.is_empty() {
                return main.call("", NONE).await;
            }
            match own(&find, "_profile_home").make("", [&name]).await {
                Ok(Some(_)) => Ok(json!(name)),
                Err(error) if !is_a(&find, &error, &[NOT_THERE]).await? => Err(error),
                _ => main.call("", NONE).await,
            }
        }
    ),
    flow!("tui_gateway.server:_db_unavailable_error", |call| async {
        let error = Live::name(call, "tui_gateway.server:_db_error");
        let failure = error.other("storage_user_copy:describe_storage_failure");
        let failure = failure.part_of("", [&error]).await?;
        let (gloss, action, code, cause): (String, String, Value, Value) =
            crate::gateway::busy::fields(&failure, &["gloss", "action", "code", "cause"]).await?;
        let details = made("storage_user_copy:storage_failure_details", &[&error]);
        let text = format!("Session storage is unavailable: {gloss}. {action}");
        let data = json!({"data": {"code": code, "cause": cause, "details": details}});
        let known = (error.given("rid"), error.given("code"), text);
        own(&error, "_err").make_named("", known, data).await
    }),
    flow!("tui_gateway.server:_profile_home", |call,
                                               profile: Option<
        String,
    >| async {
        let find = Live::name(call, "tui_gateway.server:_canonical_profile_request");
        let name = profile.unwrap_or_default();
        let name: String = find.call("", [strip(&name)]).await?;
        if name.is_empty() {
            return Ok(None);
        }
        home_of(&find, &name).await
    }),
    flow!("tui_gateway.server:_current_profile_name", |call| async {
        let find = Live::name(call, "hermes_cli.profiles:get_active_profile_name");
        let name = except(find.call::<Value>("", NONE).await)?.unwrap_or_default();
        Ok(if is_true(&name) {
            name
        } else {
            json!("default")
        })
    }),
    flow!("tui_gateway.server:_session_for_key", |call| async {
        let key = Live::argument(call, "session_key");
        let chats = own(&key, "_sessions");
        let find = async {
            for chat in chats
                .part_of("copy", NONE)
                .await?
                .part_of("values", NONE)
                .await?
                .items()
                .await?
            {
                let other = chat.make("get", ["session_key"]).await?;
                if key.function("operator:eq", (other, &key)).await? {
                    return Ok(Some(chat));
                }
            }
            Ok(None)
        };
        own(&key, "_sessions_lock").hold("", find).await
    }),
    flow!(
        "tui_gateway.server:_set_session_context",
        |call, session_key: Value, cwd: Value| async {
            let key = Live::argument(call, "session_key");
            let tokens = set_context(&key, &session_key, cwd).await;
            Ok(match except(tokens)? {
                Ok(tokens) => json!(tokens),
                Err(_) => json!([]),
            })
        }
    ),
    flow!("tui_gateway.server:_clear_session_context", |call| async {
        let tokens = Live::argument(call, "tokens");
        if tokens.is_true().await? {
            let clear = tokens.other("gateway.session_context:clear_session_vars");
            let _result = except(clear.call::<Value>("", [tokens]).await)?;
        }
        Ok(())
    }),
    flow!(
        "tui_gateway.server:_project_info_for_cwd",
        |call, cwd: Value| async {
            let any = Live::argument(call, "cwd");
            if !is_true(&cwd) || strip(&str_of(&cwd)).is_empty() {
                return Ok(None);
            }
            match except(project(&any).await)? {
                Ok(project) => Ok(project),
                Err(error) => {
                    let named = json!({"exc_info": error});
                    let line = ["failed to resolve project for cwd"];
                    own(&any, "logger")
                        .call_named::<()>("debug", line, named)
                        .await?;
                    Ok(None)
                }
            }
        }
    ),
    flow!("tui_gateway.server:_tool_ctx", |call| async {
        let name = Live::argument(call, "name");
        let show = name.other("agent.display:build_tool_preview");
        let named = json!({"max_len": 80});
        let line = show.call_named::<Value>("", (&name, name.given("args")), named);
        let line = except(line.await)?.unwrap_or_default();
        Ok(if is_true(&line) { line } else { json!("") })
    }),
];

/// Opens the saved chats of the profile in this folder.
async fn open_store<'a>(any: &Live<'a>, home: &Live<'a>) -> Step<Live<'a>> {
    let scope = any.other("persistence_assembly:profile_scope");
    let scope = scope.part_of_named("", NONE, json!({"home": home})).await?;
    any.other("persistence_assembly:open_persistence")
        .part_of_named("", [scope], json!({"eager": true}))
        .await
}

async fn home_of<'a>(any: &Live<'a>, name: &str) -> Step<Option<Live<'a>>> {
    let find = async {
        let folder = any.other("hermes_cli.profiles:get_profile_dir");
        let folder = folder.part_of("", [name]).await?;
        any.other("pathlib:Path").part_of("", [folder]).await
    };
    let home = match find.await {
        Err(error) if is_a(any, &error, &["builtins:ValueError"]).await? => None,
        Err(error) => return Err(error),
        Ok(home) => Some(home),
    };
    let is_there = match &home {
        Some(home) => home.call("is_dir", NONE).await?,
        None => false,
    };
    let Some(home) = home.filter(|_| is_there) else {
        let text = format!("Profile '{name}' does not exist.");
        return Err(HermesError::new(NOT_THERE, text));
    };
    let main = own(any, "_hermes_home");
    let main = any.other("pathlib:Path").part_of("", [main]).await?;
    let ends = (
        home.part_of("resolve", NONE).await?,
        main.part_of("resolve", NONE).await?,
    );
    if any.function("operator:eq", ends).await? {
        return Ok(None);
    }
    let served = own(any, "_served_profile_homes");
    if !served.call("__contains__", [&home]).await? {
        // This program has a second profile now. From here on, a read of a secret without a profile must fail.
        any.other("tui_gateway.launch_profile_policy:activate_multi_profile_hosting")
            .call::<Value>("", NONE)
            .await?;
    }
    served.call::<()>("add", [&home]).await?;
    Ok(Some(home))
}

/// Tells the programs that a tool starts for which chat they run.
async fn set_context<'a>(key: &Live<'a>, name: &Value, cwd: Value) -> Step<Live<'a>> {
    let chat = if is_true(name) {
        own(key, "_session_for_key").make("", [key]).await?
    } else {
        None
    };
    let folder = match &chat {
        _ if !cwd.is_null() => cwd,
        Some(chat) => {
            let folder: Value = chat.call("get", ["cwd"]).await?;
            json!(if is_true(&folder) {
                str_of(&folder)
            } else {
                String::new()
            })
        }
        None => json!(""),
    };
    let mut source: Value = own(key, "_resolve_session_platform").call("", NONE).await?;
    let mut profile: Value = own(key, "_current_profile_name").call("", NONE).await?;
    let mut id = name.clone();
    if let Some(chat) = chat {
        source = own(key, "_session_source").call("", [&chat]).await?;
        let home: Value = chat.call("get", ["profile_home"]).await?;
        let of_the_chat: Value = own(key, "profile_name_for_home").call("", [home]).await?;
        if is_true(&of_the_chat) {
            profile = of_the_chat;
        }
        if let Some(agent) = chat.make("get", ["agent"]).await? {
            let known = agent.known_field::<Value>("session_id").await?;
            id = known.filter(is_true).unwrap_or(id);
        }
    }
    let known = json!({
        "session_key": name, "session_id": id, "source": source, "profile": profile, "cwd": folder,
        "ui_session_id": key.given("ui_session_id"), "cron_session": "",
    });
    key.other("gateway.session_context:set_session_vars")
        .part_of_named("", NONE, known)
        .await
}

/// The project with a name to which a folder belongs.
async fn project(cwd: &Live<'_>) -> Step<Option<Value>> {
    let scope = cwd.other("hermes_cli.projects_db:connect_closing");
    let scope = scope.open("", NONE, json!({})).await?;
    let find = async {
        let find = cwd.other("hermes_cli.projects_db:project_for_path");
        find.make("", (scope.object()?, cwd)).await
    };
    let found = find.await;
    let Some(found) = scope.leave(found).await? else {
        return Ok(None);
    };
    let (id, slug, name, path): (Value, Value, Value, Value) =
        crate::gateway::busy::fields(&found, &["id", "slug", "name", "primary_path"]).await?;
    Ok(Some(
        json!({"id": id, "slug": slug, "name": name, "primary_path": path}),
    ))
}
