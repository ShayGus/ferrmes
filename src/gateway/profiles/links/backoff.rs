//! How long a lost bot waits for its next try, and what a person sees of it.

use std::time::Duration;

use chrono::{TimeDelta, Utc};
use serde_json::{Value, json};

use super::{Fault, app_of, gateway, healer, name_of, or_else, own, recovery, status};
use crate::gateway::{
    profiles::{
        http::{ask, made},
        served::dict_in,
    },
    python::strip,
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth, Tuple},
    },
    time::iso,
};

const CLOCK: &str = recovery!("time.monotonic");
const DELAYS: &str = recovery!("_TOKEN_CONTENTION_RECONNECT_DELAYS");
const EPISODE: &str = recovery!("_TOKEN_CONTENTION_EPISODE_SECS");
const GAP: &str = recovery!("_RECONNECT_SUSPEND_GAP_SECS");
const STRIKES: &str = "_token_contention_strikes";
const ELSEWHERE: &str = "token_in_use_elsewhere";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::plain(recovery!("_adapter_unavailable_message"), &[], |call| {
        let Truth(is_retrying) = call.get("retrying")?;
        Some(Answer::from(unavailable(&app_of(call), is_retrying)))
    }),
    Rule::plain(recovery!("is_token_contention"), &[], |call| {
        Some(Answer::from(is_contention(&call.get("error_code")?)))
    }),
    Rule::flow(recovery!("discount_suspended_wait"), &[], |call| {
        Box::pin(async move { Some(Answer::result(discount(&call).await)) })
    }),
    Rule::flow(healer!("_token_contention_reconnect_delay"), &[], |call| {
        Box::pin(async move { Some(Answer::result(contention_delay(&call).await)) })
    }),
    Rule::flow(healer!("_mark_adapter_unavailable"), &[], |call| {
        Box::pin(async move { Some(Answer::result(mark_unavailable(&call).await)) })
    }),
    Rule::flow(gateway!("_flag_reconnect_needs_attention"), &[], |call| {
        Box::pin(async move { Some(Answer::result(flag(&call).await)) })
    }),
    Rule::flow(gateway!("_mark_platform_fatal"), &[], |call| {
        Box::pin(async move {
            let mark = async {
                let fault = Fault::of(&Live::argument(&call, "adapter")).await?;
                let state = json!({
                    "platform_state": "fatal", "error_code": fault.code, "error_message": fault.text,
                });
                status(&own(&call), Object::argument("status_key"), state).await?;
                Ok(Value::Null)
            };
            Some(Answer::result(mark.await))
        })
    }),
    Rule::flow(gateway!("_bump_reconnect_backoff"), &[], |call| {
        Box::pin(async move { Some(Answer::result(bump(&call).await)) })
    }),
];

/// What a person can do when an app has no bot.
pub(super) fn unavailable(app: &Value, is_retrying: bool) -> String {
    let again = if is_retrying {
        " Retrying in the background."
    } else {
        ""
    };
    format!(
        "No adapter available for enabled {}; check the plugin, dependencies, and credentials.{again}",
        name_of(app)
    )
}

/// Whether the bot stopped because another program reads the messages of its token.
fn is_contention(code: &Value) -> bool {
    let code = or_else(code, "");
    strip(&code).to_lowercase().ends_with("_polling_conflict")
}

/// Takes the time in which the computer slept off the time of failure. Only a wait that has no work can show it. The
/// clock of Linux stands still in a sleep.
async fn discount(call: &Call) -> Result<Value, HermesError> {
    let now: f64 = ask(call, CLOCK, json!([])).await?;
    let from: f64 = call.get("waited_from").unwrap_or(now);
    let planned: f64 = call.get("planned").unwrap_or_default();
    let more = now - from - planned;
    let gap: f64 = ask(call, "builtins:float", json!([Object::name(GAP)])).await?;
    if more <= gap {
        return Ok(Value::Null);
    }
    let entries = Live::name(call, "builtins:list")
        .part_of("", [Object::argument("entries")])
        .await?;
    for place in 0..entries.length().await? {
        let Some(entry) = entries.item(place).await? else {
            continue;
        };
        let since: Option<f64> = entry.call("get", ["queued_at"]).await?;
        if let Some(since) = since.filter(|since| *since <= from + planned) {
            entry
                .call::<Value>("__setitem__", json!(["queued_at", since + more]))
                .await?;
        }
    }
    Ok(Value::Null)
}

/// The time until the next try. It is 0, unless another program has the token. Often that is the last connection of
/// this gateway, which the app ends after some minutes. A program that is still there after the last try is a real one,
/// and then the bot stops.
async fn contention_delay(call: &Call) -> Result<Value, HermesError> {
    let (own, bot) = (own(call), Live::argument(call, "adapter"));
    let fault = Fault::of(&bot).await?;
    if !fault.may_heal || !is_contention(&fault.code) {
        return Ok(json!(0.0));
    }
    let key: String = call.get("status_key").unwrap_or_default();
    let strikes = dict_in(&own, STRIKES).await?;
    let now: f64 = ask(call, CLOCK, json!([])).await?;
    let last: Option<Tuple<(usize, f64)>> = strikes.call("get", [&key]).await?;
    let (count, last) = last.map_or((0, now), |last| last.items);
    let episode: f64 = ask(call, "builtins:float", json!([Object::name(EPISODE)])).await?;
    let count = if now - last > episode { 1 } else { count + 1 };
    let entry = Tuple {
        items: (count, now),
    };
    strikes
        .call::<Value>("__setitem__", json!([key, entry]))
        .await?;
    let delays: Vec<f64> = ask(call, "builtins:list", json!([Object::name(DELAYS)])).await?;
    let most = delays.len();
    if let Some(delay) = delays.get(count - 1) {
        tracing::warn!(
            "{key}: bot token still polled elsewhere; reconnect {count}/{most} in {delay:.0}s"
        );
        let state = json!({
            "platform_state": "retrying", "error_code": fault.code, "error_message": fault.text,
        });
        status(&own, &key, state).await?;
        return Ok(json!(delay));
    }
    strikes.call::<Value>("pop", json!([key, null])).await?;
    let app: Value = bot.field("platform").await?;
    let text = format!(
        "{} bot token is in use elsewhere: another process (another machine or a leftover gateway) kept polling it \
         through {most} reconnects. Stop that poller, then run 'hermes gateway restart'.",
        name_of(&app)
    );
    tracing::error!("{key}: {text}");
    let args = json!([ELSEWHERE, text]);
    bot.call_named::<Value>("_set_fatal_error", args, json!({"retryable": false}))
        .await?;
    let state = json!({
        "platform_state": "fatal", "error_code": ELSEWHERE, "error_message": text, "needs_attention": true,
    });
    status(&own, &key, state).await?;
    Ok(json!(0.0))
}

async fn mark_unavailable(call: &Call) -> Result<Value, HermesError> {
    let Truth(is_retrying) = call.get("retrying").unwrap_or_default();
    let state = json!({
        "platform_state": if is_retrying { "retrying" } else { "fatal" },
        "error_code": "adapter_unavailable",
        "error_message": unavailable(&app_of(call), is_retrying),
        "needs_attention": Object::argument("needs_attention"),
    });
    status(&own(call), Object::argument("status_key"), state).await?;
    Ok(Value::Null)
}

/// Says once that a person must look at a bot that fails for hours. The tries go on.
async fn flag(call: &Call) -> Result<Value, HermesError> {
    let entry = Live::argument(call, "info");
    let now: f64 = call.get("now").unwrap_or_default();
    let Truth(is_flagged) = entry.call("get", ["attention_flagged"]).await?;
    let attempts: u64 = entry.call("get", json!(["attempts", 0])).await?;
    if is_flagged || attempts < 1 {
        return Ok(json!(false));
    }
    let is_long = "gateway.run:_reconnect_needs_attention";
    let Truth(is_long) = ask(call, is_long, json!([entry, now])).await?;
    if !is_long {
        return Ok(json!(false));
    }
    entry
        .call::<Value>("__setitem__", json!(["attention_flagged", true]))
        .await?;
    let since: f64 = entry.call("get", json!(["queued_at", now])).await?;
    let time = now - since;
    let key: Option<String> = call.get("status_key").flatten();
    let key = key.unwrap_or_else(|| name_of(&app_of(call)).to_owned());
    let hours = time / 3600.0;
    tracing::warn!(
        "{key} has been failing/reconnecting continuously for {hours:.1} hours ({attempts} attempts) — flagging \
         NEEDS_ATTENTION. Retries continue, but this usually means a permanent problem (revoked credentials, missing \
         intents, broken sidecar). Check `hermes status` / `/platforms list`."
    );
    let time = Duration::try_from_secs_f64(time).unwrap_or_default();
    let started = Utc::now() - TimeDelta::from_std(time).unwrap_or_default();
    let state = json!({
        "platform_state": "retrying", "needs_attention": true, "retrying_since": iso(started),
    });
    status(&own(call), key, state).await?;
    Ok(json!(true))
}

/// Marks a bot as lost and says when its next try is.
async fn bump(call: &Call) -> Result<Value, HermesError> {
    let entry = Live::argument(call, "info");
    let attempt = Object::argument("attempt");
    let state = json!({
        "platform_state": "retrying",
        "error_code": Object::argument("error_code"),
        "error_message": Object::argument("error_message"),
    });
    status(&own(call), name_of(&app_of(call)), state).await?;
    // Something that the last try did not have came in the meantime, for example the login of the relay.
    let Truth(is_now) = entry.call("pop", json!(["retry_now", false])).await?;
    let backoff: Value = if is_now {
        json!(0)
    } else {
        ask(call, "gateway.run:_reconnect_backoff", json!([attempt])).await?
    };
    let next = made(super::CLOCK, json!([]));
    let next = json!({
        "attempts": attempt, "next_retry": made("operator:add", json!([next, backoff])),
    });
    entry.call::<Value>("update", [next]).await?;
    Ok(backoff)
}
