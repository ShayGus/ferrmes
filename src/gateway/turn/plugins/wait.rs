//! The turn of a plugin waits until the work in the background of the chat ends. A message of a person ends that wait
//! at once, because a person must not wait for a plugin.

use serde_json::{Value, json};

use super::super::tools::{attributes, tell};
use crate::gateway::{
    access::ask::{Done, must},
    busy::{NONE, made, values},
    python::str_of,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Object, is_true, is_word},
    },
};

const WAIT: &str = "background_wait";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_plugin_injection:_plugin_admission",
        |call| async { is_of_plugin(&Live::argument(call, "row")).await }
    )
    .keeps(&["row"]),
    turn!(
        "gateway.run_plugin_injection:admission_turn_scope",
        |call| async {
            let owner = Live::argument(call, "authority");
            let decide = owner.other("gateway.run_plugin_injection:_plugin_admission");
            if !decide.says("", [Object::argument("row")]).await? {
                return owner.made_by("contextlib:nullcontext", ()).await;
            }
            let args = ["authority", "ref", "live"].map(Object::argument);
            let wait = "gateway.run_plugin_injection:_waiting_turn";
            owner.made_by(wait, args).await
        }
    )
    .keeps(&["row", "live"]),
    turn!(
        "gateway.run_plugin_injection:wake_background_wait",
        |call, person_input: bool| async {
            let owner = Live::argument(call, "authority");
            let id = Object::argument("ref.session_id");
            let Some(live) = owner.make("sessions.get", [id]).await? else {
                return Ok(());
            };
            let Some(wait) = pending(&live).await? else {
                return Ok(());
            };
            if person_input {
                return tell(&wait, "set", ()).await;
            }
            let look = "gateway.run_plugin_injection:_wake_if_person_queued";
            let args = json!([owner, Object::argument("ref"), wait]);
            off_the_loop(&owner, look, args).await
        }
    ),
    turn!(
        "gateway.run_plugin_injection:_wake_if_person_queued",
        |call| async {
            let owner = Live::argument(call, "authority");
            let store = "gateway.session_persistence:authority_persistence";
            let store = must(owner.made_by(store, [&owner]).await?)?;
            let named = json!({"session_id": Object::argument("ref.session_id")});
            let rows = store.part_of_named("admissions.list", (), named).await?;
            let read = Object::name("gateway.session_authority:admission_row");
            let rows = made("builtins:map", &(read, rows));
            let rows = must(owner.made_by("builtins:list", [rows]).await?)?;
            for row in rows.items().await? {
                let status: Value = row.call("__getitem__", ["status"]).await?;
                let alone = "gateway.session_unattended_unknown:is_unattended";
                if is_word(&status, "queued") && !owner.other(alone).says("", [row]).await? {
                    return tell(&owner.given("wait"), "set", ()).await;
                }
            }
            Ok(())
        }
    ),
    turn!(
        "gateway.run_plugin_injection:_log_wake_failure",
        |call| async {
            let future = Live::argument(call, "future");
            if future.says("cancelled", ()).await? {
                return Ok(());
            }
            let error: Option<HermesError> = failure(&future).await?;
            if error.is_some() {
                tracing::warn!("Plugin turn background-wait check failed");
            }
            Ok(())
        }
    )
    .keeps(&["future"]),
    turn!(
        "gateway.run_plugin_injection:person_input_joined_turn",
        |call| async {
            let run = Live::argument(call, "runner");
            let owner = "gateway.session_authorities:active_authority";
            let Some(owner) = run.made_by(owner, [&run]).await? else {
                return Ok(());
            };
            // Each message to a running turn comes here, and most times no turn of a plugin waits.
            let waits = Object::name("gateway.run_plugin_injection:_wait_pending");
            let all = owner.part_of("sessions.values", ()).await?;
            let all = made("builtins:list", &[all]);
            let waits = made("builtins:map", &(waits, all));
            if !run.function("builtins:any", [waits]).await? {
                return Ok(());
            }
            let look = "gateway.run_plugin_injection:_wake_joined_turn";
            let args = json!([run, owner, Object::argument("session_key")]);
            off_the_loop(&run, look, args).await
        }
    ),
    turn!("gateway.run_plugin_injection:_wait_pending", |call| async {
        Ok(pending(&Live::argument(call, "live")).await?.is_some())
    })
    .keeps(&["live"]),
    turn!(
        "gateway.run_plugin_injection:_wake_joined_turn",
        |call, session_key: Value| async {
            let run = Live::argument(call, "runner");
            let find = "session_store.peek_session_id";
            let session: Value = run.call(find, [session_key]).await?;
            if !is_true(&session) {
                return Ok(());
            }
            let owner = run.given("authority");
            let session: Value = owner.call("logical_owner", [session]).await?;
            let profile: Value = owner.field("profile_id").await?;
            let chat = made("gateway.session_contract:SessionRef", &(profile, session));
            let wake = run.other("gateway.run_plugin_injection:wake_background_wait");
            let named = json!({"person_input": true});
            wake.call_named::<()>("", (owner, chat), named).await
        }
    ),
];

/// Whether a plugin wrote this message of the queue. The id says so, and a person cannot choose that id.
async fn is_of_plugin(row: &Live<'_>) -> Done<bool> {
    let [id, author]: [Value; 2] = values(row, &["request_id", "principal_id"]).await?;
    let Some(id) = id.as_str().filter(|id| id.starts_with('[')) else {
        return Ok(false);
    };
    if !str_of(&author).starts_with("automation:") {
        return Ok(false);
    }
    let parts = crate::gateway::python::parse(id).ok();
    let first = parts.as_ref().and_then(|parts| parts.get(0));
    Ok(first.is_some_and(|first| first == super::admit::PLUGIN))
}

/// The wait of a turn, if the turn still waits.
async fn pending<'a>(live: &Live<'a>) -> Done<Option<Live<'a>>> {
    let Some(wait) = live.child(WAIT).await? else {
        return Ok(None);
    };
    Ok((!wait.says("is_set", ()).await?).then_some(wait))
}

/// The error of a task that ended.
pub(in crate::gateway::turn) async fn failure(future: &Live<'_>) -> Done<Option<HermesError>> {
    let Some(error) = future.make("exception", ()).await? else {
        return Ok(None);
    };
    error.field("").await.map(Some)
}

/// Reads the database in another thread, because the loop of the gateway must not wait for it. Outside of the loop it
/// reads at once.
async fn off_the_loop(any: &Live<'_>, work: &str, args: Value) -> Done<()> {
    let now = any.made_by("asyncio:get_running_loop", ()).await;
    let Some(now) = no_loop(now)? else {
        return any.function(work, args).await;
    };
    let context = made("contextvars:copy_context", &NONE);
    let enter = made("builtins:getattr", &(context, "run"));
    let mut all = vec![Value::Null, enter, json!(Object::name(work))];
    all.extend(args.as_array().into_iter().flatten().cloned());
    let future = must(now.later("run_in_executor", all).await?)?;
    let told = Object::name("gateway.run_plugin_injection:_log_wake_failure");
    tell(&future, "add_done_callback", [told]).await
}

/// The running loop, or `None` in a thread without one.
pub(super) fn no_loop<T>(found: Done<Option<T>>) -> Done<Option<T>> {
    match found {
        Err(error) if error.is("builtins:RuntimeError") => Ok(None),
        found => found,
    }
}

/// `getattr(run, name, None)` as a truth, for two fields of the gateway.
pub(super) async fn accepts(run: &Live<'_>) -> Done<bool> {
    let [runs, ends] = attributes(run, ["_running", "_draining"]).await?;
    Ok(is_true(&runs) && !is_true(&ends))
}
