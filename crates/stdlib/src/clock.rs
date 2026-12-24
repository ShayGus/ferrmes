//! The zones of the system and the text of a time. The crate `jiff` reads the zones and knows the signs of `strftime`.

use chrono::{Datelike, NaiveDate, NaiveDateTime, TimeDelta, Timelike};
use ferrmes_objects::moment::offset_text;
use jiff::{
    Timestamp, civil,
    fmt::strtime::{BrokenDownTime, Config, PosixCustom},
    tz::{AmbiguousOffset, Offset, TimeZone},
};

/// A zone with its changes between summer and winter.
#[derive(Clone)]
pub(crate) struct Place(TimeZone);

/// What a zone says about one moment.
pub(crate) struct Moment {
    pub(crate) offset: TimeDelta,
    pub(crate) name: String,
    pub(crate) is_summer: bool,
}

impl Place {
    /// The zone of the computer.
    pub(crate) fn here() -> Self {
        let zone = TimeZone::system();
        Self(if zone.is_unknown() {
            TimeZone::UTC
        } else {
            zone
        })
    }

    /// The zone with exactly this name.
    pub(crate) fn named(name: &str) -> Option<Self> {
        let zone = TimeZone::get(name).ok()?;
        (zone.iana_name() == Some(name)).then_some(Self(zone))
    }

    /// What the zone says about a moment on the clock of UTC.
    pub(crate) fn at(&self, utc: NaiveDateTime) -> Moment {
        let utc = utc.and_utc();
        let nanos = i32::try_from(utc.nanosecond()).unwrap_or_default();
        let moment = Timestamp::new(utc.timestamp(), nanos).unwrap_or_default();
        let info = self.0.to_offset_info(moment);
        Moment {
            offset: delta(info.offset()),
            name: info.abbreviation().to_owned(),
            is_summer: info.dst().is_dst(),
        }
    }

    /// The offsets before and after a change, when this time is in one. Else both are the same.
    fn both(&self, clock: NaiveDateTime) -> (TimeDelta, TimeDelta) {
        match self.0.to_ambiguous_timestamp(civil_of(clock)).offset() {
            AmbiguousOffset::Unambiguous { offset } => (delta(offset), delta(offset)),
            AmbiguousOffset::Gap { before, after } | AmbiguousOffset::Fold { before, after } => {
                (delta(before), delta(after))
            }
        }
    }

    pub(crate) fn offset(&self, clock: NaiveDateTime, is_second: bool) -> TimeDelta {
        let (before, after) = self.both(clock);
        if is_second { after } else { before }
    }

    /// What the zone says about a time on its own clock.
    pub(crate) fn on(&self, clock: NaiveDateTime, is_second: bool) -> Moment {
        let (before, after) = self.both(clock);
        // A clock that goes forward has no such time. Python takes the side of `is_second` there too.
        let is_gap = after > before;
        let offset = if is_second == is_gap { before } else { after };
        self.at(clock - offset)
    }

    /// The time on the clock of the zone, and whether it is the second one with this text.
    pub(crate) fn local(&self, utc: NaiveDateTime) -> (NaiveDateTime, bool) {
        let offset = self.at(utc).offset;
        let clock = utc + offset;
        let (before, after) = self.both(clock);
        (clock, after < before && offset == after)
    }
}

fn delta(offset: Offset) -> TimeDelta {
    TimeDelta::seconds(i64::from(offset.seconds()))
}

fn civil_of(clock: NaiveDateTime) -> civil::DateTime {
    let small = |number: u32| i8::try_from(number).unwrap_or_default();
    civil::DateTime::new(
        i16::try_from(clock.year()).unwrap_or(1),
        small(clock.month()),
        small(clock.day()),
        small(clock.hour()),
        small(clock.minute()),
        small(clock.second()),
        i32::try_from(clock.nanosecond()).unwrap_or_default(),
    )
    .unwrap_or_default()
}

/// `strftime`. `zone` has the offset and the name for `%z` and `%Z`.
pub(crate) fn text(clock: NaiveDateTime, zone: Option<(TimeDelta, &str)>, format: &str) -> String {
    // Python writes these itself.
    let mut own = String::new();
    let mut letters = format.chars().peekable();
    while let Some(letter) = letters.next() {
        if letter != '%' {
            own.push(letter);
            continue;
        }
        let has_colon = letters.next_if_eq(&':').is_some();
        let done = match (letters.peek(), zone) {
            (Some('f'), _) if !has_colon => format!("{:06}", clock.nanosecond() / 1000),
            (Some('z'), Some((offset, _))) => offset_text(offset, if has_colon { ":" } else { "" }),
            (Some('Z'), Some((_, name))) if !has_colon => name.replace('%', "%%"),
            (Some('z' | 'Z'), None) => String::new(),
            (Some('s'), zone) if !has_colon => {
                let offset = match zone {
                    Some((offset, _)) => offset,
                    None => Place::here().offset(clock, false),
                };
                (clock - offset).and_utc().timestamp().to_string()
            }
            (next, _) => {
                own.push('%');
                if has_colon {
                    own.push(':');
                }
                own.extend(next);
                letters.next();
                continue;
            }
        };
        letters.next();
        own += &done;
    }
    let config = Config::new().custom(PosixCustom::new()).lenient(true);
    BrokenDownTime::from(civil_of(clock))
        .to_string_with_config(&config, &own)
        .unwrap_or(own)
}

/// `strptime`: the time and the offset. The error is the rest of the text that the format does not have.
pub(crate) fn parse(
    text: &str,
    format: &str,
) -> Result<(NaiveDateTime, Option<TimeDelta>), Option<String>> {
    // Python takes `Z`, `+0100` and `+01:00` for `%z`.
    let mut text = text.to_owned();
    let mut format = format.to_owned();
    if format.ends_with("%z") {
        if let Some(rest) = text.strip_suffix('Z') {
            text = format!("{rest}+0000");
        } else if text
            .get(text.len().saturating_sub(3)..)
            .is_some_and(|end| end.starts_with(':'))
            && text
                .get(text.len().saturating_sub(6)..)
                .is_some_and(|end| end.starts_with(['+', '-']))
        {
            format = format.replace("%z", "%:z");
        }
    }
    let (known, mut place) = BrokenDownTime::parse_prefix(&format, &text).map_err(|_| None)?;
    if place < text.len() {
        while !text.is_char_boundary(place) {
            place += 1;
        }
        return Err(Some(text[place..].to_owned()));
    }
    let number = |number: Option<i8>, default: u32| {
        number.map_or(Some(default), |number| u32::try_from(number).ok())
    };
    let clock = || {
        let year = i32::from(known.year().unwrap_or(1900));
        let date = match known.day_of_year() {
            Some(day) if known.month().is_none() => {
                NaiveDate::from_yo_opt(year, u32::try_from(day).ok()?)?
            }
            _ => NaiveDate::from_ymd_opt(year, number(known.month(), 1)?, number(known.day(), 1)?)?,
        };
        date.and_hms_nano_opt(
            number(known.hour(), 0)?,
            number(known.minute(), 0)?,
            number(known.second(), 0)?,
            u32::try_from(known.subsec_nanosecond().unwrap_or_default()).ok()?,
        )
    };
    Ok((clock().ok_or(None)?, known.offset().map(delta)))
}
