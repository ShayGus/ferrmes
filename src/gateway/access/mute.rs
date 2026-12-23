//! The chats that a person made quiet with `/mute`. It is `gateway/chat_mute.py` of Hermes.
//!
//! The file `.chat_mutes.json` has the times of each chat: when it became quiet, and when that ends. A message counts
//! by the time of its arrival. A broken file never makes a chat quiet.

use std::{io, path::PathBuf};

use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::gateway::{
    files::{read_object, write_json},
    rules::{
        Answer, Call, HermesError, Rule,
        values::{HermesPath, Object, Record, Tuple},
    },
};

/// Text that waits can arrive some seconds after the end of a quiet time.
const KEEP_AFTER_END: f64 = 600.0;

pub(super) const RULES: &[Rule] = &[
    Rule::plain("gateway.chat_mute:is_muted", FILE_AND_TIME, |call| {
        let (key, at): (String, _) = (call.get("key")?, when(call)?);
        Some(Mutes::read(call)?.is_quiet(&key, at).into())
    }),
    Rule::plain("gateway.chat_mute:any_mutes", FILE_AND_TIME, |call| {
        Some((!Mutes::read(call)?.chats.is_empty()).into())
    }),
    Rule::flow("gateway.chat_mute:event_muted", FILE_AND_TIME, |call| {
        Box::pin(async move { drops_message(&call).await })
    }),
    Rule::plain("gateway.chat_mute:set_chat_mute", FILE_AND_TIME, |call| {
        let (key, at): (String, _) = (call.get("key")?, when(call)?);
        let end = call
            .get::<Option<f64>>("duration_seconds")?
            .map(|length| at + length);
        let begin = Mutes::read(call)?.begin(&key, at, end);
        let entry = begin.map(|begin| json!({"muted_at": begin, "expires_at": end}));
        Some(Answer::result(entry.map_err(|error| error_of(&error))))
    }),
    Rule::plain("gateway.chat_mute:clear_chat_mute", FILE_AND_TIME, |call| {
        let key: String = call.get("key")?;
        let was_quiet = Mutes::read(call)?.end(&key, when(call)?);
        Some(Answer::result(was_quiet.map_err(|error| error_of(&error))))
    }),
    Rule::plain("gateway.chat_mute:parse_mute_duration", &[], |call| {
        let text: Option<String> = call.get("arg")?;
        let (is_known, seconds) = match length(&text.unwrap_or_default()) {
            Some(Length::Seconds(seconds)) => (true, Some(seconds)),
            Some(Length::NoEnd) => (true, None),
            None => (false, None),
        };
        Answer::of(&Tuple {
            items: (is_known, seconds),
        })
    }),
    Rule::plain("gateway.chat_mute:format_remaining", &[TIME], |call| {
        let entry: Map<String, Value> = call.get("entry")?;
        let now = match call.get("now")? {
            Some(now) => now,
            None => call.need(TIME)?,
        };
        Some(remaining(&entry, now).into())
    }),
];

const HOME: &str = ":get_process_hermes_home()";
const TIME: &str = "time:time()";
const FILE_AND_TIME: &[&str] = &[HOME, TIME];

/// The time that the call names, or else the time now.
fn when(call: &Call) -> Option<f64> {
    call.get::<Option<f64>>("at")?.or_else(|| call.need(TIME))
}

fn error_of(error: &io::Error) -> HermesError {
    HermesError::new("builtins:OSError", error.to_string())
}

/// Whether the gateway does nothing with this message. A command always works.
async fn drops_message(call: &Call) -> Option<Answer> {
    #[derive(Deserialize)]
    struct Message {
        internal: bool,
        #[serde(rename = "_mute_exempt")]
        is_accepted: bool,
        #[serde(rename = "_received_at")]
        came_at: f64,
    }
    let Record::<Message> { fields, .. } = call.get("event")?;
    let key: String = call.get("key")?;
    if fields.internal || fields.is_accepted {
        return Some(false.into());
    }
    let event = Object::argument("event");
    let command = call.python::<Option<String>>(&event, "get_command", json!([]), json!({}));
    let command = match command.await {
        Ok(command) => command,
        Err(error) => return Some(Answer::raises(error)),
    };
    let is_command = command.is_some_and(|command| !command.is_empty());
    let drops = !is_command && Mutes::read(call)?.is_quiet(&key, fields.came_at);
    if drops {
        tracing::debug!("a message for a quiet chat is dropped");
    }
    Some(drops.into())
}

struct Mutes {
    file: PathBuf,
    chats: Map<String, Value>,
}

impl Mutes {
    /// It is `gateway.chat_mute:_store_path` of Hermes and `gateway.chat_mute:_load_store` of Hermes.
    fn read(call: &Call) -> Option<Self> {
        let HermesPath { path } = call.need(HOME)?;
        let file = path.join(".chat_mutes.json");
        let mut chats = read_object(&file).unwrap_or_default();
        chats.retain(|_, chat| chat.is_object());
        Some(Self { file, chats })
    }

    fn times(&self, key: &str) -> Vec<Time> {
        self.chats.get(key).map_or_else(Vec::new, times)
    }

    fn is_quiet(&self, key: &str, at: f64) -> bool {
        self.times(key).iter().any(|time| time.has(at))
    }

    /// Makes a chat quiet, or gives a quiet chat a new end. Returns when it became quiet.
    fn begin(self, key: &str, at: f64, end: Option<f64>) -> io::Result<f64> {
        let mut times = self.times(key);
        let begin = if let Some(time) = times.iter_mut().find(|time| time.has(at)) {
            time.end = end.into();
            time.begin
        } else {
            times.push(Time {
                begin: at,
                end: end.into(),
            });
            at
        };
        self.write(key, &times, at)?;
        Ok(begin)
    }

    /// Ends the quiet time. Returns `false` if the chat was not quiet.
    fn end(self, key: &str, at: f64) -> io::Result<bool> {
        let mut times = self.times(key);
        let Some(time) = times.iter_mut().find(|time| time.has(at)) else {
            return Ok(false);
        };
        time.end = at.into();
        self.write(key, &times, at)?;
        Ok(true)
    }

    /// It is `gateway.chat_mute:_write` of Hermes.
    fn write(mut self, key: &str, new: &[Time], now: f64) -> io::Result<()> {
        self.chats.insert(key.to_owned(), entry(new));
        let mut chats = Map::new();
        for (key, chat) in &self.chats {
            let mut kept = times(chat);
            kept.retain(|time| time.end() > now - KEEP_AFTER_END);
            if !kept.is_empty() {
                chats.insert(key.clone(), entry(&kept));
            }
        }
        write_json(&self.file, &chats)
    }
}

/// A quiet time of a chat. The end is a number, or `null` for no end.
struct Time {
    begin: f64,
    end: Value,
}

impl Time {
    /// An end that is no number is no end: the person wanted a quiet chat.
    /// It is `gateway.chat_mute:_end` of Hermes.
    fn end(&self) -> f64 {
        match &self.end {
            Value::String(text) => text.trim().parse().ok(),
            end => number(end),
        }
        .unwrap_or(f64::INFINITY)
    }

    /// It is `gateway.chat_mute:_live` of Hermes.
    fn has(&self, at: f64) -> bool {
        self.begin <= at && at < self.end()
    }
}

/// The number that Python sees. There, `true` is 1.
fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_bool().map(|value| f64::from(u8::from(value))))
}

/// The times of a chat, without the ones that are broken.
/// It is `gateway.chat_mute:_intervals` of Hermes.
fn times(chat: &Value) -> Vec<Time> {
    let rows = chat["intervals"].as_array().into_iter().flatten();
    rows.filter_map(|row| match row.as_array()?.as_slice() {
        [begin, end] => Some(Time {
            begin: number(begin)?,
            end: end.clone(),
        }),
        _ => None,
    })
    .collect()
}

fn entry(times: &[Time]) -> Value {
    let rows: Vec<_> = times
        .iter()
        .map(|time| json!([time.begin, time.end]))
        .collect();
    json!({"intervals": rows})
}

enum Length {
    Seconds(f64),
    NoEnd,
}

/// The length of time in the text after `/mute`. `None` is a text that is no length of time.
fn length(text: &str) -> Option<Length> {
    let text = text.trim().to_lowercase();
    if text.is_empty() || text == "on" {
        return Some(Length::NoEnd);
    }
    let unit = text.trim_start_matches(|letter: char| letter.is_numeric());
    let count: f64 = text[..text.len() - unit.len()].parse().ok()?;
    let seconds = match unit.trim_start() {
        "" | "m" | "min" | "mins" | "minute" | "minutes" => 60.0,
        "h" | "hr" | "hrs" | "hour" | "hours" => 3600.0,
        "d" | "day" | "days" => 86400.0,
        _ => return None,
    };
    (count > 0.0).then_some(Length::Seconds(count * seconds))
}

/// How long the chat stays quiet, for example `1h 59m`. It is empty without an end.
fn remaining(entry: &Map<String, Value>, now: f64) -> String {
    let end = match entry.get("expires_at") {
        Some(Value::String(text)) => text.trim().parse().ok(),
        Some(end) => number(end),
        None => None,
    };
    let Some(end) = end else {
        return String::new();
    };
    let seconds = (end - now).ceil().max(0.0);
    let [days, hours, minutes] = [86400.0, 3600.0, 60.0].map(|unit| (seconds / unit).floor());
    if days > 0.0 {
        format!("{days}d {}h", hours % 24.0)
    } else if hours > 0.0 {
        format!("{hours}h {}m", minutes % 60.0)
    } else {
        format!("{}m", minutes.max(1.0))
    }
}
