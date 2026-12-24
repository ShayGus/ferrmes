//! The clock of the timed jobs, and the settings of one job for it: `cron/jobs_time.py` of Hermes and the time
//! functions of `cron/jobs.py`.

use chrono::TimeDelta;
use ferrmes_access::access::ask::{Done, ask, must};
use ferrmes_base::{
    python,
    rules::{HermesError, live::Live, values::Plain},
    time::Moment,
};
use serde_json::{Value, json};

use super::{
    Job, log_to, value_error,
    when::{When, Zone},
};

pub const MAX_GRACE_MINUTES: i64 = 24 * 60;
/// The longest late start that a job can ask for.
pub const MAX_JITTER_SECONDS: i64 = 3600;

/// The time now, in the zone of the profile.
pub async fn now(near: &Live<'_>) -> Done<When> {
    now_of(near, "cron.jobs:_hermes_now").await
}

/// The same for a module that has its own name for the clock.
pub async fn now_of(near: &Live<'_>, clock: &str) -> Done<When> {
    when(&must(near.made_by(clock, ()).await?)?).await
}

/// An aware `datetime` of Python.
pub async fn when(time: &Live<'_>) -> Done<When> {
    let text: String = time.call("isoformat", ()).await?;
    let zone = match time.child("tzinfo").await? {
        Some(zone) => zone.known_field::<String>("key").await?,
        None => None,
    };
    let time = When::from_iso(&text).ok_or_else(|| {
        value_error(format!(
            "Invalid isoformat string: {}",
            python::quoted(&text)
        ))
    })?;
    Ok(match zone.as_deref().and_then(Zone::named) {
        Some(zone) => time.in_zone(&zone),
        None => time,
    })
}

/// The zone in the settings of the profile. `None` is the zone of the computer.
pub async fn configured_zone(near: &Live<'_>) -> Done<Option<Zone>> {
    let Some(zone) = near.made_by("cron.jobs:get_timezone", ()).await? else {
        return Ok(None);
    };
    let name: Option<String> = zone.known_field("key").await?;
    Ok(name.as_deref().and_then(Zone::named))
}

/// How far the clock of the computer is before the one of UTC now.
async fn local_offset(near: &Live<'_>) -> Done<TimeDelta> {
    let now = must(near.made_by("time:localtime", ()).await?)?;
    Ok(TimeDelta::seconds(now.field("tm_gmtoff").await?))
}

/// `_ensure_aware(moment, zone)`: an old time without a zone is one of the clock of the computer.
pub async fn aware(near: &Live<'_>, moment: Moment, zone: &Zone) -> Done<When> {
    if let Some(time) = When::from_moment(moment) {
        return Ok(time.in_zone(zone));
    }
    let offset = local_offset(near).await?;
    let utc = (moment.clock() - offset).and_utc();
    Ok(When::of(utc, zone))
}

/// `_parse_aware(value, zone)`: `None` is something that is no time.
pub async fn parse_aware(near: &Live<'_>, value: &Value, zone: &Zone) -> Done<Option<When>> {
    match value.as_str().and_then(Moment::from_iso) {
        Some(moment) => aware(near, moment, zone).await.map(Some),
        None => Ok(None),
    }
}

/// `scheduled_instant(value)`: the text of the time in UTC, or `None` for a text without a zone.
pub fn instant(value: &Value) -> Option<String> {
    let moment = Moment::from_iso(value.as_str()?)?;
    let time = When::from_moment(moment)?;
    Some(time.in_zone(&Zone::UTC).iso())
}

/// `oneshot_instant(value, zone)`: a time without a zone is on the clock of the zone of the job.
pub async fn oneshot_instant(
    near: &Live<'_>,
    value: &Value,
    job_zone: Option<&Zone>,
    home: &Zone,
) -> Done<Option<When>> {
    let Some(moment) = Moment::from_iso(&python::str_of(value)) else {
        return Ok(None);
    };
    match job_zone {
        Some(zone) if moment.offset().is_none() => {
            Ok(Some(When::on_clock(moment.clock(), zone, false)))
        }
        zone => aware(near, moment, zone.unwrap_or(home)).await.map(Some),
    }
}

/// `zone_for_job(job)`: the zone that a job has for itself. A wrong name gives one line in the log.
pub async fn zone_of_job(near: &Live<'_>, job: &Job) -> Done<Option<Zone>> {
    zone_of(near, job.get("timezone").unwrap_or(&Value::Null)).await
}

/// The same for the value itself.
pub async fn zone_of(near: &Live<'_>, value: &Value) -> Done<Option<Zone>> {
    let Some(name) = value
        .as_str()
        .map(python::strip)
        .filter(|name| !name.is_empty())
    else {
        return Ok(None);
    };
    let zone = Zone::named(name);
    if zone.is_none() {
        warn_once(near, "timezone", value, &no_zone(name)).await?;
    }
    Ok(zone)
}

/// The text of the error of `ZoneInfo(name)`.
fn no_zone(name: &str) -> String {
    if name.starts_with('/') {
        return format!("ZoneInfo keys may not be absolute paths, got: {name}");
    }
    python::quoted(&format!("No time zone found with key {name}"))
}

async fn warn_once(near: &Live<'_>, kind: &str, value: &Value, detail: &str) -> Done<()> {
    let shown = python::repr(value);
    let key = format!("{kind}:{shown}");
    let warned = near.other("cron.jobs_time:_warned");
    if warned.call("__contains__", [&key]).await? {
        return Ok(());
    }
    warned.call::<Value>("add", [&key]).await?;
    let text = format!(
        "Job {kind} {shown} is invalid ({detail}); falling back to the profile setting. Fix or clear it with \
         `hermes cron edit`."
    );
    log_to(near, "cron.jobs_time", "warning", &text).await
}

/// `grace_seconds_override(minutes)`: a wrong value gives one line in the log and counts as no value.
pub async fn grace_override(near: &Live<'_>, minutes: &Value) -> Done<Option<i64>> {
    match grace_minutes(minutes) {
        Ok(minutes) => Ok(minutes.map(|minutes| minutes * 60)),
        Err(error) => {
            warn_once(near, "grace_minutes", minutes, &error.text()).await?;
            Ok(None)
        }
    }
}

/// `normalize_timezone(value)`.
pub fn timezone(value: &Value) -> Done<Option<String>> {
    let name = match value {
        Value::Null => return Ok(None),
        Value::String(name) => python::strip(name),
        other => {
            return Err(value_error(format!(
                "timezone must be an IANA name such as 'Asia/Hong_Kong', not {}.",
                python::class_name(other)
            )));
        }
    };
    if name.is_empty() {
        return Ok(None);
    }
    if Zone::named(name).is_some() {
        return Ok(Some(name.to_owned()));
    }
    Err(value_error(format!(
        "Unknown timezone {}. Use an IANA key from `zoneinfo.available_timezones()`, e.g. 'Asia/Hong_Kong'.",
        python::quoted(name)
    )))
}

/// `normalize_grace_minutes(value)`.
pub fn grace_minutes(value: &Value) -> Done<Option<i64>> {
    let wrong = || {
        value_error(format!(
            "grace_minutes must be a whole number of minutes, not {}.",
            python::repr(value)
        ))
    };
    let minutes = match value {
        Value::Null => return Ok(None),
        Value::Bool(_) => {
            return Err(value_error(
                "grace_minutes must be a whole number of minutes (0 = never catch up), not a boolean.",
            ));
        }
        Value::String(text) if python::strip(text).is_empty() => return Ok(None),
        Value::String(text) => {
            let digits = python::strip(text).trim_start_matches(['+', '-']);
            if digits.is_empty() || !digits.chars().all(char::is_numeric) {
                return Err(wrong());
            }
            python::integer(text).ok_or_else(wrong)?
        }
        value => whole(value).ok_or_else(wrong)?,
    };
    if (0..=MAX_GRACE_MINUTES).contains(&minutes) {
        return Ok(Some(minutes));
    }
    Err(value_error(format!(
        "grace_minutes must be between 0 and {MAX_GRACE_MINUTES} (0 = never catch up), got {minutes}."
    )))
}

/// `normalize_jitter_seconds(value)`.
pub fn jitter_seconds(value: &Value) -> Done<Option<i64>> {
    let wrong = || {
        value_error(format!(
            "jitter_seconds must be a whole number of seconds, not {}.",
            python::repr(value)
        ))
    };
    let seconds = match value {
        Value::Null => return Ok(None),
        Value::Bool(_) => {
            return Err(value_error(
                "jitter_seconds must be a whole number of seconds, not a boolean.",
            ));
        }
        Value::String(text) if python::strip(text).is_empty() => return Ok(None),
        Value::String(text) => {
            if !python::strip(text).chars().all(char::is_numeric) {
                return Err(wrong());
            }
            python::integer(text).ok_or_else(wrong)?
        }
        value => whole(value).ok_or_else(wrong)?,
    };
    if (0..=MAX_JITTER_SECONDS).contains(&seconds) {
        return Ok(Some(seconds).filter(|seconds| *seconds != 0));
    }
    Err(value_error(format!(
        "jitter_seconds must be between 0 and {MAX_JITTER_SECONDS} (0 = no jitter), got {seconds}."
    )))
}

/// A whole number, also one that is written as `3.0`.
fn whole(value: &Value) -> Option<i64> {
    if let Some(number) = value.as_i64() {
        return Some(number);
    }
    let number = value.as_f64().filter(|number| number.fract() == 0.0)?;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the check keeps it in the range"
    )]
    (number.abs() < 1e15).then_some(number as i64)
}

/// `prune_inherited_knobs(job)`: a setting without a value is not in the job.
pub fn drop_empty_settings(job: &mut Job) {
    for name in ["timezone", "jitter_seconds"] {
        if job.get(name).is_some_and(|value| !python::is_true(value)) {
            job.shift_remove(name);
        }
    }
    if job.get("grace_minutes").is_some_and(Value::is_null) {
        job.shift_remove("grace_minutes");
    }
}

/// `cron_env_setting(name)`: a variable, from the secrets of the profile when one program serves many of them.
pub async fn setting(near: &Live<'_>, name: &str, default: &str) -> Done<String> {
    if !ask::<bool>(near, "cron.env_settings:is_multiplex_active", json!([])).await? {
        let value: Option<String> = ask(near, "os:getenv", json!([name])).await?;
        return Ok(value
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| default.to_owned()));
    }
    let scope = match near
        .made_by("cron.env_settings:current_secret_scope", ())
        .await?
    {
        Some(scope) => scope,
        None => {
            let home = near
                .made_by("cron.env_settings:get_hermes_home", ())
                .await?;
            must(
                near.made_by("cron.env_settings:build_profile_secret_scope", [home])
                    .await?,
            )?
        }
    };
    let Plain(value) = scope.call("get", [name]).await?;
    Ok(match value {
        Value::Null => default.to_owned(),
        value => python::str_of(&value),
    })
}

/// The error of a value that is no time, as `datetime.fromisoformat` has it.
pub fn no_time(value: &Value) -> HermesError {
    match value {
        Value::String(text) => value_error(format!(
            "Invalid isoformat string: {}",
            python::quoted(text)
        )),
        _ => HermesError::new("builtins:TypeError", "fromisoformat: argument must be str"),
    }
}
