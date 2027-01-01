//! The time that stands before each message of a person, if `gateway.message_timestamps` is on.
//!
//! `state.db` keeps the text without it. Ported from `gateway/message_timestamps.py` of Hermes Agent v1.0.8 (MIT, see
//! test-kit/HERMES-LICENSE).

use std::sync::LazyLock;

use chrono::{Datelike as _, NaiveDateTime, Timelike as _};
use ferrmes_types::Timestamp;
use jiff::{civil, tz::TimeZone};
use regex::Regex;
use serde_json::Value;

use super::{
    is_python_truthy,
    limits::{IsoTime, iso_time},
};

/// What stands before a text with an image. The model has no other place to read about the image.
const IMAGE_NOTE: &str = "[The user sent an image";

#[expect(clippy::unwrap_used, reason = "a constant pattern that a test runs")]
static MARK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\[(?:[A-Z][a-z]{2} (\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2})(?: [A-Za-z0-9_+\-/:]+)?|(\d{4}-\d{2}-\d{2}T[^\]]+))\][\s\x1c-\x1f]*").unwrap()
});

/// Puts the times before messages, in the time zone of the person.
#[derive(Clone, Debug)]
pub(super) struct Clock(TimeZone);

impl Clock {
    /// `None`: the messages come without a time (`_message_timestamps_enabled` in `gateway/run.py`).
    pub(super) fn of(settings: &Value, zone: impl FnOnce() -> TimeZone) -> Option<Self> {
        let setting = &settings["gateway"]["message_timestamps"];
        let is_on = if setting.is_object() {
            &setting["enabled"]
        } else {
            setting
        };
        is_python_truthy(is_on).then(|| Self(zone()))
    }

    /// The text with one time before it. A time that the text already has counts more than `sent_at`.
    pub(super) fn stamp(&self, text: &str, sent_at: Option<Timestamp>) -> String {
        let (text, own) = self.split(text);
        let time = own.or(sent_at).and_then(|time| self.mark(time));
        match time {
            Some(mark) if text.is_empty() => mark,
            Some(mark) => format!("{mark} {text}"),
            None => text.to_owned(),
        }
    }

    /// The text for the model of a message that `state.db` has as `stored`. `api` is what the model got at that time, and it
    /// stays when the same time stands before it (`_build_gateway_agent_history` in `gateway/run.py`).
    pub(super) fn stamp_saved(
        &self,
        stored: &str,
        api: Option<&str>,
        sent_at: Option<Timestamp>,
    ) -> Stamped {
        let text = self.stamp(stored, sent_at);
        let mark = text.strip_suffix(stored).unwrap_or(&text);
        let has_mark = |api: &str| {
            let rest = api.strip_prefix(&*text);
            rest.is_some_and(|rest| rest.is_empty() || rest.starts_with("\n\n"))
                || mark != text && api.contains(mark)
        };
        let api = api.and_then(|api| {
            if text == stored || has_mark(api) {
                Some(api.to_owned())
            } else {
                let has_image = api.contains(IMAGE_NOTE);
                has_image.then(|| self.stamp(without_times(api), sent_at))
            }
        });
        Stamped { text, api }
    }

    fn mark(&self, time: Timestamp) -> Option<String> {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a number that does not fit becomes the largest one, and no date has it"
        )]
        let microseconds = (time.as_secs_f64() * 1e6).round_ties_even() as i64;
        let time = jiff::Timestamp::from_microsecond(microseconds).ok()?;
        let time = time.to_zoned_datetime(self.0.clone());
        Some(time.strftime("[%a %Y-%m-%d %H:%M:%S %Z]").to_string())
    }

    /// The text without the times before it, and the time that stands next to the text.
    fn split<'t>(&self, mut text: &'t str) -> (&'t str, Option<Timestamp>) {
        let mut time = None;
        while let Some(found) = MARK.captures(text) {
            let of_person = found.get(1).and_then(|time| {
                NaiveDateTime::parse_from_str(time.as_str(), "%Y-%m-%d %H:%M:%S").ok()
            });
            let of_person = of_person.map(IsoTime::Local);
            let known = of_person.or_else(|| iso_time(found.get(2)?.as_str()));
            time = known.and_then(|known| self.moment(&known)).or(time);
            text = &text[found.get(0).map_or(text.len(), |mark| mark.end())..];
        }
        (text, time)
    }

    fn moment(&self, time: &IsoTime) -> Option<Timestamp> {
        match time {
            #[expect(clippy::cast_precision_loss, reason = "Python has the same number")]
            IsoTime::Exact(time) => Some(Timestamp::from_secs_f64(
                time.timestamp_micros() as f64 / 1e6,
            )),
            IsoTime::Local(time) => {
                let part = |number: u32| i8::try_from(number).ok();
                let time = civil::DateTime::new(
                    i16::try_from(time.year()).ok()?,
                    part(time.month())?,
                    part(time.day())?,
                    part(time.hour())?,
                    part(time.minute())?,
                    part(time.second())?,
                    i32::try_from(time.nanosecond()).ok()?,
                );
                let time = time
                    .ok()?
                    .to_zoned_datetime(self.0.clone())
                    .ok()?
                    .timestamp();
                #[expect(clippy::cast_precision_loss, reason = "Python has the same number")]
                Some(Timestamp::from_secs_f64(time.as_microsecond() as f64 / 1e6))
            }
        }
    }
}

/// A saved message with its time.
pub(super) struct Stamped {
    pub(super) text: String,
    pub(super) api: Option<String>,
}

/// The text without the times that stand before it (`strip_leading_message_timestamps`). Hermes takes them for its own
/// marks.
pub(super) fn without_times(mut text: &str) -> &str {
    while let Some(mark) = MARK.find(text) {
        text = &text[mark.end()..];
    }
    text
}
