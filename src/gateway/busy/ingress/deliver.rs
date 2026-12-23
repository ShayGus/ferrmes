//! The answer of a turn goes to the chat.

use serde_json::{Value, json};

use super::{
    marker::{hand_back_choice, move_marker},
    own, registry,
};
use crate::gateway::{
    busy::{Step, made},
    commands::step::except,
    delivery::objects::shown,
    rules::{Call, Rule, live::Live, macros::flow},
};

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!("gateway.session_ingress:_adapter_turn", |call| async {
        let event = Live::argument(call, "event");
        let app = Live::optional(call, "adapter");
        if let Some(app) = app {
            let class = made("builtins:type", &[&app]);
            let known = (class, "claim_admission_turn", Value::Null);
            if let Some(claim) = event.made_by("builtins:getattr", known).await?
                && claim.function("builtins:callable", [&claim]).await?
            {
                let raw = event.child("_admission_raw").await?;
                return claim.make("", (app, event, raw)).await;
            }
        }
        event.made_by("contextlib:nullcontext", ()).await
    }),
    flow!(
        "gateway.session_ingress:_launch_body_if_launch_owner",
        |call| async {
            let owner = Live::argument(call, "authority");
            let profile: Value = owner.field("profile_id").await?;
            let home = owner
                .other("pathlib:Path")
                .part_of("", [shown(&profile)])
                .await?;
            if home.call("is_absolute", ()).await?
                && own(&owner, "is_process_home").call("", [home]).await?
            {
                let body = "tui_gateway.launch_profile_policy:launch_body";
                return owner.made_by(body, ()).await;
            }
            owner.made_by("contextlib:nullcontext", ()).await
        }
    ),
    flow!(
        "gateway.session_ingress:deliver_settled",
        |call, admission_id: Value| async { deliver_settled(call, &admission_id).await }
    ),
    flow!("gateway.session_ingress:deliver_response", |call| async {
        deliver(call).await
    }),
];

/// Sends the answer of a turn after its end is saved, when no adapter waits for it.
async fn deliver_settled(call: &Call, id: &Value) -> Step<()> {
    let owner = Live::argument(call, "authority");
    let none = (id, Value::Null);
    let held = registry(&owner, "held_turn_markers").await?;
    let mut held = held.make("pop", &none).await?;
    let mut delivery = owner.make("pending_deliveries.get", [id]).await?;
    if let Some(waiting) = &delivery
        && owner.call("native_waiters.__contains__", [id]).await?
    {
        // An adapter came after the start of the turn. It sends the answer itself.
        owner.call::<()>("native_waiters.discard", [id]).await?;
        own(&owner, "_hand_back_post_delivery")
            .call::<Value>("", (&owner, id))
            .await?;
        owner.make("pending_deliveries.pop", [id]).await?;
        let adopters = registry(&owner, "marker_adopters").await?;
        if let Some(adopter) = adopters.make("get", [id]).await? {
            let event = waiting.part_of("__getitem__", [1]).await?;
            hand_back_choice(&event, &adopter).await?;
            if let Some(held) = held.take() {
                move_marker(&held, &adopter).await?;
                let run = held.child("_hermes_run_generation").await?;
                adopter.set("_hermes_run_generation", run).await?;
            }
        }
        delivery = None;
    }
    let release = own(&owner, "_release_turn_marker");
    let Some(delivery) = delivery else {
        if let Some(held) = held {
            release.call::<Value>("", (&owner, held)).await?;
        }
        let close = own(&owner, "close_settled_turn");
        return close.call::<Value>("", (&owner, id)).await.map(drop);
    };
    let app = delivery.item(0).await?;
    let event = delivery.part_of("__getitem__", [1]).await?;
    let (route, response) = (delivery.item(2).await?, delivery.item(3).await?);
    let home = delivery.item(4).await?;
    let work = async {
        let scope = own(&owner, "_execution_scope")
            .part_of("", (&owner, home))
            .await?;
        let work = async {
            let turn = own(&owner, "_adapter_turn")
                .part_of("", (&app, &event))
                .await?;
            let known = (&app, &event, route, response);
            turn.hold("", own(&owner, "deliver_response").call::<bool>("", known))
                .await
        };
        scope.hold("", work).await
    };
    let (is_sent, stop) = match except(work.await) {
        Ok(Ok(is_sent)) => (is_sent, None),
        Ok(Err(error)) => {
            let (id, error) = (shown(id), error.text());
            tracing::error!("Delivery of settled admission {id} failed: {error}");
            (false, None)
        }
        Err(cancel) => (false, Some(cancel)),
    };
    owner.make("pending_deliveries.pop", &none).await?;
    release.call::<Value>("", (&owner, event)).await?;
    let end = if is_sent { "SUCCESS" } else { "FAILURE" };
    let end = own(&owner, &format!("ProcessingOutcome.{end}"));
    let close = own(&owner, "close_producer_turn");
    close.call::<Value>("", (&owner, id, end)).await?;
    stop.map_or(Ok(()), Err)
}

/// Sends the text and the files of an answer. It is true when the chat has something, or when there was nothing to send.
async fn deliver(call: &Call) -> Step<bool> {
    let app = Live::argument(call, "adapter");
    let (event, route) = (
        Live::argument(call, "event"),
        Live::argument(call, "session_key"),
    );
    let parts = app
        .part_of("_unwrap_ephemeral", [app.given("response")])
        .await?;
    let Some(text) = parts.make("__getitem__", [0]).await? else {
        return Ok(true);
    };
    if !text.is_true().await? {
        return Ok(true);
    }
    let seconds: Value = parts.value(1).await?;
    let is_short_lived = crate::gateway::python::number(&seconds).is_some_and(|time| time > 0.0);
    // A voice said the answer already. Only the files go out.
    let is_voice =
        event.is_on("voice_reply_consumed").await? && !event.is_on("voice_text_mirror").await?;
    let results = app.other("builtins:list").part_of("", ()).await?;
    let work = async {
        let cleanup = own(&app, "AsyncExitStack").open("", (), json!({})).await?;
        let ending = cleanup.object()?;
        let work = async {
            let named = json!({"is_ephemeral_response": is_short_lived, "cleanup": ending});
            let known = (text, &event, &route);
            let found = app
                .part_of_named("_extract_response_content", known, named)
                .await?;
            let place = app.other("gateway.platforms.base:_thread_metadata_for_event");
            let place = place.make("", [&event]).await?;
            let mark = app.other("gateway.platforms.base:_mark_notify_metadata");
            let place = mark.make("", [place]).await?;
            let keep = results.part("append").await?;
            if !is_voice && found.is_on("text_content").await? {
                let text = found.child("text_content").await?;
                let known = (&event, &route, text, &place, is_short_lived, seconds, &keep);
                app.call::<Value>("_send_final_text", known).await?;
            }
            let has_sent = is_voice || results.is_true().await?;
            let named = json!({"anything_sent": has_sent, "record_delivery": keep});
            app.call_named::<Value>("_deliver_attachments", (&event, found, place), named)
                .await
        };
        cleanup.leave(work.await).await
    };
    let scopes = app.other("gateway.profile_scope_prefetch:prefetched_delivery_scopes");
    scopes.within("", (&app, &event), work).await?;
    if is_voice && !results.is_true().await? {
        return Ok(true);
    }
    for result in results.items().await? {
        if result.is_on("success").await? {
            return Ok(true);
        }
    }
    Ok(false)
}
