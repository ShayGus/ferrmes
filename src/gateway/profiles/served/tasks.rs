//! The regular work of the gateway that every served profile needs, each time in the scope of that profile.

use serde_json::{Value, json};

use super::{is_set, path, quiet};
use crate::gateway::{
    profiles::http::{ask, made},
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
const EACH: &str = module!("_for_each_served_profile");
const SERVERS: &str = module!("_mcp_config_reconciler.<locals>.all");
const SERVERS_OF_ONE: &str = module!("_mcp_config_reconciler.<locals>._reconcile_current");
const CHORE: &str = module!("profile_scoped_chore.<locals>.all");
const CHORE_OF_ONE: &str = module!("profile_scoped_chore.<locals>.one");

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(EACH, &[], |call| {
        Box::pin(async move { Some(Answer::result(for_each(&call).await)) })
    }),
    Rule::flow(module!("_mcp_config_reconciler"), &[], |call| {
        Box::pin(async move { Some(Answer::result(servers(&call).await)) })
    }),
    Rule::flow(SERVERS_OF_ONE, &[], |call| {
        Box::pin(async move { Some(Answer::result(check_servers(&call).await)) })
    }),
    Rule::flow(module!("profile_scoped_chore"), &[], |call| {
        Box::pin(async move {
            let any = Live::name(&call, EACH);
            let known = json!({"chore": Object::argument("chore")});
            let one = any.callback(CHORE_OF_ONE, known, &["label"]).await;
            Some(Answer::result(match one {
                Ok(one) => all(&any, CHORE, one).await,
                Err(error) => Err(error),
            }))
        })
    }),
    Rule::flow(CHORE_OF_ONE, &[], |call| {
        Box::pin(async move {
            let chore = Live::argument(&call, "chore");
            Some(Answer::result(chore.call::<Value>("", ()).await))
        })
    }),
    Rule::plain(SERVERS, &[], |_| Some(run_all().into())),
    Rule::plain(CHORE, &[], |_| Some(run_all().into())),
];

/// A function that does this work for each profile.
async fn all(any: &Live<'_>, name: &str, one: Option<Live<'_>>) -> Result<Value, HermesError> {
    let known = json!({"runner": Object::argument("runner"), "body": one});
    Ok(json!(any.callback(name, known, &[]).await?))
}

fn run_all() -> Value {
    let args = json!([Object::argument("runner"), Object::argument("body")]);
    made(EACH, args)
}

/// This work has a thread of its own, and nothing there says which profile it is for.
async fn for_each(call: &Call) -> Result<Value, HermesError> {
    let body = Live::argument(call, "body");
    let config = match Live::optional(call, "runner") {
        Some(runner) => runner.child("config").await?,
        None => None,
    };
    let has_more = match &config {
        Some(config) => is_set(config, "multiplex_profiles").await?,
        None => false,
    };
    if !has_more {
        // Usually the gateway has the secrets of its only profile. With a shared room it has a scope for them too.
        let scope = Live::name(call, "gateway.run_turn:GatewayTurnMixin");
        let work = body.call::<Value>("", ["default"]);
        scope.within("_standalone_launch_scope", (), work).await?;
        return Ok(Value::Null);
    }
    let homes = made("gateway.run:_multiplex_profile_homes", json!([config]));
    let homes: Vec<Tuple<(Value, Value)>> = ask(call, "builtins:list", json!([homes])).await?;
    for Tuple {
        items: (name, home),
    } in homes
    {
        let name: String = ask(call, "builtins:str", json!([name])).await?;
        let scope = Live::name(call, "gateway.run:_profile_runtime_scope");
        let work = body.call::<Value>("", [&name]);
        // A profile whose files cannot be read does not stop the work for the next ones.
        quiet(scope.within("", [path(home)], work), |error| {
            let kind = error.class_name();
            tracing::debug!("Housekeeping for profile {name} skipped: {kind}");
        })
        .await?;
    }
    Ok(Value::Null)
}

/// A function that starts the servers for tools that the settings have, and stops the other ones.
async fn servers(call: &Call) -> Result<Value, HermesError> {
    let any = Live::name(call, EACH);
    let seen = any.other("builtins:set").part_of("", ()).await?;
    let one = any
        .callback(SERVERS_OF_ONE, json!({"primed": seen}), &["label"])
        .await?;
    all(&any, SERVERS, one).await
}

/// The start of the gateway already did the first check of each profile.
async fn check_servers(call: &Call) -> Result<Value, HermesError> {
    let (seen, label) = (Live::argument(call, "primed"), Object::argument("label"));
    let Truth(is_seen) = seen.call("__contains__", [&label]).await?;
    if !is_seen {
        return seen.call("add", [label]).await;
    }
    // Nobody is there who could log in.
    let no_login = Live::name(call, "tools.mcp.auth:suppress_interactive_oauth");
    let check = "tools.mcp.manager:reconcile_mcp_servers_with_config";
    let result: Value = no_login.within("", (), ask(call, check, json!([]))).await?;
    let has = |part: &str| {
        result[part]
            .as_array()
            .is_some_and(|names| !names.is_empty())
    };
    if has("removed") || has("added") {
        let label: String = call.get("label").unwrap_or_default();
        tracing::info!(
            "MCP servers reconciled with config ({label}): removed={} added={}",
            result["removed"],
            result["added"]
        );
    }
    Ok(Value::Null)
}
