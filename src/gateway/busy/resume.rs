//! Which turns go on after a restart. A turn with a private answer does not, because the answer would go to the whole
//! chat.

use serde_json::{Value, json};

use super::{
    Step,
    fifo::{Queue, shown},
};
use crate::gateway::rules::{Call, Rule, live::Live, macros::flow, values::is_true};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._rotate_durable_active_turn",
        |call, session_key: Value, private: bool, pending: Value| async {
            let queue = Queue::of(call, &session_key);
            hand_over(call, &queue, private, &pending).await
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._private_turn_may_start",
        |call, session_key: Value| async {
            let gateway = Live::argument(call, "self");
            may_start(&gateway, &session_key, Live::optional(call, "owner")).await
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._turn_resume_skipped",
        |call| async {
            let gateway = Live::argument(call, "self");
            let event = Live::optional(call, "event");
            if let Some(event) = &event {
                let is_skipped: Option<Value> = event.known_field(SKIPPED).await?;
                if is_skipped == Some(json!(true)) {
                    return Ok(json!(true));
                }
            }
            gateway.call("_reply_is_private", [event]).await
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._restart_resume_skipped",
        |call, session_key: Value| async {
            let queue = Queue::of(call, &session_key);
            let Some(state) = queue.known_state().await? else {
                return Ok(json!(false));
            };
            let running = state.make("turn.running_event", ()).await?;
            queue.gateway.call("_turn_resume_skipped", [running]).await
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._turn_marker_stored",
        |call, session_key: Value, token: Value| async {
            let gateway = Live::argument(call, "self");
            let entry = entry(&gateway, &session_key).await?;
            Ok(match entry {
                Some(entry) => entry.field::<Value>("active_turn_token").await? == token,
                None => false,
            })
        }
    ),
];

/// The mark of a message whose turn does not go on after a restart.
const SKIPPED: &str = "_no_restart_resume";
/// The fields of a message with the mark of its turn in the store of the chats.
const MARK: [&str; 2] = [
    "_gateway_active_turn_session_key",
    "_gateway_active_turn_token",
];

async fn entry<'a>(gateway: &Live<'a>, key: &Value) -> Step<Option<Live<'a>>> {
    gateway
        .make("session_store.lookup_by_session_key", [key])
        .await
}

/// The next message of the chat runs in the same turn. From here on, its own answer says whether the turn goes on
/// after a restart. Returns `false` when the message cannot run now, and then it is the first one of the queue again.
async fn hand_over(
    call: &Call,
    queue: &Queue<'_, '_>,
    is_private: bool,
    pending: &Value,
) -> Step<bool> {
    let Queue { gateway, key } = queue;
    let next = Live::argument(call, "follow_up");
    let state = if is_true(key) {
        queue.known_state().await?
    } else {
        None
    };
    let (mut first, mut running) = (None, None);
    if let Some(state) = state {
        first = state.child("turn.event").await?;
        running = state.make("turn.running_event", ()).await?;
    }
    let is_skipped = match &running {
        Some(running) => gateway.says("_turn_resume_skipped", [running]).await?,
        None => false,
    };
    let mut before = Vec::new();
    for event in [&first, &running].into_iter().flatten() {
        let mark: Option<Value> = event.known_field(SKIPPED).await?;
        before.push((event.clone(), mark.unwrap_or(json!(false))));
    }
    // A restart that began already can have marked the chat, so that its first message goes on.
    let stops = is_true(&gateway.field("_draining").await?);
    let is_too_late = first.is_some() && is_private && stops && !is_skipped;
    if !is_too_late {
        for event in [first.as_ref(), running.as_ref(), Some(&next)]
            .into_iter()
            .flatten()
        {
            event.set(SKIPPED, is_private || is_skipped).await?;
        }
        if first.is_none()
            || !is_private
            || gateway
                .says("_private_turn_may_start", (key, &first))
                .await?
        {
            return Ok(true);
        }
        for (event, mark) in before {
            event.set(SKIPPED, mark).await?;
        }
    }
    let id = shown(key);
    tracing::info!(
        "Holding back a private-reply follow-up for session {id}: a restart could resume its opener"
    );
    let source = Live::argument(call, "source");
    gateway
        .call::<()>("_requeue_at_depth_cap", (key, source, next, pending))
        .await?;
    Ok(false)
}

/// Removes the mark of the chat before a turn with a private answer starts. After a crash, the mark would let the
/// gateway answer this message for all to see. Returns `false` when the store did not remove it.
async fn may_start(gateway: &Live<'_>, key: &Value, owner: Option<Live<'_>>) -> Step<bool> {
    let owner = match owner {
        Some(owner) if owner.is_on(MARK[1]).await? => owner,
        // The turn has the chat for itself, so an older turn left this mark.
        _ => {
            let entry = entry(gateway, key).await?;
            let token: Option<Value> = match entry {
                Some(entry) => entry.known_field("active_turn_token").await?,
                None => None,
            };
            let content = json!({MARK[0]: key, MARK[1]: token});
            gateway
                .other("types:SimpleNamespace")
                .part_of_named("", (), content)
                .await?
        }
    };
    let id: Option<Value> = owner.known_field(MARK[0]).await?;
    let token: Option<Value> = owner.known_field(MARK[1]).await?;
    if !token.as_ref().is_some_and(is_true)
        || gateway.says("_clear_durable_active_turn", [&owner]).await?
        || !gateway.says("_turn_marker_stored", (&id, &token)).await?
    {
        return Ok(true);
    }
    // The owner removes it at its own end.
    owner.set(MARK[0], id).await?;
    owner.set(MARK[1], token).await?;
    Ok(false)
}
