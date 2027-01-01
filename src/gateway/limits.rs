//! What a model server says about its limits: when it takes requests again, and that a request is too large.
//!
//! The fields, the words and their order are from Hermes (MIT, see test-kit/HERMES-LICENSE):
//! `agent/provider_error_resets.py`, `agent/retry_utils.py` and `agent/error_classifier.py`.

use std::{borrow::Cow, sync::LazyLock, time::Duration};

use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, TimeZone, Utc};
use regex::{Captures, Regex};
use reqwest::{
    StatusCode,
    header::{HeaderMap, RETRY_AFTER},
};
use serde_json::{Map, Value};

use super::{
    llm::Reason,
    text::{pattern, read_json},
};

/// A larger number is a time in milliseconds.
const MOST_SECONDS: f64 = 1_000_000_000_000.0;
/// Hermes looks for a time only in the start of an error that has no text of its own.
const LONGEST_ERROR: usize = 482;

/// When a server takes requests again.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Limit {
    /// The pause that the server asks for.
    pub(super) pause: Option<Duration>,
    /// When the limit ends. It can be over.
    pub(super) end: Option<DateTime<Utc>>,
    /// The same for the sentence about the limit of use. As in Hermes, it does not come from the fields that only
    /// some companies have.
    pub(super) end_of_use: Option<DateTime<Utc>>,
}

impl Limit {
    pub(super) fn read(status: StatusCode, head: &HeaderMap, body: &Value, words: &Words) -> Self {
        let is_limit = status == StatusCode::TOO_MANY_REQUESTS;
        let error = error_in(body, is_limit);
        let places = [details(&error), &error];
        let (in_fields, pause) = (time_in(places), pause_in(head, places));
        let end_of_use = || {
            // For this, Hermes reads the whole body when the error is no object and no text.
            let places = match *error {
                Value::Object(_) | Value::String(_) => places,
                _ => [body; 2],
            };
            let end = time_in(places).or_else(|| after(pause_in(head, places)?));
            end.or_else(|| after(time_in_text(&words.all).filter(|time| !time.is_zero())?))
        };
        Self {
            pause,
            end: end(head, places, in_fields, pause.and_then(after), &words.error),
            end_of_use: is_limit.then(end_of_use).flatten(),
        }
    }
}

fn pause_in(head: &HeaderMap, places: [&Value; 2]) -> Option<Duration> {
    let pause = field(head, RETRY_AFTER.as_str()).and_then(pause_of);
    pause.or_else(|| {
        let mut fields = places.iter().map(|place| &place["retry_after"]);
        fields.find_map(|value| match value {
            Value::String(value) => pause_of(value),
            value => pause_of(&value.to_string()),
        })
    })
}

/// Finds the end of a limit. The order is the one of `extract_api_error_context` in Hermes.
fn end(
    head: &HeaderMap,
    [error, _]: [&Value; 2],
    in_fields: Option<DateTime<Utc>>,
    after_pause: Option<DateTime<Utc>>,
    text: &str,
) -> Option<DateTime<Utc>> {
    let first = in_fields
        .or_else(|| moment(copied_field(error)?))
        .or(after_pause);
    // A wrong time in this field hides all times after it.
    let first = first
        .map(Some)
        .or_else(|| field(head, "x-ratelimit-reset").map(|time| moment(&time.into())));
    let end = match (first, end_of_plan(head)) {
        (first, Some((end, is_for_all))) if first.is_none() || is_for_all && end > Utc::now() => {
            Some(Some(end))
        }
        (first, _) => first,
    };
    if let Some(end) = end {
        return end;
    }
    let message = [
        &error["message"],
        &error["error_description"],
        &error["error"],
    ];
    let message = message.into_iter().filter_map(Value::as_str);
    let message = message.map(str::trim).find(|text| !text.is_empty());
    let start = text.char_indices().nth(LONGEST_ERROR);
    let start = start.map_or(text, |(end, _)| &text[..end]);
    end_for_bucket(head)
        .or_else(|| end_for_account(head))
        .or_else(|| after(time_in_text(message.unwrap_or(start))?))
        // It is over, but a client gets it.
        .or_else(|| {
            ["resets_at", "reset_at"]
                .iter()
                .find_map(|name| time_of(&error[*name]))
        })
}

fn field<'a>(head: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let value = head.get(name)?.to_str().ok()?.trim();
    (!value.is_empty()).then_some(value)
}

/// The library of Hermes gives only the error of a body. For a limit, Hermes also takes some fields that stand beside it.
fn error_in(body: &Value, is_limit: bool) -> Cow<'_, Value> {
    const FIELDS: [&str; 4] = ["retry_after", "reset_at", "resets_at", "resets_in_seconds"];
    let Some(error) = body.get("error") else {
        return Cow::Borrowed(body);
    };
    let takes_fields = is_limit && (error.is_object() || error.is_string());
    let fields = FIELDS.iter().filter(|_| takes_fields);
    let fields = fields.filter_map(|name| Some(((*name).to_owned(), body.get(name)?.clone())));
    let mut fields: Map<_, _> = fields.collect();
    if fields.is_empty() {
        return Cow::Borrowed(error);
    }
    fields.insert("error".to_owned(), error.clone());
    Cow::Owned(fields.into())
}

/// The part of an error with the details. A server between Hermes and the model can put another error into its own.
pub(super) fn details(error: &Value) -> &Value {
    let inner = error.get("error").filter(|error| error.is_object());
    inner.unwrap_or(error)
}

/// What a server says in an error, as Hermes sees it.
pub(super) struct Words {
    /// The text of the error.
    pub(super) error: String,
    /// The same with the messages in the error, which can be missing there or have other letters.
    pub(super) all: String,
}

impl Words {
    /// `error` is the error, and `text` is the text that Hermes makes of it.
    pub(super) fn new(text: String, error: &Value) -> Self {
        // A company between Hermes and the model puts the body of the other company here.
        let other = error["error"]["metadata"]["raw"].as_str().map(read_json);
        let other = other.unwrap_or_default();
        let messages = [&details(error)["message"], &other["error"]["message"]];
        let messages = messages.into_iter().filter_map(Value::as_str);
        let all: Vec<_> = [&*text].into_iter().chain(messages).collect();
        Self {
            all: all.join(" "),
            error: text,
        }
    }

    /// Reads the body of an error, which is `text`, and as JSON `body` or null.
    pub(super) fn of_body(body: &Value, text: &str) -> Self {
        if body.is_null() {
            return Self::new(text.to_owned(), body);
        }
        Self::new(as_python(body), body.get("error").unwrap_or(body))
    }
}

/// A value as Python prints it.
fn as_python(value: &Value) -> String {
    let in_quotes = |text: &str| {
        let text = text.replace('\\', r"\\").replace('\n', r"\n");
        format!("'{text}'")
    };
    match value {
        Value::Null => "None".to_owned(),
        Value::Bool(true) => "True".to_owned(),
        Value::Bool(false) => "False".to_owned(),
        Value::Number(number) => number.to_string(),
        Value::String(text) => in_quotes(text),
        Value::Array(values) => {
            let values: Vec<_> = values.iter().map(as_python).collect();
            format!("[{}]", values.join(", "))
        }
        Value::Object(fields) => {
            let fields = fields.iter();
            let fields =
                fields.map(|(name, value)| format!("{}: {}", in_quotes(name), as_python(value)));
            format!("{{{}}}", fields.collect::<Vec<_>>().join(", "))
        }
    }
}

fn after(time: Duration) -> Option<DateTime<Utc>> {
    Utc::now().checked_add_signed(TimeDelta::from_std(time).ok()?)
}

fn seconds(seconds: f64) -> Option<Duration> {
    Duration::try_from_secs_f64(seconds).ok()
}

/// Reads the pause that a server asks for: a number of seconds, or a date.
fn pause_of(value: &str) -> Option<Duration> {
    let value = value.trim();
    let pause = match value.parse::<f64>() {
        // The caller has a limit for its pause.
        Ok(pause) if pause.is_finite() && pause > 0.0 => {
            Some(seconds(pause).unwrap_or(Duration::MAX))
        }
        Ok(_) => None,
        Err(_) => (http_date(value)? - Utc::now()).to_std().ok(),
    };
    // A pause of zero, and a date in the past, say nothing.
    pause.filter(|pause| !pause.is_zero())
}

/// Reads a date of HTTP, which has two older forms.
fn http_date(value: &str) -> Option<DateTime<Utc>> {
    let old_form = |form| NaiveDateTime::parse_from_str(value, form).map(|then| then.and_utc());
    DateTime::parse_from_rfc2822(value)
        .map(|then| then.to_utc())
        .or_else(|_| old_form("%A, %d-%b-%y %T GMT"))
        .or_else(|_| old_form("%a %b %e %T %Y"))
        .ok()
}

/// Reads a time: the seconds or milliseconds since 1970, or a text in the ISO form.
fn moment(value: &Value) -> Option<DateTime<Utc>> {
    let number = match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => match text.trim().parse::<f64>() {
            Ok(number) => Some(number),
            Err(_) => return iso_time(text.trim())?.on_this_computer(),
        },
        _ => None,
    };
    let number = number.filter(|number| *number > 0.0)?;
    let number = if number > MOST_SECONDS {
        number / 1000.0
    } else {
        number
    };
    DateTime::UNIX_EPOCH.checked_add_signed(TimeDelta::from_std(seconds(number)?).ok()?)
}

/// A time as a text in an ISO form has it.
pub(super) enum IsoTime {
    Exact(DateTime<Utc>),
    /// The text names no time zone.
    Local(NaiveDateTime),
}

impl IsoTime {
    fn on_this_computer(self) -> Option<DateTime<Utc>> {
        match self {
            Self::Exact(time) => Some(time),
            Self::Local(time) => Some(Local.from_local_datetime(&time).earliest()?.to_utc()),
        }
    }
}

/// Reads a time in the ISO forms of `datetime.fromisoformat` in Python. A date alone is the start of the day.
pub(super) fn iso_time(text: &str) -> Option<IsoTime> {
    static FORM: LazyLock<Regex> = LazyLock::new(|| {
        const DATE: &str = r"\d{4}-\d\d-\d\d|\d{8}|\d{4}-W\d\d(?:-\d)?|\d{4}W\d\d\d?";
        const TIME: &str = r"\d\d(?::\d\d(?::\d\d(?:[.,]\d+)?)?)?|\d{4}(?:\d\d(?:[.,]\d+)?)?";
        const ZONE: &str = r"Z|[+-](?:\d\d(?::\d\d(?::\d\d)?)?|\d{4}(?:\d\d)?)";
        let form = format!("(?-i)^({DATE})(?:.({TIME})(?:([^.,]?)({ZONE}))?)?$");
        // Other scripts have digits too, but not here.
        pattern(&form.replace(r"\d", "[0-9]"))
    });
    let found = FORM.captures(text)?;
    let part = |number| found.get(number).map_or("", |part| part.as_str());
    // Without the signs between its numbers, each of the three parts has one form.
    let mut date = part(1).replace('-', "");
    if date.len() == "2030W01".len() {
        // A week begins on Monday.
        date.push('1');
    }
    let form = if date.contains('W') {
        "%GW%V%u"
    } else {
        "%Y%m%d"
    };
    let mut date = NaiveDate::parse_from_str(&date, form).ok()?;
    let time = part(2).replace(':', "").replace(',', ".");
    let (time, fraction) = time.split_once('.').unwrap_or((&time, ""));
    // Python takes a sign before the zone, but not after a short fraction.
    if !part(3).is_empty() && (1..6).contains(&fraction.len()) {
        return None;
    }
    let mut time = format!("{time:0<6}");
    if time == "240000" && fraction.trim_end_matches('0').is_empty() {
        date = date.succ_opt()?;
        "000000".clone_into(&mut time);
    }
    let time = NaiveTime::parse_from_str(&format!("{time}.{fraction:0<1}"), "%H%M%S%.f").ok()?;
    let time = date.and_time(time);
    let zone = part(4).replace(':', "");
    let sign = match zone.chars().next() {
        None => return Some(IsoTime::Local(time)),
        Some('-') => -1,
        Some(_) => 1,
    };
    let zone = format!("{:0<6}", zone.trim_start_matches(['Z', '+', '-']));
    let number = |start: usize| zone[start..start + 2].parse::<i64>().ok();
    let offset = TimeDelta::seconds(number(0)? * 3600 + number(2)? * 60 + number(4)?);
    (offset < TimeDelta::days(1)).then(|| IsoTime::Exact(time.and_utc() - offset * sign))
}

/// The time in the field of an error.
fn time_of(value: &Value) -> Option<DateTime<Utc>> {
    moment(value).or_else(|| http_date(value.as_str()?.trim()))
}

fn time_in(places: [&Value; 2]) -> Option<DateTime<Utc>> {
    places.into_iter().find_map(time_in_place)
}

fn time_in_place(place: &Value) -> Option<DateTime<Utc>> {
    let times = [&place["resets_at"], &place["reset_at"]];
    let mut times = times.into_iter().filter_map(time_of);
    times.find(|time| *time > Utc::now()).or_else(|| {
        let time = match &place["resets_in_seconds"] {
            Value::Number(time) => time.as_f64(),
            Value::String(time) => time.trim().parse().ok(),
            _ => None,
        };
        after(seconds(time?).filter(|time| !time.is_zero())?)
    })
}

/// A company between Hermes and the model can put a field of the head into the body.
fn copied_field(error: &Value) -> Option<&Value> {
    let mut head = error["metadata"]["headers"].as_object()?.iter();
    let field = head.find(|(name, _)| name.eq_ignore_ascii_case("x-ratelimit-reset"));
    field.map(|(_, value)| value)
}

/// The end of the limit of a Claude plan, and whether the limit is for all models.
fn end_of_plan(head: &HeaderMap) -> Option<(DateTime<Utc>, bool)> {
    let status = field(head, "anthropic-ratelimit-unified-status")?;
    let end = moment(&field(head, "anthropic-ratelimit-unified-reset")?.into())?;
    let limit = field(head, "anthropic-ratelimit-unified-representative-claim");
    let limit = limit.unwrap_or_default().to_lowercase();
    let is_for_all = ["five_hour", "seven_day"].contains(&&*limit);
    status
        .eq_ignore_ascii_case("rejected")
        .then_some((end, is_for_all))
}

/// The end of one of the limits for requests and for tokens.
fn end_for_bucket(head: &HeaderMap) -> Option<DateTime<Utc>> {
    const NAMES: [&str; 4] = [
        "x-ratelimit-reset-requests",
        "x-ratelimit-reset-tokens",
        "anthropic-ratelimit-requests-reset",
        "anthropic-ratelimit-tokens-reset",
    ];
    NAMES.iter().find_map(|name| {
        let value = field(head, name)?;
        match length(&value.to_lowercase()) {
            Some(length) => after(seconds(length).filter(|length| !length.is_zero())?),
            None => moment(&value.into()).filter(|end| *end > Utc::now()),
        }
    })
}

/// The seconds of a length of time such as `6m0s` or `20ms`.
fn length(text: &str) -> Option<f64> {
    static PART: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(\d+(?:\.\d+)?)(ms|h|m|s)"));
    if let Ok(seconds) = text.parse() {
        return Some(seconds);
    }
    let (mut rest, mut length) = (text, 0.0);
    while !rest.is_empty() {
        let (part, [number, unit]) = PART.captures(rest)?.extract();
        length += number.parse::<f64>().ok()? * seconds_of(unit)?;
        rest = &rest[part.len()..];
    }
    Some(length)
}

fn seconds_of(unit: &str) -> Option<f64> {
    Some(match unit {
        "d" | "day" | "days" => 86_400.0,
        "h" | "hr" | "hrs" | "hour" | "hours" => 3600.0,
        "m" | "min" | "mins" | "minute" | "minutes" => 60.0,
        "s" | "sec" | "secs" | "second" | "seconds" => 1.0,
        "ms" | "msec" | "milliseconds" => 0.001,
        _ => return None,
    })
}

/// An account of Anthropic has a limit for five hours and one for seven days. They count only when the account is
/// blocked.
fn end_for_account(head: &HeaderMap) -> Option<DateTime<Utc>> {
    let status = field(head, "anthropic-ratelimit-unified-status")?.to_lowercase();
    let names = [
        "anthropic-ratelimit-unified-5h-reset",
        "anthropic-ratelimit-unified-7d-reset",
    ];
    let ends = names
        .iter()
        .filter_map(|name| moment(&field(head, name)?.into()));
    let end = ends.filter(|end| *end > Utc::now()).min();
    end.filter(|_| ["blocked", "rejected"].contains(&&*status))
}

/// How long a limit goes on, in the words of a server.
pub(super) fn time_in_text(text: &str) -> Option<Duration> {
    const AGAIN: &str = r"(?:resets?|try\s+again|retry|available(?:\s+again)?)\s+";
    type Read = fn(&Captures<'_>, &str) -> Option<Duration>;
    static FORMS: LazyLock<[(Regex, Read); 5]> = LazyLock::new(|| {
        let number: Read = |found, _| {
            let mut numbers = found.iter().skip(1).flatten();
            seconds(numbers.next()?.as_str().parse().ok()?)
        };
        [
            (
                pattern(r#"quotaResetDelay[:\s"]+(\d+(?:\.\d+)?)(ms|s)"#),
                |found, _| {
                    let (_, [number, unit]) = found.extract();
                    seconds(number.parse::<f64>().ok()? * seconds_of(&unit.to_lowercase())?)
                },
            ),
            (
                pattern(r"retry\s+(?:after\s+)?(\d+(?:\.\d+)?)\s*(?:sec|secs|seconds|s\b)"),
                number,
            ),
            (
                pattern(
                    r#"\bresets_in_seconds['"]?\s*[:=]\s*(?:'(\d+(?:\.\d+)?)'|"(\d+(?:\.\d+)?)"|(\d+(?:\.\d+)?))\s*(?:[,}\]]|$)"#,
                ),
                number,
            ),
            (
                pattern(&format!(r"{AGAIN}(?:in|after)\s+")),
                |found, text| sum_of_units(&text[found.get(0)?.end()..]),
            ),
            (
                pattern(&format!(
                    r"{AGAIN}(?:at|on)\s+(?:(\d{{4}}-\d{{2}}-\d{{2}}[t ]\d{{1,2}}:\d{{2}}(?::\d{{2}}(?:\.\d+)?)?(?:z|[+-]\d{{2}}:?\d{{2}})?)|(\d{{1,2}})(?::(\d{{2}}))?\s*(am|pm|a\.m\.|p\.m\.)?(?:\s*\(?(utc|gmt|z)\)?)?)(?:[^\d:]|$)"
                )),
                |found, _| until(found),
            ),
        ]
    });
    FORMS.iter().find_map(|(form, read)| {
        let mut found = form.captures_iter(text);
        found.find_map(|found| read(&found, text))
    })
}

/// Reads units such as `6 days, 4 hours`, with the largest one first.
fn sum_of_units(text: &str) -> Option<Duration> {
    static PART: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"^(\d+(?:\.\d+)?)\s*([a-z]+)(\s*,?\s*)"));
    let (mut rest, mut sum, mut last) = (text, None, f64::INFINITY);
    while let Some(found) = PART.captures(rest) {
        let (part, [number, unit, space]) = found.extract();
        let unit = seconds_of(&unit.to_lowercase()).filter(|unit| *unit < last);
        let Some((unit, number)) = unit.zip(number.parse::<f64>().ok()) else {
            break;
        };
        sum = Some(sum.unwrap_or(0.0) + number * unit);
        // Nothing can stand between the seconds and the milliseconds.
        let length = part.len() - if unit > 1.0 { 0 } else { space.len() };
        (rest, last) = (&rest[length..], unit);
    }
    seconds(sum?)
}

/// The time until a moment such as `15:00 UTC` or `3 PM`. A time without a zone is one of this computer.
fn until(found: &Captures<'_>) -> Option<Duration> {
    let part = |number| found.get(number).map(|part| part.as_str());
    if let Some(time) = part(1) {
        let time = iso_time(&time.to_uppercase())?.on_this_computer()?;
        return Some((time - Utc::now()).to_std().unwrap_or_default());
    }
    let half = part(4).map(str::to_lowercase);
    let hour: u32 = part(2)?.parse().ok()?;
    let hour = match &half {
        None => {
            // A number alone is no time.
            part(3)?;
            hour
        }
        Some(_) if !(1..=12).contains(&hour) => return None,
        Some(half) => hour % 12 + if half.starts_with('p') { 12 } else { 0 },
    };
    let time = NaiveTime::from_hms_opt(hour, part(3).unwrap_or("0").parse().ok()?, 0)?;
    let now = if part(5).is_some() {
        Utc::now().naive_utc()
    } else {
        Local::now().naive_local()
    };
    let then = now.date().and_time(time);
    let then = if then > now {
        then
    } else {
        then + TimeDelta::days(1)
    };
    (then - now).to_std().ok()
}

/// The kind of a refusal with the status 413. The text says what was too large.
pub(super) fn reason_for_size(text: &str) -> Reason {
    const BYTES: &str = r"\b\d+(?:\.\d+)?\s*(?:bytes?|[kmg]i?b)\b|request entity too large|payload too large|request_too_large|request exceeds the maximum size";
    const TOKENS: &str = r"\(tpm\)|\b(?:\d[\d,]*[km]?\s*tokens?|tokens?\s*(?:per minute|/min|limit)|too many tokens|prompt is too long|(?:maximum )?context (?:length|size)|maximum context)\b";
    const REQUESTS: &str = r"rate limit|rate_limit|too many requests|throttled|requests per minute|tokens per minute|requests per day|try again in|please retry after|resource[ _-]?exhausted|rate increased too quickly|throttlingexception|too many concurrent requests|servicequotaexceededexception|throttling";
    static WORDS: LazyLock<[(Regex, Reason); 3]> = LazyLock::new(|| {
        [
            (pattern(BYTES), Reason::PayloadTooLarge),
            (pattern(TOKENS), Reason::ContextOverflow),
            (pattern(REQUESTS), Reason::RateLimit),
        ]
    });
    let mut found = WORDS.iter().filter(|(words, _)| words.is_match(text));
    found
        .next()
        .map_or(Reason::PayloadTooLarge, |(_, reason)| *reason)
}

/// The largest request that the server takes, in bytes, if its text has it.
pub(super) fn largest_request(text: &str) -> Option<usize> {
    const KILOBYTE: f64 = 1024.0;
    static SIZE: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"\b(\d+(?:\.\d+)?)\s*(bytes?|kib|kb|mib|mb|gib|gb)\b"));
    let sizes = SIZE.captures_iter(text).filter_map(|size| {
        let (_, [number, unit]) = size.extract();
        let unit = match unit.to_lowercase().as_bytes()[0] {
            b'b' => 1.0,
            b'k' => KILOBYTE,
            b'm' => KILOBYTE * KILOBYTE,
            _ => KILOBYTE * KILOBYTE * KILOBYTE,
        };
        let size = seconds(number.parse::<f64>().ok()? * unit)?.as_secs();
        usize::try_from(size).ok()
    });
    // Another size is not the one of a request.
    sizes
        .filter(|size| (64 * 1024..=512 * 1024 * 1024).contains(size))
        .min()
}

#[cfg(test)]
mod tests {
    use chrono::Datelike;
    use reqwest::header::{HeaderName, HeaderValue};
    use serde_json::json;

    use super::*;
    use crate::gateway::outages::with_times;

    /// Reads an error with this head and this body.
    fn read(status: StatusCode, head: &[(&str, &str)], body: &str) -> Limit {
        let head = head.iter().map(|(name, value)| {
            let name = HeaderName::from_bytes(name.as_bytes()).unwrap();
            (name, HeaderValue::from_str(value).unwrap())
        });
        let json = read_json(body);
        let words = Words::of_body(&json, body);
        Limit::read(status, &head.collect(), &json, &words)
    }

    fn pause(head: &[(&str, &str)], body: &Value) -> Option<Duration> {
        read(StatusCode::TOO_MANY_REQUESTS, head, &body.to_string()).pause
    }

    /// The answers of Hermes are in `tests/gateway/hermes/limits.json`.
    #[test]
    fn the_words_of_a_server_about_a_limit_are_read_as_in_hermes() {
        let read_file = |text| -> Vec<Value> { serde_json::from_str(text).unwrap() };
        let cases = include_str!("../../tests/gateway/hermes/cases.json");
        let mut cases: Value = serde_json::from_str(cases).unwrap();
        let cases: Vec<Value> = serde_json::from_value(cases["limits"].take()).unwrap();
        let answers = read_file(include_str!("../../tests/gateway/hermes/limits.json"));
        assert_eq!(cases.len(), answers.len());
        let mut wrong = Vec::new();
        for (case, hermes) in cases.iter().zip(&answers) {
            assert_eq!(case["name"], hermes["name"]);
            let status = u16::try_from(case["status"].as_u64().unwrap_or(429)).unwrap();
            let status = StatusCode::from_u16(status).unwrap();
            let fields = case["headers"].as_object().into_iter().flatten();
            let fields = fields.map(|(name, value)| (&**name, with_times(value.as_str().unwrap())));
            let fields: Vec<_> = fields.collect();
            let fields: Vec<_> = fields
                .iter()
                .map(|(name, value)| (*name, &**value))
                .collect();
            let body = case["body"].as_str().unwrap();
            // A clock has no seconds, and the other times have no parts of a second.
            let text = case.to_string();
            let has = |forms: &[&str]| forms.iter().any(|form| text.contains(form));
            let most = if has(&["CLOCK"]) {
                61.0
            } else if has(&["EPOCH", "ISO", "LOCAL", "HTTP"]) {
                1.1
            } else {
                0.01
            };
            let body = with_times(body);
            let before = Utc::now();
            let limit = read(status, &fields, &body);
            // The time for the reading does not count.
            let most = most + (Utc::now() - before).as_seconds_f64();
            let pause = limit.pause.map(|pause| pause.as_secs_f64());
            let until = |end: Option<DateTime<Utc>>| end.map(|end| (end - before).as_seconds_f64());
            let ours = [pause, until(limit.end), until(limit.end_of_use)];
            let is_same = ["pause", "ends_in", "usage_ends_in"].iter().zip(ours);
            let is_same = is_same.map(|(name, ours)| match (hermes[*name].as_f64(), ours) {
                (None, None) => true,
                // A time of 1970 is older at each run.
                (Some(hermes), Some(ours)) if hermes < -1e9 => ours < -1e9,
                (Some(hermes), Some(ours)) => f64::abs(hermes - ours) < most,
                _ => false,
            });
            let words = Words::of_body(&read_json(&body), &body);
            let reason = Reason::new(status, "", &words.all).name();
            let largest = largest_request(&words.error);
            let is_same_kind =
                hermes["reason"] == reason && hermes["largest_request"] == json!(largest);
            if is_same.collect::<Vec<_>>() != [true; 3] || !is_same_kind {
                wrong.push(format!("{hermes} and not {reason} {largest:?} {ours:?}"));
            }
        }
        assert!(
            wrong.is_empty(),
            "{} cases:\n{}",
            wrong.len(),
            wrong.join("\n")
        );
    }

    /// The cases are from `tests/agent/test_retry_utils.py` in Hermes.
    #[test]
    fn a_pause_is_a_number_of_seconds_or_a_date() {
        let seconds = |value: &str| pause_of(value).map(|pause| pause.as_secs_f64());
        assert_eq!(seconds("120"), Some(120.0));
        assert_eq!(seconds(" 4.5 "), Some(4.5));
        assert_eq!(seconds("86400"), Some(86400.0));
        assert_eq!(seconds("1100000000"), Some(1.1e9));
        assert_eq!(pause_of("1e300"), Some(Duration::MAX));
        for nothing in ["0", "-1", "nan", "inf", "soon", ""] {
            assert_eq!(seconds(nothing), None, "{nothing}");
        }
        let pause = seconds(&with_times("HTTP+90")).unwrap();
        assert!((80.0..=91.0).contains(&pause), "{pause}");
        assert_eq!(seconds(&with_times("HTTP-90")), None);
    }

    /// Hermes `test_numeric_value`, `test_429_sdk_unwrap_keeps_sibling_wait_and_header_precedence`,
    /// and `test_invalid_retry_after_does_not_mask_a_usable_outer_wait`.
    #[test]
    fn a_pause_can_be_in_the_body() {
        for (body, milliseconds) in [
            (json!({"retry_after": 1.5}), Some(1500)),
            (json!({"retry_after": "2"}), Some(2000)),
            (json!({"retry_after": 45}), Some(45000)),
            (json!({"retry_after": 3.25}), Some(3250)),
            (
                json!({"error": {"retry_after": "3.25"}, "retry_after": 19}),
                Some(3250),
            ),
            (
                json!({"error": {"retry_after": 86400}, "retry_after": 19}),
                Some(86_400_000),
            ),
            (json!({"retry_after": null}), None),
            (json!({"retry_after": true}), None),
            (json!("retry_after"), None),
            (json!({}), None),
        ] {
            assert_eq!(
                pause(&[], &body),
                milliseconds.map(Duration::from_millis),
                "{body}"
            );
        }
        for (inner, fallback) in [
            (json!({"message": "rate limit exceeded"}), 19),
            (json!("rate limit exceeded"), 19),
            (json!({"retry_after": 7}), 7),
        ] {
            let body = json!({"error": inner, "retry_after": 19});
            for (header, expected) in [
                ("3", 3),
                ("0", fallback),
                ("-1", fallback),
                ("Sun, 06 Nov 1994 08:49:37 GMT", fallback),
                ("NaN", fallback),
                ("inf", fallback),
                ("soon", fallback),
                ("", fallback),
                ("86400", 86400),
            ] {
                let pause = pause(&[("retry-after", header)], &body);
                assert_eq!(
                    pause,
                    Some(Duration::from_secs(expected)),
                    "{header:?}: {body}"
                );
            }
            assert_eq!(
                pause(&[], &body),
                Some(Duration::from_secs(fallback)),
                "{body}"
            );
        }
        for invalid in [
            json!("inf"),
            json!("NaN"),
            json!(0),
            json!(-1),
            json!(null),
            json!(true),
            json!([]),
            json!({}),
            json!(""),
        ] {
            let body = json!({"error": {"retry_after": invalid}, "retry_after": 19});
            assert_eq!(
                pause(&[], &body),
                Some(Duration::from_secs(19)),
                "{invalid}"
            );
            let body = json!({"error": {"retry_after": invalid}});
            assert_eq!(pause(&[], &body), None, "{invalid}");
        }
    }

    /// The times are those of `_parse_absolute_timestamp` in Hermes.
    #[test]
    fn a_time_has_the_iso_forms_of_python() {
        for (text, time) in [
            ("2030-01-02", "2030-01-02T00:00:00"),
            ("2030-W01-3", "2030-01-02T00:00:00"),
            ("2030W013", "2030-01-02T00:00:00"),
            ("2030-01-02T10", "2030-01-02T10:00:00"),
            ("2030-01-02 10:20", "2030-01-02T10:20:00"),
            ("2030-01-02T1020", "2030-01-02T10:20:00"),
            ("2030-01-02x10:20:30", "2030-01-02T10:20:30"),
            ("2030-01-02310:20", "2030-01-02T10:20:00"),
            ("20300102T102030", "2030-01-02T10:20:30"),
            ("2030-01-02T10:20:30,5", "2030-01-02T10:20:30.5"),
            ("2030-01-02T24:00", "2030-01-03T00:00:00"),
            ("2030-W01", "2029-12-31T00:00:00"),
            ("2030W01T10:20", "2029-12-31T10:20:00"),
        ] {
            let time: NaiveDateTime = time.parse().unwrap();
            let time = Local.from_local_datetime(&time).unwrap().to_utc();
            assert_eq!(moment(&text.into()), Some(time), "{text}");
        }
        for (text, time) in [
            ("2030-01-02T10:20:30+02", "2030-01-02T08:20:30Z"),
            ("2030-01-02T10:20:30.5+0230", "2030-01-02T07:50:30.5Z"),
            ("2030-01-02 10:20:30 -02:30", "2030-01-02T12:50:30Z"),
            ("2030-01-02T1020x+02", "2030-01-02T08:20:00Z"),
            (
                "2030-01-02T10:20:30.123456 Z",
                "2030-01-02T10:20:30.123456Z",
            ),
            ("2030-01-02T102030.5-02:30", "2030-01-02T12:50:30.5Z"),
            ("2030-01-02T10:20:30+02:30:10", "2030-01-02T07:50:20Z"),
            ("2030-01-02T10:20:30-023010", "2030-01-02T12:50:40Z"),
            ("2030-01-02T10:20Z", "2030-01-02T10:20:00Z"),
        ] {
            assert_eq!(moment(&text.into()), Some(time.parse().unwrap()), "{text}");
        }
        for text in [
            "2030-1-2",
            "2030-01-02T",
            "2030-01-02Z",
            "2030-01-02T1:20",
            "2030-01-02T10:20:3",
            "2030-01-02T10:2030",
            "2030-01-02T1020:30",
            "2030-01-02T10:20.5",
            "2030-01-02T10:20:30.5 Z",
            "2030-01-02T10:20:30+0230:10",
            "2030-01-02T10:20:30+\u{ff10}\u{ff12}:00",
            "2030-01-02T10:20:30.",
            "2030-01-02T10:20:30z",
            "2030-01-02T24:01",
            "2030-01-02T10:20:30+24:00",
            "2030-02-30",
            "2030-W60",
            "2030-002",
        ] {
            assert_eq!(moment(&text.into()), None, "{text}");
        }
    }

    /// The date cases of `tests/agent/test_retry_utils.py` in Hermes.
    #[test]
    fn dates_in_headers_and_bodies_have_all_forms_of_http() {
        let then = (Utc::now() + TimeDelta::days(370)).with_day(1).unwrap();
        let dates = [
            then.format("%a, %d %b %Y %H:%M:%S GMT").to_string(),
            then.format("%A, %d-%b-%y %H:%M:%S GMT").to_string(),
            then.format("%a %b %e %H:%M:%S %Y").to_string(),
            then.format("%a %b %-d %H:%M:%S %Y").to_string(),
            then.with_timezone(&chrono::FixedOffset::east_opt(7200).unwrap())
                .to_rfc2822(),
        ];
        for date in &dates {
            for pause in [
                pause(&[("retry-after", date)], &json!({})),
                pause(&[], &json!({"error": {"retry_after": date}})),
                pause(&[], &json!({"retry_after": date})),
            ] {
                // The first day of a month in about a year.
                let days = pause.unwrap().as_secs() / 86_400;
                assert!((335..=370).contains(&days), "{date}: {days}");
            }
        }
    }

    /// Hermes `test_parses_declared_limits` and `test_ignores_missing_or_unrelated_numbers` in
    /// `tests/agent/test_413_image_shrink_recovery.py`.
    #[test]
    fn the_smallest_size_in_the_text_is_the_largest_request() {
        const MEGABYTE: usize = 1024 * 1024;
        for (text, size) in [
            (
                "Request in excess of 10MB. That's too big.",
                Some(10 * MEGABYTE),
            ),
            (
                "Payload exceeds maximum size of 20 MiB",
                Some(20 * MEGABYTE),
            ),
            ("Request body larger than 5.5 MB", Some(5_767_168)),
            (
                "Request entity too large: max body size is 4194304 bytes",
                Some(4 * MEGABYTE),
            ),
            (
                "Content length 18900000 bytes exceeds limit of 10485760 bytes",
                Some(10 * MEGABYTE),
            ),
            ("18.5 MB exceeds 10 MB maximum", Some(10 * MEGABYTE)),
            ("Body exceeds 4096 KB cap", Some(4 * MEGABYTE)),
            ("", None),
            ("413 Request Entity Too Large", None),
            ("Error 413: payload too large (request id 123456)", None),
            ("Prompt is 250000 tokens over 200000 token window", None),
            ("chunk size 1 KB invalid", None),
            ("limit 5000 GB invalid", None),
            ("Limit 10 MBs", None),
            ("Limit 100 KiBs or 200000 byte", Some(200_000)),
        ] {
            assert_eq!(largest_request(text), size, "{text}");
        }
    }
}
