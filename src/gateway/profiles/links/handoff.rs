//! The task that takes chats from the terminal to an app, as `/handoff` asks for it.

use serde_json::{Value, json};

use super::{gateway, is_running, own};
use crate::gateway::{
    profiles::{
        http::{ask, later, made, part_of, text_of},
        served::{and_then_always, quiet, says},
    },
    python::is_true,
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth, Tuple},
    },
};

const DISPATCH: &str = gateway!("_handoff_watcher.<locals>._dispatch");
const SCOPE_OR_NULL: &str = gateway!("_async_scope_or_null");
const SCOPE: &str = "gateway.run:_async_profile_runtime_scope";
const SCOPES: &str = "gateway.run:_resolve_handoff_watch_scopes";
const STORE: &str = "aio.coordination";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(gateway!("_handoff_watcher"), &[], |call| {
        Box::pin(async move { Some(Answer::result(watch(&call).await)) })
    })
    .in_step(),
    Rule::flow(DISPATCH, &[], |call| {
        Box::pin(async move { Some(Answer::result(dispatch(&call).await)) })
    })
    .in_step(),
];

/// The profiles whose chats the task looks at. The first one has no name and no home.
type Scopes = Vec<Tuple<(Value, Value)>>;

async fn watch(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    // The bots connect first.
    ask::<Value>(call, "asyncio:sleep", json!([5])).await?;
    let method = made(
        "inspect:signature",
        json!([part_of(&own, "_process_handoff")]),
    );
    let count = json!([part_of(method, "parameters")]);
    let count = ask::<usize>(call, "builtins:len", count).await;
    let takes_profile = match count {
        Err(error) if error.is_cancel() => return Err(error),
        count => count.is_ok_and(|count| count >= 2),
    };
    // Each chat needs a full answer of the agent, so the task does not wait for it.
    let at_work = Live::name(call, "builtins:dict").part_of("", ()).await?;
    // A chat of a gateway that died in the middle blocks the next try for this chat.
    for scope in ask::<Scopes>(call, SCOPES, json!([own])).await? {
        let clean = async {
            ask::<Value>(call, "gateway.run:_reclaim_stale", json!([own])).await?;
            Ok(())
        };
        quiet(in_scope(call, &scope.items.1, clean), |error| {
            let kind = error.class_name();
            tracing::debug!("Stale-handoff reclaim failed ({kind})");
        })
        .await?;
    }
    let work = async {
        while is_running(&own).await? {
            let round = async {
                for Tuple {
                    items: (profile, home),
                } in ask::<Scopes>(call, SCOPES, json!([own])).await?
                {
                    if !home.is_null() && !has_work(call, &own, &home).await? {
                        continue;
                    }
                    let look = look(call, &own, &at_work, &profile, takes_profile);
                    in_scope(call, &home, look).await?;
                }
                Ok(())
            };
            quiet(round, |error| {
                let kind = error.class_name();
                tracing::debug!("Handoff watcher tick error: {kind}");
            })
            .await?;
            ask::<Value>(call, "asyncio:sleep", json!([Object::argument("interval")])).await?;
        }
        Ok(())
    };
    and_then_always(work, end(call, &at_work)).await?;
    Ok(Value::Null)
}

/// Does some work with the settings and the secrets of a profile.
async fn in_scope<T>(
    call: &Call,
    home: &Value,
    work: impl Future<Output = Result<T, HermesError>>,
) -> Result<T, HermesError> {
    let scope = Live::name(call, SCOPE_OR_NULL);
    let args = json!([Object::name(SCOPE), home]);
    scope.within("", args, work).await
}

/// Whether a profile has a chat that waits. This costs less than the scope of the profile.
async fn has_work(call: &Call, own: &Live<'_>, home: &Value) -> Result<bool, HermesError> {
    let check = Object::name("gateway.run_idle_gates:profile_has_pending_handoff");
    let check = made("functools:partial", json!([check, home]));
    let gate = "gateway.run_idle_gates:off_loop_gate";
    let Truth(has_work) = ask(call, gate, json!([own, check])).await?;
    Ok(has_work)
}

/// Starts the work for each chat that waits in the storage of the profile of this scope.
async fn look(
    call: &Call,
    own: &Live<'_>,
    at_work: &Live<'_>,
    profile: &Value,
    takes_profile: bool,
) -> Result<(), HermesError> {
    let Some(store) = own.child("persistence").await? else {
        return Ok(());
    };
    let chats = store.part(STORE).await?;
    let waiting = chats.part_of("list_pending_handoffs", ()).await?;
    let waiting = own.other("builtins:list").part_of("", [waiting]).await?;
    for place in 0..waiting.length().await? {
        let Some(chat) = waiting.item(place).await? else {
            continue;
        };
        let id: Value = chat.field("session_id").await?;
        if !is_true(&id) || at_work.call::<Truth>("__contains__", [&id]).await?.0 {
            continue;
        }
        let claim = json!({"session_id": id});
        let Truth(is_mine) = chats.call_named("claim_handoff", (), claim).await?;
        if !is_mine {
            continue;
        }
        let row = json!({
            "id": id,
            "handoff_platform": part_of(&chat, "platform"),
            "title": part_of(&chat, "title"),
        });
        let known = json!({
            "self": own,
            "row": row,
            "session_id": id,
            "store": store,
            "profile_name": profile,
            "takes_profile": takes_profile,
            "inflight": at_work,
        });
        let work = own.callback(DISPATCH, known, &[]).await?;
        let work = later(work, "__call__", json!([]), json!({}));
        // The task copies the scope of the profile here, and it runs after the end of the scope.
        let task = Live::name(call, "asyncio:ensure_future")
            .later("", [work])
            .await?;
        at_work
            .call::<Value>("__setitem__", json!([id, task]))
            .await?;
    }
    Ok(())
}

/// Takes one chat to its app and writes how it ended.
async fn dispatch(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let store = Live::argument(call, "store").part(STORE).await?;
    let id: Value = call.get("session_id").unwrap_or_default();
    let mut args = vec![Object::argument("row")];
    if call.get("takes_profile").unwrap_or_default() {
        args.push(Object::argument("profile_name"));
    }
    let done = async {
        own.make("_process_handoff", args).await?;
        let done = json!({"session_id": id});
        store
            .call_named::<Value>("complete_handoff", (), done)
            .await?;
        Ok::<_, HermesError>(())
    };
    let work = async {
        match done.await {
            Err(error) if !error.is_cancel() => {
                let (chat, kind) = (crate::gateway::python::str_of(&id), error.class_name());
                tracing::warn!("Handoff for session {chat} failed: {kind}");
                let failed = json!({"session_id": id, "error": text_of(call, &error).await});
                let note = store.call_named::<Value>("fail_handoff", (), failed);
                quiet(note, |error| {
                    let kind = error.class_name();
                    tracing::debug!("Could not record handoff failure ({kind})");
                })
                .await?;
                Ok(())
            }
            // After a cancel, the next start of the gateway writes that the chat failed.
            done => done,
        }
    };
    let end = async {
        let at_work = Live::argument(call, "inflight");
        at_work.call::<Value>("pop", json!([id, null])).await?;
        Ok(())
    };
    and_then_always(work, end).await?;
    Ok(Value::Null)
}

/// Waits a while for the chats at work. A cancel at once would leave them without an end.
async fn end(call: &Call, at_work: &Live<'_>) -> Result<(), HermesError> {
    let list = Live::name(call, "builtins:list");
    let all = later(at_work, "values", json!([]), json!({}));
    let all = list.part_of("", [all]).await?;
    let mut tasks = Vec::new();
    for place in 0..all.length().await? {
        if let Some(task) = all.item(place).await?
            && !says(&task, "done").await?
        {
            tasks.push(task);
        }
    }
    if tasks.is_empty() {
        return Ok(());
    }
    let wait = Live::name(call, "asyncio:wait");
    let limit = json!({"timeout": Object::argument("drain_timeout")});
    quiet(wait.call_named::<Value>("", [&tasks], limit), |error| {
        let kind = error.class_name();
        tracing::debug!("Handoff drain raised ({kind})");
    })
    .await?;
    for task in tasks {
        if !says(&task, "done").await? {
            task.call::<Value>("cancel", ()).await?;
        }
    }
    Ok(())
}
