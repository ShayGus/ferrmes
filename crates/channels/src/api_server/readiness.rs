//! Read-only readiness checks from gateway/readiness.py and gateway/status.py
//! in Hermes v1.0.8. See test-kit/HERMES-LICENSE.

mod config;
use std::{fmt::Write as _, fs, io, path::Path};

use chrono::{DateTime, NaiveDate, Utc};
use ferrmes_storage::{StorageProbe, Store};
use serde_json::{Map, Value, json};

use super::{ApiProfile, ApiWork, metrics::timestamp};
use crate::{HERMES_VERSION, python};

pub(super) type Usage = fn(&Path) -> io::Result<Disk>;

pub(super) struct Disk {
    pub(super) total: u64,
    pub(super) free: u64,
    pub(super) used: u64,
}

pub(super) fn usage(home: &Path) -> io::Result<Disk> {
    let info = rustix::fs::statvfs(home)?;
    Ok(Disk {
        total: info.f_blocks * info.f_frsize,
        free: info.f_bavail * info.f_frsize,
        used: (info.f_blocks - info.f_bfree) * info.f_frsize,
    })
}

fn status(ok: bool) -> &'static str {
    if ok { "ok" } else { "degraded" }
}

fn problem(error: &io::Error) -> &'static str {
    match error.kind() {
        io::ErrorKind::NotFound => "FileNotFoundError",
        io::ErrorKind::PermissionDenied => "PermissionError",
        io::ErrorKind::InvalidData => "UnicodeDecodeError",
        io::ErrorKind::IsADirectory => "IsADirectoryError",
        io::ErrorKind::NotADirectory => "NotADirectoryError",
        _ => "OSError",
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "shutil.disk_usage divides the byte counts as Python floats"
)]
fn disk(usage: io::Result<Disk>) -> Value {
    let info = match usage {
        Ok(info) => info,
        Err(error) => return json!({"status":"degraded", "detail":problem(&error)}),
    };
    let percent = if info.total == 0 {
        0.0
    } else {
        info.used as f64 / info.total as f64 * 100.0
    };
    let percent = format!("{percent:.1}").parse::<f64>().unwrap_or(percent);
    json!({"status":status(percent<90.0),"used_percent":percent,"free_bytes":info.free})
}

fn state_db(result: StorageProbe) -> Value {
    let detail = match result {
        StorageProbe::Ready => return json!({"status":"ok"}),
        StorageProbe::NotInitialized => return json!({"status":"ok","detail":"not initialized"}),
        StorageProbe::Corrupt => "corrupt",
        StorageProbe::DatabaseError => "DatabaseError",
        StorageProbe::OperationalError => "OperationalError",
    };
    json!({"status":"degraded","detail":detail})
}

fn session_store(runtime: &Value, db: StorageProbe) -> Value {
    if db == StorageProbe::Corrupt {
        return json!({"status":"unavailable","detail":"corrupt"});
    }
    let state = match runtime["session_store"]["status"].as_str() {
        Some(state @ ("ok" | "retrying" | "unavailable")) => state,
        _ if matches!(db, StorageProbe::Ready | StorageProbe::NotInitialized) => "ok",
        _ => "unavailable",
    };
    json!({"status":state})
}

fn gateway(runtime: &Value, platforms: &Map<String, Value>) -> Value {
    let state = runtime["gateway_state"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or("unknown");
    let connected = platforms
        .values()
        .filter(|value| {
            value["state"]
                .as_str()
                .filter(|s| !s.is_empty())
                .or_else(|| value["status"].as_str())
                .is_some_and(|s| {
                    matches!(s.to_lowercase().as_str(), "connected" | "running" | "ok")
                })
        })
        .count();
    json!({"status":status(matches!(state,"running"|"draining")), "state":state,
           "connected_platforms":connected, "platforms":platforms.len()})
}

fn iso_clock(value: &str) -> Option<(u32, u32, u32, u32)> {
    let (whole, fraction) = match value.split_once(['.', ',']) {
        Some((whole, fraction))
            if !fraction.is_empty() && fraction.bytes().all(|b| b.is_ascii_digit()) =>
        {
            (whole, fraction)
        }
        Some(_) => return None,
        None => (value, ""),
    };
    let digits = whole.replace(':', "");
    if !matches!(digits.len(), 2 | 4 | 6)
        || !digits.bytes().all(|b| b.is_ascii_digit())
        || (whole.contains(':') && !whole.split(':').all(|s| s.len() == 2))
    {
        return None;
    }
    let digits = format!("{digits:0<6}");
    let micros = format!("{:0<6}", &fraction[..fraction.len().min(6)]);
    Some((
        digits[..2].parse().ok()?,
        digits[2..4].parse().ok()?,
        digits[4..].parse().ok()?,
        micros.parse().ok()?,
    ))
}

fn parsed_time(input: &str) -> Option<String> {
    let raw = python::strip(input);
    let date_len = match raw.as_bytes().get(4) {
        Some(b'-') if raw.get(5..6) == Some("W") => {
            if raw.get(8..9) == Some("-") {
                10
            } else {
                8
            }
        }
        Some(b'-') => 10,
        Some(b'W') => {
            if raw.as_bytes().get(7).is_some_and(u8::is_ascii_digit) {
                8
            } else {
                7
            }
        }
        _ => 8,
    };
    let date = raw.get(..date_len)?;
    let day = if date.contains('W') {
        let mut week = date.replace('-', "");
        if week.len() == 7 {
            week.push('1');
        }
        NaiveDate::parse_from_str(&week, "%GW%V%u").ok()?
    } else {
        NaiveDate::parse_from_str(date, if date_len == 8 { "%Y%m%d" } else { "%Y-%m-%d" }).ok()?
    };
    if date.starts_with("0000") {
        return None;
    }
    if raw.len() == date_len {
        return Some(timestamp(&day.and_hms_opt(0, 0, 0)?.and_utc()));
    }
    let mut rest = raw[date_len..].chars();
    rest.next()?;
    let time = rest.as_str();
    let (clock, zone) = time.split_at(time.find(['Z', 'z', '+', '-']).unwrap_or(time.len()));
    let (hour, minute, second, micros) = iso_clock(clock)?;
    let local = timestamp(
        &day.and_hms_micro_opt(hour, minute, second, micros)?
            .and_utc(),
    );
    if zone.is_empty() || zone.eq_ignore_ascii_case("Z") {
        return Some(local);
    }
    let sign = zone.chars().next()?;
    if !matches!(sign, '+' | '-') {
        return None;
    }
    let (hour, minute, second, micros) = iso_clock(&zone[1..])?;
    let seconds = hour * 3600 + minute * 60 + second;
    if seconds >= 86400 {
        return None;
    }
    if seconds == 0 {
        return Some(local);
    }
    let mut result = format!(
        "{}{sign}{:02}:{:02}",
        local.strip_suffix("+00:00")?,
        seconds / 3600,
        seconds / 60 % 60
    );
    if !seconds.is_multiple_of(60) || micros != 0 {
        write!(result, ":{:02}", seconds % 60).ok()?;
    }
    if micros != 0 {
        write!(result, ".{micros:06}").ok()?;
    }
    Some(result)
}

fn updated_at(value: &Value, now: DateTime<Utc>) -> Option<String> {
    if let Some(text) = value.as_str() {
        return parsed_time(text);
    }
    let micros: i64 = format!("{:.0}", value.as_f64()? * 1_000_000.0)
        .parse()
        .ok()?;
    if !(946_684_800_000_000..=now.timestamp_micros() + 86_400_000_000).contains(&micros) {
        return None;
    }
    Some(timestamp(&DateTime::from_timestamp_micros(micros)?))
}

fn runtime_file(path: &Path) -> Value {
    // Like _read_json_file, the absence of a usable snapshot is itself an
    // expected condition on startup. It leaves the gateway check degraded.
    fs::read_to_string(path)
        .ok()
        .and_then(|text| {
            crate::web_client::json::parse(text.trim_start_matches('\u{feff}').trim()).ok()
        })
        .filter(Value::is_object)
        .unwrap_or(Value::Null)
}

pub(super) fn detailed(
    profile: &ApiProfile,
    path: &Path,
    work: ApiWork,
    metrics: &Value,
    now: DateTime<Utc>,
    pid: u32,
    usage: Usage,
) -> Value {
    let runtime = runtime_file(path);
    let state = &runtime["gateway_state"];
    let drainable = matches!(state.as_str(), Some("running" | "degraded"));
    let active = python::as_integer(&runtime["active_agents"])
        .unwrap_or_default()
        .max(0);
    let db = Store::probe(&profile.home.join("state.db"));
    let mut platforms = runtime["platforms"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    let checks = json!({
        "state_db":state_db(db),
        "session_store":session_store(&runtime, db),
        "config":config::check(profile),
        "model":{"status":status(!python::strip(&profile.model).is_empty())},
        "disk":disk(usage(&profile.home)),
        "gateway":gateway(&runtime, &platforms),
        "background_queues":{
            "status":"ok","active_api_runs":work.structured_runs,
            "process_completions":work.process_completions,"active_delegations":work.active_delegations,
        },
    });
    let overall = status(
        checks
            .as_object()
            .is_some_and(|checks| checks.values().all(|v| v["status"] == "ok")),
    );
    // The live numbers overlay the file only after counting its platforms.
    let mut api = platforms
        .get("api_server")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    api.entry("state")
        .or_insert_with(|| Value::from("connected"));
    api.insert("metrics".to_owned(), metrics.clone());
    platforms.insert("api_server".to_owned(), Value::Object(api));
    json!({
        "status":overall, "readiness":{"status":overall,"checks":checks}, "platform":"hermes-agent",
        "version":HERMES_VERSION, "gateway_state":state, "platforms":platforms,
        "api_server":metrics, "metrics_today":metrics["metrics_today"], "last_heartbeat":metrics["last_heartbeat"],
        "active_agents":active, "gateway_busy":drainable && active > 0, "gateway_drainable":drainable,
        "exit_reason":runtime["exit_reason"], "updated_at":updated_at(&runtime["updated_at"], now), "pid":pid
    })
}

#[cfg(test)]
#[test]
fn hermes_minute_offsets_keep_the_zone() {
    for (input, expected) in [
        ("2026-02-03T10:00:00z", "2026-02-03T10:00:00+00:00"),
        (
            "2026-02-03T10:00:00+05:30:15",
            "2026-02-03T10:00:00+05:30:15",
        ),
        (
            "20260203T1000-053015,25",
            "2026-02-03T10:00:00-05:30:15.250000",
        ),
        ("20260203T100000Z", "2026-02-03T10:00:00+00:00"),
        ("2026-02-03T10:00Z", "2026-02-03T10:00:00+00:00"),
        ("2026-02-03 10:00-05:30", "2026-02-03T10:00:00-05:30"),
    ] {
        assert_eq!(parsed_time(input).as_deref(), Some(expected));
    }
}

#[test]
fn hermes_detailed_health_preserves_offset_seconds() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("gateway_state.json");
    fs::write(&path, r#"{"updated_at":"2026-02-03T10:00:00+05:30:15"}"#).unwrap();
    let profile = ApiProfile {
        home: root.path().to_owned(),
        model: "test".into(),
        key: None,
        config_unavailable: false,
    };
    let result = detailed(
        &profile,
        &path,
        ApiWork::default(),
        &json!({}),
        DateTime::UNIX_EPOCH,
        1,
        usage,
    );
    assert_eq!(result["updated_at"], "2026-02-03T10:00:00+05:30:15");
}
