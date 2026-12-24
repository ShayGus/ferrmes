//! The time in front of a message: `[Tue 2026-04-28 13:40:53 CEST] hello`. The model sees each message with one time,
//! and the saved text has none.

use serde_json::{Value, json};

use super::{Result, python_text::strip};
use crate::gateway::{
    pattern::{Captures, Pattern, group, place},
    python::number,
    rules::{HermesError, Rule, live::Live, values::Tuple},
};

/// The form of today, or the older one: `[2026-04-13T17:02:06+0200]`.
static PREFIX: Pattern = Pattern::new(
    r"\[(?:[A-Z][a-z]{2} (\d{4}-\d{2}-\d{2}) (\d{2}:\d{2}:\d{2})(?: [A-Za-z0-9_+\-/:]+)?|(\d{4}-\d{2}-\d{2}T[^\]]+))\]\s*",
    "",
);

pub(super) const RULES: &[Rule] = &[
    flow!("gateway.message_timestamps:_localize", &[], |call| async {
        seconds_of(&Live::argument(call, "dt"), &Live::argument(call, "tz")).await
    }),
    flow!(
        "gateway.message_timestamps:_parse_iso",
        &[],
        |call, text: String| async { from_iso(&Live::argument(call, "tz"), &text).await }
    ),
    flow!(
        "gateway.message_timestamps:coerce_message_timestamp",
        &[],
        |call| async {
            let value = Live::argument(call, "ts_value");
            as_seconds(&value, &value.given("tz")).await
        }
    ),
    flow!(
        "gateway.message_timestamps:format_message_timestamp",
        &[],
        |call| async {
            let value = Live::argument(call, "ts_value");
            shown_time(&value, &value.given("tz")).await
        }
    ),
    flow!(
        "gateway.message_timestamps:strip_leading_message_timestamps",
        &[],
        |call, content: Value| async {
            let Value::String(text) = &content else {
                return Ok(json!(Tuple {
                    items: (content, ())
                }));
            };
            let (text, time) = without_times(&Live::argument(call, "tz"), text).await?;
            Ok(json!(Tuple {
                items: (text, time)
            }))
        }
    ),
    flow!(
        "gateway.message_timestamps:render_user_content_with_timestamp",
        &[],
        |call, content: Value| async {
            let zone = Live::argument(call, "tz");
            let Value::String(text) = &content else {
                return Ok(content);
            };
            let (text, time) = without_times(&zone, text).await?;
            let time = match time {
                Some(time) => {
                    let time = zone.other("builtins:float").part_of("", [time]).await?;
                    shown_time(&time, &zone).await?
                }
                None => shown_time(&zone.given("ts_value"), &zone).await?,
            };
            Ok(json!(match (time.is_empty(), text.is_empty()) {
                (false, false) => format!("{time} {text}"),
                (false, true) => time,
                (true, _) => text.to_owned(),
            }))
        }
    ),
];

/// Whether an error says only that there is no such time.
fn is_no_time(error: &HermesError) -> bool {
    ["ValueError", "OverflowError", "TypeError"].contains(&error.class_name()) || error.has("errno")
}

/// The seconds of a `datetime`. Without its own zone it is a time in this one, or in the zone of this computer.
async fn seconds_of(time: &Live<'_>, zone: &Live<'_>) -> Result<Option<f64>> {
    let work = async {
        if time.child("tzinfo").await?.is_some() {
            return time.call("timestamp", ()).await;
        }
        let time = match zone.child("").await? {
            Some(zone) => {
                time.part_of_named("replace", (), json!({ "tzinfo": zone }))
                    .await?
            }
            None => time.part_of("astimezone", ()).await?,
        };
        time.call("timestamp", ()).await
    };
    match work.await {
        Err(error) if is_no_time(&error) => Ok(None),
        time => time.map(Some),
    }
}

async fn from_iso(zone: &Live<'_>, text: &str) -> Result<Option<f64>> {
    // Python reads `+0200` only with a form.
    let old = ("%Y-%m-%dT%H:%M:%S%z",);
    let clock = zone.other("datetime:datetime");
    let mut time = clock.part_of("fromisoformat", [text]).await;
    if time.as_ref().is_err_and(is_no_time) {
        time = clock.part_of("strptime", (text, old.0)).await;
    }
    match time {
        Err(error) if is_no_time(&error) => Ok(None),
        time => seconds_of(&time?, zone).await,
    }
}

/// The time in front of a text. `gateway.message_timestamps:_parse_timestamp_match` of Hermes.
async fn from_prefix(zone: &Live<'_>, found: &Captures<'_>) -> Result<Option<f64>> {
    if let Some(text) = group(found, 3) {
        return from_iso(zone, text).await;
    }
    let (Some(date), Some(time)) = (group(found, 1), group(found, 2)) else {
        return Ok(None);
    };
    let text = format!("{date} {time}");
    let clock = zone.other("datetime:datetime");
    match clock.part_of("strptime", (text, "%Y-%m-%d %H:%M:%S")).await {
        Err(error) if is_no_time(&error) => Ok(None),
        time => seconds_of(&time?, zone).await,
    }
}

/// The seconds of a number, a `datetime`, or a text with a time.
async fn as_seconds(value: &Live<'_>, zone: &Live<'_>) -> Result<Option<f64>> {
    if value.is_one_of(&["builtins:int", "builtins:float"]).await? {
        return value.function("builtins:float", [value]).await.map(Some);
    }
    if !value.is_one_of(&["builtins:str"]).await? {
        if value.child("timestamp").await?.is_none() {
            return Ok(None);
        }
        let time = value.call::<Value>("timestamp", ()).await;
        return Ok(super::caught(time)?.ok().as_ref().and_then(number));
    }
    let text: String = value.field("").await?;
    let text = strip(&text);
    if text.is_empty() {
        return Ok(None);
    }
    if let Some(found) = PREFIX.fits_at(text, 0)
        && let Some(time) = from_prefix(zone, &found).await?
    {
        return Ok(Some(time));
    }
    match number(&text.into()) {
        Some(time) => Ok(Some(time)),
        None => from_iso(zone, text).await,
    }
}

async fn shown_time(value: &Live<'_>, zone: &Live<'_>) -> Result<String> {
    let Some(time) = as_seconds(value, zone).await? else {
        return Ok(String::new());
    };
    let clock = value.other("datetime:datetime");
    let work = async {
        let own = zone.child("").await?;
        let first = own.clone().unwrap_or_else(|| value.other("datetime:UTC"));
        let about = json!({ "tz": first });
        let time = clock.part_of_named("fromtimestamp", [time], about).await?;
        if own.is_some() {
            return Ok(time);
        }
        time.part_of("astimezone", ()).await
    };
    let time = match work.await {
        Err(error) if is_no_time(&error) => return Ok(String::new()),
        time => time?,
    };
    let form = "%a %Y-%m-%d %H:%M:%S %Z";
    let shown = "gateway.message_timestamps:safe_strftime";
    let time: String = value.function(shown, (time, form)).await?;
    Ok(format!("[{time}]"))
}

/// The text without the times in front of it, and the last of these times: it is the one of the app.
async fn without_times<'t>(zone: &Live<'_>, text: &'t str) -> Result<(&'t str, Option<f64>)> {
    let mut text = text;
    let mut last = None;
    while let Some(found) = PREFIX.fits_at(text, 0) {
        last = from_prefix(zone, &found).await?.or(last);
        text = &text[place(&found).end..];
    }
    Ok((text, last))
}
