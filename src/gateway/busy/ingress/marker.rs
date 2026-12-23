//! The mark of a running turn. It stays until the answer is safe, so that the next start can send an answer that a kill
//! stopped. And the work that comes after the answer, such as the removal of a temporary message.

use serde_json::{Value, json};

use super::{own, registry};
use crate::gateway::{
    busy::{Step, made},
    rules::{Rule, live::Live, macros::flow, values::Tuple},
};

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!("gateway.session_ingress:_marker_adopters", |call| async {
        registry(&Live::argument(call, "authority"), "marker_adopters").await
    }),
    flow!("gateway.session_ingress:_held_markers", |call| async {
        registry(&Live::argument(call, "authority"), "held_turn_markers").await
    }),
    flow!(
        "gateway.session_ingress:_registry",
        |call, name: String| async { registry(&Live::argument(call, "authority"), &name).await }
    ),
    flow!("gateway.session_ingress:waiter_replies", |call| async {
        registry(&Live::argument(call, "authority"), "waiter_replies").await
    }),
    flow!(
        "gateway.session_ingress:_hand_over_turn_marker",
        |call, admission_id: Value| async {
            let owner = Live::argument(call, "authority");
            let event = Live::argument(call, "event");
            let adopters = registry(&owner, "marker_adopters").await?;
            if let Some(adopter) = adopters.make("get", [&admission_id]).await? {
                move_marker(&event, &adopter).await?;
                let run = event.child("_hermes_run_generation").await?;
                adopter.set("_hermes_run_generation", run).await?;
                return hand_back_choice(&event, &adopter).await;
            }
            if owner
                .call("pending_deliveries.__contains__", [&admission_id])
                .await?
            {
                let held = registry(&owner, "held_turn_markers").await?;
                return held.put("", admission_id, event).await;
            }
            let release = own(&owner, "_release_turn_marker");
            release.call::<Value>("", (&owner, event)).await.map(drop)
        }
    ),
    flow!(
        "gateway.session_ingress:_hand_back_delivery_choice",
        |call| async {
            hand_back_choice(
                &Live::argument(call, "event"),
                &Live::argument(call, "adopter"),
            )
            .await
        }
    ),
    flow!("gateway.session_ingress:_move_marker", |call| async {
        move_marker(
            &Live::argument(call, "source"),
            &Live::argument(call, "target"),
        )
        .await
    }),
    flow!(
        "gateway.session_ingress:retain_unsettled_delivery",
        |call, admission_id: Value| async {
            let owner = Live::argument(call, "authority");
            let replies = registry(&owner, "waiter_replies").await?;
            let known = (&admission_id, Value::Null);
            let mut delivery = replies.make("pop", &known).await?;
            if let Some(delivery) = &delivery {
                let adopters = registry(&owner, "marker_adopters").await?;
                if let Some(adopter) = adopters.make("get", [&admission_id]).await? {
                    let event = delivery.part_of("__getitem__", [1]).await?;
                    move_marker(&adopter, &event).await?;
                    let held = registry(&owner, "held_turn_markers").await?;
                    held.put("", &admission_id, event).await?;
                }
            } else {
                delivery = owner.make("pending_deliveries.pop", &known).await?;
            }
            if let Some(delivery) = delivery {
                let waiting = registry(&owner, "unsettled_deliveries").await?;
                waiting.put("", admission_id, delivery).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_ingress:deliver_resolved",
        |call, admission_id: Value, owed: bool| async {
            let owner = Live::argument(call, "authority");
            let waiting = registry(&owner, "unsettled_deliveries").await?;
            let known = (&admission_id, Value::Null);
            let Some(delivery) = waiting.make("pop", known).await? else {
                return Ok(());
            };
            if owed {
                owner
                    .put("pending_deliveries", &admission_id, delivery)
                    .await?;
            }
            let deliver = own(&owner, "deliver_settled");
            deliver
                .call::<Value>("", (&owner, admission_id))
                .await
                .map(drop)
        }
    ),
    flow!(
        "gateway.session_ingress:_take_post_delivery",
        |call, admission_id: Value, route: Value| async {
            let owner = Live::argument(call, "authority");
            let event = Live::argument(call, "event");
            let is_native: bool = owner
                .call("native_waiters.__contains__", [&admission_id])
                .await?;
            let find = owner
                .part("runner")
                .await?
                .child("_adapter_for_source")
                .await?;
            let source = event.child("source").await?;
            let (Some(find), Some(source), false) = (find, source, is_native) else {
                return Ok(());
            };
            let Some(app) = find.make("", [source]).await? else {
                return Ok(());
            };
            let Some(slots) = app.child("_post_delivery_callbacks").await? else {
                return Ok(());
            };
            if let Some(entry) = slots.make("pop", (&route, Value::Null)).await? {
                let items = (slots, route, entry, app, event);
                let taken = registry(&owner, "post_delivery").await?;
                taken.put("", admission_id, Tuple { items }).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_ingress:_hand_back_post_delivery",
        |call, admission_id: Value| async {
            let owner = Live::argument(call, "authority");
            let taken = registry(&owner, "post_delivery").await?;
            if let Some(taken) = taken.make("pop", (admission_id, Value::Null)).await? {
                let slots = taken.part_of("__getitem__", [0]).await?;
                let known = (taken.value::<Value>(1).await?, taken.item(2).await?);
                slots.make("setdefault", known).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_ingress:fire_post_delivery",
        |call, admission_id: Value| async {
            let owner = Live::argument(call, "authority");
            if owner
                .call("native_waiters.__contains__", [&admission_id])
                .await?
            {
                let back = own(&owner, "_hand_back_post_delivery");
                return back
                    .call::<Value>("", (&owner, admission_id))
                    .await
                    .map(drop);
            }
            let taken = registry(&owner, "post_delivery").await?;
            let Some(taken) = taken.make("pop", (admission_id, Value::Null)).await? else {
                return Ok(());
            };
            let split = owner.other("gateway.platforms.base:_split_post_delivery_entry");
            let entry = split.part_of("", [taken.item(2).await?]).await?;
            let work = run_after(&owner, entry.item(1).await?);
            let (app, event) = (taken.item(3).await?, taken.item(4).await?);
            let turn = own(&owner, "_adapter_turn")
                .part_of("", (app, event))
                .await?;
            let scope = own(&owner, "_execution_scope");
            let scope = scope.part_of("", (&owner, Value::Null)).await?;
            scope.hold("", turn.hold("", work)).await
        }
    ),
    flow!(
        "gateway.session_ingress:_release_turn_marker",
        |call| async {
            let event = Live::argument(call, "event");
            if event.is_on("_gateway_active_turn_token").await? {
                let owner = Live::argument(call, "authority");
                owner
                    .call::<Value>("runner._clear_durable_active_turn", [event])
                    .await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_ingress:_run_own_post_delivery",
        |call, session_key: Value| async {
            let app = Live::argument(call, "adapter");
            let run = "gateway.platforms.base_post_delivery:turn_run_generation";
            let run: Value = app.function(run, [app.given("event")]).await?;
            let Some(pop) = app.child("pop_post_delivery_callback").await? else {
                return Ok(());
            };
            if run.is_null() || !app.function::<bool>("builtins:callable", [&pop]).await? {
                return Ok(());
            }
            let work = pop
                .make_named("", [session_key], json!({"generation": run}))
                .await?;
            run_after(&app, work).await
        }
    ),
];

/// Runs the work that waited for the end of the delivery. It gets only some seconds.
async fn run_after(any: &Live<'_>, work: Option<Live<'_>>) -> Step<()> {
    let limit = any.other("gateway.platforms.base:_POST_DELIVERY_CALLBACK_TIMEOUT_SECONDS");
    let run = "gateway.platforms.base_post_delivery:run_post_delivery_callback";
    any.function::<Value>(run, (work, limit)).await.map(drop)
}

/// How the answer of a turn goes out: a voice can have said it already.
pub(super) async fn hand_back_choice(event: &Live<'_>, adopter: &Live<'_>) -> Step<()> {
    if event.is_on("voice_reply_consumed").await? {
        adopter.set("voice_reply_consumed", true).await?;
        let mirrors: Value = event.field("voice_text_mirror").await?;
        adopter.set("voice_text_mirror", mirrors).await?;
    }
    Ok(())
}

pub(super) async fn move_marker(from: &Live<'_>, to: &Live<'_>) -> Step<()> {
    for name in [
        "_gateway_active_turn_session_key",
        "_gateway_active_turn_token",
    ] {
        if from.function("builtins:hasattr", (from, name)).await? {
            to.set(name, made("builtins:getattr", &(from, name)))
                .await?;
            from.call::<()>("__delattr__", [name]).await?;
        }
    }
    Ok(())
}
