//! How a message of the connector comes into the gateway. The connector may forget it only after that.

use serde_json::{Value, json};

use crate::gateway::{
    commands::step::{Step, is_a, read},
    python::{is_true, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Set, Tuple},
    },
};

const FILE: &str = "gateway.relay.inbound_admission";
const DONE: &str = "gateway.relay.inbound_admission:admit_relay_delivery.<locals>.<lambda>";

macro_rules! admission {
    ($name:literal, |$adapter:ident| $work:expr) => {
        flow!(
            concat!("gateway.relay.inbound_admission:", $name),
            |call| async move {
                let $adapter = &Live::argument(call, "adapter");
                $work.await
            }
        )
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    admission!("admit_relay_delivery", |adapter| async {
        begin(adapter).await
    }),
    // The end of a message, when no newer one of the chat came.
    inner!(DONE, |call, lane: Value| async {
        let lanes = Live::argument(call, "lanes");
        if let Some(last) = lanes.later("get", [&lane]).await?
            && last.same(&Live::argument(call, "done")).await?
        {
            lanes.later("pop", [lane]).await?;
        }
        Ok(())
    }),
    admission!("_admit_after", |adapter| async {
        if let Some(before) = adapter.given_or_none("previous") {
            // Its error belongs to its own message.
            own(adapter, "asyncio.wait").make("", [[before]]).await?;
        }
        let args = (adapter, adapter.given("runner"), adapter.given("event"));
        own(adapter, "_admit").call::<Value>("", args).await?;
        Ok(())
    }),
    admission!("_admit", |adapter| async { admit(adapter).await }),
];

fn own<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("{FILE}:{name}"))
}

/// Starts the work on a message in its own task. The messages of one chat stay in their order.
async fn begin<'a>(adapter: &Live<'a>) -> Step<Option<Live<'a>>> {
    let event = adapter.given("event");
    if event
        .known_field::<Value>("_relay_arrival")
        .await?
        .is_none()
    {
        let next = adapter.other("gateway.session_authority:route_order");
        let next: Value = adapter.function("builtins:next", [next]).await?;
        event.set("_relay_arrival", next).await?;
    }
    let names = ["source.platform.value", "source.chat_id"];
    let lane: Tuple<(Value, Value)> = read(&event, &names).await?;
    let lanes = adapter.part("_admission_lanes").await?;
    let before = lanes.later("get", [&lane]).await?;
    let args = (before, adapter, adapter.given("runner"), event);
    let work = own(adapter, "_admit_after").later("", args).await?;
    let Some(task) = own(adapter, "asyncio").later("create_task", [work]).await? else {
        return Ok(None);
    };
    lanes.put("", &lane, &task).await?;
    let known = json!({"lanes": lanes, "lane": lane});
    let done = adapter.callback(DONE, known, &["done"]).await?;
    task.call::<Value>("add_done_callback", [done]).await?;
    keep(adapter, &task).await?;
    Ok(Some(task))
}

/// The adapter ends this task when it stops.
async fn keep(adapter: &Live<'_>, task: &Live<'_>) -> Step<()> {
    adapter
        .call::<Value>("_background_tasks.add", [task])
        .await?;
    let forget = adapter.part("_background_tasks.discard").await?;
    task.call::<Value>("add_done_callback", [forget]).await?;
    Ok(())
}

async fn admit(adapter: &Live<'_>) -> Step<()> {
    let (runner, event) = (adapter.given("runner"), adapter.given("event"));
    let take = adapter.other("gateway.platforms.webhook_ingress:admit_producer");
    let receipt = match take.make("", (adapter, &event)).await {
        Ok(receipt) => receipt,
        Err(error) => return refuse(adapter, &event, error).await,
    };
    if receipt.is_some() {
        return Ok(());
    }
    // A plugin took the message, and it has an answer.
    let answer: Option<Value> = event.known_field("_consumer_reply").await?;
    let Some(answer) = answer.filter(is_true) else {
        return Ok(());
    };
    let source = event.part("source").await?;
    let key: Value = runner.call("_session_key_for_source", [source]).await?;
    let send = adapter.other("gateway.session_ingress:deliver_response");
    let send = send.later("", (adapter, event, key, answer)).await?;
    if let Some(task) = own(adapter, "asyncio").later("create_task", [send]).await? {
        keep(adapter, &task).await?;
    }
    Ok(())
}

/// A final no: the connector may forget the message, because the next try gets the same no. Each other error goes to
/// the connector, and it sends the message again.
async fn refuse(adapter: &Live<'_>, event: &Live<'_>, error: HermesError) -> Step<()> {
    let source = event.part("source").await?;
    let parked = "gateway.parked_route_refusal:ParkedProfileRefusal";
    if is_a(adapter, &error, &[parked]).await? {
        let message: Value = event.field("message_id").await?;
        let args = (adapter, source, error.field("profile"));
        adapter
            .other("gateway.parked_route_refusal:refuse_parked_route")
            .call_named::<Value>("", args, json!({"reply_to": message}))
            .await?;
        return Ok(());
    }
    if !is_a(
        adapter,
        &error,
        &["persistence.core.errors:AuthorityRefusal"],
    )
    .await?
    {
        return Err(error);
    }
    let reason = error.field("reason");
    if reason == "stale_generation" && error.field("field") == "route" {
        // The stop came first, so this message must not get a new place after it.
        let note = "gateway.session_ingress_live_turn:remember_stopped";
        adapter.function::<Value>(note, [event]).await?;
        return Ok(());
    }
    let finals = adapter.other("gateway.relay.adapter:_PERMANENT_REFUSALS");
    let finals: Set<Value> = finals.field("").await?;
    if !finals.items.contains(reason) {
        return Err(error);
    }
    let place: Tuple<(Value, Value)> = read(&source, &["platform.value", "chat_id"]).await?;
    let (app, chat) = place.items;
    tracing::warn!(
        "relay inbound refused ({}) for {} chat={}; acknowledged, not replayed",
        str_of(reason),
        str_of(&app),
        str_of(&chat)
    );
    Ok(())
}
