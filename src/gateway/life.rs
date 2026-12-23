//! How the lives of the gateway end.
//!
//! `state/gateway.lifecycle.json` says that a gateway runs, or how it ended. A gateway that was
//! killed cannot write its end. So the next one finds `running` there with a process that is gone,
//! and writes what it knows about that end to `logs/gateway-exit-diag.log`.

use std::{
    fs,
    fs::OpenOptions,
    io::{self, Write},
    path::{Path, PathBuf},
};

use chrono::Utc;
use serde_json::{Map, Value, json};

use super::{
    files::{read_object, replace_file},
    health::{OomKills, beat_path},
    ownership::{ProcessRecord, birth},
    unix_seconds,
};

/// The ends that a watchdog of Hermes writes when it kills a gateway that hangs.
const KILLED_BY_A_WATCHDOG: [&str; 2] = ["loop_liveness_watchdog", "shutdown_watchdog"];
/// Two times of birth can differ so much, in seconds, and still be of the same process.
const SAME_BIRTH: f64 = 2.0;

/// The notes about the life of this gateway.
pub(super) struct Life {
    home: PathBuf,
    process: ProcessRecord,
}

impl Life {
    pub(super) fn new(home: &Path, process: ProcessRecord) -> Self {
        Self {
            home: home.to_owned(),
            process,
        }
    }

    pub(super) fn path(&self) -> PathBuf {
        self.home.join("state/gateway.lifecycle.json")
    }

    /// Looks how the last gateway ended, and says that this one runs. Returns what is known about an
    /// end that nobody wrote down.
    pub(super) fn begin(&self) -> Option<Map<String, Value>> {
        let last = read_object(&self.path()).unwrap_or_default();
        let mut now = Map::from_iter([
            ("phase".to_owned(), "running".into()),
            ("pid".to_owned(), self.process.pid.into()),
            ("pidns".to_owned(), json!(self.process.pidns)),
            ("start_time".to_owned(), unix_seconds().into()),
            ("started_at".to_owned(), json!(Utc::now())),
        ]);
        if let Some(birth) = birth(self.process.pid) {
            now.insert("create_time".to_owned(), birth.into());
        }
        let crash = self.crash_in(&last);
        if let Some(crash) = &crash {
            let known = |name: &str| crash.get(name).unwrap_or(&Value::Null);
            tracing::warn!(
                pid = %known("prior_pid"), last_heartbeat = %known("last_heartbeat_at"),
                memory_was_full = crash.contains_key("suspected_oom"),
                "the last gateway was killed or it crashed",
            );
            self.report("gateway.previous_unclean_exit", crash.clone());
            now.insert("prior_unclean_exit".to_owned(), true.into());
            for name in ["suspected_oom", "oom_kill_seen", "oom_kill_scope"] {
                if let Some(value) = crash.get(name) {
                    now.insert(format!("prior_{name}"), value.clone());
                }
            }
        } else {
            now.extend(self.watchdog_in(&last));
        }
        self.write(&now);
        crash
    }

    /// What is known about the end of the last gateway, if it did not write it down.
    #[cfg(test)]
    pub(super) fn last_crash(&self) -> Option<Map<String, Value>> {
        self.crash_in(&read_object(&self.path())?)
    }

    fn crash_in(&self, last: &Map<String, Value>) -> Option<Map<String, Value>> {
        if last.get("phase") != Some(&"running".into()) || self.still_runs(last) {
            return None;
        }
        let known = |name: &str| last.get(name).cloned().unwrap_or_default();
        let mut crash = Map::from_iter([
            ("prior_pid".to_owned(), known("pid")),
            ("prior_started_at".to_owned(), known("started_at")),
            ("prior_start_time".to_owned(), known("start_time")),
        ]);
        let beat = read_object(&beat_path(&self.home)).unwrap_or_default();
        if !beat.is_empty() {
            let written = beat.get("updated_at").cloned().unwrap_or_default();
            crash.insert("last_heartbeat_at".to_owned(), written);
        }
        if let Some(Value::Object(memory)) = beat.get("mem") {
            crash.insert("last_heartbeat_mem".to_owned(), memory.clone().into());
            if had_no_memory(memory) {
                crash.insert("suspected_oom".to_owned(), true.into());
            }
        }
        if let Some(scope) = OomKills::before(last, &beat).and_then(|before| before.grew()) {
            crash.insert("oom_kill_seen".to_owned(), true.into());
            crash.insert("oom_kill_scope".to_owned(), scope.into());
        }
        Some(crash)
    }

    /// Whether the gateway of this note still runs. It can be about to end after a new one took its place.
    fn still_runs(&self, last: &Map<String, Value>) -> bool {
        // A number of another container says nothing here. This gateway holds the lock of the home,
        // so the other one is gone.
        let is_from_here = match last.get("pidns") {
            None | Some(Value::Null) => true,
            Some(theirs) => self
                .process
                .pidns
                .as_ref()
                .is_some_and(|mine| theirs == mine),
        };
        let pid = last.get("pid").and_then(Value::as_u64);
        let Some(pid) = pid
            .and_then(|pid| u32::try_from(pid).ok())
            .filter(|_| is_from_here)
        else {
            return false;
        };
        let Some(birth) = birth(pid) else {
            return false;
        };
        // Without its birth in the note, the process must be older than the note.
        let time = |name| last.get(name).and_then(Value::as_f64);
        match (time("create_time"), time("start_time")) {
            (Some(theirs), _) => (birth - theirs).abs() <= SAME_BIRTH,
            (None, Some(noted)) => birth <= noted + SAME_BIRTH,
            (None, None) => true,
        }
    }

    /// The end that a watchdog wrote stays known for one more life.
    fn watchdog_in(&self, last: &Map<String, Value>) -> Map<String, Value> {
        let reason = last.get("exit_reason").and_then(Value::as_str);
        let reason = reason.filter(|reason| KILLED_BY_A_WATCHDOG.contains(reason));
        let (Some(reason), Some("exited")) = (reason, last.get("phase").and_then(Value::as_str))
        else {
            return Map::new();
        };
        let mut known = Map::from_iter([("prior_exit_reason".to_owned(), reason.into())]);
        if let Some(pressure @ Value::String(text)) = last.get("host_memory_pressure")
            && !text.is_empty()
        {
            known.insert("prior_host_memory_pressure".to_owned(), pressure.clone());
        }
        let mut report = known.clone();
        for (name, field) in [
            ("prior_pid", "pid"),
            ("prior_exit_code", "exit_code"),
            ("prior_exited_at", "exited_at"),
        ] {
            let value = last.get(field).cloned().unwrap_or_default();
            report.insert(name.to_owned(), value);
        }
        self.report("gateway.previous_watchdog_exit", report);
        known
    }

    /// Writes down that this gateway ends. A new gateway that took its place keeps its own note.
    pub(super) fn end(&self, exit_code: u8) {
        let note = read_object(&self.path());
        let is_of_another = note
            .as_ref()
            .is_some_and(|note| note.get("pid") != Some(&self.process.pid.into()));
        if is_of_another {
            return;
        }
        let mut end = Map::from_iter([
            ("phase".to_owned(), "exited".into()),
            ("pid".to_owned(), self.process.pid.into()),
            ("exit_code".to_owned(), exit_code.into()),
            ("exit_reason".to_owned(), "graceful_shutdown".into()),
            ("exited_at".to_owned(), json!(Utc::now())),
        ]);
        let note = note.unwrap_or_default();
        for name in ["start_time", "create_time"] {
            if let Some(time) = note.get(name).filter(|time| !time.is_null()) {
                end.insert(name.to_owned(), time.clone());
            }
        }
        self.write(&end);
    }

    /// The gateway works without its notes, so a problem with them only goes to the log.
    fn write(&self, note: &Map<String, Value>) {
        let written = fs::create_dir_all(self.home.join("state")).and_then(|()| {
            replace_file(&self.path(), |file| Ok(serde_json::to_writer(file, note)?))
        });
        if let Err(error) = written {
            tracing::debug!(%error, "cannot write the note about the life of the gateway");
        }
    }

    fn report(&self, tag: &str, more: Map<String, Value>) {
        let mut report = Map::from_iter([
            ("ts".to_owned(), json!(Utc::now())),
            ("tag".to_owned(), tag.into()),
            ("pid".to_owned(), self.process.pid.into()),
        ]);
        report.extend(more);
        if let Err(error) = append_line(&self.home.join("logs"), &Value::from(report)) {
            tracing::debug!(%error, "cannot write the report about the last gateway");
        }
    }
}

fn append_line(logs: &Path, report: &Value) -> io::Result<()> {
    fs::create_dir_all(logs)?;
    let mut file = OpenOptions::new()
        .append(true)
        .create(true)
        .open(logs.join("gateway-exit-diag.log"))?;
    writeln!(file, "{report}")
}

/// Whether the computer had almost no memory left. The limits are those of Hermes.
fn had_no_memory(memory: &Map<String, Value>) -> bool {
    const LEAST_KIB: u64 = 64 * 1024;
    const LEAST_PART: u64 = 20;
    let size = |name| memory.get(name).and_then(Value::as_u64);
    size("mem_available_kib").is_some_and(|free| {
        free < LEAST_KIB
            || size("mem_total_kib").is_some_and(|all| free.saturating_mul(LEAST_PART) < all)
    })
}
