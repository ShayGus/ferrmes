//! A time with a time zone, as an aware `datetime` of Python.

use chrono::{DateTime, Datelike, NaiveDateTime, TimeDelta, Timelike, Utc};
use ferrmes_base::time::{Moment, clock_text};
use jiff::{
    civil,
    tz::{AmbiguousOffset, Offset, TimeZone},
};

/// The `tzinfo` of a time: a zone with a name, or a fixed distance from UTC.
#[derive(Clone, Debug, PartialEq)]
pub struct Zone(TimeZone);

impl Zone {
    pub const UTC: Self = Self(TimeZone::UTC);

    /// `ZoneInfo(name)`. `None` is a name that Python does not find either.
    pub fn named(name: &str) -> Option<Self> {
        // Python reads the name as a path, and both programs read the same files.
        let is_path = name.starts_with('/') || name.split('/').any(|part| part.starts_with('.'));
        (!is_path && !name.is_empty())
            .then(|| TimeZone::get(name).ok().map(Self))
            .flatten()
    }

    fn fixed(offset: TimeDelta) -> Self {
        let seconds = i32::try_from(offset.num_seconds()).unwrap_or_default();
        Self(TimeZone::fixed(
            Offset::from_seconds(seconds).unwrap_or(Offset::UTC),
        ))
    }

    /// How far the clock is before the one of UTC at this time of UTC.
    fn offset_at(&self, utc: NaiveDateTime) -> TimeDelta {
        let time = jiff::Timestamp::from_microsecond(utc.and_utc().timestamp_micros());
        let offset = time.map_or(Offset::UTC, |time| self.0.to_offset(time));
        TimeDelta::seconds(offset.seconds().into())
    }

    /// The same for a time on the clock of the zone. `fold` is as in Python: the second one of two equal times.
    fn offset_of(&self, clock: NaiveDateTime, fold: bool) -> TimeDelta {
        let offset = civil_of(clock).map(|clock| self.0.to_ambiguous_timestamp(clock).offset());
        let offset = match offset {
            Some(AmbiguousOffset::Unambiguous { offset }) => offset,
            Some(
                AmbiguousOffset::Gap { before, after } | AmbiguousOffset::Fold { before, after },
            ) => {
                if fold {
                    after
                } else {
                    before
                }
            }
            None => Offset::UTC,
        };
        TimeDelta::seconds(offset.seconds().into())
    }
}

fn civil_of(clock: NaiveDateTime) -> Option<civil::DateTime> {
    let small = |value: u32| i8::try_from(value).ok();
    let nanos = i32::try_from(clock.nanosecond()).ok()?;
    civil::DateTime::new(
        i16::try_from(clock.year()).ok()?,
        small(clock.month())?,
        small(clock.day())?,
        small(clock.hour())?,
        small(clock.minute())?,
        small(clock.second())?,
        nanos,
    )
    .ok()
}

/// An aware `datetime`. It keeps the clock and the offset, because a clock can show a time that its zone does not have.
#[derive(Clone, Debug)]
pub struct When {
    clock: NaiveDateTime,
    offset: TimeDelta,
    zone: Zone,
}

impl When {
    /// The time in a zone.
    pub fn of(utc: DateTime<Utc>, zone: &Zone) -> Self {
        let utc = utc.naive_utc();
        let offset = zone.offset_at(utc);
        Self {
            clock: utc + offset,
            offset,
            zone: zone.clone(),
        }
    }

    /// `clock.replace(tzinfo=zone, fold=fold)`.
    pub fn on_clock(clock: NaiveDateTime, zone: &Zone, fold: bool) -> Self {
        Self {
            clock,
            offset: zone.offset_of(clock, fold),
            zone: zone.clone(),
        }
    }

    /// `datetime.fromisoformat(text)` for a text with an offset.
    pub fn from_iso(text: &str) -> Option<Self> {
        Self::from_moment(Moment::from_iso(text)?)
    }

    pub fn from_moment(moment: Moment) -> Option<Self> {
        let offset = moment.offset()?;
        Some(Self {
            clock: moment.clock(),
            offset,
            zone: Zone::fixed(offset),
        })
    }

    pub fn utc(&self) -> DateTime<Utc> {
        (self.clock - self.offset).and_utc()
    }

    pub const fn clock(&self) -> NaiveDateTime {
        self.clock
    }

    pub const fn zone(&self) -> &Zone {
        &self.zone
    }

    pub const fn offset(&self) -> TimeDelta {
        self.offset
    }

    /// `time.astimezone(zone)`.
    pub fn in_zone(&self, zone: &Zone) -> Self {
        Self::of(self.utc(), zone)
    }

    /// The time some real seconds later, in the same zone.
    pub fn after(&self, seconds: f64) -> Self {
        Self::of(self.utc() + seconds_of(seconds), &self.zone)
    }

    /// The seconds from `earlier` to this time.
    pub fn since(&self, earlier: &Self) -> f64 {
        seconds_in(self.utc() - earlier.utc())
    }

    /// `time.timestamp()`.
    pub fn timestamp(&self) -> f64 {
        ferrmes_base::time::seconds_of(self.utc())
    }

    /// `time.isoformat()`.
    pub fn iso(&self) -> String {
        clock_text(self.clock) + &offset_text(self.offset)
    }

    /// `time.strftime("%Z")` for a zone with a name, such as `CET`.
    pub fn zone_letters(&self) -> Option<String> {
        self.zone.0.iana_name()?;
        let time = jiff::Timestamp::from_microsecond(self.utc().timestamp_micros()).ok()?;
        let zone = self.zone.0.to_offset_info(time);
        Some(zone.abbreviation().to_owned())
    }

    /// `str(time.utcoffset())`.
    pub fn offset_as_text(&self) -> String {
        let seconds = self.offset.num_seconds();
        let (days, seconds) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
        let clock = format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        );
        match days {
            0 => clock,
            -1 | 1 => format!("{days} day, {clock}"),
            days => format!("{days} days, {clock}"),
        }
    }
}

/// Two times are equal when they are the same moment.
impl PartialEq for When {
    fn eq(&self, other: &Self) -> bool {
        self.utc() == other.utc()
    }
}

impl PartialOrd for When {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        self.utc().partial_cmp(&other.utc())
    }
}

fn offset_text(offset: TimeDelta) -> String {
    let sign = if offset < TimeDelta::zero() { '-' } else { '+' };
    let seconds = offset.num_seconds().abs();
    let text = format!("{sign}{:02}:{:02}", seconds / 3600, seconds / 60 % 60);
    match seconds % 60 {
        0 => text,
        seconds => format!("{text}:{seconds:02}"),
    }
}

/// `timedelta(seconds=seconds)`.
pub fn seconds_of(seconds: f64) -> TimeDelta {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "`as` keeps a too large number at the end of the range"
    )]
    let micros = (seconds * 1e6).round_ties_even() as i64;
    TimeDelta::microseconds(micros)
}

/// `delta.total_seconds()`.
#[expect(
    clippy::cast_precision_loss,
    reason = "Python divides the microseconds as a float too"
)]
pub fn seconds_in(delta: TimeDelta) -> f64 {
    delta.num_microseconds().unwrap_or(i64::MAX) as f64 / 1e6
}
