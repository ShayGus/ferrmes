//! Questions for a secret value: the password of `sudo`, a key that a skill needs, a code that a website sends. The
//! person writes the value into a card of the client, and it goes only to the program that waits for it.

use serde_json::{Value, json};

use crate::gateway::{
    busy::{NONE, Step, made},
    delivery::caught,
    python::strip,
    rules::{
        Answer, Rule,
        live::Live,
        macros::{flow, plain},
    },
};

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_sudo_prompt:ask_sudo",
        |call, session_id: Value, command: Value| async {
            let events = Live::argument(call, "events");
            let doors = events.part_of("fanout.transports", ()).await?;
            if !doors.is_true().await? {
                let id = crate::gateway::delivery::objects::shown(&session_id);
                tracing::warn!("sudo prompt for session {id} not sent: no viewer is attached");
            }
            let ask = events.other("gateway.session_server_requests:ask_viewer");
            let known = (&events, session_id, "sudo", json!({"command": command}));
            let named = json!({
                "cancelled": events.given("cancelled"), "timeout": events.given("timeout"),
            });
            ask.call_named::<Value>("", known, named).await
        }
    ),
    plain!(
        "gateway.session_secret_prompt:_skipped",
        &[],
        |call, var_name: Value, reason: Value, message: Value| json!({
            "success": true, "reason": reason, "stored_as": var_name, "validated": false,
            "skipped": true, "message": message,
        })
    ),
    flow!(
        "gateway.session_vault_prompt:release_unlocks",
        |call, session_id: Value| async {
            let lock = "agent.vault_backends.unlock:release_session";
            let lock = Live::name(call, lock);
            if caught(lock.call::<Value>("", [session_id]).await)?.is_err() {
                tracing::debug!("vault manager lock on session close failed");
            }
            Ok(())
        }
    ),
    Rule::plain(
        "gateway.session_vault_code_card:_CodeRequest.__init__",
        &[],
        |_| {
            Some(
                Answer::from(Value::Null)
                    .changes("self._event", made("threading:Event", &NONE))
                    .changes("self._lock", made("threading:Lock", &NONE))
                    .changes("self._value", ""),
            )
        },
    ),
    flow!(
        "gateway.session_vault_code_card:_CodeRequest.submit",
        |call, code: Option<String>| async {
            let request = Live::argument(call, "self");
            let code = code.map_or_default(|code| strip(&code).to_owned());
            let work = async {
                if request.call("_event.is_set", ()).await? || code.is_empty() {
                    return Ok(false);
                }
                request.set("_value", &code).await?;
                request.call::<()>("_event.set", ()).await?;
                Ok(true)
            };
            request.hold("_lock", work).await
        }
    ),
    flow!(
        "gateway.session_vault_code_card:_CodeRequest.close",
        |call| async {
            let request = Live::argument(call, "self");
            request
                .hold("_lock", request.call::<()>("_event.set", ()))
                .await
        }
    ),
    flow!(
        "gateway.session_vault_code_card:_CodeRequest.cancel",
        |call| async {
            let request = Live::argument(call, "self");
            let work = async {
                request.set("_value", "").await?;
                request.call::<()>("_event.set", ()).await
            };
            request.hold("_lock", work).await
        }
    ),
    flow!(
        "gateway.session_vault_code_card:_CodeRequest.wait",
        |call, timeout_s: f64| async { code_of(&Live::argument(call, "self"), timeout_s).await }
    ),
    flow!(
        "gateway.session_vault_code_card:_code_card_adapter",
        |call| async {
            let adapter = Live::argument(call, "turn")
                .child("_ctx._status_adapter")
                .await?;
            let Some(adapter) = adapter else {
                return Ok(None);
            };
            // An adapter that shows such a card has the method in its class.
            let class = adapter.made_by("builtins:type", [&adapter]).await?;
            let card = match class {
                Some(class) => class.child("send_vault_code_prompt").await?,
                None => None,
            };
            Ok(card.map(|_| adapter))
        }
    ),
];

/// The code of the person, or an empty text when none comes in time. A stop of the turn wins over a code. The wait
/// tells the watch of the gateway each second that the turn is alive.
async fn code_of(request: &Live<'_>, limit: f64) -> Step<Value> {
    const NOW: &str = "gateway.session_vault_code_card:time.monotonic";
    let is_stopped = request.given("cancelled");
    let alive = request.given("heartbeat");
    let end = request.function::<f64>(NOW, ()).await? + limit;
    loop {
        let left = end - request.function::<f64>(NOW, ()).await?;
        if request.call("_event.wait", [left.clamp(0.0, 1.0)]).await? {
            break;
        }
        if is_stopped.says("", ()).await? || request.function::<f64>(NOW, ()).await? >= end {
            break;
        }
        alive.call::<Value>("", ()).await?;
    }
    request.call::<()>("close", ()).await?;
    let work = async {
        if is_stopped.says("", ()).await? {
            return Ok("".into());
        }
        request.field("_value").await
    };
    request.hold("_lock", work).await
}
