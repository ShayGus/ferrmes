//! A stored time, which a damaged file can hold as any value: `hermes_cli.timefmt`.

use chrono::{DateTime, Local, NaiveDateTime, Utc};
use serde_json::Value;

use crate::{
    python::{is_true, number, str_of},
    rules::{Rule, live::Live, macros::inner},
    step::Step,
};

const LOG: &str = "hermes_cli.timefmt:logger";
/// Around the year 2103. A 32-bit clock of each computer knows the times before it.
const LAST: f64 = 4_200_000_000.0;

pub const RULES: &[Rule] = &[
    inner!(
        "hermes_cli.timefmt:coerce_epoch",
        |call, value: Value| async {
            let chat: Option<Value> = call.get("session_id");
            let field: Option<String> = call.get("field");
            let field = field.as_deref().unwrap_or("timestamp");
            known(&Live::name(call, LOG), &value, chat.as_ref(), field).await
        }
    ),
    inner!(
        "hermes_cli.timefmt:relative_time",
        |call, ts: Value| async {
            let near = Live::name(call, LOG);
            let chat: Option<Value> = call.get("session_id");
            let time = if is_true(&ts) {
                known(&near, &ts, chat.as_ref(), "last_active").await?
            } else {
                None
            };
            let Some(time) = time else {
                return Ok("?".to_owned());
            };
            let now: f64 = near.function("hermes_cli.timefmt:_time.time", ()).await?;
            Ok(ago(now - time, time))
        }
    ),
];

/// The time as seconds, or `None` when nobody can trust it. Each reader of a stored time comes here, so one damaged row
/// never stops a whole list.
pub async fn known(
    near: &Live<'_>,
    value: &Value,
    chat: Option<&Value>,
    field: &str,
) -> Step<Option<f64>> {
    if value.is_null() || value == "" {
        return Ok(None);
    }
    let time = match value.get("$time").and_then(Value::as_str) {
        Some(text) => seconds(text),
        None => number(value),
    };
    if let Some(time) = time.filter(|time| (0.0..=LAST).contains(time)) {
        return Ok(Some(time));
    }
    let chat = chat.filter(|chat| is_true(chat));
    let end = chat.map_or_default(|chat| format!(" on session {}", str_of(chat)));
    let args = ("Ignoring corrupt %s %r%s", field, value, end);
    near.other(LOG).call::<Value>("warning", args).await?;
    Ok(None)
}

/// A `datetime` as seconds. Without a zone it is a time of this computer.
fn seconds(text: &str) -> Option<f64> {
    let time = match DateTime::parse_from_rfc3339(text) {
        Ok(time) => time.to_utc(),
        Err(_) => text
            .parse::<NaiveDateTime>()
            .ok()?
            .and_local_timezone(Local)
            .earliest()?
            .to_utc(),
    };
    #[expect(clippy::cast_precision_loss, reason = "Python has the same number")]
    Some(time.timestamp_micros() as f64 / 1e6)
}

/// The moment of a time that [`known`] gave.
pub fn moment(time: f64) -> DateTime<Utc> {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "The time is between 1970 and 2103"
    )]
    let time = DateTime::from_timestamp_micros(
        (time.trunc() * 1e6 + (time.fract() * 1e6).round_ties_even()) as i64,
    );
    time.unwrap_or_default()
}

fn ago(since: f64, time: f64) -> String {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "Python cuts the number in the same way"
    )]
    let of = |length: f64| (since / length) as i64;
    match since {
        since if since < 60.0 => "just now".to_owned(),
        since if since < 3600.0 => format!("{}m ago", of(60.0)),
        since if since < 86400.0 => format!("{}h ago", of(3600.0)),
        since if since < 172_800.0 => "yesterday".to_owned(),
        since if since < 604_800.0 => format!("{}d ago", of(86400.0)),
        _ => moment(time)
            .with_timezone(&Local)
            .format("%Y-%m-%d")
            .to_string(),
    }
}
