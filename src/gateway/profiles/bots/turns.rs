//! A bot that goes down first sends the answers that it owes.

use serde_json::{Value, json};

use super::{gateway, module, name_of, own};
use crate::gateway::{
    profiles::{
        http::ask,
        served::{TO_THREAD, is_set},
    },
    python::str_of,
    rules::{Answer, Call, HermesError, Rule, live::Live, values::Object},
};

pub(in crate::gateway::profiles) const RULES: &[Rule] =
    &[Rule::flow(gateway!("_await_adapter_turns"), &[], |call| {
        Box::pin(async move { Some(Answer::result(wait(&call).await)) })
    })
    .in_step()];

/// Waits until no work needs this bot, but not longer than a restart of the gateway waits.
async fn wait(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let limit = [Object::name(
        "hermes_cli.gateway:_get_restart_drain_timeout",
    )];
    let limit: f64 = ask(call, TO_THREAD, json!(limit)).await?;
    let now = async || ask::<f64>(call, "time:monotonic", json!([])).await;
    let end = now().await? + limit;
    let mut count = busy(call, &own).await?;
    if count > 0 {
        let app: Value = call.get("platform").unwrap_or_default();
        tracing::info!(
            "Platform reconcile: {} waits for {count} in-flight turn(s) before it goes down",
            name_of(&app)
        );
    }
    while count > 0 && now().await? < end && is_set(&own, "_running").await? {
        ask::<Value>(
            call,
            "asyncio:sleep",
            json!([Object::name(module!("_TURN_POLL_SECS"))]),
        )
        .await?;
        count = busy(call, &own).await?;
    }
    Ok(Value::Null)
}

/// How many chats wait for an answer of this bot. It is the bot that got the message, whatever profile answers it.
async fn busy(call: &Call, own: &Live<'_>) -> Result<usize, HermesError> {
    let bot = Live::argument(call, "adapter");
    let app: Value = call.get("platform").unwrap_or_default();
    let chats = own.part_of("_snapshot_running_agents", ()).await?;
    let chats: Vec<Value> = ask(call, "builtins:list", json!([chats])).await?;
    let mut count = 0;
    for chat in chats {
        let source = own.make("_get_cached_session_source", [&chat]).await?;
        let its = match source {
            Some(source) => own.make("_delivery_adapter_for", [source]).await?,
            None => None,
        };
        let needs_it = match its {
            Some(its) => its.same(&bot).await?,
            None => str_of(&chat).split(':').nth(2).unwrap_or_default() == name_of(&app),
        };
        count += usize::from(needs_it);
    }
    Ok(count)
}
