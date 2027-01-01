//! Makes sure that one gateway serves a home, and tells other programs which one it is.
//!
//! `gateway.lock` is the proof: the gateway holds a lock on it until it ends. The file itself stays,
//! because a second gateway could then lock a new file with the same name. Only a file that this
//! user cannot use and that nobody locks is replaced.

use std::{
    env, fs,
    fs::{File, OpenOptions, Permissions},
    io,
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt, fchown},
    path::{Path, PathBuf},
    process,
    sync::{
        Mutex, OnceLock, PoisonError,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};

use chrono::{DateTime, TimeDelta, Utc};
use ferrmes_channels::own_command;
#[cfg(test)]
use ferrmes_storage::profile_lock::is_alive;
pub(super) use ferrmes_storage::profile_lock::{OwnershipError, ProcessStat, process_stat};
use ferrmes_storage::profile_lock::{
    command_of, is_record_of_a_running_process, lock, read_record, recorded_pid,
};
use rustix::fs::Mode;
use serde::Serialize;
use serde_json::{Map, Value, json};
use tempfile::NamedTempFile;

use super::{
    HERMES_VERSION,
    home::{self, ProfileHome},
    host,
    ids::ProfileId,
};

/// What each record says about its process.
const KIND: &str = "hermes-gateway";
#[cfg(test)]
const ONLY_OWNER: u32 = 0o600;
const FOR_OTHERS: u32 = 0o077;
/// The rights that Hermes asks for. The umask of the user takes some of them away.
const FOR_A_PROCESS_FILE: u32 = 0o777;
const FOR_A_STATE_FILE: u32 = 0o666;

/// What Hermes writes about the process in all three files.
#[derive(Clone, Debug, Serialize)]
pub(super) struct ProcessRecord {
    pub(super) pid: u32,
    pub(super) kind: &'static str,
    argv: Vec<String>,
    /// Clock ticks from the start of the computer to the start of the process, on Linux.
    pub(super) start_time: Option<u64>,
    pub(super) hermes_home: ProfileId,
    pidns: Option<String>,
}

impl ProcessRecord {
    fn of_this_process(home: &ProfileHome) -> Self {
        Self {
            pid: process::id(),
            kind: KIND,
            argv: env::args_os()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect(),
            start_time: process_stat("self").map(|stat| stat.start_time),
            hermes_home: home.id().clone(),
            pidns: pid_namespace(),
        }
    }
}

/// The numbers of processes have a meaning only inside one namespace, such as a container.
fn pid_namespace() -> Option<String> {
    let namespace = fs::metadata("/proc/self/ns/pid").ok()?;
    Some(namespace.ino().to_string())
}

/// The content of `gateway_state.json` and the answer to the control verb `status`.
#[derive(Clone, Debug, Serialize)]
pub(super) struct RuntimeStatus {
    #[serde(flatten)]
    process: ProcessRecord,
    gateway_state: &'static str,
    exit_reason: Option<String>,
    restart_requested: bool,
    /// The number of turns that run.
    active_agents: usize,
    /// The turns that a gateway waits for before it stops. `hermes update` names them.
    pub(super) active_work: Option<Vec<Value>>,
    platforms: Map<String, Value>,
    session_store: SessionStore,
    updated_at: DateTime<Utc>,
    code_sha: Option<String>,
    code_version: &'static str,
    /// What a person wants from the gateway of a container. The commands of Hermes write it into the file,
    /// and it stays there.
    #[serde(skip_serializing_if = "Option::is_none")]
    desired_state: Option<Value>,
}

/// Whether the gateway can use `state.db`.
#[derive(Clone, Copy, Debug, Default, Serialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub(super) enum SessionStore {
    #[default]
    Unknown,
    Ok,
    Unavailable,
}

/// The right to serve one home. It ends when this value is dropped.
#[derive(Debug)]
pub(super) struct Ownership {
    #[expect(dead_code, reason = "the file holds the lock until it closes")]
    lock: Option<File>,
    process: ProcessRecord,
    pid_path: PathBuf,
    state_path: PathBuf,
    /// The rights of a new state file.
    state_mode: u32,
    /// The state file could not be written the last time.
    has_failed: AtomicBool,
    /// The start is over.
    is_ready: AtomicBool,
    /// The gateway waits for its turns, and then it stops.
    is_draining: AtomicBool,
    /// Somebody asked for a restart. The program that watches the gateway starts it again.
    wants_restart: AtomicBool,
    /// Why a watchdog ends the process now.
    given_up: OnceLock<String>,
    session_store: OnceLock<SessionStore>,
    /// What each chat app says about its connection.
    platforms: Mutex<Map<String, Value>>,
    /// A chat app failed and nothing tries it again. The gateway goes on without it.
    has_parked_platform: AtomicBool,
}

/// Whether a chat app tries to connect again.
#[derive(Clone, Copy, Debug)]
pub(super) enum Retrying {
    Since(DateTime<Utc>),
    No,
}

/// A change of the connection of a chat app. A field that is `None` keeps its old value.
#[derive(Debug, Default)]
pub(super) struct PlatformChange<'a> {
    pub(super) state: &'static str,
    /// The code and the text of a mistake.
    pub(super) error: Option<(Option<&'a str>, Option<&'a str>)>,
    pub(super) needs_attention: Option<bool>,
    pub(super) retrying: Option<Retrying>,
    /// The numbers that the API server shows about itself.
    pub(super) metrics: Option<Value>,
}

impl Ownership {
    pub(super) fn claim(home: &ProfileHome) -> Result<Self, OwnershipError> {
        let lock_path = home.path().join("gateway.lock");
        let process = ProcessRecord::of_this_process(home);
        let lock = lock(&lock_path, &process)?;
        let owner = Self {
            lock: Some(lock),
            ..Self::without_lock(home, process)
        };
        owner.write_process()?;
        Ok(owner)
    }

    fn without_lock(home: &ProfileHome, process: ProcessRecord) -> Self {
        Self {
            lock: None,
            process,
            pid_path: home.path().join("gateway.pid"),
            state_path: home.path().join("gateway_state.json"),
            state_mode: FOR_A_STATE_FILE & !umask(),
            has_failed: AtomicBool::new(false),
            is_ready: AtomicBool::new(false),
            is_draining: AtomicBool::new(false),
            wants_restart: AtomicBool::new(false),
            given_up: OnceLock::new(),
            session_store: OnceLock::new(),
            platforms: Mutex::default(),
            has_parked_platform: AtomicBool::new(false),
        }
    }

    /// Writes the state of a gateway that did not start.
    pub(super) fn announce_a_failed_start(home: &ProfileHome, exit_reason: &str) {
        let process = ProcessRecord::of_this_process(home);
        Self::without_lock(home, process)
            .announce_the_end("startup_failed", Some(exit_reason.to_owned()));
    }

    /// The next states say that the start is over.
    pub(super) fn end_the_start(&self) {
        self.is_ready.store(true, Relaxed);
    }

    pub(super) fn is_ready(&self) -> bool {
        self.is_ready.load(Relaxed)
    }

    /// The next states say that the gateway waits for its turns.
    pub(super) fn drain(&self) {
        self.is_draining.store(true, Relaxed);
    }

    pub(super) fn is_draining(&self) -> bool {
        self.is_draining.load(Relaxed)
    }

    pub(super) fn request_restart(&self) {
        self.wants_restart.store(true, Relaxed);
    }

    pub(super) fn wants_restart(&self) -> bool {
        self.wants_restart.load(Relaxed)
    }

    /// The next states say that a watchdog ends the process. A chat that ends in this moment cannot change that.
    pub(super) fn give_up(&self, reason: &str) {
        self.given_up.get_or_init(|| reason.to_owned());
    }

    pub(super) fn process(&self) -> &ProcessRecord {
        &self.process
    }

    /// Keeps the new state of a chat app for the next state file, as `write_runtime_status` of Hermes does.
    pub(super) fn set_platform(&self, name: &str, change: &PlatformChange<'_>) {
        let mut platforms = self
            .platforms
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let platform = platforms.entry(name).or_insert_with(|| json!({}));
        platform["state"] = change.state.into();
        if let Some((code, message)) = change.error {
            platform["error_code"] = code.into();
            platform["error_message"] = message.into();
        }
        let is_connected = change.state == "connected";
        if let Some(needs) = change.needs_attention.or(is_connected.then_some(false)) {
            platform["needs_attention"] = needs.into();
        }
        if let Some(retrying) = change.retrying.or(is_connected.then_some(Retrying::No)) {
            platform["retrying_since"] = match retrying {
                Retrying::Since(since) => json!(since),
                Retrying::No => Value::Null,
            };
        }
        if let Some(metrics) = &change.metrics {
            platform["metrics"] = metrics.clone();
        }
        platform["updated_at"] = json!(Utc::now());
        platform["writer_pid"] = self.process.pid.into();
        platform["writer_start_time"] = self.process.start_time.into();
    }

    /// The next states say that a chat app stays off until the gateway starts again.
    pub(super) fn park_a_platform(&self) {
        self.has_parked_platform.store(true, Relaxed);
    }

    pub(super) fn status(&self, active_agents: usize) -> RuntimeStatus {
        RuntimeStatus {
            process: self.process.clone(),
            gateway_state: if self.given_up.get().is_some() {
                "degraded"
            } else if self.is_draining() {
                "draining"
            } else if self.is_ready() && self.has_parked_platform.load(Relaxed) {
                "degraded"
            } else if self.is_ready() {
                "running"
            } else {
                "starting"
            },
            exit_reason: self.given_up.get().cloned(),
            restart_requested: self.wants_restart(),
            active_agents,
            active_work: None,
            platforms: self
                .platforms
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
            session_store: self.session_store.get().copied().unwrap_or_default(),
            updated_at: Utc::now(),
            code_sha: None,
            code_version: HERMES_VERSION,
            desired_state: None,
        }
    }

    /// Writes whether `state.db` opened. The gateway is not ready yet.
    pub(super) fn announce_the_session_store(&self, state: SessionStore) {
        self.session_store.get_or_init(|| state);
        self.announce_the_start();
    }

    /// Writes that the gateway is not ready yet.
    pub(super) fn announce_the_start(&self) {
        self.publish(&self.status(0));
    }

    /// Writes the state file. As in Hermes, the gateway goes on when that does not work. Returns whether it worked.
    pub(super) fn publish(&self, status: &RuntimeStatus) -> bool {
        let written = self.write_state(status);
        let has_worked = written.is_ok();
        match written {
            Ok(()) => {
                if self.has_failed.swap(false, Relaxed) {
                    tracing::info!(target: "gateway.status", "Gateway runtime-status persistence recovered");
                }
            }
            Err(error) => {
                let error = crate::with_causes(&error);
                if self.has_failed.swap(true, Relaxed) {
                    tracing::debug!(target: "gateway.status", "Failed to persist gateway runtime status: {error}");
                } else {
                    tracing::warn!(
                        target: "gateway.status",
                        "Failed to persist gateway runtime status; later updates will retry: {error}"
                    );
                }
            }
        }
        has_worked
    }

    /// Writes the last state of the gateway. Returns whether it worked.
    ///
    /// It is `running` after a signal that nobody planned: a container starts such a gateway again.
    pub(super) fn announce_the_end(
        &self,
        gateway_state: &'static str,
        exit_reason: Option<String>,
    ) -> bool {
        self.publish(&RuntimeStatus {
            gateway_state,
            exit_reason,
            ..self.status(0)
        })
    }

    /// Writes a new process file. One that is there is from a gateway that was killed.
    fn write_process(&self) -> Result<(), OwnershipError> {
        let write = || {
            match fs::remove_file(&self.pid_path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
            let file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(FOR_A_PROCESS_FILE)
                .open(&self.pid_path)?;
            serde_json::to_writer(file, &self.process).map_err(|error| {
                // A part of a record is of no use. The first error is the one to report.
                fs::remove_file(&self.pid_path).ok();
                error.into()
            })
        };
        write().map_err(|source| OwnershipError::Write {
            path: self.pid_path.clone(),
            source,
        })
    }

    /// Removes the process file, unless it is the one of a gateway that took the place of this one.
    pub(super) fn remove_process(&self) {
        let pid = read_record(&self.pid_path).and_then(|record| recorded_pid(&record));
        if pid.is_none_or(|pid| pid == i64::from(self.process.pid)) {
            // `hermes gateway stop` can remove it first. A file that stays names a process that has ended.
            fs::remove_file(&self.pid_path).ok();
        }
    }

    /// Replaces the state file. The new one has the owner and the rights of the old one. A link stays,
    /// and its file is replaced.
    fn write_state(&self, status: &RuntimeStatus) -> Result<(), OwnershipError> {
        let write = || {
            let link = &self.state_path;
            let path = behind(link)?;
            let old = fs::metadata(&path).ok();
            let file = match NamedTempFile::new_in(folder_of(&path)?) {
                // The file behind the link can still be one that this user may write.
                Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                    NamedTempFile::new_in(folder_of(link)?)?
                }
                staged => staged?,
            };
            // The rights of a new file do not come from an ACL of the folder.
            let mut permissions = Permissions::from_mode(self.state_mode);
            if let Some(old) = old {
                // Only root can give a file away. For others the owner is the same already.
                fchown(file.as_file(), Some(old.uid()), Some(old.gid())).ok();
                permissions = old.permissions();
            }
            file.as_file().set_permissions(permissions)?;
            let status = RuntimeStatus {
                desired_state: read_record(&path)
                    .and_then(|mut old| Some(old.get_mut("desired_state")?.take())),
                ..status.clone()
            };
            persist(file, &path, |file| {
                serde_json::to_writer(file, &status).map_err(io::Error::from)
            })
        };
        write().map_err(|source| OwnershipError::Write {
            path: self.state_path.clone(),
            source,
        })
    }
}

/// The rights that the user takes away from each new file.
fn umask() -> u32 {
    // There is no way to only read it. A file of another thread gets less rights in between, not more.
    let umask = rustix::process::umask(Mode::from(FOR_OTHERS));
    rustix::process::umask(umask);
    umask.as_raw_mode()
}

/// The gateway that holds the lock of a home.
pub(super) struct RunningGateway {
    pub(super) pid: i64,
    pub(super) start_time: Option<u64>,
    /// A client started it with `--sessions-only`, and its record proves that it is the gateway of this
    /// home. Another gateway may end only such a process.
    pub(super) gives_way: bool,
}

impl RunningGateway {
    /// The process with this number, now.
    pub(super) fn of(pid: i64) -> Self {
        Self {
            pid,
            start_time: process_stat(&pid.to_string()).map(|stat| stat.start_time),
            gives_way: false,
        }
    }

    /// Finds the gateway of the home of this process, if it left its number. Its command does not have to name the
    /// profile, because the home can also come from `HERMES_HOME` or from the file `active_profile`.
    pub(super) fn find(home: &ProfileHome) -> Option<Self> {
        Self::find_where(home, |_, _| true)
    }

    /// Finds the gateway of any home, for a look at another profile. A number can now be of the gateway of a third profile,
    /// so its command or its answer must be for this home. It can wait for the answer, so it needs a thread that may
    /// block.
    pub(super) fn find_of(home: &ProfileHome) -> Option<Self> {
        Self::find_where(home, |pid, command| {
            is_command_of(command, home) || host::serves(pid, home)
        })
    }

    /// `is_for_home` gets the number and the command of a process that is a gateway.
    fn find_where(home: &ProfileHome, is_for_home: impl Fn(i64, &str) -> bool) -> Option<Self> {
        let is_live = |record: &Value| is_a_live_gateway(record, &is_for_home);
        let in_home = |name| home.path().join(name);
        let lock = in_home("gateway.lock");
        let process_file = read_record(&in_home("gateway.pid"));
        let is_held = is_locked(&lock) != Some(false);
        let holder = process_file
            .clone()
            .into_iter()
            .chain(read_record(&lock))
            .find(|record| is_held && is_of_a_gateway(record, home) && is_live(record));
        // Only a gateway that holds the lock gives way, and only its own process file proves it.
        let gives_way = holder.is_some()
            && process_file.is_some_and(|file| {
                holder.as_ref().and_then(recorded_pid) == recorded_pid(&file)
                    && proves_a_gateway_for_chats(&file, home)
            });
        // Somebody can remove the lock file while a gateway runs. Then only its state file is left.
        let record = holder.or_else(|| {
            read_record(&in_home("gateway_state.json")).filter(|state| {
                let has_ended = [Value::Null, "stopped".into(), "startup_failed".into()];
                !has_ended.contains(&state["gateway_state"])
                    && is_of_this_home(state, home)
                    && is_live(state)
            })
        })?;
        Some(Self {
            pid: recorded_pid(&record)?,
            start_time: record["start_time"].as_u64(),
            gives_way,
        })
    }

    pub(super) fn is_alive(&self) -> bool {
        is_record_of_a_running_process(&self.record())
    }

    /// Whether the number still belongs to this gateway. Only then another gateway may kill it.
    pub(super) fn is_the_same(&self) -> bool {
        is_the_same_process(&self.record())
    }

    fn record(&self) -> Value {
        json!({"pid": self.pid, "start_time": self.start_time})
    }
}

/// Whether the files of this home prove that the process is the gateway of this home, so that another one may
/// end it. Else the reason why not, from Hermes (MIT, see test-kit/HERMES-LICENSE).
pub(super) fn prove_the_gateway(pid: i64, home: &ProfileHome) -> Result<(), String> {
    let ours = home.path().display();
    let record = read_record(&home.path().join("gateway.pid"))
        .filter(says_it_is_a_gateway)
        .ok_or_else(|| format!("no valid gateway pid record to prove ownership of PID {pid}."))?;
    let recorded = recorded_pid(&record);
    if recorded != Some(pid) {
        let recorded = recorded.map_or_else(|| "None".to_owned(), |pid| pid.to_string());
        return Err(format!("pid record names {recorded}, not target {pid}."));
    }
    if !is_the_same_process(&record) {
        return Err(format!(
            "pid record start-time does not match the live process {pid} (stale/PID-reuse record)."
        ));
    }
    match record["hermes_home"].as_str().map(str::trim) {
        None | Some("") => {
            return Err(format!(
                "pid record predates hermes_home stampings; ownership of PID {pid} unprovable."
            ));
        }
        Some(named) if !is_of_this_home(&record, home) => {
            return Err(format!(
                "pid record belongs to a different HERMES_HOME ({named}, ours {ours}). Remove the stale PID \
                 record or stop the owning profile explicitly."
            ));
        }
        Some(_) => {}
    }
    let command = command_of(pid).unwrap_or_default();
    let words: Vec<_> = command.split(' ').collect();
    if names_another_home(&words, home) {
        return Err(format!(
            "target PID {pid} command line explicitly advertises a different profile than HERMES_HOME {ours}."
        ));
    }
    Ok(())
}

/// Whether a command is clearly for another profile or home.
fn names_another_home(words: &[&str], home: &ProfileHome) -> bool {
    let value_of = |option: &str| {
        let mut values = words.iter().enumerate().filter_map(|(place, word)| {
            if *word == option {
                return words.get(place + 1).copied();
            }
            word.strip_prefix(option)?.strip_prefix('=')
        });
        values.next_back()
    };
    let profile = home::named_profile(home.path()).map(|(_, name)| name);
    let mut profiles = ["--profile", "-p"].into_iter().filter_map(value_of);
    if profiles.any(|named| Some(named) != profile) {
        return true;
    }
    let assigned = words.iter().rev();
    let assigned = || {
        assigned
            .clone()
            .find_map(|word| word.strip_prefix("HERMES_HOME="))
    };
    value_of("--hermes-home")
        .or_else(assigned)
        .is_some_and(|named| Path::new(named).components().ne(home.path().components()))
}

/// The state file of the last gateway of a home.
pub(super) fn read_state(home: &Path) -> Option<Value> {
    read_record(&home.join("gateway_state.json"))
}

/// The state file of a gateway that runs, if the gateway wrote it a moment ago.
pub(super) fn fresh_state(home: &ProfileHome) -> Option<Value> {
    const LONGEST_AGE: TimeDelta = TimeDelta::seconds(120);
    let state = read_state(home.path())?;
    let written = DateTime::parse_from_rfc3339(state["updated_at"].as_str()?).ok()?;
    let is_fresh = Utc::now().signed_duration_since(written) <= LONGEST_AGE;
    (is_fresh && is_record_of_a_running_process(&state)).then_some(state)
}

/// Whether a record names this home, or no home, as older versions did.
fn is_of_this_home(record: &Value, home: &ProfileHome) -> bool {
    match record["hermes_home"].as_str() {
        None | Some("") => true,
        Some(named) => Path::new(named)
            .canonicalize()
            .is_ok_and(|named| named == home.path()),
    }
}

/// Whether the running process of a record can be the gateway of this home. Each gateway writes its own
/// record, so the same number and the same start time are the same process.
fn is_of_a_gateway(record: &Value, home: &ProfileHome) -> bool {
    let is_our_number = match &record["pidns"] {
        Value::Null => true,
        recorded => pid_namespace().is_some_and(|ours| *recorded == ours),
    };
    is_our_number && is_of_this_home(record, home)
}

/// Whether a record proves that its process is the gateway of this home, and that a client started it
/// with `--sessions-only`. Each part must be there, because another gateway may end this process.
fn proves_a_gateway_for_chats(record: &Value, home: &ProfileHome) -> bool {
    let has_home = record["hermes_home"]
        .as_str()
        .is_some_and(|home| !home.is_empty());
    says_it_is_a_gateway(record)
        && record["argv"]
            .as_array()
            .is_some_and(|argv| argv.iter().any(|word| word == "--sessions-only"))
        && is_the_same_process(record)
        && has_home
        && is_of_a_gateway(record, home)
}

/// Whether a record is of a gateway, and its command starts one.
fn says_it_is_a_gateway(record: &Value) -> bool {
    let words = record["argv"].as_array().into_iter().flatten();
    let words: Vec<_> = words.filter_map(Value::as_str).collect();
    record["kind"] == KIND && starts_a_gateway(&words.join(" "))
}

/// Whether a command starts a gateway of Hermes or of ferrmes, as `_gateway_command_subcommand` in Hermes
/// reads it.
fn starts_a_gateway(command: &str) -> bool {
    const PROGRAMS_OF_A_GATEWAY: [&str; 2] = ["hermes-gateway", "desktop-gateway.py"];
    const PROGRAMS: [&str; 2] = ["hermes", env!("CARGO_PKG_NAME")];
    let Some(words) = own_words(command) else {
        return false;
    };
    let words: Vec<_> = words
        .iter()
        .map(|word| word.trim_matches(['"', '\'']))
        .collect();
    let program = words.first().and_then(|word| word.rsplit('/').next());
    // `launchd` starts a gateway with this program, and the gateway is its child.
    if program == Some("osascript") {
        return false;
    }
    let names_one_of = |programs: [&str; 2]| {
        let mut names = words.iter().map(|word| word.rsplit('/').next());
        names.any(|name| programs.map(Some).contains(&name))
    };
    if names_one_of(PROGRAMS_OF_A_GATEWAY)
        || words.windows(2).any(|pair| pair == ["-m", "gateway.run"])
        || words
            .iter()
            .any(|word| *word == "gateway/run.py" || word.ends_with("/gateway/run.py"))
    {
        return true;
    }
    if !names_one_of(PROGRAMS)
        && !["hermes_cli.main", "hermes_cli/main.py"]
            .iter()
            .any(|module| words.iter().any(|word| word.contains(module)))
    {
        return false;
    }
    let is_profile = |word: &str| ["--profile", "-p"].contains(&word);
    let mut before = "";
    let mut words = words.into_iter().filter(|word| {
        let is_value = is_profile(std::mem::replace(&mut before, *word));
        !is_value
            && !is_profile(word)
            && !["--profile=", "-p="]
                .iter()
                .any(|option| word.starts_with(option))
    });
    if !words.any(|word| word == "gateway") {
        return false;
    }
    let words: Vec<_> = words.collect();
    let asks_for_help = words.iter().any(|word| ["-h", "--help"].contains(word));
    let action = words.iter().find(|word| !word.starts_with('-'));
    // Without a service manager, `restart` is the gateway itself.
    !asks_for_help && action.is_none_or(|action| ["run", "restart"].contains(action))
}

/// Whether a process holds this lock. `None` when nobody can say. The rules are those of `_probe_lock_file` of Hermes.
pub(super) fn is_locked(path: &Path) -> Option<bool> {
    match File::options().read(true).write(true).open(path) {
        Ok(file) => {
            let is_held = file.try_lock().is_err();
            if !is_held {
                // A program that starts at this moment has a copy of the open file. Without this, it keeps the lock.
                file.unlock().ok();
            }
            Some(is_held)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Some(false),
        Err(_) => None,
    }
}

/// Whether the process of a record runs, and its start time proves that it is the same one.
fn is_the_same_process(record: &Value) -> bool {
    recorded_pid(record)
        .and_then(|pid| process_stat(&pid.to_string()))
        .is_some_and(|stat| stat.state != "Z" && record["start_time"] == stat.start_time)
}

/// Whether the process of a record runs, and its command starts a gateway for the home. The rules are those of
/// `_live_pid_from_record` and `_record_matches_live_gateway_pid` of Hermes.
fn is_a_live_gateway(record: &Value, is_for_home: impl Fn(i64, &str) -> bool) -> bool {
    let Some(pid) = recorded_pid(record).filter(|_| is_record_of_a_running_process(record)) else {
        return false;
    };
    let Some(command) = command_of(pid) else {
        return says_it_is_a_gateway(record);
    };
    starts_a_gateway(&command) && is_for_home(pid, &command)
}

/// Whether the command of a process is the one of a gateway. Some systems do not show it, and then the files decide.
pub(super) fn runs_a_gateway(pid: i64) -> bool {
    command_of(pid).is_none_or(|command| starts_a_gateway(&command))
}

/// Whether the command of a gateway is for this home. A gateway of a named profile must name it, and the one of the default
/// profile must name no other. The rules are those of `_command_line_belongs_to_profile` of Hermes.
fn is_command_of(command: &str, home: &ProfileHome) -> bool {
    let words = own_words(command).unwrap_or_default();
    let named = words.iter().enumerate().find_map(|(at, word)| {
        word.strip_prefix("--profile=").or_else(|| {
            let next = words.get(at + 1).map(String::as_str);
            next.filter(|_| ["-p", "--profile"].contains(&word.as_str()))
        })
    });
    let is_named = |name: &str| named.is_some_and(|named| named.eq_ignore_ascii_case(name));
    // One space at each end, because a path can have a space too.
    let text = format!(" {} ", command.to_lowercase().replace(['"', '\''], ""));
    let ours = home.path().display().to_string().to_lowercase();
    let has_our_home = ["", "/"]
        .iter()
        .any(|end| text.contains(&format!(" hermes_home={ours}{end} ")));
    match home::named_profile(home.path()) {
        Some((_, name)) => is_named(name) || has_our_home,
        None => {
            (named.is_none() || is_named(home::DEFAULT_PROFILE))
                && (has_our_home || !text.contains(" hermes_home="))
        }
    }
}

/// The words of the command that a process runs itself, in small letters. `None` for a process that only carries the
/// command of another one, such as the watcher that starts a gateway again.
fn own_words(command: &str) -> Option<Vec<String>> {
    let words: Vec<_> = command.split_whitespace().collect();
    let own = own_command(&words)?.to_lowercase();
    Some(own.split('\0').map(str::to_owned).collect())
}

/// Replaces a file in one step, so that a reader never sees a part of it. Only the user can read it.
pub(super) fn replace_file(
    path: &Path,
    write: impl FnOnce(&mut NamedTempFile) -> io::Result<()>,
) -> io::Result<()> {
    persist(NamedTempFile::new_in(folder_of(path)?)?, path, write)
}

pub(crate) fn replace_lifecycle_file(
    path: &Path,
    write: impl FnOnce(&mut NamedTempFile) -> io::Result<()>,
) -> io::Result<()> {
    let destination = behind(path)?;
    let old = fs::metadata(&destination).ok();
    let file = tempfile::Builder::new()
        .permissions(Permissions::from_mode(0o666))
        .tempfile_in(folder_of(&destination)?)?;
    if let Some(old) = old {
        file.as_file().set_permissions(old.permissions())?;
    }
    persist(file, &destination, write)
}

/// The file that a link leads to, also through other links and when it does not exist yet. Another path stays
/// the same.
fn behind(path: &Path) -> io::Result<PathBuf> {
    /// As many as the system follows.
    const MOST_LINKS: usize = 40;
    let mut path = path.to_owned();
    for _ in 0..MOST_LINKS {
        let Ok(target) = fs::read_link(&path) else {
            return Ok(path);
        };
        path = folder_of(&path)?.join(target);
    }
    Err(io::Error::other("too many links"))
}

fn folder_of(path: &Path) -> io::Result<&Path> {
    path.parent().ok_or(io::ErrorKind::InvalidInput.into())
}

fn persist(
    mut file: NamedTempFile,
    path: &Path,
    write: impl FnOnce(&mut NamedTempFile) -> io::Result<()>,
) -> io::Result<()> {
    write(&mut file)?;
    file.as_file().sync_all()?;
    match file.persist(path) {
        // A file that is a mount of its own, as in a container, or one on another disk has no such step.
        Err(failed)
            if [io::ErrorKind::ResourceBusy, io::ErrorKind::CrossesDevices]
                .contains(&failed.error.kind()) =>
        {
            fs::copy(failed.file.path(), path)?;
            File::open(path)?.sync_all()
        }
        persisted => Ok(persisted.map(drop)?),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{chown, symlink};

    fn record() -> ProcessRecord {
        ProcessRecord {
            pid: 1,
            kind: "hermes-gateway",
            argv: Vec::new(),
            start_time: None,
            hermes_home: "/home".to_owned().into(),
            pidns: None,
        }
    }

    /// Makes a lock file that this user can read but not use, as after a gateway of another user.
    fn unusable_lock(path: &Path) {
        fs::write(path, r#"{"pid": 1}"#).unwrap();
        if rustix::process::getuid().is_root() {
            chown(path, Some(65534), None).unwrap();
        } else {
            fs::set_permissions(path, Permissions::from_mode(0o400)).unwrap();
        }
    }

    #[test]
    fn a_lock_that_is_a_link_or_has_a_second_name_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        let (target, link, second) = (
            folder.path().join("target"),
            folder.path().join("link"),
            folder.path().join("second"),
        );
        fs::write(&target, "text").unwrap();
        symlink(&target, &link).unwrap();
        assert!(matches!(
            lock(&link, &record()),
            Err(OwnershipError::Write { .. })
        ));
        fs::hard_link(&target, &second).unwrap();
        assert!(matches!(
            lock(&second, &record()),
            Err(OwnershipError::UnsafeLinks)
        ));
        assert_eq!(fs::read_to_string(&target).unwrap(), "text");
    }

    /// The case of `test_stale_unopenable_gateway_lock_is_replaced_on_boot` in Hermes.
    #[test]
    fn an_old_lock_that_this_user_cannot_use_is_replaced() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("gateway.lock");
        unusable_lock(&path);
        let _held = lock(&path, &record()).unwrap();
        let new = fs::metadata(&path).unwrap();
        assert_eq!(new.mode() & 0o777, ONLY_OWNER);
        assert_eq!(new.uid(), rustix::process::getuid().as_raw());
        assert!(
            fs::read_to_string(&path)
                .unwrap()
                .contains("hermes-gateway")
        );
    }

    /// The cases of `test_unusable_gateway_lock_held_or_linked_is_never_unlinked` in Hermes.
    #[test]
    fn a_lock_that_somebody_can_hold_is_never_replaced() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("gateway.lock");
        unusable_lock(&path);
        let inode = fs::metadata(&path).unwrap().ino();
        let is_refused = || lock(&path, &record()).is_err();

        let holder = File::open(&path).unwrap();
        holder.lock().unwrap();
        assert!(is_refused());
        holder.unlock().unwrap();

        let pid_file = folder.path().join("gateway.pid");
        fs::write(&pid_file, process::id().to_string()).unwrap();
        assert!(is_refused());
        fs::remove_file(&pid_file).unwrap();

        let second = folder.path().join("second");
        fs::hard_link(&path, &second).unwrap();
        assert!(is_refused());
        fs::remove_file(&second).unwrap();

        assert_eq!(fs::metadata(&path).unwrap().ino(), inode);
        assert!(!is_refused());
    }

    /// The case of `test_reserve_refuses_an_unreadable_lock_with_recovery_command` in Hermes.
    #[test]
    fn a_lock_that_this_user_cannot_read_is_refused_with_the_way_out() {
        if rustix::process::getuid().is_root() {
            // Root can read each file. Hermes leaves out this test for root too.
            return;
        }
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("gateway.lock");
        fs::write(&path, "").unwrap();
        fs::set_permissions(&path, Permissions::from_mode(0o000)).unwrap();
        let error = lock(&path, &record()).unwrap_err().to_string();
        assert!(error.starts_with("foreign_stale_lock: "), "{error}");
        assert!(error.contains(&format!("sudo rm {}", path.display())));
        assert!(path.exists());
    }

    #[test]
    fn a_process_file_names_a_process_that_runs_only_with_its_start_time() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("gateway.pid");
        let is_alive = |text: &str| {
            fs::write(&path, text).unwrap();
            is_alive(&path)
        };
        let pid = process::id();
        assert!(is_alive(&pid.to_string()));
        assert!(is_alive(&format!(
            r#"{{"pid": {pid}, "start_time": null}}"#
        )));
        for text in ["", "text", "{}", "0", "2147483647"] {
            assert!(!is_alive(text), "{text}");
        }
        #[cfg(target_os = "linux")]
        {
            let start_time = process_stat("self").unwrap().start_time;
            let record = |time| format!(r#"{{"pid": {pid}, "start_time": {time}}}"#);
            assert!(is_alive(&record(start_time)));
            assert!(!is_alive(&record(start_time + 1)));
        }
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn the_start_time_is_the_one_that_the_system_knows() {
        // Field 22 of /proc/self/stat. The name of the test program has no spaces.
        let stat = fs::read_to_string("/proc/self/stat").unwrap();
        let expected = stat.split(' ').nth(21).unwrap().parse().ok();
        assert_eq!(process_stat("self").map(|stat| stat.start_time), expected);
    }

    fn home_in(folder: &Path) -> ProfileHome {
        ProfileHome::open(crate::gateway::home::HomeSources {
            profile: None,
            hermes_home: Some(folder.join("home")),
            user_home: None,
        })
        .unwrap()
    }

    /// The cases of `test_atomic_replace_symlinks.py` in Hermes: a link stays, also when its file does not
    /// exist yet, and a file on another disk keeps its rights.
    #[test]
    fn a_state_file_that_is_a_link_stays_a_link() {
        let folder = tempfile::tempdir().unwrap();
        // This folder is a disk of its own on Linux.
        let other_disk = tempfile::tempdir_in("/dev/shm").ok();
        let folders = [Some(&folder), other_disk.as_ref()].into_iter().flatten();
        for (target, exists) in folders
            .map(|folder| folder.path().join("target"))
            .flat_map(|target| [(target.clone(), false), (target, true)])
        {
            let folder = tempfile::tempdir().unwrap();
            let home = home_in(folder.path());
            let link = home.path().join("gateway_state.json");
            let second_link = home.path().join("current.json");
            symlink("current.json", &link).unwrap();
            symlink(&target, &second_link).unwrap();
            if exists {
                fs::set_permissions(&target, Permissions::from_mode(0o640)).unwrap();
            }
            let owner = Ownership::claim(&home).unwrap();
            owner.publish(&owner.status(2));
            assert!(link.is_symlink() && second_link.is_symlink());
            assert_eq!(read_record(&target).unwrap()["active_agents"], 2);
            if exists {
                assert_eq!(fs::metadata(&target).unwrap().mode() & 0o777, 0o640);
            }
        }
    }

    /// As for a file that is a mount of its own in a container: it cannot be replaced.
    #[test]
    #[cfg(target_os = "linux")]
    fn a_file_that_cannot_be_replaced_gets_the_new_text() {
        let (here, other_disk) = (
            tempfile::tempdir().unwrap(),
            tempfile::tempdir_in("/dev/shm").unwrap(),
        );
        let path = here.path().join("file");
        fs::write(&path, "a longer old text").unwrap();
        let new = NamedTempFile::new_in(other_disk.path()).unwrap();
        persist(new, &path, |file| io::Write::write_all(file, b"new")).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        assert_eq!(fs::read_dir(other_disk.path()).unwrap().count(), 0);
    }

    /// A process with this command, until its value goes away.
    #[cfg(target_os = "linux")]
    struct Running(process::Child);

    #[cfg(target_os = "linux")]
    impl Running {
        fn start(folder: &Path, words: &[&str]) -> Self {
            let program = folder.join("hermes");
            fs::write(&program, "echo\nread -r end\n").unwrap();
            let mut command = process::Command::new("sh");
            command.arg(&program).args(words);
            command.stdin(process::Stdio::piped());
            command.stdout(process::Stdio::piped());
            let mut child = command.spawn().unwrap();
            // `spawn` can return a moment before the system knows the new command. The line comes after that.
            let mut line = [0];
            io::Read::read_exact(child.stdout.as_mut().unwrap(), &mut line).unwrap();
            Self(child)
        }

        fn id(&self) -> u32 {
            self.0.id()
        }
    }

    #[cfg(target_os = "linux")]
    impl Drop for Running {
        fn drop(&mut self) {
            drop(self.0.stdin.take());
            self.0.wait().ok();
        }
    }

    /// The record of a process, as a gateway for chats writes it.
    #[cfg(target_os = "linux")]
    fn record_of(pid: u32, home: &ProfileHome) -> Value {
        json!({
            "pid": pid,
            "start_time": process_stat(&pid.to_string()).unwrap().start_time,
            "kind": KIND,
            "argv": ["hermes", "gateway", "run", "--sessions-only"],
            "hermes_home": home.id(),
            "pidns": pid_namespace(),
            "gateway_state": "running",
        })
    }

    #[cfg(target_os = "linux")]
    fn with(record: &Value, name: &str, value: impl Into<Value>) -> Value {
        let mut record = record.clone();
        record[name] = value.into();
        record
    }

    /// Whether the gateway that `gateway.pid`, `gateway.lock` and `gateway_state.json` name gives way.
    #[cfg(target_os = "linux")]
    fn found(
        home: &ProfileHome,
        gateway: &Running,
        is_held: bool,
        files: [&Value; 3],
    ) -> Option<bool> {
        found_by(RunningGateway::find, home, gateway, is_held, files)
    }

    #[cfg(target_os = "linux")]
    fn found_by(
        find: fn(&ProfileHome) -> Option<RunningGateway>,
        home: &ProfileHome,
        gateway: &Running,
        is_held: bool,
        files: [&Value; 3],
    ) -> Option<bool> {
        for (name, record) in ["gateway.pid", "gateway.lock", "gateway_state.json"]
            .into_iter()
            .zip(files)
        {
            fs::write(home.path().join(name), record.to_string()).unwrap();
        }
        let lock = File::open(home.path().join("gateway.lock")).unwrap();
        if is_held {
            lock.lock().unwrap();
        }
        let found = find(home);
        // Another test can start a program now, which has a copy of the open file for a moment.
        lock.unlock().unwrap();
        let found = found?;
        assert_eq!(found.pid, i64::from(gateway.id()));
        Some(found.gives_way)
    }

    /// Cases of `test_status.py` and `test_replace_ownership_guard.py` in Hermes.
    #[test]
    fn a_command_of_a_gateway_is_known() {
        for command in [
            "hermes gateway",
            "hermes --profile ops gateway run --replace",
            "hermes -p gateway gateway run",
            "/usr/bin/python3 -m hermes_cli.main --profile=ops gateway --accept-hooks run",
            "/opt/hermes/hermes_cli/main.py gateway restart",
            "/opt/hermes/gateway/run.py",
            "python -m gateway.run",
            "/usr/local/bin/hermes-gateway",
            "/opt/ferrmes gateway run --sessions-only",
            "python -c import os, re, sys\nfrom hermes_cli.main import main\nsys.exit(main()) gateway run",
        ] {
            assert!(starts_a_gateway(command), "{command}");
        }
        for command in [
            "",
            "hermes gateway status",
            "hermes gateway run --help",
            "hermes -p gateway chat",
            "hermes chat",
            "vim gateway run",
            "-c gateway run",
            // It starts the gateway later, as `_spawn_gateway_restart_watcher` does.
            "python -c import sys, time; time.sleep(1) 123 python -m hermes_cli.main gateway run",
            "python -X utf8 -uc import sys, time; time.sleep(1) 123 hermes gateway run",
            "osascript -l JavaScript -e hermes gateway run",
        ] {
            assert!(!starts_a_gateway(command), "{command}");
        }
    }

    /// Cases of `test_status.py` in Hermes and answers of `_command_line_belongs_to_profile`.
    #[test]
    fn a_command_names_its_profile() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().join("John Doe");
        let named = root.join("profiles/ops");
        fs::create_dir_all(&named).unwrap();
        let is_of = |home: &Path, command: &str| {
            let home = ProfileHome::existing(home).unwrap();
            let command = command.replace(
                "<root>",
                &root.canonicalize().unwrap().display().to_string(),
            );
            is_command_of(&command, &home)
        };
        for command in [
            "hermes gateway run",
            "hermes -p Default gateway run",
            "hermes --profile default gateway run",
            "HERMES_HOME=<root>/ hermes gateway run",
            "HERMES_HOME='<root>' hermes gateway run",
            "FOO=HERMES_HOME=/x hermes gateway run",
            "python -P -c import os, re, sys\nfrom hermes_cli.main import main\nsys.exit(main()) gateway run",
        ] {
            assert!(is_of(&root, command), "{command}");
        }
        for command in [
            "hermes --profile=ops gateway run",
            "hermes -p ops gateway run",
            "HERMES_HOME=<root>/profiles/ops hermes gateway run",
            "python -P -m hermes_cli.main gateway run",
        ] {
            assert!(!is_of(&root, command), "{command}");
        }
        for command in [
            "hermes -p ops gateway run",
            "hermes gateway run --profile OPS",
            "hermes --profile=ops gateway",
            "HERMES_HOME=<root>/profiles/ops hermes gateway run",
        ] {
            assert!(is_of(&named, command), "{command}");
        }
        for command in [
            "hermes gateway run",
            "hermes -p ops-2 gateway run",
            "hermes -p=ops gateway run",
            "HERMES_HOME=<root>/profiles/ops2 hermes gateway run",
        ] {
            assert!(!is_of(&named, command), "{command}");
        }
    }

    /// `test_runtime_status_running_pid_rejects_pid_reused_by_other_profile` and
    /// `test_runtime_status_running_pid_accepts_matching_profile_cmdline` of Hermes. The command decides, with a start time
    /// that is right and also without one. For its own home, a gateway starts with `HERMES_HOME` or `active_profile` too, so
    /// there `get_running_pid` of Hermes does not ask for the profile.
    #[test]
    #[cfg(target_os = "linux")]
    fn a_record_needs_the_command_of_the_gateway() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        let named = root.join("profiles/ops");
        fs::create_dir_all(&named).unwrap();
        let own: fn(&ProfileHome) -> _ = RunningGateway::find;
        let is_found_by = |find: fn(&ProfileHome) -> _, home: &Path, words: &[&str]| {
            let home = ProfileHome::existing(home).unwrap();
            let gateway = Running::start(root, words);
            let full = record_of(gateway.id(), &home);
            let timeless = with(&full, "start_time", Value::Null);
            let none = &Value::Null;
            let answers = [&full, &timeless].map(|record| {
                [
                    (true, [record, record, none]),
                    (false, [none, none, record]),
                ]
                .map(|(is_held, files)| found_by(find, &home, &gateway, is_held, files).is_some())
            });
            assert_eq!(answers[0], answers[1], "{words:?}");
            assert_eq!(answers[0][0], answers[0][1], "{words:?}");
            answers[0][0]
        };
        let is_found =
            |home: &Path, words: &[&str]| is_found_by(RunningGateway::find_of, home, words);
        assert!(is_found(root, &["gateway", "run", "--replace"]));
        assert!(is_found(root, &["gateway", "restart"]));
        assert!(is_found(&named, &["-p", "ops", "gateway", "run"]));
        // The number is now of another program.
        assert!(!is_found(root, &["-p", "ops", "gateway", "run"]));
        assert!(!is_found(&named, &["gateway", "run", "--replace"]));
        assert!(!is_found(root, &["chat"]));
        assert!(is_found_by(own, &named, &["gateway", "run", "--replace"]));
        assert!(!is_found_by(own, &named, &["-p", "ops", "chat"]));
    }

    /// Cases of `test_replace_ownership_guard.py`, `test_status.py` and
    /// `test_pid_namespace_lock_records.py` in Hermes.
    #[test]
    #[cfg(target_os = "linux")]
    fn the_gateway_that_holds_the_lock_is_found_by_its_own_record() {
        let folder = tempfile::tempdir().unwrap();
        let home = home_in(folder.path());
        let mut ended = process::Command::new("true").spawn().unwrap();
        while process_stat(&ended.id().to_string()).unwrap().state != "Z" {
            std::thread::yield_now();
        }
        let gateway = Running::start(folder.path(), &["gateway", "run"]);
        let found = |is_held, files: [&Value; 3]| found(&home, &gateway, is_held, files);
        let this = record_of(gateway.id(), &home);
        let full = with(&this, "argv", json!(["hermes", "gateway", "run"]));
        let none = &Value::Null;
        assert_eq!(found(true, [&this, &full, none]), Some(true));
        assert_eq!(found(true, [&full, &full, none]), Some(false));
        assert_eq!(found(true, [none, &this, none]), Some(false));
        // The process file is of another gateway, which has ended.
        let old = record_of(ended.id(), &home);
        assert_eq!(found(true, [&old, &full, none]), Some(false));
        // A number from another container means nothing here.
        for namespace in [json!("1"), json!(1)] {
            let elsewhere = with(&this, "pidns", namespace);
            assert_eq!(found(true, [&elsewhere, &elsewhere, none]), None);
        }
        ended.wait().unwrap();
    }

    /// The cases of `test_status.py` in Hermes without `gateway.lock`, which somebody can remove.
    #[test]
    #[cfg(target_os = "linux")]
    fn without_the_lock_a_gateway_is_found_by_its_state() {
        let folder = tempfile::tempdir().unwrap();
        let home = home_in(folder.path());
        let gateway = Running::start(folder.path(), &["gateway", "run"]);
        let found = |is_held, files: [&Value; 3]| found(&home, &gateway, is_held, files);
        let this = record_of(gateway.id(), &home);
        let none = &Value::Null;
        assert_eq!(found(false, [&this, &this, none]), None);
        assert_eq!(found(false, [none, none, &this]), Some(false));
        // Hermes ends only a gateway that holds its lock.
        assert_eq!(found(false, [&this, none, &this]), Some(false));
        for (name, value) in [
            ("start_time", json!(1)),
            ("gateway_state", json!("stopped")),
            ("gateway_state", json!("startup_failed")),
            ("hermes_home", json!("/")),
        ] {
            assert_eq!(found(false, [none, none, &with(&this, name, value)]), None);
        }
    }
}
