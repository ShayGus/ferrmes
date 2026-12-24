//! The commands `serve` and `unserve` of another program, for one profile.

use serde_json::{Value, json};

use super::{
    Homes, SERVED, TO_THREAD, first_profile, installed, is_set, pairs, path, says, served_homes,
    shown, started_from_a_thread,
};
use crate::gateway::{
    profiles::http::{ask, made},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth},
    },
};

macro_rules! module {
    ($name:literal) => {
        concat!("gateway.run_profile_reconcile:", $name)
    };
}
const HANDLER: &str = module!("_profile_lifecycle_verb.<locals>.handler");
const APPLY: &str = module!("_profile_lifecycle_verb.<locals>.apply");

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(module!("_profile_lifecycle_verb"), &[], |call| {
        Box::pin(async move { Some(Answer::result(verb(&call).await)) })
    }),
    Rule::flow(HANDLER, &[], |call| {
        Box::pin(async move { Some(Answer::result(answer(&call).await)) })
    }),
    Rule::flow(APPLY, &[], |call| {
        Box::pin(async move {
            let runner = Live::argument(&call, "runner");
            Some(Answer::result(apply(&call, &runner).await))
        })
    })
    .in_step(),
    Rule::flow(module!("unserve_profile_verb"), &[], |call| {
        Box::pin(async move { Some(Answer::result(which(&call, false).await)) })
    }),
    Rule::flow(module!("serve_profile_verb"), &[], |call| {
        Box::pin(async move { Some(Answer::result(which(&call, true).await)) })
    }),
];

async fn which(call: &Call, serve: bool) -> Result<Value, HermesError> {
    let verb = Live::name(call, module!("_profile_lifecycle_verb"));
    let runner = [Object::argument("runner")];
    let verb = verb.make_named("", runner, json!({"serve": serve})).await?;
    Ok(json!(verb))
}

/// The event loop does the work, and another thread answers the program that asks.
async fn verb(call: &Call) -> Result<Value, HermesError> {
    let runner = Live::argument(call, "runner");
    let mut known = json!({"runner": runner, "serve": Object::argument("serve")});
    let apply = runner.callback(APPLY, known.clone(), &["name"]).await?;
    known["apply"] = json!(apply);
    known["loop"] = made("asyncio:get_running_loop", json!([]));
    // The last work for each name, until somebody got its result.
    known["operations"] = json!(runner.other("builtins:dict").part_of("", ()).await?);
    Ok(json!(runner.callback(HANDLER, known, &["params"]).await?))
}

fn refuse(text: &str) -> Value {
    json!({"error": text})
}

/// Waits some seconds for the end of the work. After that, the answer says that the work goes on, and the other program
/// can ask for its result with `follow`.
async fn answer(call: &Call) -> Result<Value, HermesError> {
    let (params, work) = (
        Live::argument(call, "params"),
        Live::argument(call, "operations"),
    );
    let name: Value = params.call("get", ["name"]).await?;
    let key = name.as_str().unwrap_or_default();
    let Truth(is_later) = params.call("get", ["follow"]).await?;
    let future = if is_later {
        let Some(future) = work.make("get", [key]).await? else {
            let Truth(serve) = call.get("serve").unwrap_or_default();
            let verb = if serve { "serve" } else { "unserve" };
            let name: String = ask(call, "builtins:str", json!([name])).await?;
            return Ok(refuse(&format!("no {verb} of '{name}' is in flight")));
        };
        future
    } else {
        let (apply, event_loop) = (Live::argument(call, "apply"), Live::argument(call, "loop"));
        let start = started_from_a_thread(&apply, json!([name]), &event_loop);
        let future = runnerless(&work, start).await?;
        work.call::<Value>("__setitem__", json!([key, future]))
            .await?;
        future
    };
    let limit = json!({"timeout": 5.0});
    let answer = match future.call_named::<Value>("result", (), limit).await {
        Err(error) if error.class_name() == "TimeoutError" => {
            let runner = Live::argument(call, "runner");
            let names: Value = runner.call("served_profile_names", ()).await?;
            return Ok(json!({"pending": true, "follow": true, "served_profiles": names}));
        }
        Err(error) if !error.is_cancel() => {
            let kind: String =
                ask(call, "storage_user_copy:error_type_name", json!([error])).await?;
            tracing::warn!("Profile lifecycle request failed: {kind}");
            refuse(&shown(call, &kind, &error).await)
        }
        answer => answer?,
    };
    if let Some(now) = work.make("get", [key]).await?
        && now.same(&future).await?
    {
        work.call::<Value>("__delitem__", [key]).await?;
    }
    Ok(answer)
}

/// Keeps the object that Python makes for a value.
async fn runnerless<'a>(any: &Live<'a>, value: Value) -> Result<Live<'a>, HermesError> {
    let same = any.other("operator:itemgetter").part_of("", [0]).await?;
    same.part_of("", [[value]]).await
}

async fn apply(call: &Call, runner: &Live<'_>) -> Result<Value, HermesError> {
    let is_ready = says(runner, "_multiplex_on").await?
        && is_set(runner, "_running").await?
        && runner.child(SERVED).await?.is_some();
    if !is_ready {
        return Ok(refuse("host multiplexer is not ready"));
    }
    runner
        .within("_reconcile_lock", (), change(call, runner))
        .await
}

async fn change(call: &Call, runner: &Live<'_>) -> Result<Value, HermesError> {
    let first = first_profile(runner).await?;
    let name: Value = call.get("name").unwrap_or_default();
    let Some(name) = name
        .as_str()
        .filter(|name| !name.is_empty() && *name != first)
    else {
        return Ok(refuse("a non-launch profile name is required"));
    };
    let mut known: Homes = served_homes(runner).await?;
    let Truth(serve) = call.get("serve").unwrap_or_default();
    if !serve {
        let Some(home) = known.shift_remove(name) else {
            return Ok(refuse(&format!("profile '{name}' is not served")));
        };
        runner
            .call::<Value>("_unserve_profile", json!([name, path(home)]))
            .await?;
        let save = module!("record_served_profiles_off_loop");
        ask::<Value>(call, save, json!([runner, first, pairs(&known)])).await?;
        let names: Value = runner.call("served_profile_names", ()).await?;
        return Ok(json!({"unserved": name, "served_profiles": names}));
    }
    let all = installed(runner, json!({"include_parked": true})).await?;
    let Some(home) = all.get(name) else {
        return Ok(refuse(&format!("unknown profile '{name}'")));
    };
    let is_parked = json!([
        Object::name("hermes_cli.profiles:profile_is_parked"),
        path(home)
    ]);
    if name != "default" && ask::<Truth>(call, TO_THREAD, is_parked).await?.0 {
        return Ok(refuse(&format!(
            "profile '{name}' is parked (gateway.parked)"
        )));
    }
    if known.contains_key(name) {
        return Ok(refuse(&format!("profile '{name}' is already served")));
    }
    known.insert(name.to_owned(), home.clone());
    let args = json!([known, [name], [], []]);
    let why = json!({"reason": "control-socket"});
    let result: Value = runner
        .call_named("_apply_profile_changes", args, why)
        .await?;
    let names = &result["served_profiles"];
    if !names
        .as_array()
        .is_some_and(|names| names.contains(&json!(name)))
    {
        let text = format!("profile '{name}' was removed or parked during startup");
        return Ok(refuse(&text));
    }
    Ok(json!({"served": name, "served_profiles": names}))
}
