//! Finds out if a stop of the gateway was planned.
//!
//! A service manager such as systemd starts a gateway again when it ended with an error. So the
//! gateway ends with an error after a signal that nobody planned, and without one after Ctrl-C and
//! after a stop that another program announced. That program leaves a note in the home before it
//! sends the signal.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

use chrono::{DateTime, TimeDelta, Utc};
use serde_json::{Map, Value};
use tokio::{
    signal::unix::{Signal, SignalKind, signal},
    sync::mpsc::UnboundedReceiver,
};

use super::{home::ProfileHome, ownership::ProcessRecord, python_gate};

/// The note of `hermes gateway stop`.
const PLANNED_STOP: &str = ".gateway-planned-stop.json";
/// The note of a gateway that takes the place of this one (`hermes gateway run --replace`).
pub(super) const TAKEOVER: &str = ".gateway-takeover.json";
/// An older note was for another stop.
const LONGEST_AGE: TimeDelta = TimeDelta::seconds(60);
/// The name of the signal of `hermes gateway restart` and of `systemctl reload`.
const RESTART: &str = "SIGUSR1";
/// The time between two looks for a note.
const A_MOMENT: Duration = Duration::from_millis(500);

/// The signals that stop a program, and the one that asks for a restart.
pub(super) struct Signals {
    terminate: Signal,
    interrupt: Signal,
    restart: Signal,
    pending: Option<&'static str>,
    /// The numbers of the signals that a hook took for itself. The gateway follows them too, as in Hermes.
    of_hooks: UnboundedReceiver<i32>,
}

/// What somebody asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Asked {
    Stop,
    Restart,
}

impl Signals {
    /// `interrupt` is Ctrl-C, which the gateway hears earlier than the others.
    pub(super) fn listen(interrupt: Signal, of_hooks: UnboundedReceiver<i32>) -> io::Result<Self> {
        Ok(Self {
            terminate: signal(SignalKind::terminate())?,
            interrupt,
            restart: signal(SignalKind::user_defined1())?,
            pending: None,
            of_hooks,
        })
    }

    /// Returns the name of the next signal.
    async fn next(&mut self) -> &'static str {
        loop {
            if let Some(name) = self.pending {
                // The restart timer cancels and polls this future again. Keep a received signal until Python can run.
                python_gate::wait().await;
                self.pending = None;
                return name;
            }
            let kind = tokio::select! {
                _ = self.terminate.recv() => SignalKind::terminate(),
                _ = self.interrupt.recv() => SignalKind::interrupt(),
                _ = self.restart.recv() => SignalKind::user_defined1(),
                Some(number) = self.of_hooks.recv() => SignalKind::from_raw(number),
            };
            self.pending = if kind == SignalKind::terminate() {
                Some("SIGTERM")
            } else if kind == SignalKind::interrupt() {
                Some("SIGINT")
            } else if kind == SignalKind::user_defined1() {
                Some(RESTART)
            } else {
                None
            };
        }
    }
}

/// All requests to stop that came so far. The log lines are those of Hermes (MIT, see
/// test-kit/HERMES-LICENSE).
pub(super) struct StopRequests {
    signals: Signals,
    notes: Notes,
    was_planned: bool,
    was_unexpected: bool,
    is_takeover: bool,
}

impl StopRequests {
    pub(super) fn new(signals: Signals, home: &ProfileHome, process: &ProcessRecord) -> Self {
        Self {
            signals,
            notes: Notes {
                home: home.path().to_owned(),
                pid: process.pid,
                start_time: process.start_time,
            },
            was_planned: false,
            was_unexpected: false,
            is_takeover: false,
        }
    }

    /// Waits for a request: a signal, or only the note of a planned stop.
    pub(super) async fn first(&mut self) -> Asked {
        let signal = tokio::select! {
            signal = self.signals.next() => Some(signal),
            () = self.notes.planned_stop() => {
                python_gate::wait().await;
                None
            }
        };
        self.judge(signal)
    }

    /// Waits for one more signal while the gateway stops.
    pub(super) async fn next(&mut self) -> Asked {
        let signal = self.signals.next().await;
        self.judge(Some(signal))
    }

    /// Whether a signal came that nobody planned.
    pub(super) fn was_unexpected(&self) -> bool {
        self.was_unexpected
    }

    /// Whether another gateway takes the place of this one.
    pub(super) fn is_takeover(&self) -> bool {
        self.is_takeover
    }

    fn judge(&mut self, signal: Option<&'static str>) -> Asked {
        if signal == Some(RESTART) {
            tracing::info!(
                target: "gateway.run",
                "SIGUSR1 received (systemctl reload / hermes gateway restart): performing a graceful gateway \
                 restart — drain active turns, exit, supervisor relaunches. Not an in-process config reload."
            );
            return Asked::Restart;
        }
        let is_takeover = self.notes.take(TAKEOVER);
        self.is_takeover |= is_takeover;
        self.was_planned |=
            signal == Some("SIGINT") || (!is_takeover && self.notes.take(PLANNED_STOP));
        let signal = signal.unwrap_or("UNKNOWN");
        if is_takeover {
            tracing::info!(target: "gateway.run", "Received {signal} as a planned --replace takeover — exiting cleanly");
        } else if self.was_planned {
            tracing::info!(target: "gateway.run", "Received {signal} as a planned gateway stop — exiting cleanly");
        } else {
            self.was_unexpected = true;
            tracing::info!(target: "gateway.run", "Received {signal} — initiating shutdown");
        }
        tracing::warn!(target: "gateway.run", "Shutdown context: signal={signal} {}", surroundings());
        Asked::Stop
    }
}

/// Who runs this process, for a person who looks for the reason of a stop.
fn surroundings() -> String {
    let (is_of_systemd, supervisor) = match env::var("INVOCATION_ID") {
        Ok(id) if !id.is_empty() => ("yes", "systemd"),
        _ => ("no", "none"),
    };
    let parent = rustix::process::getppid().map(|pid| pid.as_raw_nonzero().get());
    let name = parent.and_then(|pid| fs::read_to_string(format!("/proc/{pid}/comm")).ok());
    let load = fs::read_to_string("/proc/loadavg").ok();
    let unknown = || "?".to_owned();
    format!(
        "under_systemd={is_of_systemd} supervisor={supervisor} parent_pid={} parent_name={} loadavg_1m={}",
        parent.map_or_else(unknown, |pid| pid.to_string()),
        name.map_or_else(unknown, |name| name.trim().to_owned()),
        load.as_deref()
            .and_then(|load| load.split(' ').next())
            .unwrap_or("?")
    )
}

/// The notes that other programs leave in the home for this process.
struct Notes {
    home: PathBuf,
    pid: u32,
    start_time: Option<u64>,
}

impl Notes {
    /// Returns when there is a note of a planned stop for this process.
    async fn planned_stop(&self) {
        let path = self.home.join(PLANNED_STOP);
        while !(path.exists() && Self::read(&path).is_some_and(|note| self.is_for_us(&note))) {
            tokio::time::sleep(A_MOMENT).await;
        }
    }

    /// Whether there is a note for this process. The note works one time.
    fn take(&self, name: &str) -> bool {
        let path = self.home.join(name);
        let Some(note) = Self::read(&path) else {
            return false;
        };
        // An old Hermes names only the home of the program that wrote the note.
        let home = ["target_hermes_home", "replacer_hermes_home"]
            .into_iter()
            .find_map(|field| note.get(field).filter(|home| !home.is_null()));
        if home.is_some_and(|home| !self.is_our_home(home)) {
            return false;
        }
        remove(&path);
        self.is_for_us(&note)
    }

    /// Reads a note, and removes one that is too old or names no process.
    fn read(path: &Path) -> Option<Map<String, Value>> {
        let text = fs::read_to_string(path).ok()?;
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text).trim();
        let note: Map<String, Value> = serde_json::from_str(text).ok()?;
        if note.is_empty() {
            return None;
        }
        let is_new = note
            .get("written_at")
            .and_then(|time| DateTime::parse_from_rfc3339(time.as_str()?).ok())
            .is_some_and(|time| Utc::now().signed_duration_since(time) <= LONGEST_AGE);
        if !is_new || note.get("target_pid").and_then(whole_number).is_none() {
            remove(path);
            return None;
        }
        Some(note)
    }

    /// Whether the note names this process. The start time shows if the number belonged to another
    /// process before.
    fn is_for_us(&self, note: &Map<String, Value>) -> bool {
        let is_our_start = |ours: u64| match note.get("target_start_time") {
            None | Some(Value::Null) => true,
            // Python takes 5.0 for 5.
            Some(Value::Number(time)) => {
                time.to_string().trim_end_matches(".0") == ours.to_string()
            }
            Some(_) => false,
        };
        note.get("target_pid").and_then(whole_number) == Some(self.pid.into())
            && self.start_time.is_none_or(is_our_start)
    }

    fn is_our_home(&self, home: &Value) -> bool {
        home.as_str()
            .and_then(|home| Path::new(home).canonicalize().ok())
            .is_some_and(|home| home == self.home)
    }
}

/// The number that `int()` of Python makes. It cuts off the part after the point.
pub(super) fn whole_number(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) => number.to_string().split('.').next()?.parse().ok(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

/// Removes a note. One that another program removed first is gone too.
fn remove(path: &Path) {
    fs::remove_file(path).ok();
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;
    use serde_json::json;

    fn no_signals() -> Signals {
        let (_, of_hooks) = tokio::sync::mpsc::unbounded_channel();
        Signals::listen(signal(SignalKind::interrupt()).unwrap(), of_hooks).unwrap()
    }

    fn notes(home: &Path) -> Notes {
        Notes {
            home: home.to_owned(),
            pid: 4321,
            start_time: Some(98765),
        }
    }

    /// The cases of `tests/gateway/hermes` with two signals. In Hermes, the second one comes while the
    /// gateway stops.
    #[tokio::test]
    async fn two_signals_count_as_in_hermes() {
        let cases: Value =
            serde_json::from_str(include_str!("../../tests/gateway/hermes/cases.json")).unwrap();
        let answers: Value =
            serde_json::from_str(include_str!("../../tests/gateway/hermes/gateways.json")).unwrap();
        let mut compared = 0;
        for (case, answer) in cases["gateways"]
            .as_array()
            .unwrap()
            .iter()
            .zip(answers.as_array().unwrap())
        {
            let steps = case["do"].as_array().unwrap();
            let signals: Vec<_> = steps
                .iter()
                .filter_map(|step| match step["signal"].as_str() {
                    Some("TERM") => Some("SIGTERM"),
                    Some("INT") => Some("SIGINT"),
                    _ => None,
                })
                .collect();
            if signals.len() < 2 {
                continue;
            }
            let folder = tempfile::tempdir().unwrap();
            if let Some(name) = steps.iter().find_map(|step| step["note"].as_str()) {
                let now = Utc::now().to_rfc3339();
                let note = json!({"target_pid": 4321, "written_at": now});
                fs::write(folder.path().join(name), note.to_string()).unwrap();
            }
            let mut requests = StopRequests {
                signals: no_signals(),
                notes: notes(folder.path()),
                was_planned: false,
                was_unexpected: false,
                is_takeover: false,
            };
            for signal in signals {
                requests.judge(Some(signal));
            }
            let is_error = answer["exit_code"] == 1;
            assert_eq!(requests.was_unexpected(), is_error, "{}", case["name"]);
            compared += 1;
        }
        assert_eq!(compared, 3);
    }

    /// The case of `test_cli_sigterm_after_watcher_consumed_the_marker_stays_planned` in Hermes. The note
    /// can come before the signal of the same `hermes gateway stop`.
    #[tokio::test]
    async fn the_signal_after_a_seen_note_is_planned_too() {
        let folder = tempfile::tempdir().unwrap();
        let note = folder.path().join(PLANNED_STOP);
        let text = json!({"target_pid": 4321, "written_at": Utc::now().to_rfc3339()});
        fs::write(&note, text.to_string()).unwrap();
        let mut requests = StopRequests {
            signals: no_signals(),
            notes: notes(folder.path()),
            was_planned: false,
            was_unexpected: false,
            is_takeover: false,
        };
        requests.first().await;
        assert!(!note.exists());
        requests.judge(Some("SIGTERM"));
        assert!(!requests.was_unexpected());
    }

    #[derive(Deserialize)]
    struct Answer {
        note: String,
        seen: (bool, bool),
        taken: (bool, bool),
    }

    /// The answers are those of Hermes, see `test-kit/gateway_oracle.py`.
    #[test]
    fn a_note_counts_when_it_counts_in_hermes() {
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path().canonicalize().unwrap().join("home");
        fs::create_dir(&home).unwrap();
        let notes = notes(&home);
        let path = home.join(PLANNED_STOP);
        let answers: Vec<Answer> =
            serde_json::from_str(include_str!("../../tests/gateway/hermes/notes.json")).unwrap();
        assert!(!answers.is_empty());
        for Answer { note, seen, taken } in answers {
            let now = Utc::now();
            let text = note
                .replace("PID", "4321")
                .replace("START", "98765")
                .replace("HOME", home.to_str().unwrap())
                .replace("NOW", &now.to_rfc3339())
                .replace("BEFORE", &(now - TimeDelta::seconds(61)).to_rfc3339())
                .replace("SOON", &(now + TimeDelta::hours(1)).to_rfc3339())
                .replace("NO_ZONE", &now.naive_utc().format("%FT%T%.6f").to_string());
            fs::write(&path, &text).unwrap();
            let is_seen = Notes::read(&path).is_some_and(|note| notes.is_for_us(&note));
            assert_eq!((is_seen, path.exists()), seen, "seen: {note}");
            fs::write(&path, &text).unwrap();
            assert_eq!(
                (notes.take(PLANNED_STOP), path.exists()),
                taken,
                "taken: {note}"
            );
        }
    }
}
