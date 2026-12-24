//! The end of a connection.

use serde_json::{Map, Value, json};

use super::super::step::{Step, except, reason};
use super::open::{is_of_client, keep, start};
use crate::gateway::rules::{Rule, live::Live, values::is_true};

pub(super) const RULES: &[Rule] = &[
    function!(LOG, |call| {
        let task = Live::argument(&call, "task");
        log(&task).await.map(|()| Value::Null)
    }),
    function!("gateway.session_controls:_retire_sibling", |call| {
        let old = Live::argument(&call, "old");
        retire(&old).await.map(|()| Value::Null)
    }),
    function!(
        "gateway.session_controls:AuthorityConnection.close",
        |call| {
            let client = Live::argument(&call, "self");
            close(&client).await.map(|()| Value::Null)
        }
    )
    .in_step(),
    function!(
        "gateway.session_controls:AuthorityConnection._teardown",
        |call| {
            let client = Live::argument(&call, "self");
            let left = leave_all(&client).await;
            let released = client.call::<Value>("_release", ()).await;
            left.and(released)
        }
    )
    .in_step(),
    function!(
        "gateway.session_controls:AuthorityConnection._release",
        |call| {
            let client = Live::argument(&call, "self");
            release(&client).await.map(|()| Value::Null)
        }
    ),
];

const LOG: &str = "gateway.session_controls:_log_abandoned_teardown";
/// The work of ending connections that runs now.
const TEARDOWNS: &str = "gateway.session_controls:_TEARDOWNS";

/// Nobody waits for the task any more, so its error goes to the log.
async fn log(task: &Live<'_>) -> Step<()> {
    if is_true(&task.call("cancelled", ()).await?) {
        return Ok(());
    }
    if let Some(error) = task.make("exception", ()).await? {
        let error: String = task.function("builtins:str", [error]).await?;
        tracing::error!("connection teardown failed: {error}");
    }
    Ok(())
}

async fn has_chats(client: &Live<'_>) -> Step<bool> {
    for name in ["_siblings", "subscriptions", "handed_back"] {
        if let Some(chats) = client.child(name).await?
            && chats.is_true().await?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

async fn forget(client: &Live<'_>) -> Step<()> {
    // Nobody reads the answers to its single questions any more.
    let forget = "gateway.session_llm_oneshot:forget";
    client.function::<Value>(forget, [client]).await.map(|_| ())
}

/// Ends a connection after a new one took its place.
async fn retire(old: &Live<'_>) -> Step<()> {
    forget(old).await?;
    let is_retired: Option<Value> = match old.child("authority").await? {
        Some(authority) => authority.known_field("retired").await?,
        None => None,
    };
    let is_retired = is_retired.is_some_and(|retired| retired == true);
    let release = async || old.call::<Value>("_release", ()).await.map(|_| ());
    if is_retired || !has_chats(old).await? {
        return release().await;
    }
    let events = old.made_by("asyncio:get_running_loop", ()).await;
    if events.is_err_and(|error| error.is("builtins:RuntimeError")) {
        return release().await;
    }
    let task = start(old, old.later("close", ()).await?).await?;
    keep(&old.other(TEARDOWNS), &task).await?;
    task.call::<Value>("add_done_callback", [old.other(LOG)])
        .await
        .map(|_| ())
}

async fn close(client: &Live<'_>) -> Step<()> {
    forget(client).await?;
    if !has_chats(client).await? {
        // Without a wait, so that a cancel cannot come in between.
        return client.call::<Value>("_release", ()).await.map(|_| ());
    }
    // A cancel of the caller must not leave chats that have this client, so the work goes on as its own task.
    let work = client.later("_teardown", ()).await?;
    let task = start(client, work).await?;
    keep(&client.other(TEARDOWNS), &task).await?;
    let ended = client.function::<Value>("asyncio:shield", [&task]).await;
    match ended {
        Err(error) if error.is_cancel() => {
            let log = [client.other(LOG)];
            task.call::<Value>("add_done_callback", log).await?;
            Err(error)
        }
        ended => ended.map(|_| ()),
    }
}

async fn leave_all(client: &Live<'_>) -> Step<()> {
    let others = client.part_of("_siblings.values", ()).await?;
    let others = client.other("builtins:list").part_of("", [others]).await?;
    for index in 0..others.length().await? {
        let other = others.part_of("__getitem__", [index]).await?;
        if let Err(error) = except(other.call::<Value>("close", ()).await)? {
            let error = error.text();
            tracing::warn!("sibling connection teardown failed: {error}");
        }
    }
    client.call::<Value>("_siblings.clear", ()).await?;
    let has = async |name: &str| client.part(name).await?.is_true().await;
    if !has("subscriptions").await? && !has("handed_back").await? {
        return Ok(());
    }
    let authority = client.part("authority").await?;
    let scope = client.other("gateway.session_authorities:async_owner_scope");
    let leave = leave_own(client, &authority);
    scope.within("", [&authority], leave).await
}

/// Leaves the chats of the own profile.
async fn leave_own(client: &Live<'_>, authority: &Live<'_>) -> Step<()> {
    let chats: Map<String, Value> = client.field("subscriptions").await?;
    for (id, subscription) in chats {
        // The chat can be deleted by now.
        let Some(live) = authority.make("sessions.get", [&id]).await? else {
            continue;
        };
        let clients = clients(&live).await?;
        if !clients.contains(&subscription) {
            continue;
        }
        if clients.iter().all(|client| *client == subscription) {
            stop_single(client, authority, &id, &subscription).await?;
        }
        let args = (client.part("actor").await?, subscription);
        let named = json!({"orphaned": true});
        authority.call_named::<Value>("detach", args, named).await?;
    }
    // The client kept these open in the background, and nobody has them now.
    let kept = client.part("handed_back").await?;
    let kept: Vec<Value> = client.function("builtins:list", [kept]).await?;
    let close = "gateway.session_viewer_close:arm_detached_orphan_close";
    for id in kept {
        client.function::<Value>(close, (authority, id)).await?;
    }
    Ok(())
}

/// The clients that have the chat open.
async fn clients(live: &Live<'_>) -> Step<Vec<Value>> {
    let clients = live.part("subscribers").await?;
    live.function("builtins:list", [clients]).await
}

/// The client of a single question is gone and never comes back, so its turn stops. Other chats go on.
async fn stop_single(
    client: &Live<'_>,
    authority: &Live<'_>,
    id: &str,
    subscription: &Value,
) -> Step<()> {
    let stop = async {
        let get = async || authority.make("sessions.get", [id]).await;
        let source = match get().await? {
            Some(live) => live.child("source").await?,
            None => None,
        };
        if !is_of_client(source.as_ref()).await? {
            return Ok(());
        }
        let Some(store) = authority.child("persistence").await? else {
            return Ok(());
        };
        let read = store.part("bindings.receipt").await?;
        let read = client.made_by("asyncio:to_thread", (read, id)).await;
        let policy = match read {
            Err(error) if reason(&error) == Some("storage_unavailable") => return Ok(()),
            Err(error) => return Err(error),
            Ok(None) => return Ok(()),
            Ok(Some(receipt)) => receipt.part("policy").await?,
        };
        if policy.call::<Value>("get", ["source"]).await? != "oneshot" {
            return Ok(());
        }
        // Another client can have it open by now.
        let Some(live) = get().await? else {
            return Ok(());
        };
        let clients = clients(&live).await?;
        if clients.is_empty() || clients.iter().any(|client| client != subscription) {
            return Ok(());
        }
        let profile: Value = authority.field("profile_id").await?;
        let make = client.other("gateway.session_contract:SessionRef");
        let chat = make.part_of("", (profile, id)).await?;
        let handle = authority.part_of("_handle", [&chat]).await?;
        if handle.field::<Value>("execution_state").await? == "running" {
            let turn: Value = handle.field("execution_generation").await?;
            let turn = json!({"execution_generation": turn});
            client.call::<Value>("interrupt", (chat, turn)).await?;
            tracing::info!("client_gone session={id} source=oneshot action=interrupt");
        }
        Ok(())
    };
    if let Err(error) = except(stop.await)? {
        let error = error.text();
        tracing::warn!("client_gone stop failed session={id}: {error}");
    }
    Ok(())
}

async fn release(client: &Live<'_>) -> Step<()> {
    let unbind = "gateway.session_local_migration:unbind_native_transport";
    let (authority, actor) = (client.part("authority").await?, client.part("actor").await?);
    client
        .function::<Value>(unbind, (&authority, &actor))
        .await?;
    for name in ["subscriptions", "staged_images", "_admitted_staged"] {
        if let Some(things) = client.child(name).await? {
            things.call::<Value>("clear", ()).await?;
        }
    }
    let id: Value = actor.field("transport_id").await?;
    authority
        .call::<Value>("events.pop", (id, Value::Null))
        .await
        .map(|_| ())
}
