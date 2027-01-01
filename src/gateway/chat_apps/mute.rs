//! `/mute`: a chat in which the bot stays silent.
//!
//! Ported from `gateway/chat_mute.py` of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use ferrmes_channels::{SessionSource, publish_private};
use serde_json::{Map, Value, json};

const FILE: &str = ".chat_mutes.json";
/// An ended mute still counts this long for a message that waited for its other parts.
const KEPT: f64 = 600.0;

/// From when to when a chat is silent, in seconds since 1970. The end is a JSON value, because a damaged one means
/// "until somebody ends it".
#[derive(Clone, Debug, PartialEq)]
struct Interval {
    start: f64,
    end: Value,
}

impl Interval {
    fn end(&self) -> f64 {
        let end = match &self.end {
            Value::Number(number) => number.as_f64(),
            Value::String(text) => text.trim().parse().ok(),
            Value::Bool(is_one) => Some(f64::from(u8::from(*is_one))),
            _ => None,
        };
        end.unwrap_or(f64::INFINITY)
    }

    fn has(&self, at: f64) -> bool {
        self.start <= at && at < self.end()
    }
}

/// The name of a chat in the file.
pub(super) fn key(source: &SessionSource) -> String {
    format!("{}:{}", source.platform.as_str(), source.chat_id)
}

/// The mutes of all chats of a profile. Each call reads the file. A file that nobody can read mutes nobody.
pub(super) struct Mutes(PathBuf);

impl Mutes {
    pub(super) fn of(home: &Path) -> Self {
        Self(home.join(FILE))
    }

    fn all(&self) -> Map<String, Value> {
        let text = fs::read_to_string(&self.0).unwrap_or_default();
        match serde_json::from_str(&text) {
            Ok(Value::Object(chats)) => chats,
            _ => Map::new(),
        }
    }

    pub(super) fn is_muted(&self, chat: &str, at: f64) -> bool {
        intervals(self.all().get(chat))
            .iter()
            .any(|interval| interval.has(at))
    }

    /// Mutes the chat for some seconds, or until somebody ends it.
    pub(super) fn mute(&self, chat: &str, at: f64, seconds: Option<f64>) -> io::Result<()> {
        let end = seconds.map_or(Value::Null, |seconds| (at + seconds).into());
        let mut chats = self.all();
        let mut own = intervals(chats.get(chat));
        match own.iter_mut().find(|interval| interval.has(at)) {
            // A message of the time before this command stays muted.
            Some(live) => live.end = end,
            None => own.push(Interval { start: at, end }),
        }
        self.write(&mut chats, chat, &own, at)
    }

    /// Ends the mute. Returns false if there was none.
    pub(super) fn unmute(&self, chat: &str, at: f64) -> io::Result<bool> {
        let mut chats = self.all();
        let mut own = intervals(chats.get(chat));
        let Some(live) = own.iter_mut().find(|interval| interval.has(at)) else {
            return Ok(false);
        };
        live.end = at.into();
        self.write(&mut chats, chat, &own, at)?;
        Ok(true)
    }

    fn write(
        &self,
        chats: &mut Map<String, Value>,
        chat: &str,
        own: &[Interval],
        now: f64,
    ) -> io::Result<()> {
        chats.insert(chat.to_owned(), entry(own));
        let kept: Map<_, _> = chats
            .iter()
            .filter_map(|(chat, value)| {
                let mut kept = intervals(Some(value));
                kept.retain(|interval| interval.end() > now - KEPT);
                (!kept.is_empty()).then(|| (chat.clone(), entry(&kept)))
            })
            .collect();
        publish_private(&self.0, format!("{:#}", Value::Object(kept)).as_bytes())
    }
}

fn entry(intervals: &[Interval]) -> Value {
    let rows: Vec<_> = intervals
        .iter()
        .map(|interval| json!([interval.start, interval.end]))
        .collect();
    json!({ "intervals": rows })
}

fn intervals(entry: Option<&Value>) -> Vec<Interval> {
    let rows = entry
        .and_then(|entry| entry.get("intervals"))
        .and_then(Value::as_array);
    let read = |row: &Value| match row.as_array().map(Vec::as_slice) {
        Some([start, end]) => Some(Interval {
            start: start.as_f64()?,
            end: end.clone(),
        }),
        _ => None,
    };
    rows.into_iter().flatten().filter_map(read).collect()
}

/// How long `/mute` asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Span {
    Open,
    Seconds(f64),
}

/// `None`: the words are no time.
pub(super) fn span(words: &str) -> Option<Span> {
    let words = words.trim().to_lowercase();
    if ["", "on"].contains(&&*words) {
        return Some(Span::Open);
    }
    let unit_at = words
        .find(|sign: char| !sign.is_ascii_digit())
        .unwrap_or(words.len());
    let (count, unit) = words.split_at(unit_at);
    let seconds = match unit.trim_start() {
        "" | "m" | "min" | "mins" | "minute" | "minutes" => 60.0,
        "h" | "hr" | "hrs" | "hour" | "hours" => 3600.0,
        "d" | "day" | "days" => 86_400.0,
        _ => return None,
    };
    let count: f64 = count.parse().ok()?;
    (count > 0.0).then_some(Span::Seconds(count * seconds))
}

/// `format_remaining`: a new mute of two hours reads `2h 0m`.
pub(super) fn shown(seconds: f64) -> String {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a number below zero becomes 0, and one that is too large the largest"
    )]
    let left = seconds.ceil() as u64;
    match left {
        86_400.. => format!("{}d {}h", left / 86_400, left % 86_400 / 3600),
        3600.. => format!("{}h {}m", left / 3600, left % 3600 / 60),
        _ => format!("{}m", (left / 60).max(1)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHAT: &str = "telegram:-1001234567890";

    fn mutes() -> (tempfile::TempDir, Mutes) {
        let folder = tempfile::tempdir().unwrap();
        let mutes = Mutes::of(folder.path());
        (folder, mutes)
    }

    /// `tests/gateway/test_chat_mute.py` of Hermes has these cases.
    #[test]
    fn a_message_counts_by_the_time_when_it_came() {
        let (_folder, mutes) = mutes();
        mutes.mute(CHAT, 100.0, None).unwrap();
        assert!(!mutes.is_muted(CHAT, 99.0));
        assert!(mutes.is_muted(CHAT, 100.0));
        assert!(!mutes.is_muted("telegram:42", 100.0));
        assert!(mutes.unmute(CHAT, 200.0).unwrap());
        assert!(mutes.is_muted(CHAT, 199.0));
        assert!(!mutes.is_muted(CHAT, 200.0));
        assert!(!mutes.unmute(CHAT, 201.0).unwrap());
    }

    #[test]
    fn a_new_time_keeps_the_start_of_the_mute() {
        let (_folder, mutes) = mutes();
        mutes.mute(CHAT, 100.0, None).unwrap();
        mutes.mute(CHAT, 150.0, Some(60.0)).unwrap();
        assert!(mutes.is_muted(CHAT, 120.0));
        assert!(!mutes.is_muted(CHAT, 210.0));
    }

    #[test]
    fn an_old_mute_leaves_the_file_and_a_damaged_file_mutes_nobody() {
        let (folder, mutes) = mutes();
        mutes.mute(CHAT, 100.0, Some(60.0)).unwrap();
        mutes.mute("telegram:42", 1000.0, None).unwrap();
        assert_eq!(mutes.all().keys().collect::<Vec<_>>(), ["telegram:42"]);
        fs::write(folder.path().join(FILE), "{").unwrap();
        assert!(!mutes.is_muted("telegram:42", 2000.0));
        let odd = r#"{"telegram:42": {"intervals": [["x", null], [5], [100, "soon"]]}}"#;
        fs::write(folder.path().join(FILE), odd).unwrap();
        assert!(!mutes.is_muted("telegram:42", 99.0));
        assert!(mutes.is_muted("telegram:42", 2000.0));
    }

    #[test]
    fn the_words_of_a_time() {
        let minutes = |count: f64| Some(Span::Seconds(count * 60.0));
        for (words, wanted) in [
            ("", Some(Span::Open)),
            (" ON ", Some(Span::Open)),
            ("30", minutes(30.0)),
            ("30m", minutes(30.0)),
            ("2 hours", minutes(120.0)),
            ("1d", minutes(1440.0)),
            ("0", None),
            ("-5", None),
            ("1w", None),
            ("soon", None),
        ] {
            assert_eq!(span(words), wanted, "{words}");
        }
        assert_eq!(shown(1800.0), "30m");
        assert_eq!(shown(7199.2), "2h 0m");
        assert_eq!(shown(90_000.0), "1d 1h");
        assert_eq!(shown(5.0), "1m");
    }
}
