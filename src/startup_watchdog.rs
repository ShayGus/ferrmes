//! Startup watchdog from Hermes v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{
    backtrace::Backtrace,
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, PoisonError, mpsc},
    thread,
    time::{Duration, Instant},
};

use rustix::time::{ClockId, DynamicClockId, clock_gettime_dynamic};
use serde_json::{Value, json};

pub(crate) const DEFAULT_TIMEOUT: u16 = 300;
const DEFAULT: f64 = DEFAULT_TIMEOUT as f64;
const FLOOR: f64 = 30.0;
const MAX_CPU_EXTENSIONS: u8 = 3;
const MAX_LEASE: Duration = Duration::from_mins(15);
const POLL_SLICE: Duration = Duration::from_secs(5);
const FORENSICS_BOUND: Duration = Duration::from_secs(10);
const LEDGER_BOUND: Duration = Duration::from_secs(5);
const TARGET: &str = "hermes_startup_watchdog";
pub(crate) const ENABLE_ENV: &str = "HERMES_STARTUP_WATCHDOG";
pub(crate) const TIMEOUT_ENV: &str = "HERMES_STARTUP_WATCHDOG_TIMEOUT_S";

static CURRENT: Mutex<Option<Arc<Watchdog>>> = Mutex::new(None);

struct Watchdog {
    started: Instant,
    timeout: f64,
    interval: Duration,
    home: PathBuf,
    exit_code: u8,
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Mode {
    Armed,
    Disarmed,
    Firing,
}

struct State {
    mode: Mode,
    deadline: Instant,
    extensions: u8,
    lease_until: Instant,
    last_phase: Option<&'static str>,
    leases: u64,
}

struct Fire {
    extensions: u8,
    last_phase: Option<&'static str>,
    leases: u64,
}

enum Step {
    Stop,
    Wait(Duration),
    Leased { phase: &'static str, left: Duration },
    Extended { count: u8, delta: Duration },
    Fire(Fire),
}

fn disabled(raw: &str) -> bool {
    matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "0" | "false" | "no" | "off"
    )
}

fn timeout(raw: &str) -> f64 {
    let raw = raw.trim();
    if raw.is_empty() {
        return DEFAULT;
    }
    match raw.parse::<f64>() {
        Ok(n) if n <= 0.0 => DEFAULT,
        Ok(n) if n.is_nan() => n,
        Ok(n) => n.max(FLOOR),
        Err(_) => DEFAULT,
    }
}

/// Arm before the runtime exists; a blocked startup must not also block the watchdog.
pub(crate) fn arm(home: PathBuf, exit_code: u8) -> bool {
    let enabled = env::var(ENABLE_ENV).unwrap_or_default();
    let raw = env::var(TIMEOUT_ENV).unwrap_or_default();
    !disabled(&enabled) && arm_at(home, exit_code, &raw)
}

pub(crate) fn configure(
    home: PathBuf,
    exit_code: u8,
    env_enabled: Option<&str>,
    env_timeout: Option<&str>,
    config_enabled: bool,
    config_timeout: Option<&str>,
) {
    if env_enabled.map_or(!config_enabled, disabled) {
        disarm();
        return;
    }
    if env_timeout.is_none() && config_timeout.is_some() {
        disarm();
    }
    let raw = env_timeout.or(config_timeout).unwrap_or_default().trim();
    if !raw.is_empty() && raw.parse::<f64>().is_err() {
        let shown = if raw.contains('\'') && !raw.contains('"') {
            format!("{raw:?}")
        } else {
            format!("'{}'", raw.escape_debug().to_string().replace("\\\"", "\""))
        };
        tracing::warn!(target: TARGET, "Ignoring non-numeric {TIMEOUT_ENV}={shown}; using default {DEFAULT:.0}s");
    }
    arm_at(home, exit_code, raw);
}

fn arm_at(home: PathBuf, exit_code: u8, raw: &str) -> bool {
    let mut current = CURRENT.lock().unwrap_or_else(PoisonError::into_inner);
    if current.is_none() {
        let seconds = timeout(raw);
        let started = Instant::now();
        // Python's NaN deadline expires at once, while infinity never expires. Use a long pollable duration for
        // values outside both Duration and the OS clock range.
        let interval = if seconds.is_nan() {
            Duration::ZERO
        } else {
            Duration::try_from_secs_f64(seconds)
                .ok()
                .filter(|interval| started.checked_add(*interval).is_some())
                .unwrap_or(Duration::from_hours(24 * 365 * 100))
        };
        let watchdog = Arc::new(Watchdog {
            started,
            timeout: seconds,
            interval,
            home,
            exit_code,
            state: Mutex::new(State {
                mode: Mode::Armed,
                deadline: started + interval,
                extensions: 0,
                lease_until: started,
                last_phase: None,
                leases: 0,
            }),
            changed: Condvar::new(),
        });
        let worker = Arc::clone(&watchdog);
        if let Err(error) = thread::Builder::new()
            .name("gateway-startup-watchdog".into())
            .spawn(move || worker.run(Instant::now))
        {
            tracing::debug!(target: TARGET, "Failed to start gateway startup watchdog: {error}");
            return false;
        }
        ferrmes_storage::startup_progress::install(report);
        *current = Some(watchdog);
    }
    true
}

pub(crate) fn disarm() {
    let mut current = CURRENT.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(watchdog) = current.take() {
        let mut state = watchdog
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if state.mode == Mode::Armed {
            state.mode = Mode::Disarmed;
        }
        watchdog.changed.notify_one();
    }
}

/// Push the deadline out before a deliberate startup wait. A call without an armed gateway does nothing.
pub fn kick(extra: Duration) {
    if let Some(watchdog) = current() {
        let mut state = watchdog
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        state.kick(Instant::now(), watchdog.interval, extra);
        watchdog.changed.notify_one();
    }
}

fn current() -> Option<Arc<Watchdog>> {
    CURRENT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

fn report(expected: Duration, phase: &'static str) -> bool {
    current().is_some_and(|watchdog| {
        watchdog
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .lease(Instant::now(), expected, phase)
    })
}

impl State {
    fn kick(&mut self, now: Instant, interval: Duration, extra: Duration) {
        if self.mode == Mode::Armed {
            self.deadline = now
                .checked_add(interval.saturating_add(extra))
                .unwrap_or_else(|| now + Duration::from_hours(24 * 365 * 100));
        }
    }

    fn lease(&mut self, now: Instant, expected: Duration, phase: &'static str) -> bool {
        if self.mode != Mode::Armed || expected.is_zero() {
            return false;
        }
        self.lease_until = self.lease_until.max(now + expected.min(MAX_LEASE));
        if !phase.is_empty() {
            self.last_phase = Some(phase);
        }
        self.leases += 1;
        true
    }

    fn advance(
        &mut self,
        now: Instant,
        interval: Duration,
        cpu_delta: impl FnOnce() -> Option<Duration>,
    ) -> Step {
        if self.mode != Mode::Armed {
            return Step::Stop;
        }
        if let Some(left) = self
            .deadline
            .checked_duration_since(now)
            .filter(|left| !left.is_zero())
        {
            return Step::Wait(left.min(POLL_SLICE));
        }
        if let Some(left) = self
            .lease_until
            .checked_duration_since(now)
            .filter(|left| !left.is_zero())
        {
            self.deadline = self.lease_until.max(now + POLL_SLICE.min(interval));
            return Step::Leased {
                phase: self.last_phase.unwrap_or("unknown"),
                left,
            };
        }
        if let Some(delta) = cpu_delta().filter(|delta| *delta >= Duration::from_secs(1))
            && self.extensions < MAX_CPU_EXTENSIONS
        {
            self.extensions += 1;
            self.deadline = now + interval;
            return Step::Extended {
                count: self.extensions,
                delta,
            };
        }
        self.mode = Mode::Firing;
        Step::Fire(Fire {
            extensions: self.extensions,
            last_phase: self.last_phase,
            leases: self.leases,
        })
    }
}

impl Watchdog {
    fn run(&self, mut now: impl FnMut() -> Instant) {
        let mut last_cpu = cpu();
        loop {
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            let mut cpu_now = None;
            let cpu_delta = || {
                cpu_now = cpu();
                cpu_now
                    .zip(last_cpu)
                    .and_then(|(now, then)| now.checked_sub(then))
            };
            let step = state.advance(now(), self.interval, cpu_delta);
            match step {
                Step::Stop => return,
                Step::Wait(left) => {
                    drop(
                        self.changed
                            .wait_timeout(state, left)
                            .unwrap_or_else(PoisonError::into_inner),
                    );
                }
                Step::Leased { phase, left } => {
                    drop(state);
                    tracing::warn!(target: TARGET, "Gateway startup exceeded {:.0}s but phase '{phase}' holds a progress lease for another {:.0}s — honoring it.", self.timeout, left.as_secs_f64());
                    last_cpu = cpu();
                }
                Step::Extended { count, delta } => {
                    drop(state);
                    last_cpu = cpu_now;
                    tracing::warn!(target: TARGET, "Gateway startup exceeded {:.0}s but is consuming CPU ({:.1}s this window); extending the startup watchdog deadline (CPU-fallback extension {count} of {MAX_CPU_EXTENSIONS} — phases doing long legitimate work should call report_startup_progress instead).", self.timeout, delta.as_secs_f64());
                }
                Step::Fire(fire) => {
                    drop(state);
                    self.fire(&fire);
                }
            }
        }
    }

    fn fire(&self, fire: &Fire) -> ! {
        let (done, finished) = mpsc::channel::<()>();
        let exit_code = self.exit_code;
        let _escort = thread::Builder::new()
            .name("gateway-startup-watchdog-exit-escort".into())
            .spawn(move || {
                if finished.recv_timeout(FORENSICS_BOUND).is_err() {
                    ferrmes_watchdog_sys::exit(exit_code);
                }
            });
        let elapsed = self.started.elapsed().as_secs_f64();
        let reason = format!(
            "Gateway startup did not reach a live event loop within {:.0}s (elapsed {elapsed:.0}s, {} extension(s)), holds no progress lease and shows no CPU progress; dumping all thread stacks and exiting with code {} so the service supervisor can restart it (OOF-298).",
            self.timeout, fire.extensions, self.exit_code
        );
        if tracing::dispatcher::has_been_set() {
            tracing::event!(name: "startup_watchdog.fired", target: TARGET, tracing::Level::ERROR, "{reason}");
        } else {
            let _stderr = writeln!(io::stderr().lock(), "{reason}");
        }
        let record = json!({
            "ts": timestamp(), "tag": "startup_watchdog.fired", "pid": std::process::id(),
            "timeout_s": self.timeout, "elapsed_s": (elapsed * 1000.0).round() / 1000.0,
            "extensions": fire.extensions, "lease_count": fire.leases,
            "last_lease_phase": fire.last_phase, "exit_code": self.exit_code,
        });
        let mut dump = open_dump(&self.home, &record, self.timeout).map_err(|error| {
            tracing::debug!(target: TARGET, "Failed to write startup watchdog dump record: {error}");
            error
        }).ok();
        let stack = ferrmes_watchdog_sys::capture_stacks_before_exit().unwrap_or_else(|error| {
            format!(
                "Thread gateway-startup-watchdog:\n{}\nNative thread enumeration failed: {error}\n",
                Backtrace::force_capture()
            )
        });
        if let Some(dump) = &mut dump
            && let Err(error) = writeln!(dump, "{stack}")
        {
            tracing::debug!(target: TARGET, "Startup watchdog file-based stack dump failed: {error}");
        }
        let _stderr = writeln!(io::stderr().lock(), "{stack}");
        let (saved, ledger) = mpsc::channel();
        let home = self.home.clone();
        let _thread = thread::Builder::new().name("gateway-startup-watchdog-ledger".into()).spawn(move || {
            if let Err(error) = write_ledger(&home, exit_code, "startup_liveness_watchdog", None) {
                tracing::debug!(target: TARGET, "Failed to mark lifecycle sentinel exited: {error}");
            }
            let _notified = saved.send(());
        });
        let _saved = ledger.recv_timeout(LEDGER_BOUND);
        let _notified = done.send(());
        ferrmes_watchdog_sys::exit(exit_code);
    }
}

fn open_dump(home: &Path, record: &Value, timeout: f64) -> io::Result<fs::File> {
    let folder = home.join("logs");
    fs::create_dir_all(&folder)?;
    let mut dump = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(folder.join("gateway-startup-watchdog.log"))?;
    let record = record.to_string();
    // Python JSON writes a non-finite timeout as a bare token; serde_json encodes it as null.
    let record = if timeout.is_nan() {
        record.replacen("\"timeout_s\":null", "\"timeout_s\":NaN", 1)
    } else if timeout.is_infinite() {
        record.replacen("\"timeout_s\":null", "\"timeout_s\":Infinity", 1)
    } else {
        record
    };
    writeln!(dump, "{record}")?;
    Ok(dump)
}

fn timestamp() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Micros, false)
}

/// Marks this life of the gateway as over. `memory_pressure` is how short the memory of the computer was, when a watchdog
/// looked at it. Hermes: `mark_exited` in `gateway/lifecycle_ledger.py`.
pub(crate) fn write_ledger(
    home: &Path,
    code: u8,
    reason: &str,
    memory_pressure: Option<&str>,
) -> io::Result<()> {
    let folder = home.join("state");
    let path = folder.join("gateway.lifecycle.json");
    let pid = std::process::id();
    let previous = fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .filter(Value::is_object);
    if let Some(previous) = &previous
        && previous["pid"].as_u64() != Some(u64::from(pid))
    {
        return Ok(());
    }
    let mut exited = json!({"phase": "exited", "pid": pid, "exit_code": code,
                           "exit_reason": reason, "exited_at": timestamp()});
    if let Some(memory_pressure) = memory_pressure {
        exited["host_memory_pressure"] = memory_pressure.into();
    }
    if let Some(previous) = previous {
        for key in ["start_time", "create_time"] {
            if let Some(identity) = previous.get(key).filter(|value| !value.is_null()) {
                exited[key] = identity.clone();
            }
        }
    }
    ferrmes_storage::make_profile_dir(&folder, Some(home)).map_err(io::Error::other)?;
    crate::gateway::replace_lifecycle_file(&path, |file| write!(file, "{exited}"))
}

fn cpu() -> Option<Duration> {
    let time = clock_gettime_dynamic(DynamicClockId::Known(ClockId::ProcessCPUTime)).ok()?;
    Some(Duration::new(
        time.tv_sec.try_into().ok()?,
        time.tv_nsec.try_into().ok()?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answers() -> Value {
        serde_json::from_str(include_str!("../tests/gateway/hermes/disk-watchdog.json")).unwrap()
    }

    fn state(start: Instant, initial: Duration) -> State {
        State {
            mode: Mode::Armed,
            deadline: start + initial,
            extensions: 0,
            lease_until: start,
            last_phase: None,
            leases: 0,
        }
    }

    // WD-001: these are the timeout answers from Hermes, including Python's special floats.
    #[test]
    fn disk_watchdog_timeout_environment_matches_hermes() {
        let expected = answers();
        for (input, value) in expected["timeouts"].as_object().unwrap() {
            let actual = timeout(input);
            match value.as_str() {
                Some("nan") => assert!(actual.is_nan()),
                Some("inf") => assert!(actual.is_infinite() && actual.is_sign_positive()),
                _ => assert_eq!(
                    actual.to_bits(),
                    value.as_f64().unwrap().to_bits(),
                    "{input}"
                ),
            }
        }
        for input in ["0", "false", "no", "off", "FALSE", " Off "] {
            assert!(disabled(input), "{input}");
        }
        for input in ["", "1", "true", "yes"] {
            assert!(!disabled(input), "{input}");
        }
    }

    // WD-002: a process started with the environment switch off does not arm before config is loaded.
    #[test]
    fn disk_watchdog_environment_turns_off_the_early_arm() {
        const CHILD_HOME: &str = "FERRMES_TEST_WATCHDOG_DISABLED_HOME";
        if let Some(home) = env::var_os(CHILD_HOME) {
            assert!(!arm(PathBuf::from(home), 75));
            assert!(current().is_none());
            return;
        }
        let home = tempfile::tempdir().unwrap();
        let child = std::process::Command::new(env::current_exe().unwrap())
            .args([
                "--exact",
                "startup_watchdog::tests::disk_watchdog_environment_turns_off_the_early_arm",
            ])
            .env(CHILD_HOME, home.path())
            .env(ENABLE_ENV, "0")
            .env_remove(TIMEOUT_ENV)
            .output()
            .unwrap();
        assert!(
            child.status.success(),
            "{}",
            String::from_utf8_lossy(&child.stdout)
        );
    }

    // WD-002: a disarm that gets the lock first wins, even after the deadline passed.
    #[test]
    fn disk_watchdog_disarm_wins_before_the_fire_transition() {
        let home = tempfile::tempdir().unwrap();
        assert!(arm_at(home.path().to_owned(), 75, ""));
        let first = current().unwrap();
        assert!(arm_at(home.path().to_owned(), 42, ""));
        assert!(Arc::ptr_eq(&first, &current().unwrap()));
        disarm();
        disarm();
        let expired = first.started + first.interval + Duration::from_secs(1);
        assert!(matches!(
            first
                .state
                .lock()
                .unwrap()
                .advance(expired, first.interval, || None),
            Step::Stop
        ));
        configure(
            home.path().to_owned(),
            42,
            Some("on"),
            Some("83"),
            false,
            Some("54"),
        );
        let fresh = current().unwrap();
        assert_eq!(fresh.exit_code, 42);
        assert_eq!(fresh.interval, Duration::from_secs(83));
        configure(home.path().to_owned(), 42, None, None, true, Some("54"));
        assert_eq!(current().unwrap().interval, Duration::from_secs(54));
        configure(home.path().to_owned(), 42, None, None, false, None);
        assert!(current().is_none());
        assert!(arm_at(home.path().to_owned(), 42, "83"));
        configure(
            home.path().to_owned(),
            42,
            Some("0"),
            None,
            true,
            Some("54"),
        );
        assert!(current().is_none());
        kick(Duration::from_secs(90));
        assert!(!report(Duration::from_secs(60), "unarmed"));
    }

    // WD-003 and WD-004: the state transition judges owned storage work before process-wide CPU.
    #[test]
    fn disk_watchdog_kicks_and_owned_leases_outlast_the_cpu_cap() {
        let start = Instant::now();
        let interval = Duration::from_secs(2);
        let mut state = state(start, interval);
        let now = |s| start + Duration::from_secs(s);
        let busy = || Some(Duration::from_secs(1));
        state.kick(now(1), interval, Duration::from_secs(3));
        assert!(
            matches!(state.advance(now(2), interval, || None), Step::Wait(left) if left == Duration::from_secs(4))
        );
        for (deadline, expected_count) in [(6, 1), (8, 2), (10, 3)] {
            assert!(
                matches!(state.advance(now(deadline), interval, busy), Step::Extended { count, .. } if count == expected_count)
            );
        }
        assert!(!state.lease(now(10), Duration::ZERO, "unused"));
        assert!(state.lease(now(11), Duration::from_secs(1000), "brief_phase"));
        assert!(
            matches!(state.advance(now(12), interval, || None), Step::Leased { phase: "brief_phase", left } if left == Duration::from_secs(899))
        );
        assert!(matches!(
            state.advance(now(911), interval, busy),
            Step::Fire(Fire {
                extensions: 3,
                leases: 1,
                last_phase: Some("brief_phase")
            })
        ));
    }

    // ferrmes-3fk: the watchdog sends the same warning and critical lines as Hermes.
    #[tokio::test]
    async fn disk_watchdog_logs_the_hermes_warning_and_critical_lines() {
        const CHILD_HOME: &str = "FERRMES_TEST_WATCHDOG_LOG_HOME";
        if let Some(home) = env::var_os(CHILD_HOME) {
            let home = PathBuf::from(home);
            let mut log = crate::logging::Log::start(
                &home,
                false,
                crate::logging::LogSettings::default(),
                tracing::level_filters::LevelFilter::WARN,
            );
            log.add_gateway().unwrap();
            configure(home.clone(), 75, None, Some("soon"), true, None);
            disarm();
            let started = Instant::now();
            let interval = Duration::from_millis(100);
            let mut leased = state(started, interval);
            assert!(leased.lease(started, Duration::from_millis(150), "brief_phase"));
            let mut readings = [started + interval, started + interval * 2].into_iter();
            Watchdog {
                started,
                timeout: 0.1,
                interval,
                home,
                exit_code: 75,
                state: Mutex::new(leased),
                changed: Condvar::new(),
            }
            .run(|| readings.next().unwrap());
            panic!("the armed watchdog returned");
        }

        let home = tempfile::tempdir().unwrap();
        let mut child = tokio::process::Command::new(env::current_exe().unwrap());
        child
            .args([
                "--exact",
                "startup_watchdog::tests::disk_watchdog_logs_the_hermes_warning_and_critical_lines",
            ])
            .env(CHILD_HOME, home.path())
            .kill_on_drop(true);
        let ended = tokio::time::timeout(Duration::from_secs(13), child.output())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            i64::from(ended.status.code().unwrap()),
            answers()["watchdog"]["exit"]
        );
        let text = String::from_utf8_lossy(&ended.stderr);
        let elapsed = regex::Regex::new(r"\(elapsed [0-9]+s,").unwrap();
        let text = elapsed.replace_all(&text, "(elapsed <time>s,");
        let oracle = answers();
        for key in ["bad_timeout", "lease", "hang"] {
            let expected = oracle["watchdog_log"][key].as_str().unwrap();
            let expected = elapsed.replace_all(expected, "(elapsed <time>s,");
            assert_eq!(text.matches(expected.as_ref()).count(), 1, "{key}: {text}");
        }
    }

    // WD-005: a logging lock held by the stuck thread cannot stop the watchdog from exiting.
    #[tokio::test]
    async fn disk_watchdog_exits_even_if_logging_is_locked() {
        const CHILD_HOME: &str = "FERRMES_TEST_WATCHDOG_LOG_LOCK_HOME";
        if let Some(home) = env::var_os(CHILD_HOME) {
            struct LockedLog(PathBuf, Arc<Mutex<()>>);

            impl Write for LockedLog {
                fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                    fs::write(self.0.join("logging-attempted"), bytes)?;
                    let _lock = self.1.lock().unwrap();
                    Ok(bytes.len())
                }

                fn flush(&mut self) -> io::Result<()> {
                    Ok(())
                }
            }

            let home = PathBuf::from(home);
            let lock = Arc::new(Mutex::new(()));
            let held = Arc::clone(&lock);
            let log_home = home.clone();
            tracing::subscriber::set_global_default(
                tracing_subscriber::fmt()
                    .with_ansi(false)
                    .with_writer(move || LockedLog(log_home.clone(), Arc::clone(&held)))
                    .finish(),
            )
            .unwrap();
            let _lock = lock.lock().unwrap();
            assert!(arm_at(home, 75, "nan"));
            loop {
                thread::park();
            }
        }

        let home = tempfile::tempdir().unwrap();
        let mut child = tokio::process::Command::new(env::current_exe().unwrap());
        child
            .args([
                "--exact",
                "startup_watchdog::tests::disk_watchdog_exits_even_if_logging_is_locked",
            ])
            .env(CHILD_HOME, home.path())
            .kill_on_drop(true);
        let ended = tokio::time::timeout(Duration::from_secs(15), child.output())
            .await
            .expect("the held log lock prevented the watchdog from ending startup")
            .unwrap();
        assert_eq!(
            i64::from(ended.status.code().unwrap()),
            answers()["watchdog"]["exit"]
        );
        let attempted = fs::read_to_string(home.path().join("logging-attempted")).unwrap();
        assert!(attempted.contains("Gateway startup did not reach a live event loop"));
    }

    // WD-005: a replacement gateway keeps its own ledger, and an owned ledger keeps its file and start identity.
    #[test]
    fn disk_watchdog_ledger_respects_ownership_and_retains_file_metadata() {
        use std::os::unix::fs::{PermissionsExt as _, symlink};

        let home = tempfile::tempdir().unwrap();
        let state = home.path().join("state");
        fs::create_dir(&state).unwrap();
        let link = state.join("gateway.lifecycle.json");
        let record = home.path().join("service-lifecycle.json");
        symlink(&record, &link).unwrap();
        let foreign = json!({"pid": 0, "phase": "running"});
        fs::write(&record, foreign.to_string()).unwrap();
        fs::set_permissions(&record, fs::Permissions::from_mode(0o640)).unwrap();
        write_ledger(home.path(), 75, "startup_liveness_watchdog", None).unwrap();
        assert_eq!(fs::read_to_string(&record).unwrap(), foreign.to_string());

        let owned = json!({"pid": std::process::id(), "phase": "running", "start_time": 1_798_353_126.5,
                           "create_time": 1_798_353_126.25});
        fs::write(&record, owned.to_string()).unwrap();
        write_ledger(home.path(), 75, "startup_liveness_watchdog", None).unwrap();
        let ended: Value = serde_json::from_slice(&fs::read(&record).unwrap()).unwrap();
        let oracle = answers();
        for name in ["exit_code", "exit_reason", "phase"] {
            assert_eq!(ended[name], oracle["watchdog"]["ledger"][name]);
        }
        for name in ["pid", "start_time", "create_time"] {
            assert_eq!(ended[name], owned[name]);
        }
        assert!(link.is_symlink());
        assert_eq!(
            fs::metadata(record).unwrap().permissions().mode() & 0o777,
            0o640
        );
    }

    // WD-003: a failed process CPU reading does not grant extra startup time.
    #[test]
    fn disk_watchdog_failed_cpu_probe_does_not_extend() {
        let now = Instant::now();
        let mut state = state(now, Duration::ZERO);
        assert!(matches!(
            state.advance(now, Duration::from_secs(30), || None),
            Step::Fire(Fire { extensions: 0, .. })
        ));
    }
}
