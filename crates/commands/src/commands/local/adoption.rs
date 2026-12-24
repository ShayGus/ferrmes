//! Writes the steps of a compression into the receipt of a chat, when an older version did not. The write can wait for
//! the database, so a thread does it, and the thread that serves all chats goes on.

use serde_json::{Value, json};

use super::super::{
    loose::to_text,
    step::{Step, is_a, reason},
};
use super::restore::{RESTORE, Receipt, binding, is_wrong};
use crate::{
    commands::step::storage,
    rules::{HermesError, Rule, live::Live, values::is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_local_adoption:on_owner_loop", |call| {
        let any = Live::name(&call, "asyncio:get_running_loop");
        is_on_loop(&any).await
    }),
    function!("gateway.session_local_adoption:_binding", |call| {
        let receipt: Receipt = call.get("receipt")?;
        Ok(binding(&receipt))
    }),
    function!(DUE, |call| {
        let authority = Live::argument(&call, "authority");
        due(&authority, &call.get("sid")?).await
    }),
    function!(ADOPT, |call| {
        let authority = Live::argument(&call, "authority");
        let receipt = call.get("receipt")?;
        let adopted = adopt(&authority, &call.get("sid")?, &receipt).await;
        adopted.map(|()| Value::Null)
    }),
    function!(
        "gateway.session_local_adoption:adopt_before_restore",
        |call| {
            let authority = Live::argument(&call, "authority");
            is_adopted(&authority, &call.get("sid")?, call.get("tracked")?).await
        }
    )
    .in_step(),
    function!(
        "gateway.session_local_adoption:adopt_local_compressions",
        |call| {
            let authority = Live::argument(&call, "authority");
            let all = adopt_all(&authority, call.get("tracked")?).await;
            all.map(|()| Value::Null)
        }
    )
    .in_step(),
    function!("gateway.session_local_adoption:schedule_adoption", |call| {
        let authority = Live::argument(&call, "authority");
        let receipt = Live::argument(&call, "receipt");
        let planned = plan(&authority, &call.get("sid")?, &receipt).await;
        planned.map(|()| Value::Null)
    }),
    function!(LATER, |call| {
        let authority = Live::argument(&call, "authority");
        let receipt = Live::argument(&call, "receipt");
        let adopted = adopt_later(&authority, &call.get("sid")?, &receipt).await;
        adopted.map(|()| Value::Null)
    })
    .in_step(),
];

const DUE: &str = "gateway.session_local_adoption:_due";
pub(super) const ADOPT: &str = "gateway.session_local_adoption:_adopt";
const LATER: &str = "gateway.session_local_adoption:schedule_adoption.<locals>.adopt_then_publish";

/// Whether this is the thread that serves all chats.
pub(super) async fn is_on_loop(any: &Live<'_>) -> Step<bool> {
    let events = any.other("asyncio:get_running_loop");
    match events.make("", ()).await {
        Err(error) if is_a(any, &error, &["builtins:RuntimeError"]).await? => Ok(false),
        events => events.map(|_| true),
    }
}

/// The receipt of the chat when it misses steps, or else `null`. A restore refuses a wrong receipt and tells the log.
async fn due(authority: &Live<'_>, id: &Value) -> Step<Value> {
    let find = async {
        let owned = "gateway.session_local_recovery:owned_receipt";
        let owned = authority.other(owned).part_of("", (authority, id)).await?;
        let receipt: Receipt = owned.value(0).await?;
        let store = storage(authority).await?;
        let is_due = store.call::<Value>("bindings.compression_adoptable", [binding(&receipt)]);
        let is_due = is_true(&is_due.await?);
        Ok(is_due.then_some(receipt))
    };
    let found: Step<Option<Receipt>> = find.await;
    match found {
        Err(error) if is_wrong(authority, &error).await? => Ok(Value::Null),
        found => found.map(|receipt| json!(receipt)),
    }
}

async fn adopt(authority: &Live<'_>, id: &Value, receipt: &Receipt) -> Step<()> {
    let store = storage(authority).await?;
    let named = json!({
        "epoch": authority.given("authority.epoch"), "session_id": id, "expected": binding(receipt),
    });
    let write = "bindings.adopt_untracked_compression";
    let written = store.call_named::<Value>(write, (), named);
    written.await.map(|_| ())
}

fn short(error: &HermesError) -> Option<String> {
    reason(error).map(str::to_owned)
}

/// Whether the receipt has all steps now. Nobody knows an owner that still starts, so its write has no place in the
/// list of the open writes.
async fn is_adopted(authority: &Live<'_>, id: &Value, is_tracked: bool) -> Step<bool> {
    let in_thread = authority.other("asyncio:to_thread");
    let receipt = in_thread.make("", (authority.other(DUE), authority, id));
    let Some(receipt) = receipt.await? else {
        return Ok(true);
    };
    let write = authority.other("functools:partial");
    let args = (authority.other(ADOPT), authority, id, receipt);
    let write = write.part_of("", args).await?;
    let written = if is_tracked {
        let tracked = "gateway.session_runtime_workers:tracked_write";
        authority
            .function::<Value>(tracked, (authority, write))
            .await
    } else {
        in_thread.call("", [write]).await
    };
    match written {
        Err(error) => match short(&error) {
            // The restore after it refuses the receipt.
            Some(why) => {
                tracing::warn!(
                    "Local session {} compression catch-up failed: {why}",
                    to_text(id)
                );
                Ok(false)
            }
            None => Err(error),
        },
        Ok(_) => Ok(true),
    }
}

async fn adopt_all(authority: &Live<'_>, is_tracked: bool) -> Step<()> {
    let in_thread = authority.other("asyncio:to_thread");
    let ids = "gateway.session_local_recovery:local_receipt_ids";
    let ids: Vec<Value> = in_thread
        .call("", (authority.other(ids), authority))
        .await?;
    for id in ids {
        let one = "gateway.session_local_adoption:adopt_before_restore";
        let named = json!({"tracked": is_tracked});
        let one = authority.other(one);
        one.call_named::<Value>("", (authority, id), named).await?;
    }
    Ok(())
}

/// Starts the work for a chat, one time.
async fn plan(authority: &Live<'_>, id: &Value, receipt: &Live<'_>) -> Step<()> {
    if authority.child("_local_adoptions").await?.is_none() {
        authority.set("_local_adoptions", json!({})).await?;
    }
    let started = authority.part("_local_adoptions").await?;
    if let Some(task) = started.later("get", [id]).await?
        && !task.call::<bool>("done", ()).await?
    {
        return Ok(());
    }
    tracing::info!(
        "Local session {}: committing its compression catch-up off the owner loop",
        to_text(id)
    );
    let known = json!({"authority": authority, "sid": id, "receipt": receipt});
    let Some(work) = authority.callback(LATER, known, &[]).await? else {
        return Ok(());
    };
    let work = work.later("", ()).await?;
    let track = authority.other("gateway.session_runtime_workers:track_mutation");
    let task = track.later("", (authority, work)).await?;
    started
        .call::<Value>("__setitem__", (id, task))
        .await
        .map(|_| ())
}

async fn adopt_later(authority: &Live<'_>, id: &Value, receipt: &Live<'_>) -> Step<()> {
    let work = async {
        let in_thread = authority.other("asyncio:to_thread");
        let args = (authority.other(ADOPT), authority, id, receipt);
        in_thread.call::<Value>("", args).await?;
        let is_ending = match authority.child("retiring").await? {
            Some(ending) => ending.is_true().await?,
            None => false,
        };
        if !is_ending {
            authority
                .function::<Value>(RESTORE, (authority, id))
                .await?;
        }
        Ok(())
    };
    let done: Step<()> = work.await;
    match done {
        Err(error) => match short(&error) {
            Some(why) => {
                tracing::warn!(
                    "Local session {} paused after its compression catch-up: {why}",
                    to_text(id)
                );
                Ok(())
            }
            None => Err(error),
        },
        Ok(()) => Ok(()),
    }
}
