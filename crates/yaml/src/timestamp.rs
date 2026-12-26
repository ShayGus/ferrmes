//! Dates and times: `timestamp_regexp` and `create_timestamp` of `ruamel.yaml`.

use std::{fmt, sync::LazyLock};

use chrono::{Datelike, NaiveDate, NaiveDateTime, TimeDelta, Timelike};
use ferrmes_types::str_repr;
use regex::Regex;

use crate::{
    Yaml,
    scalar::{Class, constant},
};

/// A date with a time: `datetime.datetime` of Python.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Timestamp {
    /// The time as it stands in the text, without the zone.
    pub local: NaiveDateTime,
    /// The distance to UTC, and the zone as it stands in the text.
    pub zone: Option<(TimeDelta, String)>,
}

static TIMESTAMP: LazyLock<Regex> = LazyLock::new(|| {
    constant(
        r"(?x)^([0-9]{4})-([0-9]{1,2})-([0-9]{1,2})
        (?:(?:[Tt]|[\ \t]+)([0-9]{1,2}):([0-9]{2}):([0-9]{2})(?:\.([0-9]*))?
        (?:[\ \t]*(Z|([-+])([0-9]{1,2})(?::([0-9]{2}))?))?)?$",
    )
});

/// A date without a time needs two digits for the month and for the day.
pub(crate) fn is_plain(text: &str) -> bool {
    TIMESTAMP
        .captures(text)
        .is_some_and(|parts| parts.get(4).is_some() || text.len() == "2026-01-02".len())
}

pub(crate) fn read(text: &str) -> Result<Yaml, Class> {
    let parts = TIMESTAMP.captures(text).ok_or("ConstructorError")?;
    let part = |place| parts.get(place).map(|part| part.as_str());
    let number = |place| {
        part(place)
            .and_then(|digits| digits.parse::<u32>().ok())
            .unwrap_or(0)
    };
    let year = parts[1].parse().ok().filter(|year| *year > 0);
    let date = year.and_then(|year| NaiveDate::from_ymd_opt(year, number(2), number(3)));
    let date = date.ok_or("ValueError")?;
    if part(4).is_none() {
        return Ok(Yaml::Date(date));
    }
    let (micros, is_next_second) = micros(part(7).unwrap_or_default());
    let local = date.and_hms_micro_opt(number(4), number(5), number(6), micros);
    let mut local = local.ok_or("ValueError")?;
    let zone = match part(8) {
        None => None,
        Some(name) => {
            let minutes = i64::from(number(10) * 60 + number(11));
            if minutes >= 24 * 60 {
                return Err("ValueError");
            }
            let sign = if part(9) == Some("-") { -1 } else { 1 };
            Some((TimeDelta::minutes(sign * minutes), name.to_owned()))
        }
    };
    if is_next_second {
        local += TimeDelta::seconds(1);
        if local.date() > NaiveDate::from_ymd_opt(9999, 12, 31).unwrap_or(NaiveDate::MAX) {
            return Err("OverflowError");
        }
    }
    Ok(Yaml::Time(Timestamp { local, zone }))
}

/// The first six digits, after the seventh one rounds them, and if that fills the second.
fn micros(fraction: &str) -> (u32, bool) {
    let digits = fraction.get(..6).unwrap_or(fraction);
    let number = format!("{digits:0<6}").parse().unwrap_or(0);
    let rounds_up = fraction
        .as_bytes()
        .get(6)
        .is_some_and(|digit| *digit > b'4');
    match number + u32::from(rounds_up) {
        1_000_000 => (0, true),
        micros => (micros, false),
    }
}

/// `str(value)`.
impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.local.format("%Y-%m-%d %H:%M:%S"))?;
        match self.micros() {
            0 => {}
            micros => write!(f, ".{micros:06}")?,
        }
        if let Some((distance, _)) = &self.zone {
            let sign = if *distance < TimeDelta::zero() {
                '-'
            } else {
                '+'
            };
            let minutes = distance.num_minutes().abs();
            write!(f, "{sign}{:02}:{:02}", minutes / 60, minutes % 60)?;
        }
        Ok(())
    }
}

impl Timestamp {
    fn micros(&self) -> u32 {
        self.local.nanosecond() / 1000
    }

    /// `repr(value)`.
    pub(crate) fn write_repr(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (date, time) = (self.local.date(), self.local.time());
        write!(
            f,
            "datetime.datetime({}, {}, {}, {}, {}",
            date.year(),
            date.month(),
            date.day(),
            time.hour(),
            time.minute(),
        )?;
        match (time.second(), self.micros()) {
            (0, 0) => {}
            (second, 0) => write!(f, ", {second}")?,
            (second, micros) => write!(f, ", {second}, {micros}")?,
        }
        if let Some((distance, name)) = &self.zone {
            f.write_str(", tzinfo=datetime.timezone(datetime.timedelta(")?;
            let seconds = distance.num_seconds();
            match (seconds.div_euclid(86_400), seconds.rem_euclid(86_400)) {
                (0, 0) => f.write_str("0")?,
                (0, seconds) => write!(f, "seconds={seconds}")?,
                (days, seconds) => write!(f, "days={days}, seconds={seconds}")?,
            }
            write!(f, "), {})", str_repr(name.as_str()))?;
        }
        f.write_str(")")
    }
}
