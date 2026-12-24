//! The turns that a crash left. A turn whose answer is in the conversation must only send it, and another one goes on.

use serde_json::{Value, json};

use super::{
    TO_THREAD, log, method,
    objects::{text_of, things, values},
    word_of,
};
use crate::gateway::{
    commands::step::{Step, each, except},
    python::{is_true, str_of, strip},
    rules::{HermesError, Rule, live::Live, values::Tuple},
};

pub(in crate::gateway::life) const RULES: &[Rule] = &[
    method!(
        "gateway.run_startup:GatewayStartupMixin._consume_clean_shutdown_marker",
        |runner| async {
            let discard = "async_session_store.discard_active_turn_markers";
            let count: Value = runner.call(discard, ()).await?;
            // The mark goes only now. An error before it must stop the start.
            runner
                .given("marker_path")
                .call::<Value>("unlink", ())
                .await?;
            Ok::<_, HermesError>(count)
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._recover_unclean_sessions",
        |runner| async {
            let age: Value = runner
                .function("gateway.session_lifecycle:crash_turn_max_age", ())
                .await?;
            let (mut resumed, mut ledgered) = (Value::from(0), Value::from(0));
            match except(runner.call("_ledger_crash_left_replies", [&age]).await)? {
                Ok(count) => ledgered = count,
                Err(error) => {
                    let error = error.text();
                    tracing::warn!("Crash-left reply recovery on startup failed: {error}");
                }
            }
            let count = "gateway.stuck_loop_counts:count_crash_left_turns";
            let count = runner.function::<Value>(count, (runner, &age));
            if let Err(error) = except(count.await)? {
                let error = error.text();
                tracing::warn!("Crash-left strike counting on startup failed: {error}");
            }
            let recover = "async_session_store.recover_interrupted_turns";
            let recover = runner.call_named(recover, (), json!({"max_age_seconds": age}));
            match except::<Value>(recover.await)? {
                // The store of some tests has no number here.
                Ok(count) if count.is_number() => resumed = count,
                Ok(_) => {}
                Err(error) => {
                    let error = error.text();
                    tracing::warn!("Exact active-turn recovery on startup failed: {error}");
                }
            }
            Ok::<_, HermesError>(Tuple {
                items: (resumed, ledgered),
            })
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._ledger_crash_left_replies",
        |runner, max_age_seconds: f64| async {
            let is_on = runner.other("gateway.delivery_ledger:ledger_enabled");
            let is_on: Value = runner.function(TO_THREAD, [is_on]).await?;
            let is_on = is_true(&is_on);
            let now: f64 = runner.function(super::NOW, ()).await?;
            let Some(store) = runner.child("session_store").await? else {
                return Ok(0);
            };
            let load = store.part("_ensure_loaded").await?;
            runner.function::<Value>(TO_THREAD, [load]).await?;
            let marked = store.hold("_lock", marked(&store)).await?;
            let mut count = 0;
            for turn in marked {
                // An old mark goes away without an answer.
                let is_old = turn.start < now - max_age_seconds;
                if !is_old && settle(runner, &turn, is_on).await? {
                    count += 1;
                }
            }
            Ok::<_, HermesError>(count)
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._crash_left_reply",
        |runner,
         history: Vec<Value>,
         started: f64,
         silence_decision: Value,
         active_token: Value| async {
            let turn = Decision {
                decision: silence_decision,
                token: active_token,
            };
            reply(runner, &history, started, &turn).await
        }
    ),
];

/// A turn that the dead gateway left with its mark.
struct Left<'a> {
    key: Value,
    chat: Value,
    token: Value,
    start: f64,
    origin: Live<'a>,
    profile: Value,
}

/// The turns with a mark. The caller has the lock of the store.
async fn marked<'a>(store: &Live<'a>) -> Step<Vec<Left<'a>>> {
    let entries = store.part_of("_entries.values", ()).await?;
    let entries = things(&entries).await?;
    let token = store
        .other("operator:attrgetter")
        .part_of("", ["active_turn_token"])
        .await?;
    let tokens = values(&each(&token, &entries).await?).await?;
    let mut found = Vec::new();
    for (entry, token) in entries.into_iter().zip(tokens) {
        if !is_true(&token) || is_true(&entry.field("suspended").await?) {
            continue;
        }
        let (Some(start), Some(origin)) = (
            entry.child("active_turn_started_at").await?,
            entry.child("origin").await?,
        ) else {
            continue;
        };
        found.push(Left {
            key: entry.field("session_key").await?,
            chat: entry.field("session_id").await?,
            token,
            start: start.call("timestamp", ()).await?,
            origin,
            profile: entry.field("transport_profile").await?,
        });
    }
    Ok(found)
}

/// Gives the answer of a turn to the store for the open answers. Returns whether there is one now.
async fn settle(runner: &Live<'_>, turn: &Left<'_>, is_on: bool) -> Step<bool> {
    let store = runner.part("async_session_store").await?;
    let decision = (&turn.key, "room_silence_decision", json!({}));
    let decision: Value = store.call("get_session_metadata", decision).await?;
    let history: Value = store.call("load_transcript", [&turn.chat]).await?;
    let named = json!({"silence_decision": decision, "active_token": turn.token});
    let reply: Option<String> = runner
        .call_named(
            "_crash_left_reply",
            (history, turn.start, &turn.origin),
            named,
        )
        .await?;
    // Without an answer the turn goes on.
    let Some(reply) = reply.filter(|reply| is_on || reply.is_empty()) else {
        return Ok(false);
    };
    if !reply.is_empty() {
        let id = "gateway.delivery_ledger:compute_obligation_id";
        let place = format!("crash:{}", str_of(&turn.token));
        let id: Value = runner.function(id, (&turn.key, place, &reply)).await?;
        let app: Value = turn.origin.field("platform").await?;
        let about = json!({
            "obligation_id": id, "session_key": turn.key, "platform": word_of(runner, &app).await?,
            "chat_id": turn.origin.field::<Value>("chat_id").await?,
            "thread_id": turn.origin.field::<Value>("thread_id").await?,
            "content": reply, "since": turn.start, "adapter_profile": turn.profile,
        });
        let record = runner.other("gateway.delivery_ledger:record_crash_left_reply");
        let run = runner.other(TO_THREAD);
        run.call_named::<Value>("", [record], about).await?;
    }
    let clear = (&turn.key, &turn.token);
    let is_clear: Value = store.call("clear_turn_active", clear).await?;
    Ok(is_true(&is_clear) && !reply.is_empty())
}

/// What the agent decided about an answer without words.
struct Decision {
    decision: Value,
    token: Value,
}

impl Decision {
    /// Whether the agent said for this answer that it stays quiet.
    fn is_silent(&self, last: &Value) -> bool {
        let get = |name| self.decision.get(name).unwrap_or(&Value::Null);
        !self.token.is_null()
            && *get("token") == self.token
            && get("timestamp") == &last["timestamp"]
            && *get("silent") == true
    }
}

/// What a turn of a crash still has to send. `None`: it has no answer. An empty text: nobody would have seen it.
async fn reply(
    runner: &Live<'_>,
    history: &[Value],
    start: f64,
    decision: &Decision,
) -> Step<Option<String>> {
    let is_seen =
        |message: &&Value| message["role"] != "session_meta" && message["role"] != "system";
    let seen: Vec<_> = history.iter().filter(is_seen).collect();
    let Some(last) = seen.last() else {
        return Ok(None);
    };
    let content = last["content"].as_str();
    let (Some(content), false) = (
        content.filter(|_| last["role"] == "assistant"),
        is_true(&last["tool_calls"]),
    ) else {
        return Ok(None);
    };
    let is_cut: Value = runner
        .function("session_rules.turns:is_interrupted_fragment", [last])
        .await?;
    if is_true(&is_cut) {
        return Ok(None);
    }
    let time: Option<f64> = runner
        .function("hermes_cli.timefmt:coerce_epoch", [&last["timestamp"]])
        .await?;
    if time.unwrap_or_default() < start {
        return Ok(None);
    }
    let prompt = seen.iter().rev().find(|message| message["role"] == "user");
    let prompt = prompt.map_or(&Value::Null, |prompt| *prompt);
    let kind = &prompt["display_kind"];
    let about = &prompt["display_metadata"];
    let origin = runner.given("origin");
    let app = origin.part("platform").await?;
    let is_machine: Value = runner
        .function("gateway.response_filters:is_machinery_display_kind", [kind])
        .await?;
    if is_true(&is_machine) && is_muted(runner, &origin, about, &app).await? {
        return Ok(Some(String::new()));
    }
    let is_silent: Value = runner
        .function(
            "gateway.response_filters:is_intentional_silence_response",
            [content],
        )
        .await?;
    if is_true(&is_silent) {
        let expected = &about["reply_expected"];
        let named = json!({"allow_silence": decision.is_silent(last), "agent_result": {}});
        let is_allowed: Value = runner
            .other("gateway.response_filters:silence_allowed")
            .call_named("", (kind, expected), named)
            .await?;
        if is_true(&is_allowed) {
            return Ok(Some(String::new()));
        }
        let notice = "gateway.run_turn:_unexpected_silence_reply";
        return runner.function(notice, ()).await;
    }
    let strip_mark = "gateway.response_filters:strip_trailing_silence_marker";
    let text: Value = runner.function(strip_mark, [content]).await?;
    let clean = "gateway.run:_sanitize_gateway_final_response";
    let text: Value = runner.function(clean, (app, text)).await?;
    let strip_media = "gateway.platforms.base:_strip_media_directives";
    let text: String = runner.function(strip_media, [text]).await?;
    let text = strip(&text);
    Ok((!text.is_empty()).then(|| text.to_owned()))
}

/// Whether the settings of the profile hide such a message of the gateway itself.
async fn is_muted(
    runner: &Live<'_>,
    origin: &Live<'_>,
    about: &Value,
    app: &Live<'_>,
) -> Step<bool> {
    let scope = runner.part_of("_media_delivery_scope_for_source", [origin]);
    let muted = "gateway.warning_notifications:diagnostic_turn_muted";
    let is_muted = runner.function::<Value>(muted, (about, app));
    let is_muted = match except(scope.await)? {
        Ok(scope) => scope.hold("", is_muted).await?,
        Err(error) => {
            let chat = text_of(runner, &origin.field("chat_id").await?).await?;
            let text = format!("Crash-left reply: no routed scope for {chat}");
            log(runner, "debug", &text, &error).await?;
            is_muted.await?
        }
    };
    Ok(is_true(&is_muted))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_decision_for_this_answer_counts() {
        let last = json!({"timestamp": 12.5});
        let decision = |token: Value, time: f64| Decision {
            decision: json!({"token": "a", "timestamp": time, "silent": true}),
            token,
        };
        assert!(decision("a".into(), 12.5).is_silent(&last));
        assert!(!decision("b".into(), 12.5).is_silent(&last));
        assert!(!decision("a".into(), 11.0).is_silent(&last));
        assert!(!decision(Value::Null, 12.5).is_silent(&last));
    }
}
