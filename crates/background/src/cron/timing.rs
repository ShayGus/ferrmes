//! When a job runs: the text of a schedule, and the next time of it.

use std::sync::LazyLock;

use chrono::Timelike;
use ferrmes_access::access::ask::{Done, except};
use ferrmes_base::{
    python,
    rules::{HermesError, live::Live},
    time::Moment,
};
use regex::Regex;
use serde_json::{Value, json};

use super::{
    Job,
    clock::{self, aware, oneshot_instant, parse_aware, zone_of},
    crontab::{BadCron, Crontab},
    get, value_error,
    when::{When, Zone},
};

/// How late a job that runs once can start.
pub const ONESHOT_GRACE: f64 = 120.0;
const MIN_GRACE: i64 = 120;
const MAX_GRACE: i64 = 7200;
/// A job this late is still on time, because a busy program can miss a minute or two.
const LATE_AFTER: f64 = 300.0;

static DURATION: LazyLock<Regex> = LazyLock::new(|| {
    python::pattern(r"^(\d*)\s*(m|min|mins|minute|minutes|h|hr|hrs|hour|hours|d|day|days)$")
});
static CLOCK: LazyLock<Regex> =
    LazyLock::new(|| python::pattern(r"^(\d{1,2})(?::(\d{2}))?(am|pm)?$"));
static DATE: LazyLock<Regex> = LazyLock::new(|| python::pattern(r"^\d{4}-\d{2}-\d{2}"));

/// The time of one step of the work.
pub struct Times {
    pub now: When,
    /// The zone in the settings of the profile.
    configured: Option<Zone>,
}

impl Times {
    pub async fn read(near: &Live<'_>) -> Done<Self> {
        Ok(Self {
            now: clock::now(near).await?,
            configured: clock::configured_zone(near).await?,
        })
    }

    /// The same settings at another time.
    pub fn at(&self, now: When) -> Self {
        Self {
            now,
            configured: self.configured.clone(),
        }
    }

    /// The zone that times without another one are in.
    pub const fn home(&self) -> &Zone {
        self.now.zone()
    }
}

fn bad_cron(error: &BadCron) -> HermesError {
    HermesError::new(
        &format!("croniter.croniter:{}", error.class),
        error.text.clone(),
    )
}

/// The expression of a schedule. A person can write another kind of value into the file.
fn crontab(expression: &Value) -> Done<Crontab> {
    let Value::String(text) = expression else {
        let class = python::class_name(expression);
        return Err(HermesError::new(
            "builtins:AttributeError",
            format!("'{class}' object has no attribute 'lower'"),
        ));
    };
    Crontab::read(text).map_err(|error| bad_cron(&error))
}

/// `compute_next_run(schedule, last_run, timezone=timezone)`: the text of the next time, or `None` when there is none.
pub async fn next_run(
    near: &Live<'_>,
    times: &Times,
    schedule: &Value,
    last_run: &Value,
    timezone: &Value,
) -> Done<Option<String>> {
    let Value::Object(schedule) = schedule else {
        return Ok(None);
    };
    let kind = get(schedule, "kind").as_str().unwrap_or_default();
    let job_zone = zone_of(near, timezone).await?;
    if kind == "once" {
        let run = oneshot_run(near, times, schedule, last_run, job_zone.as_ref()).await?;
        return Ok(run.map(|run| python::str_of(&run)));
    }
    let last = if python::is_true(last_run) {
        parse_aware(near, last_run, times.home()).await?
    } else {
        None
    };
    let base = last.unwrap_or_else(|| times.now.clone());
    match kind {
        "interval" => {
            let minutes = get(schedule, "minutes");
            if minutes.is_null() {
                return Ok(None);
            }
            let minutes = match minutes {
                Value::Number(_) | Value::Bool(_) => python::number(minutes),
                _ => None,
            };
            let Some(minutes) = minutes else {
                let class = python::class_name(get(schedule, "minutes"));
                return Err(HermesError::new(
                    "builtins:TypeError",
                    format!("unsupported type for timedelta minutes component: {class}"),
                ));
            };
            Ok(Some(base.after(minutes * 60.0).iso()))
        }
        "cron" => {
            let expression = get(schedule, "expr");
            if !python::is_true(expression) {
                return Ok(None);
            }
            let zone = job_zone.or_else(|| times.configured.clone());
            let zone = zone.as_ref().unwrap_or_else(|| base.zone());
            next_cron(expression, &base, zone).map(Some)
        }
        _ => Ok(None),
    }
}

/// The next time of an expression on the clock of a zone. An hour that comes two times in autumn has two moments.
fn next_cron(expression: &Value, base: &When, zone: &Zone) -> Done<String> {
    let cron = crontab(expression)?;
    let next = |from| {
        cron.next_on_clock(from).ok_or_else(|| {
            HermesError::new(
                "croniter.croniter:CroniterBadDateError",
                "failed to find next date",
            )
        })
    };
    let mut wall = next(base.in_zone(zone).clock())?;
    for _ in 0..2 {
        for is_second in [false, true] {
            let time = When::on_clock(wall, zone, is_second);
            if time > *base {
                return Ok(time.iso());
            }
        }
        wall = next(wall)?;
    }
    Ok(When::on_clock(wall, zone, false).iso())
}

/// `_recoverable_oneshot_run_at`: the time of a job that runs once, when it can still start.
pub async fn oneshot_run(
    near: &Live<'_>,
    times: &Times,
    schedule: &Job,
    last_run: &Value,
    job_zone: Option<&Zone>,
) -> Done<Option<Value>> {
    if get(schedule, "kind") != "once" || python::is_true(last_run) {
        return Ok(None);
    }
    let run_at = get(schedule, "run_at");
    if !python::is_true(run_at) {
        return Ok(None);
    }
    let time = oneshot_instant(near, run_at, job_zone, times.home()).await?;
    Ok(time
        .filter(|time| times.now.since(time) <= ONESHOT_GRACE)
        .map(|_| run_at.clone()))
}

/// `_schedule_cadence_seconds(schedule)`: about how long it is from one run to the next one.
pub fn cadence(times: &Times, schedule: &Value) -> Option<f64> {
    let schedule = schedule.as_object()?;
    match get(schedule, "kind").as_str()? {
        "interval" => {
            let minutes = get(schedule, "minutes");
            python::is_true(minutes)
                .then(|| python::number(minutes))
                .flatten()
                .map(|minutes| minutes * 60.0)
        }
        "cron" => {
            let expression = get(schedule, "expr");
            if !python::is_true(expression) {
                return None;
            }
            let cron = crontab(expression).ok()?;
            let first = cron.next(&times.now)?;
            let gap = cron.next(&first)?.since(&first);
            (gap > 0.0).then_some(gap)
        }
        _ => None,
    }
}

/// `_compute_grace_seconds(schedule, minutes)`: how late a job can be and still run.
pub async fn grace(near: &Live<'_>, times: &Times, schedule: &Value, minutes: &Value) -> Done<i64> {
    if let Some(own) = clock::grace_override(near, minutes).await? {
        return Ok(own.max(MIN_GRACE));
    }
    Ok(match cadence(times, schedule) {
        Some(period) if period != 0.0 => half(period),
        _ => MIN_GRACE,
    })
}

/// Half of a period, in the limits of the grace.
#[expect(
    clippy::cast_possible_truncation,
    reason = "`as` keeps a too large number at the end of the range"
)]
pub fn half(period: f64) -> i64 {
    (period as i64).div_euclid(2).clamp(MIN_GRACE, MAX_GRACE)
}

/// `_classify_dispatch_lateness(lateness, grace)`.
pub fn lateness_kind(lateness: f64, grace: f64) -> &'static str {
    if lateness > grace {
        "catch_up"
    } else if lateness > LATE_AFTER {
        "late"
    } else {
        "on_time"
    }
}

/// `_cron_next_run_matches_expr(schedule, time)`: whether the expression has this time. A schedule that nobody can
/// check counts as good.
pub fn fits(schedule: &Value, time: &When) -> bool {
    let Some(schedule) = schedule.as_object() else {
        return true;
    };
    let expression = get(schedule, "expr");
    if get(schedule, "kind") != "cron" || !python::is_true(expression) {
        return true;
    }
    let Ok(cron) = Crontab::read(&python::str_of(expression)) else {
        return true;
    };
    cron.previous(&time.after(1.0))
        .is_none_or(|last| last.since(time).abs() < 1.0)
}

/// Why a time in the file is not one of the expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stale {
    /// It is one.
    Fits,
    /// The zone of the profile changed.
    ZoneChanged,
    /// Somebody changed the expression in the file.
    Edited,
}

/// `_classify_stale_cron_next_run(schedule, raw, time)`.
pub fn why_stale(schedule: &Value, raw: &Moment, time: &When) -> Stale {
    if fits(schedule, time) {
        return Stale::Fits;
    }
    let raw = When::from_moment(*raw);
    match raw {
        Some(raw) if raw.clock() != time.clock() && fits(schedule, &raw) => Stale::ZoneChanged,
        _ => Stale::Edited,
    }
}

/// `parse_duration(text)`: minutes.
pub fn duration(text: &str) -> Done<i64> {
    let text = python::strip(text).to_lowercase();
    let found = DURATION.captures(&text).and_then(|found| {
        let count = match found.get(1)?.as_str() {
            "" => 1,
            count => python::integer(count)?,
        };
        let minutes = match found.get(2)?.as_str().chars().next()? {
            'm' => 1,
            'h' => 60,
            _ => 1440,
        };
        count.checked_mul(minutes)
    });
    found.ok_or_else(|| {
        value_error(format!(
            "Invalid duration: '{text}'. Use format like '30m', '2h', '1d', or a bare unit like 'hour' (defaults to 1)."
        ))
    })
}

/// `_parse_clock_time(text)`: the hour and the minute.
pub fn clock_time(text: &str) -> Option<(u32, u32)> {
    let text = python::strip(text).to_lowercase().replace(' ', "");
    match text.as_str() {
        "" => return None,
        "noon" | "midday" => return Some((12, 0)),
        "midnight" => return Some((0, 0)),
        _ => {}
    }
    let found = CLOCK.captures(&text)?;
    let read = |index| {
        let part: Option<regex::Match<'_>> = found.get(index);
        part.map_or(Some(0), |part| {
            u32::try_from(python::integer(part.as_str())?).ok()
        })
    };
    let (mut hour, minute) = (read(1)?, read(2)?);
    if let Some(half) = found.get(3) {
        if !(1..=12).contains(&hour) {
            return None;
        }
        hour = hour % 12 + if half.as_str() == "pm" { 12 } else { 0 };
    }
    (hour <= 23 && minute <= 59).then_some((hour, minute))
}

/// The number of a day in an expression, by its name.
fn weekday(name: &str) -> Option<&'static str> {
    Some(match name {
        "sunday" | "sun" => "0",
        "monday" | "mon" => "1",
        "tuesday" | "tue" | "tues" => "2",
        "wednesday" | "wed" | "weds" => "3",
        "thursday" | "thu" | "thur" | "thurs" => "4",
        "friday" | "fri" => "5",
        "saturday" | "sat" => "6",
        _ => return None,
    })
}

/// `_natural_every_to_cron(rest)`: the expression of `monday, wednesday at 9am`.
pub fn natural(rest: &str) -> Option<String> {
    let text = rest.to_lowercase().replace(',', " ");
    let words: Vec<&str> = python::words(&text).collect();
    let (days, rest) = match *words.first()? {
        "day" | "daily" | "everyday" => ("*".to_owned(), &words[1..]),
        "weekday" | "weekdays" => ("1-5".to_owned(), &words[1..]),
        "weekend" | "weekends" => ("0,6".to_owned(), &words[1..]),
        _ => {
            let is_day = |word: &&str| *word == "and" || weekday(word).is_some();
            let count = words.iter().take_while(|word| is_day(word)).count();
            let mut days: Vec<&str> = Vec::new();
            for day in words[..count].iter().filter_map(|word| weekday(word)) {
                if !days.contains(&day) {
                    days.push(day);
                }
            }
            if days.is_empty() {
                return None;
            }
            (days.join(","), &words[count..])
        }
    };
    let rest = rest.strip_prefix(&["at"]).unwrap_or(rest);
    if rest.is_empty() {
        return None;
    }
    let (hour, minute) = clock_time(&rest.join(" "))?;
    Some(format!("{minute} {hour} * * {days}"))
}

fn cron_schedule(expression: &str, shown: &str, label: &str) -> Done<Value> {
    match Crontab::read(expression) {
        Ok(_) => Ok(json!({"kind": "cron", "expr": expression, "display": shown})),
        Err(error) => Err(value_error(format!("Invalid {label} '{shown}': {error}"))),
    }
}

fn interval_schedule(minutes: i64) -> Value {
    json!({"kind": "interval", "minutes": minutes, "display": format!("every {minutes}m")})
}

/// `parse_schedule(text, timezone=timezone)`. `timezone` is a job or the name of a zone.
pub async fn parse(near: &Live<'_>, text: &str, timezone: &Value) -> Done<Value> {
    let text = python::strip(text);
    let lower = text.to_lowercase();
    let after_every = lower
        .starts_with("every ")
        .then(|| python::strip(text.get(6..).unwrap_or_default()));
    if let Some(expression) = natural(after_every.unwrap_or(&lower)) {
        return cron_schedule(&expression, text, "schedule");
    }
    if let Some(rest) = after_every {
        return duration(rest).map(interval_schedule);
    }
    let parts: Vec<&str> = python::words(text).collect();
    let is_field = |part: &&str| {
        part.chars().all(|letter| {
            letter.is_ascii_alphabetic() || letter.is_numeric() || "*-,/".contains(letter)
        })
    };
    if parts.len() >= 5 && parts[..5].iter().all(is_field) {
        return cron_schedule(text, text, "cron expression");
    }
    if text.contains('T') || DATE.is_match(text) {
        return at_time(near, text, timezone).await;
    }
    if lower.starts_with("in ") {
        let rest = python::strip(text.get(3..).unwrap_or_default());
        let minutes = duration(rest).map_err(|_| {
            value_error(format!(
                "Invalid duration '{rest}' after 'in '. Use e.g. 'in 30m', 'in 2h'."
            ))
        })?;
        let now = clock::now(near).await?;
        #[expect(
            clippy::cast_precision_loss,
            reason = "Python counts seconds as a float too"
        )]
        let time = now.after(minutes as f64 * 60.0);
        return Ok(
            json!({"kind": "once", "run_at": time.iso(), "display": format!("once in {rest}")}),
        );
    }
    if let Ok(minutes) = duration(text) {
        return Ok(interval_schedule(minutes));
    }
    Err(value_error(format!(
        "Invalid schedule '{text}'. Use:\n  - Interval: '30m', 'every 30m', 'every 2h' (recurring)\n  \
         - One-shot delay: 'in 30m', 'in 2h' (fires once)\n  \
         - Weekly/daily: 'every monday 9am', 'weekdays at 9am' (recurring)\n  \
         - Cron: '0 9 * * *' (cron expression)\n  \
         - Timestamp: '2026-02-03T14:00:00' (one-shot at time)"
    )))
}

/// A schedule for one time. Without a zone it is on the clock of the job or of the profile.
async fn at_time(near: &Live<'_>, text: &str, timezone: &Value) -> Done<Value> {
    let Some(moment) = Moment::from_iso(text) else {
        let read = near.function::<Value>("datetime:datetime.fromisoformat", [text]);
        let error = match except(read.await)? {
            Err(error) => error.text(),
            Ok(_) => format!("Invalid isoformat string: {}", python::quoted(text)),
        };
        return Err(value_error(format!("Invalid timestamp '{text}': {error}")));
    };
    let time = match When::from_moment(moment) {
        Some(time) => time,
        None => {
            let timezone = timezone.get("timezone").unwrap_or(timezone);
            let zone = match zone_of(near, timezone).await? {
                Some(zone) => zone,
                None => clock::now(near).await?.zone().clone(),
            };
            When::on_clock(moment.clock(), &zone, false)
        }
    };
    let shown = time.clock().format("%Y-%m-%d %H:%M");
    Ok(json!({"kind": "once", "run_at": time.iso(), "display": format!("once at {shown}")}))
}

/// `normalize_repeat_value(value)`.
pub fn repeat(value: &Value) -> Done<Option<i64>> {
    let count = match value {
        Value::Null => return Ok(None),
        Value::String(text) => match python::strip(text).to_lowercase().as_str() {
            "forever" | "infinite" | "inf" | "none" | "" => return Ok(None),
            "once" | "one" | "1x" => return Ok(Some(1)),
            text => python::integer(text).ok_or_else(|| {
                value_error(format!(
                    "Invalid repeat value {}: use an integer, 'forever', or 'once'.",
                    python::repr(value)
                ))
            })?,
        },
        value => match python::number(value) {
            // `0.5` is more than nothing, and the whole number of it is 0.
            Some(number) if number <= 0.0 => return Ok(None),
            _ => python::whole_number(value).ok_or_else(|| {
                HermesError::new(
                    "builtins:TypeError",
                    format!(
                        "'<=' not supported between instances of '{}' and 'int'",
                        python::class_name(value)
                    ),
                )
            })?,
        },
    };
    Ok(Some(count).filter(|count| *count > 0 || !value.is_string()))
}

/// Whether a job runs again and again.
pub fn is_recurring(job: &Job) -> bool {
    let kind = get(job, "schedule").get("kind").and_then(Value::as_str);
    matches!(kind, Some("cron" | "interval"))
}

/// `time.strftime("%H:%M:%S")`.
pub fn short_clock(time: &When) -> String {
    let clock = time.clock();
    format!(
        "{:02}:{:02}:{:02}",
        clock.hour(),
        clock.minute(),
        clock.second()
    )
}

/// A time in the file, for a step that needs it to be one. The error is the one of Python.
pub async fn read_time(near: &Live<'_>, value: &Value, zone: &Zone) -> Done<(Moment, When)> {
    let moment = value.as_str().and_then(Moment::from_iso);
    let moment = moment.ok_or_else(|| clock::no_time(value))?;
    Ok((moment, aware(near, moment, zone).await?))
}
