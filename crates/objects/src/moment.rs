//! `datetime.datetime`, and its zones.

use std::{
    fmt::Write,
    sync::{Arc, OnceLock},
};

use chrono::{DateTime as Exact, Datelike, NaiveDateTime, TimeDelta, Timelike, Utc};
use ferrmes_base::time::{Moment, clock_text};

use crate::{Object, Val};

/// `datetime.tzinfo`: a zone tells how far its clock is before the one of UTC.
pub trait Zone: Object {
    /// The offset at a time on the clock of the zone. `is_second` is the second of two equal times, when the clock
    /// goes back (`fold`).
    fn offset(&self, clock: NaiveDateTime, is_second: bool) -> TimeDelta;

    /// `tzname()`.
    fn name(&self, clock: NaiveDateTime, is_second: bool) -> String;

    /// `dst()`. `None` means that the zone does not know it.
    fn summer(&self, _clock: NaiveDateTime, _is_second: bool) -> Option<TimeDelta> {
        None
    }

    /// The time on the clock of the zone, and whether it is the second one with this text.
    fn local(&self, utc: NaiveDateTime) -> (NaiveDateTime, bool);
}

/// A `datetime`, with or without a zone.
#[derive(Clone)]
pub struct DateTime {
    pub clock: NaiveDateTime,
    pub zone: Option<Arc<dyn Zone>>,
    /// `fold`.
    pub is_second: bool,
    /// The seconds of a time from the storage of Hermes, with all their digits. A `datetime` has only microseconds, so
    /// `_StoredInstant` keeps them in `_stored_epoch`.
    pub stored: OnceLock<f64>,
}

impl DateTime {
    pub fn new(clock: NaiveDateTime, zone: Option<Arc<dyn Zone>>) -> Self {
        Self {
            clock,
            zone,
            is_second: false,
            stored: OnceLock::new(),
        }
    }

    /// `datetime.fromtimestamp(seconds, UTC)`.
    pub fn utc(seconds: f64) -> Val {
        Val::object(Self::from_seconds(seconds).unwrap_or_default())
    }

    /// The same. `None` is a time that Python cannot hold.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "`as` stops at the largest number, and that one has no time"
    )]
    pub fn from_seconds(seconds: f64) -> Option<Self> {
        // Python rounds the fraction alone, so that a large time loses nothing.
        let (whole, part) = (seconds.floor(), seconds - seconds.floor());
        let micros = (part * 1e6).round_ties_even() as i64;
        let micros = (whole as i64).checked_mul(1_000_000)?.checked_add(micros)?;
        let clock = Exact::<Utc>::from_timestamp_micros(micros)?.naive_utc();
        (1..=9999)
            .contains(&clock.year())
            .then(|| Self::new(clock, Some(Fixed::utc())))
    }

    /// The ISO text of the wire, as `datetime.fromisoformat` reads it.
    pub fn read(text: &str) -> Option<Val> {
        Self::from_iso(text).map(Val::object)
    }

    pub fn from_iso(text: &str) -> Option<Self> {
        let moment = Moment::from_iso(text)?;
        let zone = moment.offset().map(Fixed::of);
        Some(Self::new(moment.clock(), zone))
    }

    /// `value.isoformat()`. `None` means that it is no `datetime`.
    pub fn write(value: &Val) -> Option<String> {
        value.as_object::<Self>().map(|time| time.iso())
    }

    pub fn offset(&self) -> Option<TimeDelta> {
        let zone = self.zone.as_ref()?;
        Some(zone.offset(self.clock, self.is_second))
    }

    pub fn iso(&self) -> String {
        clock_text(self.clock)
            + &self
                .offset()
                .map_or_default(|offset| offset_text(offset, ":"))
    }

    /// The time on the clock of UTC. A time without a zone stays as it is.
    pub fn in_utc(&self) -> NaiveDateTime {
        self.clock - self.offset().unwrap_or_default()
    }
}

impl Default for DateTime {
    /// 1970-01-01 in UTC.
    fn default() -> Self {
        Self::new(NaiveDateTime::default(), Some(Fixed::utc()))
    }
}

/// `+02:00`, and the seconds and the microseconds when there are any.
pub fn offset_text(offset: TimeDelta, colon: &str) -> String {
    let sign = if offset < TimeDelta::zero() { '-' } else { '+' };
    let offset = offset.abs();
    let (seconds, micros) = (offset.num_seconds(), offset.subsec_micros());
    let mut text = format!("{sign}{:02}{colon}{:02}", seconds / 3600, seconds / 60 % 60);
    // To write into a `String` cannot fail.
    if seconds % 60 != 0 || micros != 0 {
        write!(text, "{colon}{:02}", seconds % 60).ok();
    }
    if micros != 0 {
        write!(text, ".{micros:06}").ok();
    }
    text
}

/// `repr(timedelta)`.
pub fn delta_repr(delta: TimeDelta) -> String {
    let (days, seconds, micros) = delta_parts(delta);
    let parts = [
        ("days", days),
        ("seconds", seconds),
        ("microseconds", micros),
    ];
    let parts = parts.iter().filter(|(_, count)| *count != 0);
    let parts: Vec<_> = parts
        .map(|(name, count)| format!("{name}={count}"))
        .collect();
    let parts = if parts.is_empty() {
        "0".to_owned()
    } else {
        parts.join(", ")
    };
    format!("datetime.timedelta({parts})")
}

/// The days, the seconds and the microseconds of a `timedelta`. Only the days can be below zero.
pub fn delta_parts(delta: TimeDelta) -> (i64, i64, i64) {
    const DAY: i64 = 86_400;
    let (mut seconds, mut micros) = (delta.num_seconds(), i64::from(delta.subsec_micros()));
    if micros < 0 {
        seconds -= 1;
        micros += 1_000_000;
    }
    (seconds.div_euclid(DAY), seconds.rem_euclid(DAY), micros)
}

impl Object for DateTime {
    fn class(&self) -> &'static str {
        "datetime:datetime"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "year" => self.clock.year().into(),
            "month" => self.clock.month().into(),
            "day" => self.clock.day().into(),
            "hour" => self.clock.hour().into(),
            "minute" => self.clock.minute().into(),
            "second" => self.clock.second().into(),
            "microsecond" => (self.clock.nanosecond() / 1000).into(),
            "fold" => i32::from(self.is_second).into(),
            "tzinfo" => match &self.zone {
                Some(zone) => Val::Object(Arc::clone(zone) as _),
                None => Val::None,
            },
            "_stored_epoch" => (*self.stored.get()?).into(),
            _ => return None,
        })
    }

    fn set(&self, name: &str, value: Val) -> bool {
        name == "_stored_epoch"
            && value
                .number()
                .is_some_and(|seconds| self.stored.set(seconds).is_ok())
    }

    fn text(&self) -> Option<String> {
        Some(self.iso().replacen('T', " ", 1))
    }

    fn repr(&self) -> Option<String> {
        let clock = self.clock;
        let mut parts = vec![
            clock.year().to_string(),
            clock.month().to_string(),
            clock.day().to_string(),
            clock.hour().to_string(),
            clock.minute().to_string(),
        ];
        let micros = clock.nanosecond() / 1000;
        if clock.second() != 0 || micros != 0 {
            parts.push(clock.second().to_string());
        }
        if micros != 0 {
            parts.push(micros.to_string());
        }
        if self.is_second {
            parts.push("fold=1".to_owned());
        }
        if let Some(zone) = &self.zone {
            parts.push(format!("tzinfo={}", zone.repr().unwrap_or_default()));
        }
        let name = self
            .stored
            .get()
            .map_or("datetime.datetime", |_| "_StoredInstant");
        Some(format!("{name}({})", parts.join(", ")))
    }

    /// Two times with a zone are equal when they are the same moment. A time without a zone is never equal to one with
    /// a zone.
    fn key(&self) -> Option<Val> {
        let micros = self.in_utc().and_utc().timestamp_micros();
        let has_zone = self.zone.is_some();
        Some(Val::tuple([
            "datetime:datetime".into(),
            has_zone.into(),
            micros.into(),
        ]))
    }
}

/// `datetime.timezone`: a zone that is always the same time before UTC.
pub struct Fixed {
    pub offset: TimeDelta,
    pub name: Option<String>,
}

impl Fixed {
    /// `datetime.UTC`.
    pub fn utc() -> Arc<dyn Zone> {
        Self::of(TimeDelta::zero())
    }

    pub fn of(offset: TimeDelta) -> Arc<dyn Zone> {
        Arc::new(Self { offset, name: None })
    }
}

impl Zone for Fixed {
    fn offset(&self, _: NaiveDateTime, _: bool) -> TimeDelta {
        self.offset
    }

    fn name(&self, _: NaiveDateTime, _: bool) -> String {
        self.text().unwrap_or_default()
    }

    fn local(&self, utc: NaiveDateTime) -> (NaiveDateTime, bool) {
        (utc + self.offset, false)
    }
}

impl Object for Fixed {
    fn class(&self) -> &'static str {
        "datetime:timezone"
    }

    fn text(&self) -> Option<String> {
        Some(match &self.name {
            Some(name) => name.clone(),
            None if self.offset.is_zero() => "UTC".to_owned(),
            None => format!("UTC{}", offset_text(self.offset, ":")),
        })
    }

    fn repr(&self) -> Option<String> {
        if self.offset.is_zero() && self.name.is_none() {
            return Some("datetime.timezone.utc".to_owned());
        }
        let name = self.name.as_deref().map(Val::from);
        let name = name.map_or_default(|name| format!(", {}", name.repr()));
        Some(format!(
            "datetime.timezone({}{name})",
            delta_repr(self.offset)
        ))
    }

    fn key(&self) -> Option<Val> {
        let micros = self.offset.num_microseconds();
        Some(Val::tuple(["datetime:timezone".into(), micros.into()]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The results come from `datetime` of Python 3.14.
    #[test]
    fn a_time_goes_over_the_wire_as_in_python() {
        for text in [
            "2026-01-02T03:04:05+00:00",
            "2026-01-02T03:04:05.000006",
            "2026-01-02T00:00:00-05:30",
        ] {
            let time = DateTime::read(text).unwrap();
            assert_eq!(DateTime::write(&time).unwrap(), text);
        }
        let time = DateTime::utc(1_700_000_000.123_456);
        assert_eq!(
            time.repr(),
            "datetime.datetime(2023, 11, 14, 22, 13, 20, 123456, tzinfo=datetime.timezone.utc)"
        );
        assert_eq!(time.to_text(), "2023-11-14 22:13:20.123456+00:00");
        assert_eq!(
            DateTime::write(&DateTime::utc(-0.5)).unwrap(),
            "1969-12-31T23:59:59.500000+00:00"
        );
    }

    #[test]
    fn the_same_moment_in_two_zones_is_equal() {
        let read = |text| DateTime::read(text).unwrap();
        let time = read("2026-01-02T03:00:00+01:00");
        assert!(time.is_equal(&read("2026-01-02T02:00:00Z")));
        assert!(!time.is_equal(&read("2026-01-02T03:00:00")));
        assert!(
            time.repr()
                .ends_with("tzinfo=datetime.timezone(datetime.timedelta(seconds=3600)))")
        );
    }
}
