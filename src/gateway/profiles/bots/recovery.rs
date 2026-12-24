//! At the start of the gateway, the plugins that the bots need come beside the start, so a slow install stops no other
//! bot.

use serde_json::{Value, json};

use super::module;
use crate::gateway::{
    profiles::http::{ask, made, part_of},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth},
    },
};

const RUN: &str = module!("_recover_beside_start.<locals>._run");
const SETTLE: &str = module!("_recover_beside_start.<locals>._settle");
const DONE: &str = module!("start_recovered_platforms.<locals>._done");

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(module!("_recover_beside_start"), &[], |call| {
        Box::pin(async move { Some(Answer::result(begin(&call).await)) })
    }),
    Rule::flow(RUN, &[], |call| {
        Box::pin(async move { Some(Answer::result(install(&call).await)) })
    }),
    Rule::flow(SETTLE, &[], |call| {
        Box::pin(async move { Some(Answer::result(settle(&call).await)) })
    }),
    Rule::flow(module!("recover_plugins_for_start"), &[], |call| {
        Box::pin(async move { Some(Answer::result(wait(&call).await)) })
    })
    .in_step(),
    Rule::flow(module!("start_recovered_platforms"), &[], |call| {
        Box::pin(async move { Some(Answer::result(follow(&call).await)) })
    }),
    Rule::flow(DONE, &[], |call| {
        Box::pin(async move { Some(Answer::result(end(&call).await)) })
    }),
];

/// The install has a thread of its own. A download that hangs does not hold the end of the gateway.
async fn begin(call: &Call) -> Result<Value, HermesError> {
    let event_loop = Live::name(call, "asyncio:get_running_loop")
        .part_of("", ())
        .await?;
    let future = event_loop.make("create_future", ()).await?;
    let settle = event_loop.callback(SETTLE, json!({"future": future}), &["outcome", "error"]);
    let known = json!({"loop": event_loop, "settle": settle.await?});
    let run = event_loop.callback(RUN, known, &[]).await?;
    let thread = Live::name(call, "agent.memory_provider:spawn_context_thread");
    let name = json!({"name": "gateway-start-plugin-recovery"});
    let thread = thread.part_of_named("", [run], name).await?;
    thread.call::<Value>("start", ()).await?;
    Ok(json!(future))
}

async fn install(call: &Call) -> Result<Value, HermesError> {
    let install = "gateway.run_startup:recover_left_core_at_gateway_start";
    let (done, error) = match ask::<Value>(call, install, json!([])).await {
        Ok(done) => (done, None),
        Err(error) if !error.is_cancel() => (Value::Null, Some(error)),
        Err(error) => return Err(error),
    };
    let event_loop = Live::argument(call, "loop");
    let Truth(is_over) = event_loop.call("is_closed", ()).await?;
    if !is_over {
        let args = json!([Object::argument("settle"), done, error]);
        event_loop
            .call::<Value>("call_soon_threadsafe", args)
            .await?;
    }
    Ok(Value::Null)
}

async fn settle(call: &Call) -> Result<Value, HermesError> {
    let future = Live::argument(call, "future");
    let Truth(is_done) = future.call("done", ()).await?;
    if is_done {
        return Ok(Value::Null);
    }
    match Live::optional(call, "error") {
        Some(error) => future.call("set_exception", [error]).await,
        None => {
            future
                .call("set_result", [Object::argument("outcome")])
                .await
        }
    }
}

/// The start of the gateway waits only some seconds for the install. The result says whether it brought a new app, and
/// it has the rest of the work if there is some.
async fn wait(call: &Call) -> Result<Value, HermesError> {
    let answer = |has_new: Value, rest: Value| json!({"$tuple": [has_new, rest]});
    let Truth(has_no_bots) = call.get("skip").unwrap_or_default();
    if has_no_bots {
        return Ok(answer(json!(false), Value::Null));
    }
    let begin = Live::name(call, module!("_recover_beside_start"));
    // Python must not wait for the future here.
    let work = begin.later("", ()).await?;
    let limit = json!({"timeout": Object::name(module!("_RECOVERY_HEAD_START_SECS"))});
    let wait = Live::name(call, "asyncio:wait");
    let done = wait
        .part_of_named("", json!([{"$set": [work], "frozen": false}]), limit)
        .await?;
    let Truth(is_done) = ask(call, "builtins:bool", json!([done.item(0).await?])).await?;
    if let Some(work) = work.as_ref().filter(|_| is_done) {
        let Truth(has_new) = work.call("result", ()).await?;
        return Ok(answer(json!(has_new), Value::Null));
    }
    tracing::info!(
        "Plugin install for this profile's platforms continues beside the start; the platforms it brings start when it lands"
    );
    Ok(answer(json!(false), json!(work)))
}

/// When the install ends after the start, the gateway starts the bots of the new apps.
async fn follow(call: &Call) -> Result<Value, HermesError> {
    let Some(work) = Live::optional(call, "recovery") else {
        return Ok(Value::Null);
    };
    let known = json!({"runner": Object::argument("runner")});
    let end = work.callback(DONE, known, &["future"]).await?;
    work.call("add_done_callback", [end]).await
}

async fn end(call: &Call) -> Result<Value, HermesError> {
    let work = Live::argument(call, "future");
    let Truth(is_cancelled) = work.call("cancelled", ()).await?;
    if is_cancelled {
        return Ok(Value::Null);
    }
    if work.make("exception", ()).await?.is_some() {
        let error = part_of(&work, "exception");
        let error = json!([made("operator:call", json!([error]))]);
        let error: String = ask(call, "builtins:str", error).await?;
        tracing::warn!("gateway-start plugin recovery failed: {error}");
        return Ok(Value::Null);
    }
    let Truth(has_new) = work.call("result", ()).await?;
    if has_new {
        let runner = Live::argument(call, "runner");
        let args = json!([null, "plugin-installed"]);
        return runner.call("_schedule_platform_reconcile", args).await;
    }
    Ok(Value::Null)
}
