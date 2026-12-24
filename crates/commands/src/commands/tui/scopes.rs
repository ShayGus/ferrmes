//! The profile that a chat of the older server works with: its settings, its keys and its database. A scope holds them
//! for the time of one work.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::super::step::{Step, except, log_error};
use crate::rules::{Call, Rule, live::Live, macros::inner, values::is_true};

pub(super) const RULES: &[Rule] = &[
    inner!(
        "tui_gateway.model_switch:_profile_runtime_scope_tokens",
        |call, profile_home: Value, hydrate_secrets: Value| async {
            take(&Live::name(call, BIND), &profile_home, &hydrate_secrets).await
        }
    ),
    inner!(
        "tui_gateway.model_switch:_release_profile_runtime_scope_tokens",
        |call| async {
            match Live::optional(call, "token") {
                Some(token) => token.call::<IgnoredAny>("reset", ()).await.map(drop),
                None => Ok(()),
            }
        }
    ),
    inner!(
        "tui_gateway.model_switch:_session_profile_runtime_scope",
        |call, hydrate_secrets: Value| async {
            let session = Live::argument(call, "session");
            let home: Value = session.call("get", ["profile_home"]).await?;
            let take = server(&session, "_profile_runtime_scope_tokens");
            let named = json!({"hydrate_secrets": hydrate_secrets});
            let before = take.make_named("", [home], named).await?;
            let done = call.give::<IgnoredAny>(Value::Null).await;
            let end = server(&session, "_release_profile_runtime_scope_tokens");
            end.call::<IgnoredAny>("", [before]).await?;
            done.map(drop)
        }
    ),
    inner!(
        "tui_gateway.session_registry:_bind_build_profile_scopes",
        |call, profile_home: Value| async {
            take_for_agent(&Live::name(call, BIND), &profile_home).await
        }
    ),
    inner!(
        "tui_gateway.session_registry:_release_build_profile_scopes",
        |call| async {
            let end = Live::name(
                call,
                "tui_gateway.server:_release_profile_runtime_scope_tokens",
            );
            let done = end
                .call::<IgnoredAny>("", [Live::optional(call, "scopes")])
                .await;
            except(done).map(drop)
        }
    ),
    inner!(
        "tui_gateway.session_workdir:_workdir_owner_db",
        |call, fail_log: String| async {
            give_database(call, &Live::argument(call, "session"), &fail_log).await
        }
    ),
    inner!("tui_gateway.session_workdir:_session_db", |call| async {
        let session = Live::argument(call, "session");
        let open = server(&session, "_workdir_owner_db");
        let args = (&session, "failed to open profile db for session");
        let place = open.open("", args, json!({})).await?;
        let work = async {
            let mut database = place.object().ok();
            if let Some(found) = &database
                && found.same(&server(&session, NOT_OPEN)).await?
            {
                database = None;
            }
            call.give::<IgnoredAny>(database).await.map(drop)
        };
        let done = work.await;
        place.leave(done).await
    }),
    inner!("tui_gateway.store_handles:_persistence_for", |call| async {
        let is_store = Live::name(call, "tui_gateway.server:_is_handle");
        let database = Live::optional(call, "db");
        let is_store = is_true(&is_store.call("", [&database]).await?);
        call.give::<IgnoredAny>(database.filter(|_| is_store))
            .await
            .map(drop)
    }),
];

const BIND: &str = "agent.runtime_scope:bind_state";
const SCOPE: &str = "agent.runtime_scope:scope_for_profile";
/// What the server has in the place of a database that did not open.
const NOT_OPEN: &str = "_WORKDIR_DB_OPEN_FAILED";

fn server<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("tui_gateway.server:{name}"))
}

/// Takes the settings, the keys and the rules for commands of a profile, all at the same time. The result can put the
/// old ones back. `None` is the profile that the program was started with. The keys never leave Python.
async fn take<'a>(bind: &Live<'a>, home: &Value, needs_logins: &Value) -> Step<Option<Live<'a>>> {
    if is_true(home) {
        let profile = bind.made_by(SCOPE, [home]).await?;
        // A login can need a program of the person, which takes seconds. Who only saves a chat does not ask for it.
        let named = json!({"hydrate_secrets": needs_logins});
        return bind.make_named("", [profile], named).await;
    }
    let home = server(bind, "_launch_home").part_of("", ()).await?;
    let has_others: Value = bind
        .function("agent.secret_scope:is_multiplex_active", ())
        .await?;
    let has_others = is_true(&has_others);
    let own = |name| format!("tui_gateway.launch_profile_policy:{name}");
    let profile = bind.made_by(SCOPE, [&home]).await?;
    let secrets = bind.made_by(&own("launch_secret_scope"), [&home]).await?;
    let settings = if has_others {
        bind.made_by(&own("launch_terminal_env"), ()).await?
    } else {
        None
    };
    let named = json!({
        "secrets": secrets, "stamp_home": false, "env_overlay": settings, "home_override": has_others,
        "terminal": has_others,
    });
    bind.make_named("", [profile], named).await
}

/// The same for the start of an agent, which must not fail because of the keys. Without them, the profile has no keys,
/// and never those of another one.
async fn take_for_agent<'a>(bind: &Live<'a>, home: &Value) -> Step<Option<Live<'a>>> {
    let take = server(bind, "_profile_runtime_scope_tokens");
    if let Ok(before) = except(take.make("", [home]).await)? {
        return Ok(before);
    }
    if !is_true(home) {
        return Ok(None);
    }
    let without = async {
        let profile = bind.made_by(SCOPE, [home]).await?;
        bind.make_named("", [profile], json!({"secrets": {}})).await
    };
    Ok(except(without.await)?.ok().flatten())
}

/// The database with the chat: the one of its profile, which closes at the end, or the one of the program.
async fn give_database(call: &Call, session: &Live<'_>, problem: &str) -> Step<()> {
    let home: Value = session.call("get", ["profile_home"]).await?;
    let mut own = None;
    let database = if is_true(&home) {
        let open = async {
            let home = session.other("pathlib:Path").part_of("", [home]).await?;
            let place = session.other("persistence_assembly:profile_scope");
            let place = place.part_of_named("", (), json!({"home": home})).await?;
            let open = session.other("persistence_assembly:open_persistence");
            open.make_named("", [place], json!({"eager": true})).await
        };
        match except(open.await)? {
            Ok(database) => {
                own.clone_from(&database);
                database
            }
            Err(error) => {
                log_error(session, "tui_gateway.server", "debug", problem, &error).await?;
                Some(server(session, NOT_OPEN))
            }
        }
    } else {
        server(session, "_get_db").make("", ()).await?
    };
    let done = call.give::<IgnoredAny>(database).await;
    if let Some(own) = own {
        except(own.call::<IgnoredAny>("close", ()).await)?.ok();
    }
    done.map(drop)
}
