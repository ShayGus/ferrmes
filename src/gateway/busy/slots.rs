//! How many chats can have a turn at the same time.

use serde_json::{Value, json};

use super::{Step, fifo::shown};
use crate::gateway::{
    delivery::caught,
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._goal_still_active_for_session",
        |call, session_id: Value, round_key: Value| async {
            if !is_true(&session_id) {
                return Ok(json!(false));
            }
            let gateway = Live::argument(call, "self");
            match caught(is_goal_open(&gateway, &session_id, &round_key).await)? {
                Ok(is_open) => Ok(is_open),
                Err(error) => {
                    let error = error.text();
                    tracing::debug!("goal continuation: active-state recheck failed: {error}");
                    Ok(json!(false))
                }
            }
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._get_max_concurrent_sessions",
        |call| async {
            let gateway = Live::argument(call, "self");
            let limit = async {
                let config = gateway.child("config").await?;
                gateway
                    .function::<Value>(
                        "hermes_cli.active_sessions:resolve_max_concurrent_sessions",
                        [config],
                    )
                    .await
            };
            Ok(caught(limit.await)?.unwrap_or_default())
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._active_session_limit_message",
        |call, session_key: Value| async {
            let gateway = Live::argument(call, "self");
            let limit: Option<i64> = gateway.call("_get_max_concurrent_sessions", ()).await?;
            let Some(limit) = limit else {
                return Ok(Value::Null);
            };
            if gateway.says("_is_session_running", [session_key]).await? {
                return Ok(Value::Null);
            }
            let count: i64 = gateway.call("_running_agent_count", ()).await?;
            if count < limit {
                return Ok(Value::Null);
            }
            gateway
                .function(
                    "hermes_cli.active_sessions:active_session_limit_message",
                    (count, limit),
                )
                .await
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._claim_active_session_slot",
        |call, session_key: Value| async {
            let gateway = Live::argument(call, "self");
            let source = Live::optional(call, "source");
            let nothing = |text| {
                json!(Tuple {
                    items: (Value::Null, text)
                })
            };
            if gateway.says("_is_session_running", [&session_key]).await? {
                return Ok(nothing(Value::Null));
            }
            let refusal: Value = gateway
                .call("_active_session_limit_message", [&session_key])
                .await?;
            if !refusal.is_null() {
                return Ok(nothing(refusal));
            }
            match caught(claim(&gateway, &session_key, source).await)? {
                Ok(claim) => Ok(claim),
                Err(error) => {
                    tracing::warn!("Failed to claim active session slot: {}", error.text());
                    Ok(nothing(Value::Null))
                }
            }
        }
    ),
];

/// Whether `/goal` still works in this chat, and nothing else will start its next step.
async fn is_goal_open(gateway: &Live<'_>, id: &Value, round: &Value) -> Step<Value> {
    let goal = gateway
        .other("hermes_cli.goals:GoalManager")
        .part_of_named("", (), json!({"session_id": id}))
        .await?;
    let is_open: Value = goal.call("is_active", ()).await?;
    if !is_true(&is_open) {
        return Ok(is_open);
    }
    if is_true(round) {
        let state = goal.child("state").await?;
        let now: Value = gateway
            .function("gateway.run_goals:goal_round_key", [state])
            .await?;
        if now != *round {
            return Ok(json!(false));
        }
    }
    if goal.says("is_waiting", ()).await? {
        return Ok(json!(false));
    }
    let helpers: Value = gateway
        .function("hermes_cli.goals:count_active_delegations", [id])
        .await?;
    Ok(json!(!is_true(&helpers)))
}

/// Tells the other programs of Hermes that this chat has a turn. The answer is a lease, or why there is none.
async fn claim(gateway: &Live<'_>, key: &Value, source: Option<Live<'_>>) -> Step<Value> {
    let text = |value: Option<Value>| value.filter(is_true).unwrap_or_else(|| "".into());
    let (mut app, mut chat, mut person) = ("gateway".into(), "".into(), "".into());
    if let Some(source) = source {
        if let Some(platform) = source.child("platform").await? {
            app = platform.field("value").await?;
        }
        chat = text(source.known_field("chat_id").await?);
        person = text(source.known_field("user_id").await?);
    }
    let config = gateway.child("config").await?;
    let content = json!({
        "session_id": key, "surface": format!("gateway:{}", shown(&app)), "config": config,
        "metadata": {
            "platform": app, "chat_id": chat, "user_id": person,
            // With this name, the next turn of the chat gets a lease back that an earlier turn did not give back.
            "live_session_id": shown(key),
        },
    });
    gateway
        .other("hermes_cli.active_sessions:try_acquire_active_session")
        .call_named("", (), content)
        .await
}
