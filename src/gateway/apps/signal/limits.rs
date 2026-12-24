//! The limit of Signal for files. The server gives each account a few places for files, and an old place comes back
//! after some seconds. The gateway counts the places in the same way, so it waits before the server refuses a file.
//!
//! One object of Python counts for the whole program: the bot and the jobs without a bot use it.

use std::sync::LazyLock;

use serde_json::{Value, json};

use crate::gateway::{
    apps::kit::text_of,
    commands::step::Step,
    pattern::{Pattern, group},
    python::{number, str_of},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::is_true,
    },
};

/// A function of the object that counts.
macro_rules! places {
    ($name:literal, $($rest:tt)+) => {
        flow!(concat!("plugins.platforms.signal.signal_rate_limit:SignalAttachmentScheduler.", $name), $($rest)+)
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    plain!(
        "plugins.platforms.signal.signal_rate_limit:_error_message",
        &[],
        |call, err: Value| words(&err)
    ),
    flow!(
        "plugins.platforms.signal.signal_rate_limit:_extract_retry_after_seconds",
        |call, err: Value| async { wait_of(&Live::name(call, SECONDS), &err).await }
    ),
    plain!(
        "plugins.platforms.signal.signal_rate_limit:_is_signal_rate_limit_error",
        &[],
        |call, err: Value| is_limit(&err)
    ),
    flow!(
        "plugins.platforms.signal.signal_rate_limit:_format_wait",
        |call, seconds: f64| async {
            let seconds = seconds.max(0.0);
            let (key, count) = if seconds < 90.0 {
                ("platform.signal.wait_seconds", seconds)
            } else {
                let minutes = (seconds / 60.0).round_ties_even().max(1.0);
                ("platform.signal.wait_minutes", minutes)
            };
            let translate = Live::name(call, "plugins.platforms.signal.signal_rate_limit:t");
            let count = json!({"count": whole(count)});
            translate.call_named::<Value>("", [key], count).await
        }
    ),
    plain!(
        "plugins.platforms.signal.signal_rate_limit:_signal_send_timeout",
        &[],
        |call, num_attachments: i32| longest(num_attachments)
    ),
    Rule::plain(
        "plugins.platforms.signal.signal_rate_limit:SignalAttachmentScheduler._projected_tokens",
        STATE,
        |call| {
            let state = State::of(call)?;
            let now: Option<f64> = call.get("now")?;
            Some(state.at(now.unwrap_or(state.now)).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.signal.signal_rate_limit:SignalAttachmentScheduler._refill",
        STATE,
        |call| {
            let state = State::of(call)?;
            let answer = Answer::from(Value::Null).changes("self.tokens", state.at(state.now));
            Some(answer.changes("self.last_refill", state.now))
        },
    ),
    Rule::plain(
        "plugins.platforms.signal.signal_rate_limit:SignalAttachmentScheduler.estimate_wait",
        STATE,
        |call| {
            let state = State::of(call)?;
            let missing = call.get::<f64>("n")? - state.at(state.now);
            let wait = (missing > 0.0).then(|| missing / state.speed);
            Some(wait.unwrap_or_default().into())
        },
    ),
    Rule::plain(
        "plugins.platforms.signal.signal_rate_limit:SignalAttachmentScheduler.state",
        STATE,
        |call| {
            let state = State::of(call)?;
            let speed = Some(state.speed).filter(|speed| *speed > 0.0)?;
            Answer::of(&json!({
                "tokens": rounded(state.at(state.now), 1), "capacity": whole(state.most.trunc()),
                "refill_rate": rounded(speed, 4), "refill_seconds_per_token": rounded(1.0 / speed, 1),
            }))
        },
    ),
    Rule::plain(
        "plugins.platforms.signal.signal_rate_limit:SignalAttachmentScheduler.feedback",
        STATE,
        |call| {
            let state = State::of(call)?;
            let wait: Option<f64> = call.get("retry_after")?;
            let speed = wait
                .filter(|wait| *wait > 0.0)
                .map(|wait| (wait, 1.0 / wait));
            let mut answer = Answer::from(Value::Null);
            if let Some((wait, speed)) = speed.filter(|(_, speed)| differs(*speed, state.speed)) {
                tracing::info!(
                    "Signal scheduler: calibrating refill_rate to {speed:.4} tokens/sec (server \
                     retry_after={wait:.1}s per token)"
                );
                answer = answer.changes("self.refill_rate", speed);
            }
            let answer = answer.changes("self.tokens", 0.0);
            Some(answer.changes("self.last_refill", state.now))
        },
    ),
    places!("acquire", |call, n: i64| async {
        if n <= 0 {
            return Ok(0.0);
        }
        wait_for_places(&Live::argument(call, "self"), n).await
    }),
    places!(
        "report_rpc_duration",
        |call, rpc_duration: f64, n_attachments: i32| async {
            if n_attachments <= 0 {
                return Ok(());
            }
            let places = Live::argument(call, "self");
            take(&places, rpc_duration, n_attachments).await
        }
    ),
    flow!(
        "plugins.platforms.signal.signal_rate_limit:get_scheduler",
        &[COUNTER],
        |call| async {
            if let Some(known) = call.need::<Value>(COUNTER).filter(|known| !known.is_null()) {
                return Ok(known);
            }
            let near = Live::name(call, "importlib:import_module");
            let new = near
                .other("plugins.platforms.signal.signal_rate_limit:SignalAttachmentScheduler")
                .part_of("", ())
                .await?;
            let module = "plugins.platforms.signal.signal_rate_limit";
            let module = near.part_of("", [module]).await?;
            module.set("_scheduler", &new).await?;
            let speed: f64 = new.field("refill_rate").await?;
            tracing::info!(
                "Signal scheduler: created (capacity={:.0} tokens, refill={speed:.4}/s ≈ {:.1}s/token)",
                new.field::<f64>("capacity").await?.trunc(),
                1.0 / speed
            );
            Ok(json!(new))
        }
    ),
];

const SECONDS: &str = "plugins.platforms.signal.signal_rate_limit:parse_retry_after_seconds";
const COUNTER: &str = "plugins.platforms.signal.signal_rate_limit:_scheduler";
const TIME: &str = "plugins.platforms.signal.signal_rate_limit:time.monotonic";
const NOW: &str = "plugins.platforms.signal.signal_rate_limit:time.monotonic()";
const STATE: &[&str] = &["tokens", "capacity", "refill_rate", "last_refill", NOW];
/// The number of the error that a new `signal-cli` gives.
const LIMIT_ERROR: i64 = -5;

/// The words of the server inside another error.
static RETRY: LazyLock<Pattern> =
    LazyLock::new(|| Pattern::new(r"Retry after (\d+(?:\.\d+)?)\s*second", "i"));

/// What the object knows now.
struct State {
    tokens: f64,
    most: f64,
    /// The places that come back in one second.
    speed: f64,
    last: f64,
    now: f64,
}

impl State {
    fn of(call: &Call) -> Option<Self> {
        Some(Self {
            tokens: call.need("tokens")?,
            most: call.need("capacity")?,
            speed: call.need("refill_rate")?,
            last: call.need("last_refill")?,
            now: call.need(NOW)?,
        })
    }

    /// The free places at a time.
    fn at(&self, now: f64) -> f64 {
        let time = now - self.last;
        if time > 0.0 && self.tokens < self.most {
            return self.most.min(self.tokens + time * self.speed);
        }
        self.tokens
    }
}

/// `round(number, digits)`.
fn rounded(number: f64, digits: usize) -> f64 {
    format!("{number:.digits$}").parse().unwrap_or(number)
}

/// `round(number)`, which is a whole number in Python.
fn whole(number: f64) -> Value {
    format!("{number:.0}")
        .parse::<i64>()
        .map_or(Value::Null, Value::from)
}

#[expect(clippy::float_cmp, reason = "Hermes compares the exact numbers")]
fn differs(left: f64, right: f64) -> bool {
    left != right
}

/// The most seconds for one message. `signal-cli` sends its files one after the other while the gateway waits.
pub(super) fn longest(files: i32) -> f64 {
    if files <= 0 {
        return 30.0;
    }
    (5.0 * f64::from(files)).max(60.0)
}

/// The text of an error of `signal-cli`.
pub(super) fn words(error: &Value) -> String {
    match error {
        Value::Object(error) if !error.contains_key("$ref") => {
            error.get("message").map_or_default(str_of)
        }
        error => str_of(error),
    }
}

pub(super) fn is_limit(error: &Value) -> bool {
    if error.is_object() && error["code"] == LIMIT_ERROR {
        return true;
    }
    let text = words(error);
    let small = text.to_lowercase();
    let mut names = ["ratelimit", "retrylaterexception", "retry after"].iter();
    text.contains("[429]") || names.any(|name| small.contains(name))
}

/// The seconds that one place needs, as the server says it.
pub(super) async fn wait_of(near: &Live<'_>, error: &Value) -> Step<Option<f64>> {
    let read = async |value: &Value| near.other(SECONDS).call::<Option<f64>>("", [value]).await;
    if error.is_object() {
        let mut results = error;
        for name in ["data", "response", "results"] {
            results = match results.get(name).filter(|value| is_true(value)) {
                Some(value) if name == "results" || value.is_object() => value,
                Some(_) => return Err(for_python()),
                None => &Value::Null,
            };
        }
        let mut longest: Option<f64> = None;
        for result in results.as_array().into_iter().flatten() {
            if let Some(wait) = result.get("retryAfterSeconds").filter(|wait| is_true(wait))
                && let Some(wait) = read(wait).await?
            {
                longest = Some(longest.map_or(wait, |known| known.max(wait)));
            }
        }
        if longest.is_some() {
            return Ok(longest);
        }
    }
    let text = words(error);
    let wait = RETRY.all(&text).next();
    Ok(wait.and_then(|found| number(&text_of(group(&found, 1).map(Value::from).as_ref()).into())))
}

/// Waits until the server has enough free places. It does not take them: the message can still fail.
async fn wait_for_places(places: &Live<'_>, count: i64) -> Step<f64> {
    let most: f64 = places.field("capacity").await?;
    let needed = number(&count.into()).unwrap_or(f64::INFINITY);
    if needed > most {
        let most = str_of(&most.into());
        return Err(HermesError::new(
            "plugins.platforms.signal.signal_rate_limit:SignalSchedulerError",
            format!("Signal scheduler was called requesting {count} tokens (max is {most})"),
        ));
    }
    let (mut slept, mut is_first) = (0.0, true);
    loop {
        // Another chat can take its turn during the wait, so only the look at the numbers holds the lock.
        let look = async {
            places.call::<Value>("_refill", ()).await?;
            places.field::<f64>("tokens").await
        };
        let free = places.hold("_lock", look).await?;
        if free >= needed {
            if !is_first {
                tracing::debug!(
                    "Signal scheduler: tokens sufficient for {count} (remaining={free:.1}, total_slept={slept:.1}s)"
                );
            }
            return Ok(slept);
        }
        let speed: f64 = places.field("refill_rate").await?;
        let missing = needed - free;
        let wait = missing / speed;
        if is_first {
            tracing::info!(
                "Signal scheduler: pausing {wait:.1}s for {count} tokens (available={free:.1}, deficit={missing:.1}, \
                 refill={speed:.4}/s ≈ {:.1}s/token)",
                1.0 / speed
            );
            is_first = false;
        }
        places
            .other("plugins.platforms.signal.signal_rate_limit:asyncio.sleep")
            .call::<Value>("", [wait])
            .await?;
        slept += wait;
    }
}

/// Takes the places of a message that the server has. A place does not come back while the server still reads a file.
async fn take(places: &Live<'_>, seconds: f64, count: i32) -> Step<()> {
    let change = async {
        let before: f64 = places.field("tokens").await?;
        let now = (before - f64::from(count)).max(0.0);
        places.set("tokens", now).await?;
        let time: f64 = places.function(TIME, ()).await?;
        places.set("last_refill", time).await?;
        Ok((before, now))
    };
    let (before, now) = places.hold("_lock", change).await?;
    let speed: f64 = places.field("refill_rate").await?;
    let text = format!(
        "Signal scheduler: RPC for {count} att took {seconds:.1}s — tokens {before:.1} → {now:.1} (deducted={count}, \
         no upload refill credited, refill={speed:.4}s⁻¹)"
    );
    if seconds > 10.0 && count > 5 {
        tracing::info!("{text}");
    } else {
        tracing::debug!("{text}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_limit_has_many_forms() {
        assert!(is_limit(&json!({"code": -5, "message": "no"})));
        assert!(is_limit(&json!({"message": "[429] too many"})));
        assert!(is_limit(&json!("AttachmentInvalid: Retry after 4 seconds")));
        assert!(!is_limit(
            &json!({"code": -1, "message": "no such account"})
        ));
    }

    #[test]
    fn free_places_come_back_with_the_time() {
        let state = State {
            tokens: 10.0,
            most: 50.0,
            speed: 0.25,
            last: 100.0,
            now: 108.0,
        };
        let is = |left: f64, right: f64| (left - right).abs() < 1e-9;
        assert!(is(state.at(state.now), 12.0));
        assert!(is(state.at(99.0), 10.0));
        assert!(is(state.at(10_000.0), 50.0));
    }
}
