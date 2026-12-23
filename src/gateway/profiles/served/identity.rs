//! A new name for a profile, or the end of one. The gateway has the list of the chats in its memory and writes it again
//! and again, so another program asks the gateway to change it.

use serde_json::{Value, json};

use super::{path, shown, started_from_a_thread};
use crate::gateway::{
    profiles::http::{ask, is_a, made, part_of},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth, Tuple},
    },
};

macro_rules! module {
    ($name:literal) => {
        concat!("gateway.run_profile_reconcile:", $name)
    };
}
const RENAME: &str = module!("migrate_profile_identity_verb.<locals>._handler");
const REMOVE: &str = module!("purge_profile_identity_verb.<locals>._handler");
const REFRESH: &str = module!("_refresh_live_local_policies.<locals>._apply_locked");

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(module!("migrate_profile_identity_verb"), &[], |call| {
        Box::pin(async move { Some(Answer::result(handler(&call, RENAME).await)) })
    }),
    Rule::flow(module!("purge_profile_identity_verb"), &[], |call| {
        Box::pin(async move { Some(Answer::result(handler(&call, REMOVE).await)) })
    }),
    Rule::flow(RENAME, &[], |call| {
        Box::pin(async move { Some(Answer::result(rename(&call).await)) })
    }),
    Rule::flow(REMOVE, &[], |call| {
        Box::pin(async move { Some(Answer::result(remove(&call).await)) })
    }),
    Rule::flow(module!("_identity_verb_error"), &[], |call| {
        Box::pin(async move {
            let error: HermesError = call.need("exc")?;
            Some(Answer::result(problem(&call, &error).await))
        })
    }),
    Rule::flow(module!("_refresh_live_local_policies"), &[], |call| {
        Box::pin(async move { Some(Answer::result(refresh(&call).await)) })
    }),
    Rule::flow(REFRESH, &[], |call| {
        Box::pin(async move { Some(Answer::result(refresh_locked(&call).await)) })
    })
    .in_step(),
];

async fn handler(call: &Call, name: &str) -> Result<Value, HermesError> {
    let runner = Live::argument(call, "runner");
    let handler = runner.callback(name, json!({"runner": runner}), &["params"]);
    Ok(json!(handler.await?))
}

fn refuse(text: impl Into<Value>) -> Value {
    json!({"ok": false, "error": text.into()})
}

/// The error for the other program. It names the error of the storage, not the one around it.
async fn problem(call: &Call, error: &HermesError) -> Result<String, HermesError> {
    let taken = "persistence.housekeeping.profile_identity:ProfileIdentityCollision";
    let kind = if is_a(call, error, Object::name(taken)).await {
        "ValueError".to_owned()
    } else {
        ask(call, "storage_user_copy:error_type_name", json!([error])).await?
    };
    Ok(shown(call, &kind, error).await)
}

/// A name that the other program gave.
async fn param(call: &Call, name: &str) -> Result<String, HermesError> {
    let value: Value = Live::argument(call, "params").call("get", [name]).await?;
    let Truth(is_given) = ask(call, "builtins:bool", json!([value])).await?;
    if !is_given {
        return Ok(String::new());
    }
    let text: String = ask(call, "builtins:str", json!([value])).await?;
    Ok(text.trim().to_owned())
}

/// What the storage says that it changed.
async fn counts(done: Live<'_>) -> Result<Value, HermesError> {
    done.call("as_dict", ()).await
}

async fn rename(call: &Call) -> Result<Value, HermesError> {
    let (old, new) = (param(call, "old").await?, param(call, "new").await?);
    if old.is_empty() || new.is_empty() || old == new {
        return Ok(refuse("old/new required and must differ"));
    }
    let runner = Live::argument(call, "runner");
    let Some(chats) = runner.child("session_store").await? else {
        return Ok(refuse("live gateway has no session store"));
    };
    let mut opened = None;
    let work = rename_in(call, &runner, &chats, [&old, &new], &mut opened).await;
    if let Some(store) = opened {
        let close = store.call::<Value>("close", ());
        super::quiet(close, |error| {
            let kind = error.class_name();
            tracing::debug!("Failed to release renamed profile state DB: {kind}");
        })
        .await?;
    }
    answer(call, work, "migration").await
}

/// The result for the other program.
async fn answer(
    call: &Call,
    work: Result<Value, HermesError>,
    what: &str,
) -> Result<Value, HermesError> {
    match work {
        Err(error) if !error.is_cancel() => {
            let kind = error.class_name();
            tracing::warn!("Profile identity {what} failed: {kind}");
            let problem = module!("_identity_verb_error");
            Ok(refuse(ask::<Value>(call, problem, json!([error])).await?))
        }
        work => work,
    }
}

async fn rename_in<'a>(
    call: &'a Call,
    runner: &Live<'a>,
    chats: &Live<'a>,
    names: [&String; 2],
    opened: &mut Option<Live<'a>>,
) -> Result<Value, HermesError> {
    let mut db = json!({});
    if let Some(routes) = chats.child("_routing_persistence").await? {
        let done = routes
            .part_of("profile_identity.rekey_profile", names)
            .await?;
        db["routing"] = counts(done).await?;
    }
    let home: Value = chats
        .known_field("_routing_home")
        .await?
        .unwrap_or_default();
    let has_home: Truth = ask(call, "builtins:bool", json!([home])).await?;
    if has_home.0 {
        let home = made("operator:truediv", json!([path(home), "profiles"]));
        let home = made("operator:truediv", json!([home, names[1]]));
        let scope = Live::name(call, "persistence_assembly:profile_scope");
        let scope = scope.part_of_named("", (), json!({"home": home})).await?;
        if ask(call, "persistence_assembly:store_exists", json!([scope])).await? {
            let open = Live::name(call, "persistence_assembly:open_persistence");
            let store = opened.insert(open.part_of("", [&scope]).await?);
            let done = store
                .part_of("profile_identity.rekey_profile", names)
                .await?;
            db["profile"] = counts(done).await?;
            let refresh = module!("_refresh_live_local_policies");
            let args = json!([runner, part_of(&scope, "profile_dir"), store]);
            ask::<Value>(call, refresh, args).await?;
        }
    }
    let done: Value = chats.call("rekey_profile_routing", names).await?;
    Ok(json!({"ok": true, "rekeyed": done, "db": db}))
}

/// Only the end of a profile does this. A profile with a new name also leaves the served ones, and its chats must stay.
async fn remove(call: &Call) -> Result<Value, HermesError> {
    let name = param(call, "name").await?;
    if name.is_empty() {
        return Ok(refuse("name required"));
    }
    let runner = Live::argument(call, "runner");
    let Some(chats) = runner.child("session_store").await? else {
        return Ok(refuse("live gateway has no session store"));
    };
    let work = async {
        let mut db = json!({});
        if let Some(routes) = chats.child("_routing_persistence").await? {
            let done = routes
                .part_of("profile_identity.purge_profile", [&name])
                .await?;
            db["routing"] = counts(done).await?;
        }
        let done: Value = chats.call("purge_profile_routing", [&name]).await?;
        Ok(json!({"ok": true, "dropped": done, "db": db}))
    };
    answer(call, work.await, "purge").await
}

/// The rules of the chats of this computer that the gateway has in its memory follow the new name.
async fn refresh(call: &Call) -> Result<Value, HermesError> {
    let runner = Live::argument(call, "runner");
    let Some(registry) = runner.child("session_authorities").await? else {
        return Ok(Value::Null);
    };
    let home = [Object::argument("profile_dir")];
    let Some(owner) = registry.make("for_home", home).await? else {
        return Ok(Value::Null);
    };
    let bots = owner.other("gateway.session_local_recovery:local_adapter_map");
    let bots = bots.part_of("", [&owner]).await?;
    let local = Object::name("gateway.config:Platform.LOCAL");
    let Some(bot) = bots.make("get", [local]).await? else {
        return Ok(Value::Null);
    };
    let Some(rules) = bot.child("policies").await? else {
        return Ok(Value::Null);
    };
    if !rules.is_true().await? {
        return Ok(Value::Null);
    }
    let chats = owner.child("sessions").await?;
    let known = json!({
        "policies": rules,
        "sessions": chats.map_or_else(|| json!({}), |chats| json!(chats)),
        "profile_store": Object::argument("profile_store"),
    });
    if let Some(event_loop) = runner.child("_loop").await?
        && event_loop.call::<bool>("is_running", ()).await?
    {
        // A person can change the settings of a chat now, so each chat has its lock.
        let work = runner.callback(REFRESH, known, &[]).await?;
        let work = started_from_a_thread(&json!(work), json!([]), &event_loop);
        let end = Live::name(call, "operator:methodcaller");
        let end = end
            .part_of_named("", ["result"], json!({"timeout": 5.0}))
            .await?;
        return end.call("", [work]).await;
    }
    let store = Live::argument(call, "profile_store");
    let keys: Vec<Value> = ask(call, "builtins:list", json!([rules])).await?;
    for chat in keys {
        refresh_one(call, &rules, &store, &chat).await?;
    }
    Ok(Value::Null)
}

async fn refresh_locked(call: &Call) -> Result<Value, HermesError> {
    let (rules, chats, store) = (
        Live::argument(call, "policies"),
        Live::argument(call, "sessions"),
        Live::argument(call, "profile_store"),
    );
    let keys: Vec<Value> = ask(call, "builtins:list", json!([rules])).await?;
    for key in keys {
        let lock = match chats.make("get", [&key]).await? {
            Some(chat) => chat.child("mutation_lock").await?,
            None => None,
        };
        let one = refresh_one(call, &rules, &store, &key);
        match lock {
            Some(lock) => lock.hold("", one).await?,
            None => one.await?,
        }
    }
    Ok(Value::Null)
}

async fn refresh_one(
    call: &Call,
    rules: &Live<'_>,
    store: &Live<'_>,
    chat: &Value,
) -> Result<(), HermesError> {
    if !rules.call::<bool>("__contains__", [chat]).await? {
        return Ok(());
    }
    let saved = match store.part_of("bindings.receipt", [chat]).await {
        Err(error) => {
            let classes = Tuple {
                items: [
                    Object::name("persistence.core.errors:AuthorityRefusal"),
                    Object::name("builtins:KeyError"),
                ],
            };
            return if is_a(call, &error, classes).await {
                Ok(())
            } else {
                Err(error)
            };
        }
        saved => saved?,
    };
    let rule = made(
        "gateway.session_policy:restore_policy",
        json!([part_of(saved, "policy")]),
    );
    rules
        .call::<Value>("__setitem__", json!([chat, rule]))
        .await?;
    Ok(())
}
