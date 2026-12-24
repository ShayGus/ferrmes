//! Which storage a request reads and writes. Each profile has its own one.

use serde_json::{Value, json};

use crate::gateway::{
    profiles::http::{Made, ask, later, part_of},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth},
    },
};

/// While a thread has this lock, no other one opens or closes a storage of the listener.
const LOCK: &str = "_session_db_cache_lock";
const IS_CLOSED: &str = "_session_db_cache_closed";
const STORES: &str = "_home_stores";
const HOME: &str = "hermes_constants:get_hermes_home";
const GATE: &str = "gateway.platforms.api_server_drain:drain_gate";

/// The object, or `None`.
type Found<'a> = Result<Option<Live<'a>>, HermesError>;

fn answer(found: Found<'_>) -> Answer {
    Answer::result(found.map(|found| json!(found)))
}

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._current_response_store",
        &[],
        |call| Box::pin(async move { Some(answer(answers(&call).await)) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._open_and_cache_session_db",
        &[],
        |call| Box::pin(async move { Some(answer(open(&call).await)) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._close_cached_session_dbs",
        &[],
        |call| {
            Box::pin(async move {
                let close = "gateway.platforms.api_server_store:close_cached_stores";
                let done = ask::<Value>(&call, close, json!([Object::argument("self")]));
                Some(Answer::result(done.await))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._ensure_store",
        &[],
        |call| {
            Box::pin(async move {
                let own = Live::argument(&call, "self");
                Some(answer(match known(&call, &own).await {
                    Ok(None) => or_nothing(first(&call, &own).await),
                    Ok(Some(known)) => Ok(known),
                    Err(error) => Err(error),
                }))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._ensure_store_async",
        &[],
        |call| {
            Box::pin(async move {
                let own = Live::argument(&call, "self");
                Some(answer(match known(&call, &own).await {
                    Ok(None) => or_nothing(first_without_wait(&call, &own).await),
                    Ok(Some(known)) => Ok(known),
                    Err(error) => Err(error),
                }))
            })
        },
    )
    .in_step(),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._store_beside",
        &[],
        |call| Box::pin(async move { Some(answer(beside(&call).await)) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server_store:selected_session_db",
        &[],
        |call| {
            Box::pin(async move {
                let adapter = Live::argument(&call, "adapter");
                let home = json!(Object::argument("home"));
                Some(answer(of_owner(&adapter, &home, true).await))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_store:adapter_persistence",
        &[],
        |call| Box::pin(async move { Some(answer(persistence(&call).await)) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server_store:authority_store",
        &[],
        |call| {
            Box::pin(async move {
                let find = Live::name(&call, "gateway.session_persistence:authority_persistence");
                let found = find.make("", [Object::argument("authority")]).await;
                let none = || {
                    let text = "the authority has no storage interface handle";
                    HermesError::new("persistence:StoreUnavailable", text)
                };
                Some(Answer::result(
                    found
                        .and_then(|store| store.ok_or_else(none))
                        .map(|store| json!(store)),
                ))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_store:close_cached_stores",
        &[],
        |call| Box::pin(async move { Some(Answer::result(close(&call).await)) }),
    ),
];

/// A profile without a storage gets no error: the request answers that there is none.
fn or_nothing(found: Found<'_>) -> Found<'_> {
    match found {
        Err(error) if !error.is_cancel() => {
            let kind = error.class_name();
            tracing::debug!("Session store unavailable for API server: {kind}");
            Ok(None)
        }
        found => found,
    }
}

async fn is_closed(own: &Live<'_>) -> Result<bool, HermesError> {
    let Truth(is_closed) = own.field(IS_CLOSED).await?;
    Ok(is_closed)
}

/// The home of the profile that the request is for.
async fn home(call: &Call) -> Result<Value, HermesError> {
    ask(call, HOME, json!([])).await
}

/// The saved answers of the profile. The client chooses the names in it, so a storage for all profiles would let the
/// key of one profile read the chats of another.
async fn answers(call: &Call) -> Found<'_> {
    let own = Live::argument(call, "self");
    let home = home(call).await?;
    let name: String = ask(call, "builtins:str", json!([home])).await?;
    let usual: Value = own.field("_response_store_home").await?;
    if usual == name {
        return own.child("_response_store").await;
    }
    let find = async {
        if let Some(store) = own.make("_response_stores.get", [&name]).await? {
            return Ok(Some(store));
        }
        let path = Made::by(
            "operator:truediv",
            json!([home, "response_store.db"]),
            json!({}),
        );
        let path: String = ask(call, "builtins:str", json!([path])).await?;
        let gate = Made::by(GATE, json!([own]), json!({}));
        let make = Live::name(call, "gateway.platforms.api_server:ResponseStore");
        let named = json!({"db_path": path, "drain_gate": gate});
        let store = make.part_of_named("", (), named).await?;
        own.call::<Value>("_response_stores.__setitem__", json!([name, store]))
            .await?;
        Ok(Some(store))
    };
    own.hold("_response_store_lock", find).await
}

/// The storage of the owner of all chats of this home. There is none for a profile that this gateway does not own.
async fn of_owner<'a>(own: &Live<'a>, home: &Value, must_be: bool) -> Found<'a> {
    let find = "gateway.session_authorities:authority_for_home";
    let runner = part_of(own, "gateway_runner");
    let owner = own.made_by(find, json!([runner, home])).await?;
    if must_be && owner.is_none() {
        return Ok(None);
    }
    if own.hold(LOCK, is_closed(own)).await? {
        return Ok(None);
    }
    match owner {
        Some(owner) if must_be => owner.part("persistence").await.map(Some),
        Some(owner) => owner.child("persistence").await,
        None => Ok(None),
    }
}

/// Opens the storage of a home, or takes the open one. It fails when the storage cannot open, so that the caller sees it.
async fn open(call: &Call) -> Found<'_> {
    let own = Live::argument(call, "self");
    let home = json!(Object::argument("home"));
    if own.child("gateway_runner").await?.is_some() {
        let find = "gateway.platforms.api_server_store:selected_session_db";
        return own.made_by(find, json!([own, home])).await;
    }
    let name: String = ask(call, "builtins:str", json!([home])).await?;
    let find = async {
        if is_closed(&own).await? {
            return Ok((None, true));
        }
        if let Some(store) = own.make(&format!("{STORES}.get"), [&name]).await? {
            return Ok((Some(store), false));
        }
        let scope = "persistence_assembly:profile_scope";
        let scope = Made::by(
            "operator:call",
            json!([Object::name(scope)]),
            json!({"home": home}),
        );
        let open = Live::name(call, "persistence_assembly:open_persistence");
        let store = open
            .part_of_named("", [scope], json!({"eager": true}))
            .await?;
        own.call::<Value>(&format!("{STORES}.__setitem__"), json!([name, store]))
            .await?;
        Ok((Some(store), true))
    };
    let (store, is_ready) = own.hold(LOCK, find).await?;
    if let Some(store) = store.as_ref().filter(|_| !is_ready) {
        // The storage can be closed since then, for example when its profile was removed and came back.
        store.call::<Value>("ready", ()).await?;
    }
    Ok(store)
}

/// The storage that needs no search: the one of the owner of all chats, or the one that this listener was given.
async fn known<'a>(
    call: &'a Call,
    own: &Live<'a>,
) -> Result<Option<Option<Live<'a>>>, HermesError> {
    if own.child("gateway_runner").await?.is_some() {
        let find = "gateway.platforms.api_server_store:selected_session_db";
        let home = home(call).await?;
        return own.made_by(find, json!([own, home])).await.map(Some);
    }
    Ok(own.child("_session_db").await?.map(Some))
}

async fn first<'a>(call: &'a Call, own: &Live<'a>) -> Found<'a> {
    let home = home(call).await?;
    own.make("_open_and_cache_session_db", [home]).await
}

/// The same for the event loop: only a worker thread waits for the disk, and only one request opens the storage.
async fn first_without_wait<'a>(call: &'a Call, own: &Live<'a>) -> Found<'a> {
    // The thread does not see the profile of the request, so the home is known before.
    let home = home(call).await?;
    let name: String = ask(call, "builtins:str", json!([home])).await?;
    let get = format!("{STORES}.get");
    let cached = async || own.hold(LOCK, own.make(&get, [&name])).await;
    let gate = Live::name(call, GATE).part_of("", [own]).await?;
    if let Some(store) = cached().await? {
        gate.call::<Value>("to_thread", [part_of(&store, "ready")])
            .await?;
        return Ok(Some(store));
    }
    if own.child("_session_db_lock").await?.is_none() {
        let lock = Live::name(call, "asyncio:Lock").part_of("", ()).await?;
        own.set("_session_db_lock", lock).await?;
    }
    let open = async {
        if let Some(store) = cached().await? {
            return Ok(Some(store));
        }
        let open = part_of(own, "_open_and_cache_session_db");
        gate.make("to_thread", json!([open, home])).await
    };
    own.hold("_session_db_lock", open).await
}

/// The other way to the same storage, for the code that does not wait for it.
async fn beside(call: &Call) -> Found<'_> {
    let own = Live::argument(call, "self");
    if Live::optional(call, "db").is_none() {
        return Ok(None);
    }
    let find = "gateway.platforms.api_server_store:adapter_persistence";
    let Some(store) = own.made_by(find, [&own]).await? else {
        return Ok(None);
    };
    let wrap = "gateway.platforms.api_server_drain:wrap_store_aio";
    let gate = Made::by(GATE, json!([own]), json!({}));
    own.made_by(wrap, json!([store, gate])).await
}

async fn persistence(call: &Call) -> Found<'_> {
    let own = Live::argument(call, "adapter");
    let given: Value = call.get("home").unwrap_or_default();
    let home = if given.is_null() {
        home(call).await?
    } else {
        given
    };
    if own.child("gateway_runner").await?.is_some() {
        return of_owner(&own, &home, false).await;
    }
    let given = own.child("_session_db").await?;
    let has_given = given.is_some();
    let find = async {
        if is_closed(&own).await? {
            return Ok(None);
        }
        if given.is_some() {
            return Ok(given);
        }
        let name: String = ask(call, "builtins:str", json!([home])).await?;
        own.make(&format!("{STORES}.get"), [name]).await
    };
    let found = own.hold(LOCK, find).await?;
    if let (true, Some(given)) = (has_given, &found)
        && !given
            .is_one_of(&["persistence_assembly:Persistence"])
            .await?
    {
        return Ok(None);
    }
    Ok(found)
}

/// Closes the storages of the listener. None can open after that.
async fn close(call: &Call) -> Result<Value, HermesError> {
    let own = Live::argument(call, "adapter");
    let take = async {
        own.set(IS_CLOSED, true).await?;
        let all = Live::name(call, "builtins:list");
        let all = all
            .part_of(
                "",
                [later(
                    &own,
                    &format!("{STORES}.values"),
                    json!([]),
                    json!({}),
                )],
            )
            .await;
        own.call::<Value>(&format!("{STORES}.clear"), ()).await?;
        all
    };
    let all = own.hold(LOCK, take).await?;
    for place in 0..all.length().await? {
        let Some(store) = all.item(place).await? else {
            continue;
        };
        match store.call::<Value>("close", ()).await {
            Err(error) if error.is_cancel() => return Err(error),
            Err(error) => {
                let kind = error.class_name();
                tracing::debug!("a storage did not close: {kind}");
            }
            Ok(_) => {}
        }
    }
    Ok(Value::Null)
}
