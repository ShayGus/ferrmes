//! `datetime` and `zoneinfo`. The types `datetime` and `timezone` are in the store, because other parts of the gateway
//! use them too.

use std::{collections::HashMap, sync::LazyLock};

use chrono::{Datelike, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, Timelike, Utc};
use ferrmes_base::python::pattern;
use ferrmes_objects::{
    DateTime, Set,
    moment::{Fixed, Zone, delta_parts, delta_repr, offset_text},
};
use regex::Regex;

use crate::{
    arguments::{class_name, number_of},
    clock::{self, Place},
    prelude::*,
    record::Record,
    time,
};

type Tz = Option<Arc<dyn Zone>>;

/// `zoneinfo.ZoneInfo`.
struct ZoneInfo {
    key: String,
    place: Place,
}

impl Zone for ZoneInfo {
    fn offset(&self, clock: NaiveDateTime, is_second: bool) -> TimeDelta {
        self.place.offset(clock, is_second)
    }

    fn name(&self, clock: NaiveDateTime, is_second: bool) -> String {
        self.place.on(clock, is_second).name
    }

    fn summer(&self, clock: NaiveDateTime, is_second: bool) -> Option<TimeDelta> {
        let moment = self.place.on(clock, is_second);
        if !moment.is_summer {
            return Some(TimeDelta::zero());
        }
        // The usual time of the zone is the one of half a year before or after.
        let usual = [-182, 182]
            .into_iter()
            .map(|days| self.place.on(clock + TimeDelta::days(days), false))
            .find(|other| !other.is_summer);
        Some(usual.map_or(TimeDelta::hours(1), |usual| moment.offset - usual.offset))
    }

    fn local(&self, utc: NaiveDateTime) -> (NaiveDateTime, bool) {
        self.place.local(utc)
    }
}

impl Object for ZoneInfo {
    fn class(&self) -> &'static str {
        "zoneinfo:ZoneInfo"
    }

    fn get(&self, name: &str) -> Option<Val> {
        (name == "key").then(|| self.key.as_str().into())
    }

    fn text(&self) -> Option<String> {
        Some(self.key.clone())
    }

    fn repr(&self) -> Option<String> {
        let key = Val::from(self.key.as_str()).repr();
        Some(format!("zoneinfo.ZoneInfo(key={key})"))
    }
}

/// `ZoneInfo(key)`. The same name gives the same object.
fn zone_info(args: &Args) -> Result<Val> {
    static KNOWN: LazyLock<Mutex<HashMap<String, Arc<ZoneInfo>>>> = LazyLock::new(Mutex::default);
    let key = args.text(0, "key")?;
    if let Some(zone) = lock(&KNOWN).get(key) {
        return Ok(Val::Object(Arc::clone(zone) as _));
    }
    if key.starts_with('/') {
        return Err(value_error(format!(
            "ZoneInfo keys may not be absolute paths, got: {key}"
        )));
    }
    if key.starts_with("../") {
        return Err(value_error(format!(
            "ZoneInfo keys must refer to subdirectories of TZPATH, got: {key}"
        )));
    }
    if key.split('/').any(|part| matches!(part, "" | "." | "..")) && !key.is_empty() {
        return Err(value_error(format!(
            "ZoneInfo keys must be normalized relative paths, got: {key}"
        )));
    }
    let place = Place::named(key).ok_or_else(|| {
        let text = format!("No time zone found with key {key}");
        Error::new("zoneinfo._common:ZoneInfoNotFoundError", text.as_str())
            .with_text(Val::from(text).repr())
    })?;
    let zone = Arc::new(ZoneInfo {
        key: key.to_owned(),
        place,
    });
    lock(&KNOWN).insert(key.to_owned(), Arc::clone(&zone));
    Ok(Val::Object(zone as _))
}

fn available() -> Val {
    let names = jiff::tz::db().available();
    let names = names.map(|name| (Val::from(name.as_str()).into(), Val::None));
    Val::Set(Arc::new(Set::new(names.collect(), false)))
}

/// The zone of an argument. The outer `None` is an argument that is not there.
fn zone_of(value: Option<&Val>) -> Result<Option<Tz>> {
    let Some(value) = value else { return Ok(None) };
    if value.is_none() {
        return Ok(Some(None));
    }
    if let Some(zone) = value.as_object::<Fixed>() {
        return Ok(Some(Some(zone)));
    }
    if let Some(zone) = value.as_object::<ZoneInfo>() {
        return Ok(Some(Some(zone)));
    }
    let class = class_name(value);
    Err(type_error(format!(
        "tzinfo argument must be None or of a tzinfo subclass, not type '{class}'"
    )))
}

fn zone_value(zone: &Tz) -> Val {
    zone.as_ref()
        .map_or(Val::None, |zone| Val::Object(Arc::clone(zone) as _))
}

// timedelta

/// `datetime.timedelta`.
pub(crate) struct Delta(pub(crate) TimeDelta);

pub(crate) fn delta(delta: TimeDelta) -> Val {
    Val::object(Delta(delta))
}

const MOST_DAYS: i64 = 999_999_999;

#[expect(
    clippy::cast_precision_loss,
    reason = "Python divides the same whole numbers"
)]
fn total_seconds(delta: TimeDelta) -> f64 {
    let (days, seconds, micros) = delta_parts(delta);
    let micros = i128::from(days * 86_400 + seconds) * 1_000_000 + i128::from(micros);
    micros as f64 / 1e6
}

/// A `timedelta` from microseconds.
fn from_micros(micros: i128) -> Result<TimeDelta> {
    let days = micros.div_euclid(86_400_000_000);
    if days.abs() > i128::from(i32::MAX) {
        let text = "Python int too large to convert to C int";
        return Err(Error::new("builtins:OverflowError", text));
    }
    if days.abs() > i128::from(MOST_DAYS) {
        return Err(Error::new(
            "builtins:OverflowError",
            format!("days={days}; must have magnitude <= {MOST_DAYS}"),
        ));
    }
    let seconds = i64::try_from(micros.div_euclid(1_000_000)).unwrap_or_default();
    let micros = i64::try_from(micros.rem_euclid(1_000_000)).unwrap_or_default();
    Ok(TimeDelta::seconds(seconds) + TimeDelta::microseconds(micros))
}

fn micros_of(delta: TimeDelta) -> i128 {
    let (days, seconds, micros) = delta_parts(delta);
    i128::from(days * 86_400 + seconds) * 1_000_000 + i128::from(micros)
}

fn make_delta(args: &Args) -> Result<Val> {
    const UNITS: &[(&str, i128)] = &[
        ("days", 86_400_000_000),
        ("seconds", 1_000_000),
        ("microseconds", 1),
        ("milliseconds", 1000),
        ("minutes", 60_000_000),
        ("hours", 3_600_000_000),
        ("weeks", 604_800_000_000),
    ];
    let (mut whole, mut part) = (0_i128, 0.0);
    for (place, (name, unit)) in UNITS.iter().enumerate() {
        let Some(value) = args.given(place, name) else {
            continue;
        };
        if let Some(number) = int_of(value) {
            whole += number * unit;
            continue;
        }
        let Some(number) = number_of(value) else {
            let class = class_name(value);
            return Err(type_error(format!(
                "unsupported type for timedelta {name} component: {class}"
            )));
        };
        if !number.is_finite() {
            return Err(value_error("cannot convert float NaN to integer"));
        }
        let (count, rest) = scale(number, *unit);
        whole += count;
        part += rest;
    }
    from_micros(whole + round(part)).map(delta)
}

/// A number of units as whole microseconds and the rest.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Python has the same steps with floats"
)]
fn scale(number: f64, unit: i128) -> (i128, f64) {
    let whole = number.trunc();
    let part = (number - whole) * unit as f64;
    (whole as i128 * unit + part.trunc() as i128, part.fract())
}

/// Rounds a half to the even number.
#[expect(clippy::cast_possible_truncation, reason = "it is a small number")]
fn round(number: f64) -> i128 {
    number.round_ties_even() as i128
}

impl Object for Delta {
    fn class(&self) -> &'static str {
        "datetime:timedelta"
    }

    fn get(&self, name: &str) -> Option<Val> {
        let (days, seconds, micros) = delta_parts(self.0);
        Some(match name {
            "days" => days.into(),
            "seconds" => seconds.into(),
            "microseconds" => micros.into(),
            _ => return None,
        })
    }

    fn text(&self) -> Option<String> {
        let (days, seconds, micros) = delta_parts(self.0);
        let days = match days {
            0 => String::new(),
            1 | -1 => format!("{days} day, "),
            _ => format!("{days} days, "),
        };
        let (hours, minutes) = (seconds / 3600, seconds / 60 % 60);
        let seconds = seconds % 60;
        let micros = match micros {
            0 => String::new(),
            _ => format!(".{micros:06}"),
        };
        Some(format!("{days}{hours}:{minutes:02}:{seconds:02}{micros}"))
    }

    fn repr(&self) -> Option<String> {
        Some(delta_repr(self.0))
    }

    fn key(&self) -> Option<Val> {
        Some(Val::tuple([
            "datetime:timedelta".into(),
            micros_of(self.0).into(),
        ]))
    }

    fn is_true(&self) -> bool {
        !self.0.is_zero()
    }
}

/// What an operator gives for values that it does not know. Then Python asks the other value.
fn not_known(world: &World) -> Result {
    world.name("builtins:NotImplemented")
}

fn delta_of(value: &Val) -> Option<TimeDelta> {
    value.as_object::<Delta>().map(|delta| delta.0)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "Python divides the same whole numbers"
)]
fn delta_operator(name: &str, args: &Args, world: &World) -> Result {
    let own = micros_of(args.me::<Delta>()?.0);
    let other = args.items.get(1).cloned().unwrap_or_default();
    let zero = || Error::new("builtins:ZeroDivisionError", "division by zero");
    let made = |micros| from_micros(micros).map(delta);
    if let Some(other) = delta_of(&other).map(micros_of) {
        return match name {
            "+" => made(own + other),
            "-" => made(own - other),
            "r-" => made(other - own),
            "/" | "//" | "%" if other == 0 => Err(zero()),
            "/" => Ok((own as f64 / other as f64).into()),
            "//" => Ok(own.div_euclid(other).into()),
            "%" => made(own.rem_euclid(other)),
            _ => not_known(world),
        };
    }
    match (name, int_of(&other), number_of(&other)) {
        ("*", Some(count), _) => made(own * count),
        ("*", None, Some(count)) => made(round(own as f64 * count)),
        ("/" | "//", Some(0), _) | ("/", None, Some(0.0)) => Err(zero()),
        ("/", _, Some(count)) => made(round(own as f64 / count)),
        ("//", Some(count), _) => made(own.div_euclid(count)),
        _ => not_known(world),
    }
}

// datetime

/// The arguments of a constructor, with the errors for a number out of its range.
fn part(args: &Args, place: usize, name: &str, default: Option<i64>) -> Result<i64> {
    match args.given(place, name) {
        None => default.ok_or_else(|| {
            let text = format!(
                "function missing required argument '{name}' (pos {})",
                place + 1
            );
            type_error(text)
        }),
        Some(_) => args
            .whole(place, name)?
            .ok_or_else(|| type_error("'NoneType' object cannot be interpreted as an integer")),
    }
}

fn day_of(year: i64, month: i64, day: i64) -> Result<NaiveDate> {
    if !(1..=9999).contains(&year) {
        return Err(value_error(format!("year must be in 1..9999, not {year}")));
    }
    if !(1..=12).contains(&month) {
        return Err(value_error(format!("month must be in 1..12, not {month}")));
    }
    let [year_number, month_number, day_number] =
        [year, month, day].map(|number| u32::try_from(number).unwrap_or_default());
    let year_number = i32::try_from(year_number).unwrap_or_default();
    NaiveDate::from_ymd_opt(year_number, month_number, day_number).ok_or_else(|| {
        let last = (28..=31)
            .rev()
            .find(|day| NaiveDate::from_ymd_opt(year_number, month_number, *day).is_some());
        let last = last.unwrap_or(31);
        value_error(format!(
            "day {day} must be in range 1..{last} for month {month} in year {year}"
        ))
    })
}

fn time_of(parts: [i64; 4]) -> Result<NaiveTime> {
    let names = ["hour", "minute", "second", "microsecond"];
    let most = [23, 59, 59, 999_999];
    for ((number, name), most) in parts.iter().zip(names).zip(most) {
        if !(0..=most).contains(number) {
            return Err(value_error(format!(
                "{name} must be in 0..{most}, not {number}"
            )));
        }
    }
    let [hour, minute, second, micro] =
        parts.map(|number| u32::try_from(number).unwrap_or_default());
    Ok(NaiveTime::from_hms_micro_opt(hour, minute, second, micro).unwrap_or_default())
}

fn fold(args: &Args, default: bool) -> Result<bool> {
    match part(args, usize::MAX, "fold", Some(i64::from(default)))? {
        0 => Ok(false),
        1 => Ok(true),
        other => Err(value_error(format!(
            "fold must be either 0 or 1, not {other}"
        ))),
    }
}

fn make(args: &Args) -> Result<Val> {
    let date = day_of(
        part(args, 0, "year", None)?,
        part(args, 1, "month", None)?,
        part(args, 2, "day", None)?,
    )?;
    let time = time_of([
        part(args, 3, "hour", Some(0))?,
        part(args, 4, "minute", Some(0))?,
        part(args, 5, "second", Some(0))?,
        part(args, 6, "microsecond", Some(0))?,
    ])?;
    let zone = zone_of(args.given(7, "tzinfo"))?.flatten();
    Ok(Val::object(DateTime {
        is_second: fold(args, false)?,
        ..DateTime::new(date.and_time(time), zone)
    }))
}

fn cut(clock: NaiveDateTime) -> NaiveDateTime {
    let nanos = clock.nanosecond() / 1000 * 1000;
    clock.with_nanosecond(nanos).unwrap_or(clock)
}

/// A moment on the clock of a zone. Without a zone it is the clock of the computer.
fn at(utc: NaiveDateTime, zone: Tz) -> Val {
    let (clock, is_second) = match &zone {
        Some(zone) => zone.local(utc),
        None => Place::here().local(utc),
    };
    Val::object(DateTime {
        is_second,
        ..DateTime::new(clock, zone)
    })
}

fn now(args: &Args) -> Result<Val> {
    let zone = zone_of(args.given(0, "tz"))?.flatten();
    Ok(at(cut(Utc::now().naive_utc()), zone))
}

fn from_seconds(seconds: f64) -> Result<NaiveDateTime> {
    if seconds.is_nan() {
        return Err(value_error("Invalid value NaN (not a number)"));
    }
    DateTime::from_seconds(seconds)
        .map(|time| time.clock)
        .ok_or_else(|| {
            let year = 1970.0 + (seconds / 31_556_952.0).floor();
            if seconds.abs() > 1e15 {
                let text = "timestamp out of range for platform time_t";
                Error::new("builtins:OverflowError", text)
            } else {
                value_error(format!("year must be in 1..9999, not {year}"))
            }
        })
}

fn from_timestamp(args: &Args) -> Result<Val> {
    let given = args.need(0, "timestamp")?;
    let seconds = number_of(given).ok_or_else(|| {
        let class = class_name(given);
        type_error(format!("argument must be int or float, not {class}"))
    })?;
    let utc = from_seconds(seconds)?;
    Ok(at(utc, zone_of(args.given(1, "tz"))?.flatten()))
}

/// The error for a text that `fromisoformat` does not take.
fn not_iso(text: &str) -> Error {
    static PARTS: LazyLock<Regex> = LazyLock::new(|| {
        pattern(r"^(\d{4})-?(\d\d)-?(\d\d)(?:.(\d\d)(?::?(\d\d)(?::?(\d\d))?)?)?")
    });
    if let Some(found) = PARTS.captures(text) {
        let number = |place| found.get(place)?.as_str().parse().ok();
        let [year, month, day, hour, minute, second] =
            [1, 2, 3, 4, 5, 6].map(|place| number(place).unwrap_or_default());
        let checked = day_of(year, month, day).and_then(|_| time_of([hour, minute, second, 0]));
        if let Err(error) = checked {
            return error;
        }
    }
    value_error(format!(
        "Invalid isoformat string: {}",
        Val::from(text).repr()
    ))
}

fn from_iso(args: &Args) -> Result<Val> {
    let given = args.need(0, "date_string")?;
    let text = text_of(given).ok_or_else(|| type_error("fromisoformat: argument must be str"))?;
    DateTime::read(&text).ok_or_else(|| not_iso(&text))
}

fn strptime(args: &Args) -> Result<Val> {
    let (clock, offset) = time::parse(args.text(0, "date_string")?, args.text(1, "format")?)?;
    Ok(Val::object(DateTime::new(clock, offset.map(Fixed::of))))
}

fn combine(args: &Args) -> Result<Val> {
    let date = args.need(0, "date")?;
    let day = date
        .as_object::<Day>()
        .map(|day| day.0)
        .or_else(|| Some(date.as_object::<DateTime>()?.clock.date()));
    let day = day.ok_or_else(|| {
        let class = class_name(date);
        type_error(format!(
            "combine() argument 1 must be datetime.date, not {class}"
        ))
    })?;
    let hour: Arc<Hour> = args
        .need(1, "time")?
        .as_object()
        .ok_or_else(|| type_error("combine() argument 2 must be datetime.time"))?;
    let zone = zone_of(args.given(2, "tzinfo"))?.unwrap_or_else(|| hour.zone.clone());
    Ok(Val::object(DateTime {
        is_second: hour.is_second,
        ..DateTime::new(day.and_time(hour.clock), zone)
    }))
}

/// The offset of a time, for one without a zone the one of the computer.
fn offset(time: &DateTime) -> TimeDelta {
    time.offset()
        .unwrap_or_else(|| Place::here().offset(time.clock, time.is_second))
}

fn timestamp(args: &Args) -> Result<f64> {
    let own: Arc<DateTime> = args.me()?;
    if let Some(seconds) = own.stored.get() {
        return Ok(*seconds);
    }
    Ok(total_seconds(
        own.clock - offset(&own) - NaiveDateTime::default(),
    ))
}

fn as_time_zone(args: &Args) -> Result<Val> {
    let own: Arc<DateTime> = args.me()?;
    let utc = own.clock - offset(&own);
    let zone = if let Some(zone) = zone_of(args.given(1, "tz"))?.flatten() {
        zone
    } else {
        let here = Place::here().at(utc);
        Arc::new(Fixed {
            offset: here.offset,
            name: Some(here.name),
        })
    };
    Ok(at(utc, Some(zone)))
}

fn replace(args: &Args) -> Result<Val> {
    let own: Arc<DateTime> = args.me()?;
    let clock = own.clock;
    let date = day_of(
        part(args, 1, "year", Some(clock.year().into()))?,
        part(args, 2, "month", Some(clock.month().into()))?,
        part(args, 3, "day", Some(clock.day().into()))?,
    )?;
    let time = time_of(times(args, 4, clock.time())?)?;
    let zone = zone_of(args.given(8, "tzinfo"))?.unwrap_or_else(|| own.zone.clone());
    Ok(Val::object(DateTime {
        is_second: fold(args, own.is_second)?,
        ..DateTime::new(date.and_time(time), zone)
    }))
}

/// The new hour, minute, second and microsecond of `replace`.
fn times(args: &Args, first: usize, old: NaiveTime) -> Result<[i64; 4]> {
    Ok([
        part(args, first, "hour", Some(old.hour().into()))?,
        part(args, first + 1, "minute", Some(old.minute().into()))?,
        part(args, first + 2, "second", Some(old.second().into()))?,
        part(
            args,
            first + 3,
            "microsecond",
            Some((old.nanosecond() / 1000).into()),
        )?,
    ])
}

/// The time of a day for `isoformat`, with as many parts as `timespec` wants.
fn iso_time(time: NaiveTime, form: &str) -> Result<String> {
    let micros = time.nanosecond() / 1000;
    let form = match (form, micros) {
        ("auto", 0) => "seconds",
        ("auto", _) => "microseconds",
        (form, _) => form,
    };
    let seconds = time.format("%H:%M:%S");
    Ok(match form {
        "hours" => time.format("%H").to_string(),
        "minutes" => time.format("%H:%M").to_string(),
        "seconds" => seconds.to_string(),
        "milliseconds" => format!("{seconds}.{:03}", micros / 1000),
        "microseconds" => format!("{seconds}.{micros:06}"),
        _ => return Err(value_error("Unknown timespec value")),
    })
}

fn iso_format(args: &Args) -> Result<String> {
    let own: Arc<DateTime> = args.me()?;
    let between = args.maybe_text(1, "sep").unwrap_or_else(|| "T".to_owned());
    let form = args
        .maybe_text(2, "timespec")
        .unwrap_or_else(|| "auto".to_owned());
    let zone = own
        .offset()
        .map_or_default(|offset| offset_text(offset, ":"));
    let time = iso_time(own.clock.time(), &form)?;
    Ok(format!(
        "{}{between}{time}{zone}",
        date_text(own.clock.date())
    ))
}

fn date_text(date: NaiveDate) -> String {
    format!("{:04}-{:02}-{:02}", date.year(), date.month(), date.day())
}

fn zone_name(time: &DateTime) -> Option<String> {
    let zone = time.zone.as_ref()?;
    Some(zone.name(time.clock, time.is_second))
}

fn format(own: &DateTime, format: &str) -> String {
    let name = zone_name(own).unwrap_or_default();
    let zone = own.offset().map(|offset| (offset, name.as_str()));
    clock::text(own.clock, zone, format)
}

fn strftime(args: &Args) -> Result<String> {
    let own: Arc<DateTime> = args.me()?;
    Ok(format(&own, args.text(1, "format")?))
}

/// `format(time, spec)` and an f-text. No format is `str(time)`.
fn shown(args: &Args, write: impl Fn(&str) -> String) -> Result<String> {
    let format = args.maybe_text(1, "format_spec").unwrap_or_default();
    Ok(if format.is_empty() {
        args.need(0, "self")?.to_text()
    } else {
        write(&format)
    })
}

fn time_tuple(args: &Args) -> Result<Val> {
    let own: Arc<DateTime> = args.me()?;
    let summer = own.zone.as_ref().map_or(-1, |zone| {
        let summer = zone.summer(own.clock, own.is_second);
        summer.map_or(-1, |summer| i32::from(!summer.is_zero()))
    });
    Ok(time::parts(own.clock, None, summer))
}

fn move_time(args: &Args, world: &World, sign: i32) -> Result {
    let own: Arc<DateTime> = args.me()?;
    let other = args.items.get(1).cloned().unwrap_or_default();
    if let Some(more) = delta_of(&other) {
        let clock = own.clock.checked_add_signed(more * sign);
        let clock = clock.filter(|clock| (1..=9999).contains(&clock.year()));
        let clock =
            clock.ok_or_else(|| Error::new("builtins:OverflowError", "date value out of range"))?;
        return Ok(Val::object(DateTime::new(clock, own.zone.clone())));
    }
    match other.as_object::<DateTime>() {
        Some(other) if sign < 0 => {
            if own.zone.is_some() != other.zone.is_some() {
                return Err(type_error(
                    "can't subtract offset-naive and offset-aware datetimes",
                ));
            }
            // Python takes the clocks as they are when both have the same zone.
            let is_same = match (&own.zone, &other.zone) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                _ => true,
            };
            Ok(delta(if is_same {
                own.clock - other.clock
            } else {
                own.in_utc() - other.in_utc()
            }))
        }
        _ => not_known(world),
    }
}

/// `<` between a time with a zone and one without. The store does all others.
fn no_order(args: &Args, world: &World) -> Result {
    let other = args.items.get(1).and_then(Val::as_object::<DateTime>);
    if other.is_some() {
        return Err(type_error(
            "can't compare offset-naive and offset-aware datetimes",
        ));
    }
    not_known(world)
}

// date

/// `datetime.date`.
struct Day(NaiveDate);

impl Object for Day {
    fn class(&self) -> &'static str {
        "datetime:date"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "year" => self.0.year().into(),
            "month" => self.0.month().into(),
            "day" => self.0.day().into(),
            _ => return None,
        })
    }

    fn text(&self) -> Option<String> {
        Some(date_text(self.0))
    }

    fn repr(&self) -> Option<String> {
        let (year, month, day) = (self.0.year(), self.0.month(), self.0.day());
        Some(format!("datetime.date({year}, {month}, {day})"))
    }

    fn key(&self) -> Option<Val> {
        Some(Val::tuple([
            "datetime:date".into(),
            self.0.num_days_from_ce().into(),
        ]))
    }
}

/// The date of a `date` or of a `datetime`.
fn date_of(args: &Args) -> Result<NaiveDate> {
    let own = args.need(0, "self")?;
    match own.as_object::<Day>() {
        Some(day) => Ok(day.0),
        None => Ok(args.me::<DateTime>()?.clock.date()),
    }
}

fn iso_calendar(args: &Args) -> Result<Val> {
    let week = date_of(args)?.iso_week();
    let day = date_of(args)?.weekday().number_from_monday();
    let items = vec![week.year().into(), week.week().into(), day.into()];
    let names = &["year", "week", "weekday"];
    Ok(Val::object(Record::new(
        "datetime:IsoCalendarDate",
        names,
        items,
    )))
}

fn move_day(args: &Args, world: &World, sign: i32) -> Result {
    let own: Arc<Day> = args.me()?;
    let other = args.items.get(1).cloned().unwrap_or_default();
    if let Some(more) = delta_of(&other) {
        let days = TimeDelta::days(delta_parts(more).0) * sign;
        let day = own.0.checked_add_signed(days);
        let day = day.filter(|day| (1..=9999).contains(&day.year()));
        return day
            .map(|day| Val::object(Day(day)))
            .ok_or_else(|| Error::new("builtins:OverflowError", "date value out of range"));
    }
    match other.as_object::<Day>() {
        Some(other) if sign < 0 => Ok(delta(own.0 - other.0)),
        _ => not_known(world),
    }
}

// time

/// `datetime.time`.
struct Hour {
    clock: NaiveTime,
    zone: Tz,
    is_second: bool,
}

impl Object for Hour {
    fn class(&self) -> &'static str {
        "datetime:time"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "hour" => self.clock.hour().into(),
            "minute" => self.clock.minute().into(),
            "second" => self.clock.second().into(),
            "microsecond" => (self.clock.nanosecond() / 1000).into(),
            "fold" => i32::from(self.is_second).into(),
            "tzinfo" => zone_value(&self.zone),
            _ => return None,
        })
    }

    fn text(&self) -> Option<String> {
        iso_time(self.clock, "auto").ok()
    }

    fn repr(&self) -> Option<String> {
        let clock = self.clock;
        let mut parts = vec![clock.hour().to_string(), clock.minute().to_string()];
        let micros = clock.nanosecond() / 1000;
        if clock.second() != 0 || micros != 0 {
            parts.push(clock.second().to_string());
        }
        if micros != 0 {
            parts.push(micros.to_string());
        }
        if let Some(zone) = &self.zone {
            parts.push(format!("tzinfo={}", zone.repr().unwrap_or_default()));
        }
        Some(format!("datetime.time({})", parts.join(", ")))
    }

    fn key(&self) -> Option<Val> {
        let micros = self.clock - NaiveTime::MIN;
        Some(Val::tuple([
            "datetime:time".into(),
            micros_of(micros).into(),
        ]))
    }
}

fn make_time(args: &Args) -> Result<Val> {
    Ok(Val::object(Hour {
        clock: time_of(times(args, 0, NaiveTime::MIN)?)?,
        zone: zone_of(args.given(4, "tzinfo"))?.flatten(),
        is_second: fold(args, false)?,
    }))
}

// timezone

fn make_zone(args: &Args) -> Result<Val> {
    let given = args.need(0, "offset")?;
    let offset = delta_of(given).ok_or_else(|| {
        let class = class_name(given);
        type_error(format!(
            "timezone() argument 1 must be datetime.timedelta, not {class}"
        ))
    })?;
    if offset.abs() >= TimeDelta::days(1) {
        let text = "offset must be a timedelta strictly between -timedelta(hours=24) and timedelta(hours=24), not ";
        return Err(value_error(format!("{text}{}", delta_repr(offset))));
    }
    let name = args.maybe_text(1, "name");
    if name.is_none() && offset.is_zero() {
        return Ok(utc());
    }
    Ok(Val::object(Fixed { offset, name }))
}

fn utc() -> Val {
    static UTC: LazyLock<Arc<dyn Zone>> = LazyLock::new(Fixed::utc);
    Val::Object(Arc::clone(&UTC) as _)
}

/// A method of a zone, for the time in the argument.
fn of_zone(args: &Args, work: impl Fn(&dyn Zone, &DateTime) -> Val) -> Result<Val> {
    let zone = zone_of(args.items.first())?.flatten();
    let zone = zone.ok_or_else(|| type_error("a zone is needed"))?;
    let time = args.items.get(1).and_then(Val::as_object::<DateTime>);
    Ok(work(
        &*zone,
        &time.map_or_else(DateTime::default, |time| (*time).clone()),
    ))
}

fn year_and(clock: NaiveDate, args: &Args) -> Result<Val> {
    let date = day_of(
        part(args, 1, "year", Some(clock.year().into()))?,
        part(args, 2, "month", Some(clock.month().into()))?,
        part(args, 3, "day", Some(clock.day().into()))?,
    )?;
    Ok(Val::object(Day(date)))
}

/// A method of `datetime` that needs only the object.
macro_rules! of_time {
    ($work:expr) => {
        quick!(|args: &Args| {
            let own: Arc<DateTime> = args.me()?;
            let work: fn(&DateTime) -> Val = $work;
            Ok::<_, Error>(work(&own))
        })
    };
}

macro_rules! of_date {
    ($work:expr) => {
        quick!(|args: &Args| {
            let work: fn(NaiveDate) -> Val = $work;
            Ok::<_, Error>(work(date_of(args)?))
        })
    };
}

macro_rules! operator {
    ($work:expr) => {
        Native::Function(|args, world| {
            let work: fn(&Args, &World) -> Result = $work;
            Box::pin(std::future::ready(work(&args, world)))
        })
    };
}

const WEEKDAY: Native = of_date!(|date| date.weekday().num_days_from_monday().into());
const ISO_WEEKDAY: Native = of_date!(|date| date.weekday().number_from_monday().into());
const ORDINAL: Native = of_date!(|date| date.num_days_from_ce().into());

fn midnight(date: NaiveDate) -> DateTime {
    DateTime::new(date.and_time(NaiveTime::MIN), None)
}

fn date_from_text(args: &Args) -> Result<Val> {
    let text = args.text(0, "date_string")?;
    let time = DateTime::from_iso(text).filter(|_| text.len() <= 10);
    let time = time.ok_or_else(|| not_iso(text))?;
    Ok(Val::object(Day(time.clock.date())))
}

fn time_from_text(args: &Args) -> Result<Val> {
    let text = args.text(0, "time_string")?;
    let whole = format!("1970-01-01T{}", text.trim_start_matches('T'));
    let time = DateTime::from_iso(&whole).ok_or_else(|| not_iso(text))?;
    Ok(Val::object(Hour {
        clock: time.clock.time(),
        zone: time.zone,
        is_second: false,
    }))
}

pub(crate) static NAMES: Names = &[
    ("datetime:tzinfo", class!(&[], quickly!(make_zone))),
    ("datetime:UTC", value!(utc())),
    ("datetime:MINYEAR", value!(1)),
    ("datetime:MAXYEAR", value!(9999)),
    // timedelta
    ("datetime:timedelta", class!(&[], quickly!(make_delta))),
    (
        "datetime:timedelta.total_seconds",
        quick!(|args: &Args| Ok::<_, Error>(total_seconds(args.me::<Delta>()?.0))),
    ),
    (
        "datetime:timedelta.__add__",
        operator!(|args, world| delta_operator("+", args, world)),
    ),
    (
        "datetime:timedelta.__radd__",
        operator!(|args, world| delta_operator("+", args, world)),
    ),
    (
        "datetime:timedelta.__sub__",
        operator!(|args, world| delta_operator("-", args, world)),
    ),
    (
        "datetime:timedelta.__rsub__",
        operator!(|args, world| delta_operator("r-", args, world)),
    ),
    (
        "datetime:timedelta.__mul__",
        operator!(|args, world| delta_operator("*", args, world)),
    ),
    (
        "datetime:timedelta.__rmul__",
        operator!(|args, world| delta_operator("*", args, world)),
    ),
    (
        "datetime:timedelta.__truediv__",
        operator!(|args, world| delta_operator("/", args, world)),
    ),
    (
        "datetime:timedelta.__floordiv__",
        operator!(|args, world| delta_operator("//", args, world)),
    ),
    (
        "datetime:timedelta.__mod__",
        operator!(|args, world| delta_operator("%", args, world)),
    ),
    (
        "datetime:timedelta.__neg__",
        quick!(|args: &Args| Ok::<_, Error>(delta(-args.me::<Delta>()?.0))),
    ),
    (
        "datetime:timedelta.__abs__",
        quick!(|args: &Args| Ok::<_, Error>(delta(args.me::<Delta>()?.0.abs()))),
    ),
    (
        "datetime:timedelta.max",
        value!(delta(
            TimeDelta::days(MOST_DAYS + 1) - TimeDelta::microseconds(1)
        )),
    ),
    (
        "datetime:timedelta.min",
        value!(delta(TimeDelta::days(-MOST_DAYS))),
    ),
    (
        "datetime:timedelta.resolution",
        value!(delta(TimeDelta::microseconds(1))),
    ),
    // datetime
    (
        "datetime:datetime",
        class!(&["datetime:date"], quickly!(make)),
    ),
    ("datetime:datetime.now", quick!(now)),
    (
        "datetime:datetime.today",
        quick!(|_: &Args| now(&Args::default())),
    ),
    (
        "datetime:datetime.utcnow",
        quick!(|_: &Args| {
            Ok::<_, Error>(Val::object(DateTime::new(
                cut(Utc::now().naive_utc()),
                None,
            )))
        }),
    ),
    ("datetime:datetime.fromtimestamp", quick!(from_timestamp)),
    (
        "datetime:datetime.utcfromtimestamp",
        quick!(|args: &Args| {
            let clock = from_seconds(args.need_float(0, "timestamp")?)?;
            Ok::<_, Error>(Val::object(DateTime::new(clock, None)))
        }),
    ),
    ("datetime:datetime.fromisoformat", quick!(from_iso)),
    ("datetime:datetime.strptime", quick!(strptime)),
    ("datetime:datetime.combine", quick!(combine)),
    (
        "datetime:datetime.min",
        value!(Val::object(midnight(
            NaiveDate::from_ymd_opt(1, 1, 1).unwrap_or_default()
        ))),
    ),
    (
        "datetime:datetime.max",
        value!({
            let day = NaiveDate::from_ymd_opt(9999, 12, 31).unwrap_or_default();
            let last = TimeDelta::days(1) - TimeDelta::microseconds(1);
            Val::object(DateTime::new(midnight(day).clock + last, None))
        }),
    ),
    ("datetime:datetime.timestamp", quick!(timestamp)),
    ("datetime:datetime.astimezone", quick!(as_time_zone)),
    ("datetime:datetime.replace", quick!(replace)),
    ("datetime:datetime.isoformat", quick!(iso_format)),
    ("datetime:datetime.strftime", quick!(strftime)),
    (
        "datetime:datetime.__format__",
        quick!(|args: &Args| {
            let own: Arc<DateTime> = args.me()?;
            shown(args, |spec| format(&own, spec))
        }),
    ),
    (
        "datetime:datetime.ctime",
        of_time!(|own| format(own, "%a %b %e %H:%M:%S %Y").into()),
    ),
    (
        "datetime:datetime.date",
        of_time!(|own| Val::object(Day(own.clock.date()))),
    ),
    (
        "datetime:datetime.time",
        of_time!(|own| Val::object(Hour {
            clock: own.clock.time(),
            zone: None,
            is_second: own.is_second,
        })),
    ),
    (
        "datetime:datetime.timetz",
        of_time!(|own| Val::object(Hour {
            clock: own.clock.time(),
            zone: own.zone.clone(),
            is_second: own.is_second,
        })),
    ),
    (
        "datetime:datetime.utcoffset",
        of_time!(|own| own.offset().map_or(Val::None, delta)),
    ),
    (
        "datetime:datetime.tzname",
        of_time!(|own| zone_name(own).map_or(Val::None, Val::from)),
    ),
    (
        "datetime:datetime.dst",
        of_time!(|own| {
            let zone = own.zone.as_ref();
            let summer = zone.and_then(|zone| zone.summer(own.clock, own.is_second));
            summer.map_or(Val::None, delta)
        }),
    ),
    ("datetime:datetime.timetuple", quick!(time_tuple)),
    (
        "datetime:datetime.utctimetuple",
        of_time!(|own| time::parts(own.in_utc(), None, 0)),
    ),
    (
        "datetime:datetime.__add__",
        operator!(|args, world| move_time(args, world, 1)),
    ),
    (
        "datetime:datetime.__radd__",
        operator!(|args, world| move_time(args, world, 1)),
    ),
    (
        "datetime:datetime.__sub__",
        operator!(|args, world| move_time(args, world, -1)),
    ),
    ("datetime:datetime.__lt__", operator!(no_order)),
    ("datetime:datetime.__le__", operator!(no_order)),
    ("datetime:datetime.__gt__", operator!(no_order)),
    ("datetime:datetime.__ge__", operator!(no_order)),
    // date. The methods without a clock are for `datetime` too.
    (
        "datetime:date",
        class!(
            &[],
            quickly!(|args: &Args| {
                let date = day_of(
                    part(args, 0, "year", None)?,
                    part(args, 1, "month", None)?,
                    part(args, 2, "day", None)?,
                )?;
                Ok::<_, Error>(Val::object(Day(date)))
            })
        ),
    ),
    (
        "datetime:date.today",
        quick!(|_: &Args| {
            let (clock, _) = Place::here().local(Utc::now().naive_utc());
            Ok::<_, Error>(Val::object(Day(clock.date())))
        }),
    ),
    (
        "datetime:date.fromtimestamp",
        quick!(|args: &Args| {
            let (clock, _) = Place::here().local(from_seconds(args.need_float(0, "timestamp")?)?);
            Ok::<_, Error>(Val::object(Day(clock.date())))
        }),
    ),
    ("datetime:date.fromisoformat", quick!(date_from_text)),
    (
        "datetime:date.fromordinal",
        quick!(|args: &Args| {
            let days = i32::try_from(args.need_whole(0, "ordinal")?).unwrap_or_default();
            let date = NaiveDate::from_num_days_from_ce_opt(days);
            let date = date.filter(|date| (1..=9999).contains(&date.year()));
            let date = date.ok_or_else(|| value_error("ordinal must be >= 1"))?;
            Ok::<_, Error>(Val::object(Day(date)))
        }),
    ),
    (
        "datetime:date.isoformat",
        of_date!(|date| date_text(date).into()),
    ),
    (
        "datetime:date.strftime",
        quick!(|args: &Args| {
            let own = midnight(date_of(args)?);
            Ok::<_, Error>(format(&own, args.text(1, "format")?))
        }),
    ),
    (
        "datetime:date.__format__",
        quick!(|args: &Args| {
            let own = midnight(date_of(args)?);
            shown(args, |spec| format(&own, spec))
        }),
    ),
    ("datetime:date.weekday", WEEKDAY),
    ("datetime:date.isoweekday", ISO_WEEKDAY),
    ("datetime:date.isocalendar", quick!(iso_calendar)),
    ("datetime:date.toordinal", ORDINAL),
    (
        "datetime:date.replace",
        quick!(|args: &Args| year_and(date_of(args)?, args)),
    ),
    (
        "datetime:date.timetuple",
        of_date!(|date| time::parts(midnight(date).clock, None, -1)),
    ),
    (
        "datetime:date.__add__",
        operator!(|args, world| move_day(args, world, 1)),
    ),
    (
        "datetime:date.__radd__",
        operator!(|args, world| move_day(args, world, 1)),
    ),
    (
        "datetime:date.__sub__",
        operator!(|args, world| move_day(args, world, -1)),
    ),
    // time
    ("datetime:time", class!(&[], quickly!(make_time))),
    ("datetime:time.fromisoformat", quick!(time_from_text)),
    (
        "datetime:time.isoformat",
        quick!(|args: &Args| {
            let form = args.maybe_text(1, "timespec");
            iso_time(args.me::<Hour>()?.clock, form.as_deref().unwrap_or("auto"))
        }),
    ),
    (
        "datetime:time.strftime",
        quick!(|args: &Args| {
            let clock = NaiveDate::from_ymd_opt(1900, 1, 1).unwrap_or_default();
            let clock = clock.and_time(args.me::<Hour>()?.clock);
            Ok::<_, Error>(clock::text(clock, None, args.text(1, "format")?))
        }),
    ),
    (
        "datetime:time.replace",
        quick!(|args: &Args| {
            let own: Arc<Hour> = args.me()?;
            Ok::<_, Error>(Val::object(Hour {
                clock: time_of(times(args, 1, own.clock)?)?,
                zone: zone_of(args.given(5, "tzinfo"))?.unwrap_or_else(|| own.zone.clone()),
                is_second: fold(args, own.is_second)?,
            }))
        }),
    ),
    // timezone
    (
        "datetime:timezone",
        class!(&["datetime:tzinfo"], quickly!(make_zone)),
    ),
    ("datetime:timezone.utc", value!(utc())),
    (
        "datetime:tzinfo.utcoffset",
        quick!(|args: &Args| of_zone(args, |zone, time| delta(
            zone.offset(time.clock, time.is_second)
        ))),
    ),
    (
        "datetime:tzinfo.tzname",
        quick!(|args: &Args| of_zone(args, |zone, time| zone
            .name(time.clock, time.is_second)
            .into())),
    ),
    (
        "datetime:tzinfo.dst",
        quick!(|args: &Args| {
            of_zone(args, |zone, time| {
                zone.summer(time.clock, time.is_second)
                    .map_or(Val::None, delta)
            })
        }),
    ),
    // zoneinfo
    (
        "zoneinfo:ZoneInfo",
        class!(&["datetime:tzinfo"], quickly!(zone_info)),
    ),
    (
        "zoneinfo:available_timezones",
        quick!(|_: &Args| Ok::<_, Error>(available())),
    ),
    (
        "zoneinfo._common:ZoneInfoNotFoundError",
        Native::Error(&["builtins:KeyError"]),
    ),
    (
        "zoneinfo:ZoneInfoNotFoundError",
        Native::Same("zoneinfo._common:ZoneInfoNotFoundError"),
    ),
];
