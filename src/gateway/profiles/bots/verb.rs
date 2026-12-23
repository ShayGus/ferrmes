//! The command `reconcile-platforms` of another program, for example after a person saved the settings.

use serde_json::{Value, json};

use super::{keys, ledger::LISTS, module, names_of, plan::Plan};
use crate::gateway::{
    profiles::{
        http::{ask, made},
        served::{SERVED, dict_or_new, is_set, path, started_from_a_thread},
    },
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth},
    },
};

const HANDLER: &str = module!("reconcile_platforms_verb.<locals>._handler");
const HOME: &str = "hermes_constants:get_process_hermes_home";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(module!("reconcile_platforms_verb"), &[], |call| {
        Box::pin(async move {
            let runner = Live::argument(&call, "runner");
            let known = json!({
                "runner": runner,
                "loop": Object::argument("loop"),
                // The other program can leave this out.
                "params": null,
            });
            let handler = runner.callback(HANDLER, known, &["params"]).await;
            Some(Answer::result(handler.map(|handler| json!(handler))))
        })
    }),
    Rule::flow(HANDLER, &[], |call| {
        Box::pin(async move { Some(Answer::result(answer(&call).await)) })
    }),
];

/// Waits some seconds for the event loop. A bot can need longer to connect, and then the answer says what goes on.
async fn answer(call: &Call) -> Result<Value, HermesError> {
    let runner = Live::argument(call, "runner");
    let home = match Live::optional(call, "params") {
        Some(params) => params.call("get", ["home"]).await?,
        None => Value::Null,
    };
    let Truth(is_given) = ask(call, "builtins:bool", json!([home])).await?;
    let home = if is_given {
        home
    } else {
        made(HOME, json!([]))
    };
    let home = path(made("builtins:str", json!([home])));
    let home: Value = ask(call, "pathlib:Path.expanduser", json!([home])).await?;
    let key = async |home: Value| {
        ask::<Value>(call, "hermes_constants:hermes_home_key", json!([home])).await
    };
    let wanted = key(home.clone()).await?;
    let first: Value = runner.call("_primary_platform_home", ()).await?;
    let mut profile = None;
    if wanted != key(first).await? && wanted != key(made(HOME, json!([]))).await? {
        let served = dict_or_new(&runner, SERVED).await?;
        for name in keys(&served).await? {
            if key(served.call("get", [&name]).await?).await? == wanted {
                profile = Some(ask::<String>(call, "builtins:str", json!([name])).await?);
                break;
            }
        }
        if profile.is_none() {
            let home: String = ask(call, "builtins:str", json!([home])).await?;
            let error = "home is not served by this gateway";
            return Ok(json!({"applied": false, "error": error, "home": home}));
        }
    }
    let event_loop = Live::argument(call, "loop");
    let start = runner.part("answer_platform_reconcile").await?;
    let work = started_from_a_thread(&start, json!([profile]), &event_loop);
    let limit = json!({"timeout": Object::name(module!("_VERB_WAIT_SECS"))});
    let end = Live::name(call, "operator:methodcaller")
        .part_of_named("", ["result"], limit)
        .await?;
    match end.call::<Value>("", [work]).await {
        // The work goes on. The next answer has what it does.
        Err(error) if error.class_name() == "TimeoutError" => pending(&runner, profile).await,
        receipt => deliver(&runner, receipt?).await,
    }
}

async fn pending(runner: &Live<'_>, profile: Option<String>) -> Result<Value, HermesError> {
    let plan: Value = runner.call("platform_plan_in_flight", [&profile]).await?;
    let plan: Plan = serde_json::from_value(plan["f"].clone()).unwrap_or_default();
    let installs = profile.is_none() && is_set(runner, "_primary_installing").await?;
    Ok(json!({
        "applied": true,
        "pending": true,
        "starting": names_of(&plan.start),
        "restarting": names_of(&plan.restart),
        "stopping": names_of(&plan.stop),
        "installing": installs,
    }))
}

/// The answer has all changes that nobody got yet. Nothing waits after that, so no change is in two answers.
async fn deliver(runner: &Live<'_>, mut receipt: Value) -> Result<Value, HermesError> {
    let Some(profile) = receipt.get("profile").filter(|profile| !profile.is_null()) else {
        return Ok(receipt);
    };
    let answer: Value = runner
        .call("platform_change_ledger.drain", [profile])
        .await?;
    if !answer.is_null() {
        return Ok(answer);
    }
    // The gateway does not serve the profile any more.
    for list in LISTS {
        receipt[list] = json!([]);
    }
    receipt["changed"] = json!(false);
    Ok(receipt)
}
