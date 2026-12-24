//! What the gateway writes into its log when somebody stops it: who asked for it, and how busy the computer is. It is
//! `gateway/shutdown_forensics.py` of Hermes.
//!
//! The gateway looks at this inside the handler of the signal, so it must take only some milliseconds. It never writes
//! the command line of a program, because one can hold a password.

use std::{
    collections::HashMap,
    fs::{self, OpenOptions, Permissions},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use serde_json::{Map, Value, json};
use tokio::{process::Command, time::timeout};

use super::objects::whole;
use crate::gateway::{
    commands::step::Step,
    python::{first_letters, is_true, json_dumps, known_repr, sorted, str_of, strip, whole_number},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{AnyText, HermesPath},
    },
};

const PID: &str = "gateway.shutdown_forensics:os.getpid()";
const PARENT: &str = "gateway.shutdown_forensics:os.getppid()";
const NOW: &str = "gateway.shutdown_forensics:time.time()";
const CLOCK: &str = "gateway.shutdown_forensics:time.monotonic()";
const LAUNCHD: &str = "gateway.shutdown_forensics:launchd_job_label()";
const SERVICE: &str = "$env:INVOCATION_ID";
const JOURNAL: &str = "$env:JOURNAL_STREAM";
const HOME: &str = "$env:HERMES_HOME";
const USER: &str = "$env:HOME";
const CONTEXT: &[&str] = &[
    PID, PARENT, NOW, CLOCK, LAUNCHD, SERVICE, JOURNAL, HOME, USER,
];
const TIME_TO_STOP: &str = "gateway.shutdown_forensics:_systemd_timeout_stop_us";

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.shutdown_forensics:_signal_name",
        &[],
        |call, sig: Value| signal_name(&sig)
    ),
    plain!(
        "gateway.shutdown_forensics:_read_proc_field",
        &[],
        |call, pid: i64, key: String| Process::of(pid).field(&key)
    )
    .alone(),
    plain!(
        "gateway.shutdown_forensics:_proc_summary",
        &[],
        |call, pid: i64| Process::of(pid).summary()
    )
    .alone(),
    plain!(
        "gateway.shutdown_forensics:_read_marker",
        &[],
        |call, path: HermesPath| marker(&path.path)
    )
    .alone(),
    plain!(
        "gateway.shutdown_forensics:snapshot_shutdown_context",
        CONTEXT,
        |call, received_signal: Value| {
            let number = match &received_signal {
                Value::Null => Value::Null,
                signal => signal_number(signal)?.into(),
            };
            let variable = |name: &str| {
                let value: Option<String> = call.need(name);
                value.filter(|value| !value.is_empty())
            };
            let (pid, parent): (i64, i64) = (call.need(PID)?, call.need(PARENT)?);
            let own = Process::of(pid);
            let mut found = json!({
                "ts": call.need::<Value>(NOW)?, "ts_monotonic": call.need::<Value>(CLOCK)?,
                "signal": signal_name(&received_signal), "signal_num": number, "pid": pid, "ppid": parent,
                "parent": Process::of(parent).summary(), "self": own.summary(),
            });
            for (name, value) in [
                ("systemd_invocation_id", variable(SERVICE)),
                ("systemd_journal_stream", variable(JOURNAL)),
            ] {
                if let Some(value) = value {
                    found[name] = value.into();
                }
            }
            // A program whose parent ended also has the parent 1. Only the variable proves systemd.
            let is_service = variable(SERVICE).is_some();
            let label: Option<Value> = call.need(LAUNCHD);
            found["under_systemd"] = is_service.into();
            found["supervisor"] = match label {
                _ if is_service => "systemd",
                Some(label) if is_true(&label) => "launchd",
                _ => "none",
            }
            .into();
            if let Some(load) = load() {
                found["loadavg_1m"] = load.into();
            }
            if let Some(tracer) = own.field("TracerPid").filter(|tracer| tracer != "0") {
                let number: Option<i64> = tracer.parse().ok();
                found["tracer_pid"] = number.map_or_else(|| tracer.into(), Into::into);
                found["tracer"] = number.map_or(Value::Null, |number| Process::of(number).summary());
            }
            if let Some(home) = variable(HOME) {
                let home = expanded(&home, variable(USER));
                if let Some(text) = marker(&home.join(".gateway-takeover.json")) {
                    found["takeover_marker"] = first_letters(&text, 300).into();
                    let is_mine = [format!("\"target_pid\": {pid}"), format!("'target_pid': {pid}")]
                        .iter()
                        .any(|mine| text.contains(mine));
                    found["takeover_marker_for_self"] = is_mine.into();
                }
                if let Some(text) = marker(&home.join(".gateway-planned-stop.json")) {
                    found["planned_stop_marker"] = first_letters(&text, 300).into();
                }
            }
            found
        }
    )
    .alone(),
    plain!(
        "gateway.shutdown_forensics:_async_diagnostic_script",
        &[],
        |call, signal_name: String, self_pid: i64| script(&signal_name, self_pid)
    ),
    flow!(
        "gateway.shutdown_forensics:spawn_async_diagnostic",
        |call, log_path: HermesPath, signal_name: Value, timeout_seconds: f64| async {
            let near = Live::name(call, "gateway.shutdown_forensics:subprocess.Popen");
            look_at_programs(&near, &log_path, &signal_name, timeout_seconds).await
        }
    ),
    plain!(
        "gateway.shutdown_forensics:format_context_for_log",
        &[],
        |call, ctx: Map<String, Value>| line(&ctx)
    ),
    plain!(
        "gateway.shutdown_forensics:context_as_json",
        &[],
        |call, ctx: Value| {
            // Python writes an object of another kind as its text.
            known_repr(&ctx)?;
            json_dumps(&sorted(ctx)).ok()?
        }
    ),
    flow!(
        "gateway.shutdown_forensics:check_systemd_timing_alignment",
        &[SERVICE],
        |call, drain_timeout: Value, cron_drain_timeout: Value| async {
            let service: Option<String> = call.need(SERVICE);
            if service.is_none_or(|service| service.is_empty()) {
                return Ok(None);
            }
            let groups = fs::read_to_string("/proc/self/cgroup").unwrap_or_default();
            let Some(unit) = unit_of(&groups) else {
                return Ok(None);
            };
            let near = Live::name(call, TIME_TO_STOP);
            let Some(time) = near.call::<Option<f64>>("", [unit]).await? else {
                return Ok(None);
            };
            let time = time / 1_000_000.0;
            let least = "gateway.shutdown_forensics:resolve_systemd_timeout_stop_sec";
            let least: f64 = near
                .function(least, (&drain_timeout, &cron_drain_timeout))
                .await?;
            Ok::<_, HermesError>(Some(json!({
                "unit": unit, "timeout_stop_sec": time, "drain_timeout": drain_timeout,
                "cron_drain_timeout": cron_drain_timeout, "expected_min": least, "mismatch": time < least,
            })))
        }
    ),
    flow!(TIME_TO_STOP, |call, unit_name: String| async {
        Ok::<_, HermesError>(time_to_stop(&unit_name).await)
    })
    .alone(),
    plain!(
        "gateway.shutdown_forensics:parse_systemd_duration_to_us",
        &[],
        |call, raw: Option<String>| parts_of_a_second(&raw.unwrap_or_default())
    ),
];

/// `int(sig)`, also for a member of `signal.Signals`.
fn signal_number(signal: &Value) -> Option<i64> {
    whole_number(signal.get("v").unwrap_or(signal))
}

fn signal_name(signal: &Value) -> String {
    if signal.is_null() {
        return "UNKNOWN".to_owned();
    }
    let Some(number) = signal_number(signal) else {
        return str_of(signal);
    };
    let name = match number {
        1 => "SIGHUP",
        2 => "SIGINT",
        3 => "SIGQUIT",
        10 => "SIGUSR1",
        12 => "SIGUSR2",
        15 => "SIGTERM",
        number => return format!("signal#{number}"),
    };
    name.to_owned()
}

/// What Linux tells about a program, without its command line.
struct Process {
    pid: i64,
    fields: HashMap<String, String>,
}

impl Process {
    fn of(pid: i64) -> Self {
        let text = if pid > 0 {
            fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default()
        } else {
            String::new()
        };
        let fields = text.lines().filter_map(|line| line.split_once(':'));
        let fields = fields.map(|(name, value)| (name.to_owned(), strip(value).to_owned()));
        let fields = fields.collect();
        Self { pid, fields }
    }

    fn field(&self, name: &str) -> Option<String> {
        self.fields.get(name).cloned()
    }

    fn summary(&self) -> Value {
        let mut found = json!({"pid": self.pid});
        for (name, field) in [("name", "Name"), ("state", "State")] {
            if let Some(value) = self.field(field) {
                found[name] = value.into();
            }
        }
        if let Some(parent) = self
            .field("PPid")
            .and_then(|parent| parent.parse::<i64>().ok())
        {
            found["ppid"] = parent.into();
        }
        // The first of the four numbers is the real user.
        if let Some(user) = self.field("Uid") {
            found["uid"] = user.split_whitespace().next().unwrap_or_default().into();
        }
        found
    }
}

fn marker(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    Some(text.trim_start_matches('\u{feff}').to_owned())
}

/// `os.path.expanduser` for the folder of this user.
fn expanded(path: &str, user: Option<String>) -> PathBuf {
    match (path.strip_prefix('~'), user) {
        (Some(rest), Some(user)) if rest.is_empty() || rest.starts_with('/') => {
            PathBuf::from(format!("{user}{rest}"))
        }
        _ => path.into(),
    }
}

/// How many programs wanted to work in the last minute.
fn load() -> Option<f64> {
    let load = fs::read_to_string("/proc/loadavg").ok()?;
    load.split_whitespace().next()?.parse().ok()
}

/// The program for the shell that lists the busy programs. It writes only their names.
fn script(signal: &str, pid: i64) -> String {
    format!(
        "echo '=== shutdown diagnostic @ {signal} ==='; echo '--- date ---'; date -u +%Y-%m-%dT%H:%M:%SZ; echo '--- \
         ps (top 60 by cpu, comm only) ---'; ps -eo pid,ppid,user,pcpu,pmem,stat,comm 2>/dev/null | {{ IFS= read -r \
         h; echo \"$h\"; sort -nrk4; }} | head -60; echo '--- pstree of self ---'; pstree -pl {pid} 2>/dev/null | \
         head -40 || true; echo '--- loadavg ---'; cat /proc/loadavg 2>/dev/null || sysctl -n vm.loadavg 2>/dev/null \
         || true; echo '--- recent dmesg (oom/killed) ---'; dmesg -T 2>/dev/null | tail -20 || journalctl --user -n \
         20 --no-pager 2>/dev/null | tail -20 || true; echo '=== end ==='"
    )
}

/// Starts the list of the busy programs beside the gateway. It goes on when the gateway ends.
async fn look_at_programs(
    start: &Live<'_>,
    log: &HermesPath,
    signal: &Value,
    seconds: f64,
) -> Step<Option<i64>> {
    let make = || {
        if let Some(folder) = log.path.parent() {
            fs::create_dir_all(folder)?;
        }
        let mut file = OpenOptions::new();
        file.append(true).create(true).mode(0o600).open(&log.path)?;
        // An older Hermes made the file so that each user could read it.
        fs::set_permissions(&log.path, Permissions::from_mode(0o600))
    };
    if make().is_err() {
        return Ok(None);
    }
    let pid: i64 = start
        .function("gateway.shutdown_forensics:os.getpid", ())
        .await?;
    let script = "gateway.shutdown_forensics:_async_diagnostic_script";
    let script: String = start.function(script, (signal, pid)).await?;
    let mut command = Vec::new();
    for name in ["timeout", "gtimeout"] {
        let which = "gateway.shutdown_forensics:shutil.which";
        if let Some(AnyText(limit)) = start.function::<Option<AnyText>>(which, [name]).await? {
            command = vec![limit, format!("{seconds:.0}")];
            break;
        }
    }
    command.extend(["bash".to_owned(), "-c".to_owned(), script]);
    let work = async {
        let file = start.other("builtins:open");
        let file = file.open("", (log, "ab"), json!({})).await?;
        let program = async {
            let number =
                |name| start.other(&format!("gateway.shutdown_forensics:subprocess.{name}"));
            // systemd ends all programs of the service. A session of its own lets this one write its end.
            let how = json!({
                "stdout": file.object()?, "stderr": number("STDOUT"), "stdin": number("DEVNULL"),
                "start_new_session": true, "close_fds": true,
            });
            start
                .part_of_named("", [command], how)
                .await?
                .field("pid")
                .await
        };
        let pid = program.await;
        file.leave(pid).await
    };
    match work.await {
        Err(error)
            if start
                .function(
                    "builtins:isinstance",
                    (&error, start.other("builtins:OSError")),
                )
                .await? =>
        {
            Ok(None)
        }
        pid => pid.map(Some),
    }
}

/// The one line for the log.
fn line(found: &Map<String, Value>) -> String {
    let none = Value::Null;
    let get = |name: &str| found.get(name).unwrap_or(&none);
    let or_unknown = |value: Option<&Value>| match value {
        Some(value) if is_true(value) => str_of(value),
        _ => "?".to_owned(),
    };
    let parent = get("parent");
    let load = get("loadavg_1m").as_f64();
    let load = load.map_or_else(|| "?".to_owned(), |load| format!("{load:.2}"));
    let mut more = String::new();
    if !get("takeover_marker").is_null() {
        let who = if is_true(get("takeover_marker_for_self")) {
            "self"
        } else {
            "other"
        };
        more.push_str(" takeover_marker_present=");
        more.push_str(who);
    }
    if !get("planned_stop_marker").is_null() {
        more += " planned_stop_marker_present=yes";
    }
    if is_true(get("tracer_pid")) {
        more.push_str(" tracer_pid=");
        more.push_str(&str_of(get("tracer_pid")));
    }
    let signal = found.get("signal").map_or_else(|| "?".to_owned(), str_of);
    let is_service = if is_true(get("under_systemd")) {
        "yes"
    } else {
        "no"
    };
    let supervisor = or_unknown(found.get("supervisor"));
    let (pid, name) = (
        or_unknown(parent.get("pid")),
        or_unknown(parent.get("name")),
    );
    format!(
        "signal={signal} under_systemd={is_service} supervisor={supervisor} parent_pid={pid} parent_name={name} \
         loadavg_1m={load}{more}"
    )
}

/// The name of the service that this program belongs to.
fn unit_of(groups: &str) -> Option<&str> {
    let units = groups.lines().map(|line| {
        let mut parts = strip(line).rsplit('/');
        parts.find(|part| part.ends_with(".service"))
    });
    units.flatten().next()
}

/// The time that systemd gives the service to stop. A service of the user goes first, as Hermes installs it.
async fn time_to_stop(unit: &str) -> Option<i64> {
    const LIMIT: Duration = Duration::from_secs(2);
    for user in [Some("--user"), None] {
        let mut ask = Command::new("systemctl");
        ask.args(user)
            .args(["show", unit, "--property=TimeoutStopUSec"])
            .stdin(Stdio::null())
            .kill_on_drop(true);
        let Ok(Ok(answer)) = timeout(LIMIT, ask.output()).await else {
            continue;
        };
        if !answer.status.success() {
            continue;
        }
        let text = String::from_utf8_lossy(&answer.stdout).into_owned();
        let time = text
            .lines()
            .filter_map(|line| line.strip_prefix("TimeoutStopUSec="))
            .find_map(|time| {
                let time = strip(time);
                time.parse().ok().or_else(|| parts_of_a_second(time))
            });
        if time.is_some() {
            return time;
        }
    }
    None
}

/// A time such as `1min 30s` in millionths of a second. A number without a unit is in seconds.
fn parts_of_a_second(text: &str) -> Option<i64> {
    let (mut all, mut number, mut unit) = (0.0, String::new(), String::new());
    let size = |unit: &str| {
        Some(match unit.to_lowercase().as_str() {
            "us" => 1.0,
            "ms" => 1e3,
            "" | "s" | "sec" => 1e6,
            "min" => 6e7,
            "h" | "hr" => 3.6e9,
            "d" => 8.64e10,
            "w" => 6.048e11,
            // systemd counts a month and a year always as the same time.
            "month" => 2.6298e12,
            "y" => 3.15576e13,
            _ => return None,
        })
    };
    for letter in text.chars().chain([' ']) {
        let is_number = letter.is_numeric() || letter == '.';
        if letter.is_alphabetic() {
            unit.push(letter);
            continue;
        }
        // A number after a unit, or a space after a number, ends the part before it.
        if if is_number {
            !unit.is_empty()
        } else {
            !number.is_empty()
        } {
            all += (number.parse::<f64>().ok()? * size(&unit)?).trunc();
            number.clear();
            unit.clear();
        }
        if is_number {
            number.push(letter);
        }
    }
    (all > 0.0 && all < 9e18).then(|| whole(all))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_of_systemd_is_in_parts_of_a_second() {
        assert_eq!(parts_of_a_second("1min 30s"), Some(90_000_000));
        assert_eq!(parts_of_a_second("90"), Some(90_000_000));
        assert_eq!(parts_of_a_second("1h30min"), Some(5_400_000_000));
        assert_eq!(parts_of_a_second("infinity"), None);
        assert_eq!(parts_of_a_second("5parsecs"), None);
        // As in Hermes, a unit without a number is not read.
        assert_eq!(parts_of_a_second("5 parsecs"), Some(5_000_000));
        assert_eq!(parts_of_a_second(""), None);
    }

    #[test]
    fn the_service_is_the_last_one_in_the_path() {
        let groups =
            "0::/user.slice/user-1.slice/user@1.service/app.slice/hermes-gateway.service\n";
        assert_eq!(unit_of(groups), Some("hermes-gateway.service"));
        assert_eq!(unit_of("0::/user.slice\n"), None);
    }

    #[test]
    fn a_signal_has_a_name() {
        assert_eq!(signal_name(&json!(15)), "SIGTERM");
        assert_eq!(
            signal_name(&json!({"$enum": "signal:Signals", "v": 2})),
            "SIGINT"
        );
        assert_eq!(signal_name(&json!(64)), "signal#64");
        assert_eq!(signal_name(&json!("odd")), "odd");
        assert_eq!(signal_name(&Value::Null), "UNKNOWN");
    }
}
