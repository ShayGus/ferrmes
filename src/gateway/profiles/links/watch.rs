//! The task that connects the lost bots of the first profile again.

use serde_json::{Value, json};

use super::{CLOCK, WAITING, gateway, is_running, module, own};
use crate::gateway::{
    profiles::{
        bots::apps_in,
        http::{ask, later, made, part_of},
        served::says,
    },
    rules::{Answer, Call, HermesError, Rule, live::Live, values::Object},
};

const TASK: &str = "_reconnect_watcher_task";
const AGAIN: &str = gateway!("_schedule_slow_reconnect_watcher_respawn.<locals>._slow_respawn");
const GAVE_UP: &str =
    gateway!("_schedule_slow_reconnect_watcher_respawn.<locals>._slow_respawn.<locals>.<lambda>");
const DISCOUNT: &str = module!("discount_suspended_wait");

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(gateway!("_on_reconnect_watcher_gave_up"), &[], |call| {
        Box::pin(async move { Some(Answer::result(gave_up(&call).await)) })
    }),
    Rule::flow(
        gateway!("_schedule_slow_reconnect_watcher_respawn"),
        &[],
        |call| Box::pin(async move { Some(Answer::result(start_later(&call).await)) }),
    ),
    Rule::flow(AGAIN, &[], |call| {
        Box::pin(async move { Some(Answer::result(again(&call).await)) })
    })
    .in_step(),
    Rule::flow(GAVE_UP, &[], |call| {
        Box::pin(async move {
            let attempt: u32 = call.get("attempt").unwrap_or_default();
            Some(Answer::result(slowly(&own(&call), attempt + 1).await))
        })
    }),
    Rule::flow(gateway!("_spawn_reconnect_watcher"), &[], |call| {
        Box::pin(async move { Some(Answer::result(start(&call).await)) })
    }),
    Rule::flow(gateway!("_ensure_reconnect_watcher_running"), &[], |call| {
        Box::pin(async move { Some(Answer::result(ensure(&call).await)) })
    }),
    Rule::flow(gateway!("_platform_reconnect_watcher"), &[], |call| {
        Box::pin(async move { Some(Answer::result(watch(&call).await)) })
    })
    .in_step(),
];

async fn is_waiting(own: &Live<'_>) -> Result<bool, HermesError> {
    match own.child(WAITING).await? {
        Some(waiting) => waiting.is_true().await,
        None => Ok(false),
    }
}

/// Whether the task lives.
async fn is_alive(own: &Live<'_>) -> Result<bool, HermesError> {
    match own.child(TASK).await? {
        Some(task) => Ok(!says(&task, "done").await?),
        None => Ok(false),
    }
}

async fn slowly(own: &Live<'_>, attempt: u32) -> Result<Value, HermesError> {
    let method = "_schedule_slow_reconnect_watcher_respawn";
    own.call_named(method, (), json!({"attempt": attempt}))
        .await
}

/// The gateway does not start the task again after too many errors. But while a bot waits, there must be a task or a time
/// when a new one comes.
async fn gave_up(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    if !is_running(&own).await? {
        return Ok(Value::Null);
    }
    if is_waiting(&own).await? {
        return slowly(&own, 0).await;
    }
    tracing::warn!(
        "Reconnect watcher supervision exhausted with an empty retry queue — leaving it down until a platform is queued."
    );
    Ok(Value::Null)
}

async fn start_later(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let attempt: u32 = call.get("attempt").unwrap_or_default();
    let most: u32 = own.field("_MAX_SLOW_WATCHER_RESPAWNS").await?;
    if attempt >= most {
        let apps = apps_in(&own, WAITING).await?;
        let mut names = Vec::new();
        for app in &apps {
            names.push(ask::<String>(call, "builtins:str", json!([app])).await?);
        }
        let (count, names) = (apps.len(), names.join(", "));
        tracing::error!(
            "Reconnect watcher could not be kept alive after {attempt} slow respawns; {count} platform(s) remain queued \
             and unattended: {names}. Manual intervention or a gateway restart is required."
        );
        return Ok(Value::Null);
    }
    let known = json!({"self": own, "attempt": attempt});
    let again = own.callback(AGAIN, known, &[]).await?;
    let work = later(again, "__call__", json!([]), json!({}));
    let task = made("asyncio:create_task", json!([work]));
    own.call::<Value>("_retain_background_task", [task]).await?;
    Ok(Value::Null)
}

async fn again(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let time = part_of(&own, "_RECONNECT_WATCHER_SLOW_RETRY_SECS");
    ask::<Value>(call, "asyncio:sleep", json!([time])).await?;
    if !is_running(&own).await? || !is_waiting(&own).await? || is_alive(&own).await? {
        return Ok(Value::Null);
    }
    let attempt: u32 = call.get("attempt").unwrap_or_default();
    let count = apps_in(&own, WAITING).await?.len();
    let (now, most) = (
        attempt + 1,
        own.field::<u32>("_MAX_SLOW_WATCHER_RESPAWNS").await?,
    );
    tracing::warn!(
        "Reconnect watcher still down with {count} platform(s) queued — slow respawn {now}/{most}"
    );
    let known = json!({"self": own, "attempt": attempt});
    let gave_up = own.callback(GAVE_UP, known, &["_name"]).await?;
    own.make_named(
        "_spawn_reconnect_watcher",
        (),
        json!({"on_give_up": gave_up}),
    )
    .await?;
    Ok(Value::Null)
}

async fn start(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    // A new start of the task changes the field too. Otherwise the gateway takes the task for dead and starts a second
    // one.
    let args = json!([Object::name("builtins:setattr"), own, TASK]);
    let set = made("functools:partial", args);
    let gave_up = match Live::optional(call, "on_give_up") {
        Some(gave_up) => json!(gave_up),
        None => part_of(&own, "_on_reconnect_watcher_gave_up"),
    };
    let watcher = part_of(&own, "_platform_reconnect_watcher");
    let args = json!([watcher, "platform_reconnect_watcher"]);
    let named = json!({"on_spawn": set, "on_give_up": gave_up});
    let task = own.make_named("_spawn_supervised", args, named).await?;
    let task = task.map_or(Value::Null, |task| json!(task));
    own.set(TASK, task).await?;
    Ok(part_of(&own, TASK))
}

async fn ensure(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    if !is_running(&own).await? {
        return Ok(Value::Null);
    }
    let done = match own.child(TASK).await? {
        Some(task) if !says(&task, "done").await? => return Ok(Value::Null),
        Some(_) => "True",
        None => "N/A",
    };
    tracing::warn!("Reconnect watcher task is dead (done={done}) — respawning");
    own.make("_spawn_reconnect_watcher", ()).await?;
    Ok(Value::Null)
}

async fn watch(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let clock = async || ask::<f64>(call, CLOCK, json!([])).await;
    let sleep = async |time: u32| ask::<Value>(call, "asyncio:sleep", json!([time])).await;
    // The time in which the computer slept is not a time of failure.
    let discount = async |from: f64, time: u32| {
        let waiting = part_of(&own, WAITING);
        let waiting = later(waiting, "values", json!([]), json!({}));
        ask::<Value>(call, DISCOUNT, json!([waiting, from, time])).await
    };
    let start = clock().await?;
    sleep(10).await?;
    discount(start, 10).await?;
    while is_running(&own).await? {
        if !is_waiting(&own).await? {
            for _ in 0..30 {
                if !is_running(&own).await? {
                    return Ok(Value::Null);
                }
                if is_waiting(&own).await? {
                    break;
                }
                let from = clock().await?;
                sleep(1).await?;
                discount(from, 1).await?;
            }
            continue;
        }
        let now = clock().await?;
        for app in apps_in(&own, WAITING).await? {
            if !is_running(&own).await? {
                return Ok(Value::Null);
            }
            own.call::<Value>("_reconnect_failed_platform", json!([app, now]))
                .await?;
        }
        let from = clock().await?;
        for _ in 0..10 {
            if !is_running(&own).await? {
                return Ok(Value::Null);
            }
            sleep(1).await?;
        }
        discount(from, 10).await?;
    }
    Ok(Value::Null)
}
