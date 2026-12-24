//! How the lives of the gateway end. It is `gateway/lifecycle_ledger.py` of Hermes.
//!
//! `state/gateway.lifecycle.json` says that a gateway runs, or how it ended. A gateway that was killed cannot write
//! its end. So the next one finds `running` there with a process that is gone, and writes what it knows about that end
//! to `logs/gateway-exit-diag.log`.

use std::{
    fs::OpenOptions,
    io::{self, Write},
    path::{Path, PathBuf},
};

use serde_json::{Map, Value, json};

use super::{
    lock,
    memory::{KILLS, Kills, pressure},
    process,
};
use crate::gateway::{
    files::{make_folder, read_object, replace_file},
    python::{json_dumps, str_of},
    rules::{Answer, Call, Rule, values::HermesPath},
    time::{now, seconds},
};

/// The home of the gateway, for a function that gets none.
pub(super) const HOME: &str = "gateway.lifecycle_ledger:_process_hermes_home()";
/// The ends that a watchdog of Hermes writes when it kills a gateway that hangs.
const WATCHDOGS: [&str; 2] = ["loop_liveness_watchdog", "shutdown_watchdog"];

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.lifecycle_ledger:get_lifecycle_sentinel_path",
        &[HOME],
        |call| Some(json!({"$path": path(&home(call)?)}).into()),
    )
    .alone(),
    Rule::plain(
        "gateway.shutdown_watchdog:get_loop_heartbeat_path",
        &[HOME],
        |call| Some(json!({"$path": beat_path(&home(call)?)}).into()),
    )
    .alone(),
    Rule::plain("gateway.lifecycle_ledger:record_startup", KILLS, |call| {
        // The check of the database at this point is a wish of nobody, and Python has it.
        call.get("defer_integrity_check").filter(|later| *later)?;
        Some(begin(call, &Life::of(call)?).into())
    })
    .alone(),
    Rule::plain(
        "gateway.lifecycle_ledger:detect_unclean_exit",
        KILLS,
        |call| {
            let life = Life::of(call)?;
            let last = read_object(&path(&life.home)).unwrap_or_default();
            Some(life.crash_in(call, &last).into())
        },
    )
    .alone(),
    Rule::plain("gateway.lifecycle_ledger:mark_exited", &[HOME], |call| {
        let (code, reason): (Value, Value) = (call.get("exit_code")?, call.get("reason")?);
        let pressure: Option<String> = call.get("host_memory_pressure")?;
        Life::of(call)?.end(code, reason, pressure);
        Some(Value::Null.into())
    })
    .alone(),
    Rule::plain(
        "gateway.lifecycle_ledger:read_prior_exit_label",
        &[],
        |call| {
            let HermesPath { path: home } = call.get("profile_home")?;
            let last = read_object(&path(&home)).unwrap_or_default();
            Some(match last.get("phase").and_then(Value::as_str) {
                Some("exited") => "clean".into(),
                Some("running") => "unclean".into(),
                _ => Answer::from("unknown"),
            })
        },
    )
    .alone(),
    Rule::plain("gateway.status:is_watchdog_exit_reason", &[], |call| {
        Some(is_watchdog(&call.get("reason")?).into())
    })
    .alone(),
];

/// The home that a function gets, or else the home of the gateway. With the names that follow it, it is
/// `gateway.lifecycle_ledger:_home_path` of Hermes.
pub(super) fn home(call: &Call) -> Option<PathBuf> {
    let HermesPath { path } = match call.get("home")? {
        Some(home) => home,
        None => call.need(HOME)?,
    };
    Some(path)
}

pub(super) fn path(home: &Path) -> PathBuf {
    home.join("state/gateway.lifecycle.json")
}

pub(super) fn beat_path(home: &Path) -> PathBuf {
    home.join("state/gateway.heartbeat")
}

/// Whether the gateway hung, and Hermes killed it for that.
pub(super) fn is_watchdog(reason: &Value) -> bool {
    reason
        .as_str()
        .is_some_and(|reason| WATCHDOGS.contains(&reason))
}

struct Life {
    home: PathBuf,
    pid: i64,
}

/// Says that this gateway runs. Returns what is known about the end of the last one, if nobody wrote it down.
fn begin(call: &Call, life: &Life) -> Option<Map<String, Value>> {
    let last = read_object(&path(&life.home)).unwrap_or_default();
    let crash = life.crash_in(call, &last).map(|mut crash| {
        crash.insert("state_db_integrity".to_owned(), "deferred".into());
        crash
    });
    let mut now = fields(json!({
        "phase": "running", "pid": life.pid, "pidns": process::namespace(), "start_time": seconds(),
        "started_at": now(),
    }));
    if let Some(birth) = process::birth(life.pid) {
        now.insert("create_time".to_owned(), birth.into());
    }
    if let Some(crash) = &crash {
        life.report("gateway.previous_unclean_exit", crash.clone());
        warn(crash);
        now.insert("prior_unclean_exit".to_owned(), true.into());
        for name in ["suspected_oom", "oom_kill_seen", "oom_kill_scope"] {
            if let Some(value) = crash.get(name) {
                now.insert(format!("prior_{name}"), value.clone());
            }
        }
    } else {
        now.extend(life.watchdog_in(&last));
    }
    life.write(&now);
    crash
}

/// The text is from Hermes (MIT, see test-kit/HERMES-LICENSE). With the report it is
/// `gateway.lifecycle_ledger:_report_unclean_exit` of Hermes.
fn warn(crash: &Map<String, Value>) {
    let known = |name: &str| str_of(crash.get(name).unwrap_or(&Value::Null));
    let is = |name: &str| str_of(crash.get(name).unwrap_or(&false.into()));
    tracing::warn!(
        "Previous gateway life (pid={}, started_at={}) exited UNCLEANLY (no exit path ran — SIGKILL / OOM / VM death, \
         or a process kill issued by the agent or one of its descendants, e.g. a pkill/taskkill of the host \
         interpreter image; see #113667). last_heartbeat_at={} last_mem={} suspected_oom={} oom_kill_seen={} \
         oom_kill_scope={}",
        known("prior_pid"),
        known("prior_started_at"),
        known("last_heartbeat_at"),
        known("last_heartbeat_mem"),
        is("suspected_oom"),
        is("oom_kill_seen"),
        known("oom_kill_scope"),
    );
}

impl Life {
    /// `call` needs [`HOME`].
    fn of(call: &Call) -> Option<Self> {
        let (home, pid) = (home(call)?, call.get("$PID")?);
        Some(Self { home, pid })
    }

    /// What is known about the end of the last gateway, if it did not write it down. It is
    /// `gateway.lifecycle_ledger:_unclean_exit_evidence` of Hermes, with
    /// `gateway.lifecycle_ledger:_suspected_oom` of Hermes.
    fn crash_in(&self, call: &Call, last: &Map<String, Value>) -> Option<Map<String, Value>> {
        if last.get("phase") != Some(&"running".into()) || self.still_runs(last) {
            return None;
        }
        let known = |name: &str| last.get(name).unwrap_or(&Value::Null);
        let mut crash = fields(json!({
            "prior_pid": known("pid"), "prior_started_at": known("started_at"),
            "prior_start_time": known("start_time"),
        }));
        let beat = read_object(&beat_path(&self.home)).unwrap_or_default();
        if !beat.is_empty() {
            let written = beat.get("updated_at").cloned().unwrap_or_default();
            crash.insert("last_heartbeat_at".to_owned(), written);
        }
        if let Some(Value::Object(memory)) = beat.get("mem") {
            crash.insert("last_heartbeat_mem".to_owned(), memory.clone().into());
            let size = |name| memory.get(name).unwrap_or(&Value::Null);
            if pressure(size("mem_available_kib"), size("mem_total_kib")) == "critical" {
                crash.insert("suspected_oom".to_owned(), true.into());
            }
        }
        if let Some(scope) = Kills::since(call, last, &beat) {
            crash.insert("oom_kill_seen".to_owned(), true.into());
            crash.insert("oom_kill_scope".to_owned(), scope.into());
        }
        Some(crash)
    }

    /// Whether the gateway of this note still runs. It can be about to end after a new one took its place. It is
    /// `gateway.lifecycle_ledger:_pid_is_sentinel_owner` of Hermes.
    fn still_runs(&self, last: &Map<String, Value>) -> bool {
        /// Two times of birth can differ so much, in seconds, and still be of the same process.
        const SAME_BIRTH: f64 = 2.0;
        let is_from_here = match last.get("pidns") {
            None | Some(Value::Null) => true,
            Some(theirs) => process::namespace().is_some_and(|mine| *theirs == *mine),
        };
        if !is_from_here {
            // A number of another container says nothing here, but the lock of the home does.
            return lock::is_held_by_another(&self.home, self.pid);
        }
        let Some(pid) = last
            .get("pid")
            .and_then(Value::as_i64)
            .filter(|pid| *pid > 0)
        else {
            return false;
        };
        if !process::exists(pid) {
            return false;
        }
        let Some(birth) = process::birth(pid) else {
            return true;
        };
        // Without its birth in the note, the process must be older than the note.
        let time = |name| last.get(name).and_then(Value::as_f64);
        match (time("create_time"), time("start_time")) {
            (Some(theirs), _) => (birth - theirs).abs() <= SAME_BIRTH,
            (None, Some(noted)) => birth <= noted + SAME_BIRTH,
            (None, None) => true,
        }
    }

    /// The end that a watchdog wrote stays known for one more life. It is
    /// `gateway.lifecycle_ledger:_report_watchdog_exit` of Hermes.
    fn watchdog_in(&self, last: &Map<String, Value>) -> Map<String, Value> {
        let known = |name: &str| last.get(name).unwrap_or(&Value::Null);
        let reason = known("exit_reason");
        if known("phase") != "exited" || !is_watchdog(reason) {
            return Map::new();
        }
        let mut kept = fields(json!({"prior_exit_reason": reason}));
        let pressure = known("host_memory_pressure");
        if pressure
            .as_str()
            .is_some_and(|pressure| !pressure.is_empty())
        {
            kept.insert("prior_host_memory_pressure".to_owned(), pressure.clone());
        }
        let mut report = fields(json!({
            "prior_pid": known("pid"), "prior_exit_code": known("exit_code"),
            "prior_exited_at": known("exited_at"),
        }));
        report.extend(kept.clone());
        self.report("gateway.previous_watchdog_exit", report);
        kept
    }

    /// Writes down that this gateway ends. A new gateway that took its place keeps its own note.
    fn end(&self, code: Value, reason: Value, pressure: Option<String>) {
        let note = read_object(&path(&self.home));
        let pid = Value::from(self.pid);
        if note
            .as_ref()
            .is_some_and(|note| note.get("pid") != Some(&pid))
        {
            return;
        }
        let mut end = fields(json!({"phase": "exited", "pid": pid}));
        end.insert("exit_code".to_owned(), code);
        end.insert("exit_reason".to_owned(), reason);
        end.insert("exited_at".to_owned(), now().into());
        if let Some(pressure) = pressure.filter(|pressure| !pressure.is_empty()) {
            end.insert("host_memory_pressure".to_owned(), pressure.into());
        }
        let note = note.unwrap_or_default();
        for name in ["start_time", "create_time"] {
            if let Some(time) = note.get(name).filter(|time| !time.is_null()) {
                end.insert(name.to_owned(), time.clone());
            }
        }
        self.write(&end);
    }

    /// The gateway works without its notes, so a problem with them only goes to the log. It is
    /// `gateway.lifecycle_ledger:_write_sentinel` of Hermes.
    fn write(&self, note: &Map<String, Value>) {
        let text = json_dumps(note).map_err(io::Error::from);
        let written = make_folder(&self.home.join("state"))
            .and(text)
            .and_then(|text| {
                replace_file(&path(&self.home), |file| file.write_all(text.as_bytes()))
            });
        if let Err(error) = written {
            tracing::debug!("Failed to write lifecycle sentinel: {error}");
        }
    }

    fn report(&self, tag: &str, more: Map<String, Value>) {
        let mut report = fields(json!({"ts": now(), "tag": tag, "pid": self.pid}));
        report.extend(more);
        append(&self.home, &report);
    }
}

/// Adds a line to the list of the ends of this gateway. It is `gateway.lifecycle_ledger:_append_exit_diag` of Hermes.
pub(super) fn append(home: &Path, report: &Map<String, Value>) {
    if let Err(error) = append_line(&home.join("logs"), report) {
        tracing::debug!("Failed to append unclean-exit record: {error}");
    }
}

fn append_line(logs: &Path, report: &Map<String, Value>) -> io::Result<()> {
    make_folder(logs)?;
    let path = logs.join("gateway-exit-diag.log");
    let mut file = OpenOptions::new().append(true).create(true).open(path)?;
    writeln!(file, "{}", json_dumps(report)?)
}

/// The fields of an object that this program wrote itself.
fn fields(object: Value) -> Map<String, Value> {
    match object {
        Value::Object(fields) => fields,
        _ => Map::new(),
    }
}
