//! Times as Python reads and writes them.

use std::{fmt::Write, fs::Metadata, os::unix::fs::MetadataExt};

use chrono::{
    DateTime, Datelike, Days, NaiveDate, NaiveDateTime, TimeDelta, Timelike, Utc, Weekday,
};

/// A `datetime`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment {
    /// The time on the clock of its zone.
    clock: NaiveDateTime,
    /// How far that clock is before the one of UTC. `None` is a time without a zone.
    offset: Option<TimeDelta>,
}

impl Moment {
    /// `datetime.fromisoformat(text)`. `None` is a text that Python refuses.
    pub fn from_iso(text: &str) -> Option<Self> {
        let (date, rest) = text.split_at_checked(length_of_date(text.as_bytes())?)?;
        let date = date_of(date)?;
        let mut letters = rest.chars();
        if letters.next().is_none() {
            let clock = date.and_time(chrono::NaiveTime::MIN);
            return Some(Self {
                clock,
                offset: None,
            });
        }
        let time = letters.as_str();
        let zone = time.find(['+', '-', 'Z']);
        let (time, zone) = time.split_at(zone.unwrap_or(time.len()));
        let offset = match zone.split_at_checked(1) {
            None => None,
            Some(("Z", "")) => Some(TimeDelta::zero()),
            Some(("Z", _)) => return None,
            Some((sign, zone)) => {
                let offset = Clock::from_iso(zone)?.since_midnight();
                let is_a_day = offset >= TimeDelta::days(1);
                let offset = if sign == "-" { -offset } else { offset };
                if is_a_day {
                    return None;
                }
                Some(offset)
            }
        };
        let time = Clock::from_iso(time)?;
        let (date, hour) = match time.hour {
            24 if time.since_midnight() == TimeDelta::days(1) => {
                (date.checked_add_days(Days::new(1))?, 0)
            }
            hour => (date, hour),
        };
        let clock = date.and_hms_micro_opt(hour, time.minute, time.second, time.micros)?;
        Some(Self { clock, offset })
    }

    /// The time on the clock of its zone.
    pub const fn clock(self) -> NaiveDateTime {
        self.clock
    }

    /// How far that clock is before the one of UTC. `None` is a time without a zone.
    pub const fn offset(self) -> Option<TimeDelta> {
        self.offset
    }

    pub fn has_zone(self) -> bool {
        self.offset.is_some()
    }

    /// The same moment, with the clock of UTC. A time without a zone is one of UTC.
    pub fn utc(self) -> DateTime<Utc> {
        (self.clock - self.offset.unwrap_or_default()).and_utc()
    }

    /// `(time if time.tzinfo else time.replace(tzinfo=UTC)).isoformat()`.
    pub fn iso_with_zone(self) -> String {
        let offset = self.offset.unwrap_or_default();
        let sign = if offset < TimeDelta::zero() { '-' } else { '+' };
        let offset = offset.abs();
        let (seconds, micros) = (offset.num_seconds(), offset.subsec_nanos() / 1000);
        let mut text = clock_text(self.clock);
        // To write into a `String` cannot fail.
        write!(text, "{sign}{:02}:{:02}", seconds / 3600, seconds / 60 % 60).ok();
        if seconds % 60 != 0 || micros != 0 {
            write!(text, ":{:02}", seconds % 60).ok();
        }
        if micros != 0 {
            write!(text, ".{micros:06}").ok();
        }
        text
    }
}

/// `datetime.now(UTC).isoformat()`. One place of it is `gateway.lifecycle_ledger:_now_iso` of Hermes.
pub fn now() -> String {
    iso(Utc::now())
}

/// `time.isoformat()` for a time in UTC.
pub fn iso(time: DateTime<Utc>) -> String {
    clock_text(time.naive_utc()) + "+00:00"
}

pub fn clock_text(clock: NaiveDateTime) -> String {
    let format = if clock.nanosecond() / 1000 == 0 {
        "%Y-%m-%dT%H:%M:%S"
    } else {
        "%Y-%m-%dT%H:%M:%S%.6f"
    };
    clock.format(format).to_string()
}

/// `time.time()`.
pub fn seconds() -> f64 {
    seconds_of(Utc::now())
}

/// `time.timestamp()`.
#[expect(
    clippy::cast_precision_loss,
    reason = "a time of today in microseconds fits into 53 bits"
)]
pub fn seconds_of(time: DateTime<Utc>) -> f64 {
    time.timestamp_micros() as f64 / 1e6
}

/// `st_mtime`: when a file changed last. It has nanoseconds, so it can differ from a time in microseconds.
#[expect(
    clippy::cast_precision_loss,
    reason = "`st_mtime` of Python is a float too"
)]
pub fn changed_at(file: &Metadata) -> f64 {
    let (seconds, parts) = (file.mtime() as f64, file.mtime_nsec() as f64);
    parts.mul_add(1e-9, seconds)
}

/// Where the date ends. Python finds that from the length and the place of the signs, and any letter can come after it.
fn length_of_date(text: &[u8]) -> Option<usize> {
    let at = |index: usize| text.get(index).copied();
    let is_digit = |index: usize| at(index).is_some_and(|letter| letter.is_ascii_digit());
    Some(match (at(4)?, at(5)?) {
        _ if text.len() < 7 => return None,
        _ if text.len() == 7 => 7,
        (b'-', b'W') => match at(8) {
            // A day of the week with one digit, or the end of the date and a time.
            Some(b'-') if text.len() == 9 => return None,
            Some(b'-') if !is_digit(10) => 10,
            _ => 8,
        },
        (b'-', _) => 10,
        (b'W', _) => {
            let end = (7..text.len())
                .find(|index| !is_digit(*index))
                .unwrap_or(text.len());
            match end {
                ..9 => end,
                end if end % 2 == 0 => 7,
                _ => 8,
            }
        }
        _ => 8,
    })
}

fn date_of(text: &str) -> Option<NaiveDate> {
    let (year, rest) = text.split_at_checked(4)?;
    let year = i32::try_from(digits(year)?).ok()?;
    let (has_signs, rest) = match rest.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, rest),
    };
    let next = |rest: &str| -> Option<Option<u32>> {
        match rest.strip_prefix('-') {
            _ if rest.is_empty() => Some(None),
            Some(rest) if has_signs => digits(rest).map(Some),
            None if !has_signs => digits(rest).map(Some),
            _ => None,
        }
    };
    if let Some(rest) = rest.strip_prefix('W') {
        let (week, day) = rest.split_at_checked(2)?;
        let day = next(day)?.unwrap_or(1);
        let day = Weekday::try_from(u8::try_from(day.checked_sub(1)?).ok()?).ok()?;
        return NaiveDate::from_isoywd_opt(year, digits(week)?, day).filter(|date| date.year() > 0);
    }
    let (month, day) = rest.split_at_checked(2)?;
    if day.len() != 2 + usize::from(has_signs) {
        return None;
    }
    NaiveDate::from_ymd_opt(year, digits(month)?, next(day)??).filter(|_| year > 0)
}

/// `text` with digits only.
fn digits(text: &str) -> Option<u32> {
    let is_number = !text.is_empty() && text.bytes().all(|letter| letter.is_ascii_digit());
    is_number.then(|| text.parse().ok())?
}

struct Clock {
    hour: u32,
    minute: u32,
    second: u32,
    micros: u32,
}

impl Clock {
    fn from_iso(text: &str) -> Option<Self> {
        let has_signs = text.as_bytes().get(2) == Some(&b':');
        let (mut values, mut rest) = ([0; 3], text);
        for (index, value) in values.iter_mut().enumerate() {
            let (number, after) = rest.split_at_checked(2)?;
            *value = digits(number)?;
            rest = match after.chars().next() {
                None => after,
                Some('.' | ',') if index == 2 => &after[1..],
                Some(':') if has_signs && index < 2 => &after[1..],
                Some(_) if !has_signs => after,
                Some(_) => return None,
            };
            if after.is_empty() {
                return Some(Self::of(values, 0));
            }
        }
        let all = rest.bytes().take_while(u8::is_ascii_digit).count();
        if all != rest.len() || all == 0 {
            return None;
        }
        let known = &rest[..all.min(6)];
        Some(Self::of(values, format!("{known:0<6}").parse().ok()?))
    }

    fn of([hour, minute, second]: [u32; 3], micros: u32) -> Self {
        Self {
            hour,
            minute,
            second,
            micros,
        }
    }

    fn since_midnight(&self) -> TimeDelta {
        let seconds =
            i64::from(self.hour) * 3600 + i64::from(self.minute) * 60 + i64::from(self.second);
        TimeDelta::seconds(seconds) + TimeDelta::microseconds(self.micros.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The results come from `datetime.fromisoformat` of Python 3.14.
    #[test]
    fn a_time_is_read_as_in_python() {
        for (text, expected) in [
            ("2024-02-29", Some("2024-02-29T00:00:00+00:00")),
            ("20240229", Some("2024-02-29T00:00:00+00:00")),
            ("2024-02-30", None),
            ("2024-2-01", None),
            ("2024W01", Some("2024-01-01T00:00:00+00:00")),
            ("2024W011", Some("2024-01-01T00:00:00+00:00")),
            ("2024-W01", Some("2024-01-01T00:00:00+00:00")),
            ("2024-W01-7", Some("2024-01-07T00:00:00+00:00")),
            ("2024-W53-1", None),
            ("2020-W53-7", Some("2021-01-03T00:00:00+00:00")),
            ("2024-W01-8", None),
            ("2024-W01-0", None),
            ("2024-W01-3T10", Some("2024-01-03T10:00:00+00:00")),
            ("2024-W01T10:11", Some("2024-01-01T10:11:00+00:00")),
            ("2024-W01-", None),
            ("2024W0110", None),
            ("2024W011T10", Some("2024-01-01T10:00:00+00:00")),
            ("2024W01T10", Some("2024-01-01T10:00:00+00:00")),
            ("2024-01-01T", None),
            ("2024-01-01T1", None),
            ("2024-01-01T10", Some("2024-01-01T10:00:00+00:00")),
            ("2024-01-01 10:11", Some("2024-01-01T10:11:00+00:00")),
            ("2024-01-01é10:11:12", Some("2024-01-01T10:11:12+00:00")),
            (
                "2024-01-01T10:11:12.5",
                Some("2024-01-01T10:11:12.500000+00:00"),
            ),
            (
                "2024-01-01T10:11:12,123456789",
                Some("2024-01-01T10:11:12.123456+00:00"),
            ),
            ("2024-01-01T10:11:12.", None),
            ("2024-01-01T10:11.5", None),
            ("2024-01-01T10:11:12Z", Some("2024-01-01T10:11:12+00:00")),
            ("2024-01-01T10:11:12z", None),
            ("2024-01-01T10:11:12ZZ", None),
            (
                "2024-01-01T10:11:12+0530",
                Some("2024-01-01T10:11:12+05:30"),
            ),
            ("2024-01-01T10:11:12-05", Some("2024-01-01T10:11:12-05:00")),
            (
                "2024-01-01T10:11:12-05:30:15.000250",
                Some("2024-01-01T10:11:12-05:30:15.000250"),
            ),
            ("2024-01-01T10:11:12+24:00", None),
            (
                "2024-01-01T10:11:12+23:59:59.999999",
                Some("2024-01-01T10:11:12+23:59:59.999999"),
            ),
            ("2024-01-01T10:11:12+", None),
            ("2024-01-01T24:00", Some("2024-01-02T00:00:00+00:00")),
            ("2024-12-31T24:00:00", Some("2025-01-01T00:00:00+00:00")),
            ("2024-01-01T24:00:01", None),
            ("2024-01-01T10:60", None),
            ("20240101T101112", Some("2024-01-01T10:11:12+00:00")),
            (
                "20240101T101112.25+01",
                Some("2024-01-01T10:11:12.250000+01:00"),
            ),
            ("20240101T10:1112", None),
            ("20240101T1011:12", None),
            ("20240101101112", None),
            ("2024-01-01T101112", Some("2024-01-01T10:11:12+00:00")),
            (
                "2024-01-01T10:11:12+01:60",
                Some("2024-01-01T10:11:12+02:00"),
            ),
            ("0000-01-01", None),
            (
                "0001-01-01T00:00:00+00:00",
                Some("0001-01-01T00:00:00+00:00"),
            ),
            ("2024-01-01T10:11:12 ", None),
            ("2024-01", None),
            ("202401", None),
            ("2024-01-01T10:11:12:13", None),
            ("2024-01-01T10:11:12.1a", None),
            (
                "2024-01-01T10:11:12.1234567Z",
                Some("2024-01-01T10:11:12.123456+00:00"),
            ),
        ] {
            let time = Moment::from_iso(text).map(Moment::iso_with_zone);
            assert_eq!(time.as_deref(), expected, "{text}");
        }
        let time = Moment::from_iso("2024-01-01T01:30:00+02:00").unwrap();
        assert_eq!(iso(time.utc()), "2023-12-31T23:30:00+00:00");
    }
}
