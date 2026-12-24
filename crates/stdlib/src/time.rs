//! `time`.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use chrono::{DateTime, Datelike, NaiveDate, NaiveDateTime, TimeDelta, Timelike, Utc};
use rustix::time::{ClockId, clock_gettime};

use crate::{
    clock::{self, Place},
    prelude::*,
    record::{Record, items_of},
};

const PARTS: &[&str] = &[
    "tm_year", "tm_mon", "tm_mday", "tm_hour", "tm_min", "tm_sec", "tm_wday", "tm_yday", "tm_isdst",
];

fn now() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}

fn read(clock: ClockId) -> Duration {
    let time = clock_gettime(clock);
    let seconds = u64::try_from(time.tv_sec).unwrap_or_default();
    Duration::new(seconds, u32::try_from(time.tv_nsec).unwrap_or_default())
}

fn nanos(time: Duration) -> i128 {
    i128::try_from(time.as_nanos()).unwrap_or(i128::MAX)
}

/// The seconds of an argument as a moment. `None` and nothing are now.
#[expect(
    clippy::cast_possible_truncation,
    reason = "`as` stops at the largest number, and that one has no time"
)]
fn moment(args: &Args) -> Result<NaiveDateTime> {
    let seconds = args
        .float(0, "seconds")?
        .map_or_else(|| Utc::now().timestamp(), |seconds| seconds.floor() as i64);
    DateTime::from_timestamp(seconds, 0)
        .map(|time| time.naive_utc())
        .ok_or_else(|| {
            Error::new(
                "builtins:OverflowError",
                "timestamp out of range for platform time_t",
            )
        })
}

/// `time.struct_time`.
pub(crate) fn parts(clock: NaiveDateTime, zone: Option<&clock::Moment>, summer: i32) -> Val {
    let items = vec![
        clock.year().into(),
        clock.month().into(),
        clock.day().into(),
        clock.hour().into(),
        clock.minute().into(),
        clock.second().into(),
        clock.weekday().num_days_from_monday().into(),
        clock.ordinal().into(),
        summer.into(),
    ];
    let mut record = Record::new("time:struct_time", PARTS, items);
    if let Some(zone) = zone {
        record = record.also(vec![
            ("tm_zone", zone.name.as_str().into()),
            ("tm_gmtoff", zone.offset.num_seconds().into()),
        ]);
    }
    Val::object(record)
}

fn localtime(args: &Args) -> Result<Val> {
    let (utc, place) = (moment(args)?, Place::here());
    let zone = place.at(utc);
    let summer = i32::from(zone.is_summer);
    Ok(parts(utc + zone.offset, Some(&zone), summer))
}

fn gmtime(args: &Args) -> Result<Val> {
    let zone = clock::Moment {
        offset: TimeDelta::zero(),
        name: "GMT".to_owned(),
        is_summer: false,
    };
    Ok(parts(moment(args)?, Some(&zone), 0))
}

/// The time of a `struct_time` or of a tuple with nine numbers.
fn clock_of(value: &Val) -> Result<NaiveDateTime> {
    let items =
        items_of(value).ok_or_else(|| type_error("Tuple or struct_time argument required"))?;
    let numbers: Vec<i64> = items
        .iter()
        .filter_map(|item| i64::try_from(int_of(item)?).ok())
        .collect();
    let [year, month, day, hour, minute, second, ..] = numbers.as_slice() else {
        return Err(type_error("function takes exactly 9 arguments"));
    };
    let year = i32::try_from(*year).unwrap_or(i32::MAX);
    let month = u32::try_from(*month).unwrap_or_default().max(1);
    let start = NaiveDate::from_ymd_opt(year, month, 1)
        .ok_or_else(|| value_error("month out of range"))?
        .and_time(chrono::NaiveTime::MIN);
    // `mktime` takes a day or an hour that is too large and goes on in the next month or day.
    Ok(start
        + TimeDelta::days(day.max(&1) - 1)
        + TimeDelta::hours(*hour)
        + TimeDelta::minutes(*minute)
        + TimeDelta::seconds(*second))
}

#[expect(clippy::cast_precision_loss, reason = "Python gives a float too")]
fn mktime(args: &Args) -> Result<f64> {
    let clock = clock_of(args.need(0, "t")?)?;
    let offset = Place::here().offset(clock, false);
    Ok((clock - offset).and_utc().timestamp() as f64)
}

fn strftime(args: &Args) -> Result<String> {
    let format = args.text(0, "format")?;
    let given = match args.get(1, "t") {
        Some(given) => given.clone(),
        None => localtime(&Args::default())?,
    };
    let clock = clock_of(&given)?;
    let field = |name: &str| given.as_object::<Record>()?.get(name);
    let (offset, name) = if let (Some(offset), Some(name)) = (field("tm_gmtoff"), field("tm_zone"))
    {
        let offset = offset.int().and_then(|offset| i64::try_from(offset).ok());
        (
            TimeDelta::seconds(offset.unwrap_or_default()),
            name.to_text(),
        )
    } else {
        let zone = Place::here().on(clock, false);
        (zone.offset, zone.name)
    };
    Ok(clock::text(clock, Some((offset, &name)), format))
}

fn strptime(args: &Args) -> Result<Val> {
    let format = args.maybe_text(1, "format");
    let format = format.unwrap_or_else(|| "%a %b %d %H:%M:%S %Y".to_owned());
    let (clock, _) = parse(args.text(0, "string")?, &format)?;
    Ok(parts(clock, None, -1))
}

/// `strptime` with the errors of Python.
pub(crate) fn parse(text: &str, format: &str) -> Result<(NaiveDateTime, Option<TimeDelta>)> {
    clock::parse(text, format).map_err(|rest| {
        value_error(match rest {
            Some(rest) => format!("unconverted data remains: {rest}"),
            None => format!(
                "time data {} does not match format {}",
                Val::from(text).repr(),
                Val::from(format).repr()
            ),
        })
    })
}

fn ctime(clock: NaiveDateTime) -> String {
    clock.format("%a %b %e %H:%M:%S %Y").to_string()
}

async fn sleep(args: Args, _: &World) -> Result<()> {
    let seconds = args.need_float(0, "seconds")?;
    if seconds < 0.0 {
        return Err(value_error("sleep length must be non-negative"));
    }
    let time = Duration::try_from_secs_f64(seconds)
        .map_err(|_| value_error("Invalid value NaN (not a number)"))?;
    tokio::time::sleep(time).await;
    Ok(())
}

pub(crate) static NAMES: Names = &[
    (
        "time:time",
        quick!(|_: &Args| Ok::<_, Error>(now().as_secs_f64())),
    ),
    (
        "time:time_ns",
        quick!(|_: &Args| Ok::<_, Error>(nanos(now()))),
    ),
    (
        "time:monotonic",
        quick!(|_: &Args| Ok::<_, Error>(read(ClockId::Monotonic).as_secs_f64())),
    ),
    (
        "time:monotonic_ns",
        quick!(|_: &Args| Ok::<_, Error>(nanos(read(ClockId::Monotonic)))),
    ),
    (
        "time:perf_counter",
        quick!(|_: &Args| Ok::<_, Error>(read(ClockId::Monotonic).as_secs_f64())),
    ),
    (
        "time:perf_counter_ns",
        quick!(|_: &Args| Ok::<_, Error>(nanos(read(ClockId::Monotonic)))),
    ),
    (
        "time:process_time",
        quick!(|_: &Args| Ok::<_, Error>(read(ClockId::ProcessCPUTime).as_secs_f64())),
    ),
    ("time:sleep", calls!(sleep)),
    ("time:localtime", quick!(localtime)),
    ("time:gmtime", quick!(gmtime)),
    ("time:mktime", quick!(mktime)),
    ("time:strftime", quick!(strftime)),
    ("time:strptime", quick!(strptime)),
    (
        "time:ctime",
        quick!(|args: &Args| {
            let utc = moment(args)?;
            Ok::<_, Error>(ctime(utc + Place::here().at(utc).offset))
        }),
    ),
    (
        "time:asctime",
        quick!(|args: &Args| Ok::<_, Error>(ctime(clock_of(args.need(0, "t")?)?))),
    ),
    (
        "time:struct_time",
        class!(
            &["builtins:tuple"],
            quickly!(|args: &Args| {
                let given = args.need(0, "iterable")?;
                Ok::<_, Error>(parts(clock_of(given)?, None, -1))
            })
        ),
    ),
];
