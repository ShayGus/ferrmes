//! The one gateway of a user.
//!
//! Hermes wants one gateway for each user of a computer. The first one holds a lock and leaves a
//! record in a folder that all homes of the user share. A second one finds the first one there, asks
//! it which profiles it serves, and ends if there is nothing left to serve.
//!
//! The messages and the log lines are texts from Hermes (MIT, see test-kit/HERMES-LICENSE).

use std::{
    env,
    fmt::{self, Write as _},
    fs::{self, DirBuilder, File, OpenOptions, Permissions},
    io,
    os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use chrono::Utc;
use serde::Serialize;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::UnixStream,
    runtime::Handle,
};

use super::{
    control,
    home::{self, ProfileHome},
    ownership::{self, ProcessRecord, RunningGateway, is_locked, replace_file},
    stopping::whole_number,
    takeover,
};

const ROLE: &str = "gateway";
const PROTOCOL: u32 = 1;
const ONLY_OWNER_FOLDER: u32 = 0o700;
const FOR_OTHERS: u32 = 0o077;
/// Two start times of one process are at most so far apart, in clock ticks and in seconds.
const CLOCK_DRIFT_TICKS: u64 = 200;
const CLOCK_DRIFT: f64 = 2.0;
/// A record without the name of its boot can be this much older than the boot, in seconds.
const BOOT_SLACK: f64 = 120.0;

const ANSWER_TIME: Duration = Duration::from_secs(2);
const RESCAN_TIME: Duration = Duration::from_secs(8);
/// The first gateway leaves its record a moment before it opens its control socket.
const SOCKET_TIME: Duration = Duration::from_secs(5);
const SOCKET_POLL: Duration = Duration::from_millis(250);

/// The exit code that asks a supervisor to try again later.
const TRY_AGAIN: u8 = 75;
/// The exit code that asks a supervisor to stop trying.
const NEVER: u8 = 78;

/// What a gateway needs to find the others of this user.
#[derive(Clone)]
pub(super) struct Host {
    /// The folder that all homes of the user share.
    folder: PathBuf,
    /// The folder that holds all homes of this install.
    root: PathBuf,
    /// Whether a program watches this one and starts it again. Not each program that starts a gateway
    /// does that, see [`control::supervisor`].
    is_supervised: bool,
}

/// Why this program does not start a gateway.
pub(super) struct Declined {
    /// The text for the person, on stdout. It can be empty.
    pub(super) message: String,
    pub(super) exit_code: u8,
}

impl Host {
    pub(super) fn new(home: &ProfileHome, variable: impl Fn(&str) -> Option<String>) -> Self {
        Self {
            folder: folder(&variable),
            root: home::root_of(home.path()),
            is_supervised: is_supervised(&variable),
        }
    }

    fn record_path(&self) -> PathBuf {
        self.folder.join(format!("host-{ROLE}.json"))
    }

    fn lock_path(&self) -> PathBuf {
        self.folder.join(format!("host-{ROLE}.lock"))
    }

    /// The gateway that the record names, also when it has ended.
    fn owner(&self) -> Option<Owner> {
        Owner::read_from(&self.record_path(), &self.root)
    }

    /// Looks if there is room for this gateway, or says why it must not start.
    ///
    /// A gateway that a client started with `--sessions-only` gives its place to one that serves all, if
    /// it has no work. Returns whether there is one, and [`Self::take_the_place`] ends it.
    pub(super) fn look_for_room(
        &self,
        home: &ProfileHome,
        is_only_for_chats: bool,
    ) -> Result<bool, Declined> {
        if is_only_for_chats || !RunningGateway::find(home).is_some_and(|old| old.gives_way) {
            return self.look(home).map(|()| false);
        }
        if !has_work(home).unwrap_or(true) {
            return Ok(true);
        }
        self.look(home).map(|()| false).map_err(|declined| Declined {
            message: format!(
                "ℹ The dashboard's sessions-only gateway has live work (a chat turn or a job), so it was left \
                 running. Start the full gateway once that work ends, or end it first: hermes gateway stop\n{}",
                declined.message
            ),
            ..declined
        })
    }

    /// Ends the old gateway. Some time went by since [`Self::look_for_room`], so another one can run now.
    pub(super) fn take_the_place(&self, home: &ProfileHome) -> Result<(), Declined> {
        let Some(old) = RunningGateway::find(home).filter(|old| old.gives_way) else {
            return self.look(home);
        };
        if takeover::end(&old, home) {
            return Ok(());
        }
        Err(Declined {
            message: String::new(),
            exit_code: 1,
        })
    }

    /// Looks for a gateway that serves this home already. Waits some seconds if there is one that does
    /// not answer.
    fn look(&self, home: &ProfileHome) -> Result<(), Declined> {
        if let Some(first) = FirstGateway::find(self, Duration::ZERO)
            && !is_of_another_install(&first.home, home.path())
        {
            let (message, exit_code) = match first.answer_for(self, home.name()) {
                Answer::Serves(first) => (
                    first.serves_already(home.name()),
                    if self.is_supervised { TRY_AGAIN } else { 0 },
                ),
                Answer::DoesNotServe(first) if first.profiles.is_none() => {
                    (first.does_not_answer(home.name()), TRY_AGAIN)
                }
                Answer::DoesNotServe(first) => (first.will_not_serve(home.name()), NEVER),
                Answer::ServesOnlyItself | Answer::IsGone => return self.look_in(home),
            };
            return Err(Declined { message, exit_code });
        }
        self.look_in(home)
    }

    /// Looks for a gateway of this home that could not leave a record for the user.
    fn look_in(&self, home: &ProfileHome) -> Result<(), Declined> {
        let Some(RunningGateway { pid, .. }) = RunningGateway::find(home) else {
            return Ok(());
        };
        let message = if self.is_supervised {
            format!(
                "\n❌ A gateway already owns this host (PID {pid}).\n   \
                 One gateway per host serves every profile, so there is nothing to start here.\n   \
                 Attach is impossible: PID {pid} published no usable host record\n   \
                 (an older build, or an unwritable lock directory).\n   \
                 Take the host over:  hermes gateway run --replace\n   \
                 Or stop it first:    hermes gateway stop\n"
            )
        } else {
            format!(
                "✗ A gateway is already running (PID {pid}), so your bots are most likely online already.\n  \
                 Check with `hermes gateway status`.\n  \
                 To restart it: `hermes gateway restart`. To stop it: `hermes gateway stop`.\n  \
                 To replace it from here: `hermes gateway run --replace`."
            )
        };
        Err(Declined {
            message,
            exit_code: 1,
        })
    }
}

/// Whether a stop of the gateway of this home would end some work. `None` when nobody can say.
fn has_work(home: &ProfileHome) -> Option<bool> {
    let work = ask(home.path(), "active-work", ANSWER_TIME)
        .filter(|work| work["active_work"].is_array())
        // A gateway that does not answer, or an older one. Its state file says the same.
        .or_else(|| ownership::fresh_state(home))?;
    let units = work["active_work"].as_array();
    Some(
        whole_number(&work["active_agents"]).is_some_and(|count| count > 0)
            || units.is_some_and(|units| !units.is_empty()),
    )
}

/// The lock and the record of this gateway. Both go away when this value is dropped.
pub(super) struct HostRole {
    _lock: File,
    host: Host,
    record: HostRecord,
}

impl HostRole {
    /// Makes this gateway the one of the user. Without a role, it runs and nobody finds it here:
    /// another gateway has the role and does not mind, or the folder cannot be used.
    pub(super) fn claim(
        host: Host,
        home: &ProfileHome,
        this: &ProcessRecord,
    ) -> Result<Option<Self>, Declined> {
        let path = host.lock_path();
        let lock = make(&host.folder).and_then(|()| {
            OpenOptions::new()
                .read(true)
                .append(true)
                .create(true)
                .open(&path)
        });
        let lock = match lock {
            Ok(lock) => lock,
            Err(error) => {
                tracing::warn!(
                    target: "gateway.run",
                    "Host gateway lock could not be opened ({}); this gateway is not discoverable. \
                     No second gateway is implied — the lock directory itself is unusable.",
                    PythonError(&error, &path)
                );
                return Ok(None);
            }
        };
        if lock.try_lock().is_ok() {
            let role = Self {
                _lock: lock,
                host,
                record: HostRecord::new(home, this),
            };
            role.publish();
            return Ok(Some(role));
        }
        let owner = host.owner();
        let name = || owner.as_ref().map(Owner::describe);
        if let Some(owner) = &owner
            && is_of_another_install(&owner.home, home.path())
        {
            tracing::warn!(
                target: "gateway.run",
                "Another Hermes home's gateway owns this host ({}); starting this home's gateway beside it.",
                owner.describe()
            );
            return Ok(None);
        }
        let first = FirstGateway::find(&host, Duration::ZERO);
        if first.is_some_and(|first| {
            matches!(first.ask_to_serve(home.name()), Answer::ServesOnlyItself)
        }) {
            tracing::warn!(
                target: "gateway.run",
                "Another profile's standalone gateway owns this host ({}); starting beside it rather \
                 than retrying a race no second profile can win. Fold every profile onto one gateway \
                 with: hermes gateway migrate --multiplex",
                name().unwrap_or_else(|| "owner unknown".to_owned())
            );
            return Ok(None);
        }
        let name = name().unwrap_or_else(|| "owner unknown (its record is gone)".to_owned());
        tracing::error!(target: "gateway.run", "Refusing to start a second gateway on this host: {name}");
        Err(Declined {
            message: format!(
                "❌ Another gateway already owns this host: {name}\n   \
                 Exactly one gateway per host serves every profile, so this process will not start a\n   \
                 second one (it would double-bind this profile's platforms).\n   \
                 Fold every profile onto the owner:  hermes gateway migrate --multiplex\n   \
                 Or stop the other gateway first, then start this one.\n   \
                 Or start one anyway (skips the host-lock check):  hermes gateway run --force\n   \
                 (--replace does not skip this check; it only replaces an owner that serves this profile.)"
            ),
            exit_code: TRY_AGAIN,
        })
    }

    /// Writes which profile this gateway serves. The control socket must be open, because other
    /// programs ask there.
    pub(super) fn serve(&mut self, profile: &str) {
        self.record.profiles = vec![profile.to_owned()];
        self.publish();
    }

    fn publish(&self) {
        let record = HostRecord {
            updated_at: Utc::now().to_rfc3339(),
            ..self.record.clone()
        };
        let written = replace_file(&self.host.record_path(), |file| {
            serde_json::to_writer_pretty(file, &record).map_err(io::Error::from)
        });
        if written.is_err() {
            tracing::warn!(
                target: "gateway.host_rendezvous",
                "host {ROLE} record could not be published; discovery will not find it"
            );
        }
    }
}

impl Drop for HostRole {
    fn drop(&mut self) {
        let owner = self.host.owner();
        if owner.is_none_or(|owner| owner.pid == i64::from(self.record.pid)) {
            // Without the folder there is no record.
            fs::remove_file(self.host.record_path()).ok();
        }
    }
}

/// What the gateway of the user writes about itself.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct HostRecord {
    role: &'static str,
    home: String,
    pid: u32,
    create_time: Option<f64>,
    start_time: Option<u64>,
    boot_epoch: String,
    host: &'static str,
    port: Option<u16>,
    protocol_version: u32,
    token_fingerprint: &'static str,
    profiles: Vec<String>,
    updated_at: String,
}

impl HostRecord {
    fn new(home: &ProfileHome, this: &ProcessRecord) -> Self {
        Self {
            role: ROLE,
            home: home.path().display().to_string(),
            pid: this.pid,
            create_time: this.start_time.and_then(seconds_from_1970),
            start_time: this.start_time,
            boot_epoch: boot_epoch(),
            host: "",
            port: None,
            protocol_version: PROTOCOL,
            token_fingerprint: "",
            profiles: Vec::new(),
            updated_at: String::new(),
        }
    }
}

/// The gateway that a record names. It can have ended.
struct Owner {
    pid: i64,
    home: PathBuf,
    create_time: Option<f64>,
    start_time: Option<u64>,
    boot_epoch: String,
    is_our_protocol: bool,
    /// Where it listens, for the person.
    place: String,
    profiles: Vec<String>,
}

impl Owner {
    /// Reads a record. One that another user made does not count. An old record without a home is of the
    /// install in `root`.
    fn read_from(path: &Path, root: &Path) -> Option<Self> {
        let this_user = rustix::process::getuid().as_raw();
        for part in [path, path.parent()?] {
            let owner = fs::metadata(part).ok()?.uid();
            if owner != this_user {
                tracing::warn!(
                    target: "gateway.host_rendezvous",
                    "ignoring host record {}: owned by uid {owner} (expected {this_user})",
                    path.display()
                );
                return None;
            }
        }
        let text = fs::read_to_string(path).ok()?;
        let record: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
        if record["role"] != ROLE {
            return None;
        }
        let text = |name: &str| record[name].as_str().unwrap_or_default();
        let port = record["port"]
            .as_u64()
            .filter(|port| (1..=65535).contains(port));
        let host = Some(text("host")).filter(|host| !host.is_empty());
        Some(Self {
            pid: record["pid"].as_i64().filter(|pid| *pid > 0)?,
            home: match text("home") {
                "" => root.to_owned(),
                home => home.into(),
            },
            create_time: record["createTime"].as_f64(),
            start_time: record["startTime"].as_u64().filter(|time| *time > 0),
            boot_epoch: text("bootEpoch").to_owned(),
            is_our_protocol: record["protocolVersion"] == PROTOCOL,
            place: port.map_or_else(
                || "no bound port".to_owned(),
                |port| format!("{}:{port}", host.unwrap_or("127.0.0.1")),
            ),
            profiles: texts(&record["profiles"]),
        })
    }

    fn describe(&self) -> String {
        let profiles = if self.profiles.is_empty() {
            "unknown".to_owned()
        } else {
            self.profiles.join(", ")
        };
        format!("PID {} ({}; profiles: {profiles})", self.pid, self.place)
    }

    /// Whether the process still runs. Its number can belong to a new process, also after a new start
    /// of the computer. The gateway holds `lock` until it ends.
    fn is_alive(&self, lock: &Path) -> bool {
        if !self.is_our_protocol || (!self.boot_epoch.is_empty() && self.boot_epoch != boot_epoch())
        {
            return false;
        }
        let Some((state, start_time)) = ownership::process_stat(&self.pid.to_string()) else {
            return false;
        };
        let is_same = match (self.start_time, self.create_time) {
            (Some(recorded), _) => recorded.abs_diff(start_time) <= CLOCK_DRIFT_TICKS,
            (None, Some(recorded)) => seconds_from_1970(start_time)
                .is_some_and(|created| (created - recorded).abs() < CLOCK_DRIFT),
            (None, None) => false,
        };
        // An old record does not name its boot, so there the lock must prove it.
        let is_from_before_the_boot = self.boot_epoch.is_empty()
            && self
                .create_time
                .zip(boot_time())
                .is_some_and(|(created, boot)| created < boot - BOOT_SLACK);
        let is_locked = is_locked(lock);
        state != "Z"
            && is_same
            && is_locked != Some(false)
            && (!is_from_before_the_boot || is_locked == Some(true))
    }
}

/// A gateway that runs.
struct FirstGateway {
    pid: i64,
    home: PathBuf,
    /// The profiles that it says it serves. `None` when it does not answer.
    profiles: Option<Vec<String>>,
}

/// What the first gateway does about a profile.
enum Answer {
    Serves(FirstGateway),
    /// It never serves another profile, so another gateway can run beside it.
    ServesOnlyItself,
    DoesNotServe(FirstGateway),
    IsGone,
}

impl FirstGateway {
    /// Finds the gateway of the user, and waits for its answer for this time.
    fn find(host: &Host, patience: Duration) -> Option<Self> {
        let owner = host.owner()?;
        if !owner.is_alive(&host.lock_path()) {
            return None;
        }
        let end = Instant::now() + patience;
        let profiles = loop {
            let identity = ask(&owner.home, "identify", ANSWER_TIME)
                .filter(|identity| is_from(identity, &owner));
            if let Some(identity) = identity {
                break Some(served_profiles(&identity));
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break None;
            }
            thread::sleep(left.min(SOCKET_POLL));
        };
        Some(Self {
            pid: owner.pid,
            home: owner.home,
            profiles,
        })
    }

    fn serves(&self, profile: &str) -> bool {
        let normal = |name: &str| name.trim().to_lowercase();
        self.profiles
            .iter()
            .flatten()
            .any(|served| normal(served) == normal(profile))
    }

    fn answer_for(self, host: &Host, profile: &str) -> Answer {
        if self.serves(profile) {
            return Answer::Serves(self);
        }
        if self.profiles.is_some() {
            return self.ask_to_serve(profile);
        }
        match Self::find(host, SOCKET_TIME) {
            None => Answer::IsGone,
            Some(first) => first.ask_to_serve(profile),
        }
    }

    /// Asks the gateway to look for new profiles.
    fn ask_to_serve(self, profile: &str) -> Answer {
        if self.serves(profile) {
            return Answer::Serves(self);
        }
        let Some(answer) = ask(&self.home, "rescan-profiles", RESCAN_TIME) else {
            return Answer::DoesNotServe(self);
        };
        let now = Self {
            profiles: Some(texts(&answer["served_profiles"])),
            home: self.home.clone(),
            ..self
        };
        if now.serves(profile) {
            Answer::Serves(now)
        } else if answer["multiplex"] == false {
            Answer::ServesOnlyItself
        } else {
            Answer::DoesNotServe(self)
        }
    }

    fn describe(&self) -> String {
        let served = match &self.profiles {
            None => "not published yet (its control socket has not answered)".to_owned(),
            Some(profiles) if profiles.is_empty() => "nothing".to_owned(),
            Some(profiles) => profiles.join(", "),
        };
        format!(
            "PID {} (launched by profile '{}'; serves: {served})",
            self.pid,
            home::profile_name(&self.home)
        )
    }

    fn serves_already(&self, profile: &str) -> String {
        format!(
            "✓ The host gateway already serves profile '{profile}' — nothing to start.\n  \
             {}\n  \
             One gateway per host serves every profile; manage it with `hermes -p {} gateway restart`.",
            self.describe(),
            home::profile_name(&self.home)
        )
    }

    fn does_not_answer(&self, profile: &str) -> String {
        format!(
            "⏳ A gateway already owns this host and has not published its served set yet.\n   \
             {}\n   \
             Whether it will serve profile '{profile}' is unknown, so starting a second gateway\n   \
             now could double-bind this profile's platforms. Nothing was started; this is a\n   \
             transient state and a service supervisor will retry.\n   \
             Take the host over (only from the home that launched it):  hermes gateway run --replace\n   \
             Start anyway:  hermes gateway run --force",
            self.describe()
        )
    }

    fn will_not_serve(&self, profile: &str) -> String {
        format!(
            "❌ A gateway already owns this host and will not serve profile '{profile}'.\n   \
             {}\n   \
             Exactly one gateway per host serves every profile, so starting a second one\n   \
             would double-bind this profile's platforms.\n   \
             Fold this profile into it:   hermes gateway migrate --multiplex\n   \
             Or start one anyway:         hermes gateway run --force\n   \
             (--replace only replaces an owner that serves this profile, so it would not take this one over.)",
            self.describe()
        )
    }
}

/// Whether the answer comes from the gateway that the record names.
fn is_from(identity: &Value, owner: &Owner) -> bool {
    identity["pid"] == owner.pid
        && match identity["hermes_home"].as_str() {
            None | Some("") => true,
            Some(home) => is_same_folder(Path::new(home), &owner.home),
        }
}

/// The names of the profiles in the answer to `identify`.
fn served_profiles(identity: &Value) -> Vec<String> {
    match identity["served_profiles"].as_array() {
        Some(served) if !served.is_empty() => served
            .iter()
            .map(|entry| match entry {
                // Older gateways gave only the names.
                Value::String(name) => name.clone(),
                entry => {
                    let home = [&entry["home"], &entry["profile_id"]]
                        .into_iter()
                        .find_map(Value::as_str);
                    home.map_or_else(
                        || home::DEFAULT_PROFILE.to_owned(),
                        |home| home::profile_name(Path::new(home)).to_owned(),
                    )
                }
            })
            .collect(),
        _ => vec![
            identity["profile"]
                .as_str()
                .unwrap_or(home::DEFAULT_PROFILE)
                .to_owned(),
        ],
    }
}

/// Sends one request to the control socket of a home. A gateway that does not answer in time, or
/// that refuses, gives nothing.
fn ask(home: &Path, verb: &str, patience: Duration) -> Option<Value> {
    let request = json!({"verb": verb, "id": 1, "protocol": PROTOCOL});
    let path = socket_of(home)?;
    let talk = async {
        let mut socket = UnixStream::connect(path).await?;
        socket.write_all(format!("{request}\n").as_bytes()).await?;
        let mut line = Vec::new();
        BufReader::new(socket.take(control::LONGEST_ANSWER as u64 + 1))
            .read_until(b'\n', &mut line)
            .await?;
        io::Result::Ok(line)
    };
    // The caller is on a thread that may block, see `with_other_gateways`. One time limit is for all steps.
    let line = Handle::current()
        .block_on(async { tokio::time::timeout(patience, talk).await })
        .ok()?
        .ok()?;
    let mut answer: Value = serde_json::from_slice(&line).ok()?;
    let result = answer["result"].take();
    (answer["ok"] == true && result.is_object()).then_some(result)
}

/// The control socket of a home: in the home, or where a file in the home says.
fn socket_of(home: &Path) -> Option<PathBuf> {
    let direct = home.join("gateway.sock");
    if direct.exists() {
        let is_private = fs::symlink_metadata(&direct).ok()?.mode() & FOR_OTHERS == 0;
        // A shared folder can keep an old socket that everybody can use. Then only a private file in the
        // home may name another one.
        let elsewhere = (!is_private).then(|| control::private_socket_elsewhere(home));
        return Some(elsewhere.flatten().unwrap_or(direct));
    }
    let pointer = home.join("gateway.sock.path");
    // To read another kind of file can take for ever.
    let text = pointer
        .is_file()
        .then(|| fs::read_to_string(pointer).ok())??;
    let path = PathBuf::from(text.trim_start_matches('\u{feff}').trim());
    path.exists().then_some(path)
}

/// Whether two homes have nothing to do with each other. Both can have a profile with one name.
fn is_of_another_install(one: &Path, other: &Path) -> bool {
    !is_same_folder(&home::root_of(one), &home::root_of(other))
}

fn is_same_folder(one: &Path, other: &Path) -> bool {
    let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_owned());
    real(one) == real(other)
}

fn is_supervised(variable: impl Fn(&str) -> Option<String>) -> bool {
    let variable = |name| variable(name).unwrap_or_default();
    !variable("INVOCATION_ID").is_empty()
        || !variable("HERMES_S6_SUPERVISED_CHILD").is_empty()
        || !["", "0"].contains(&variable("XPC_SERVICE_NAME").as_str())
        || variable("HERMES_LAUNCHD_LABEL").starts_with("ai.hermes")
        || ["1", "true", "yes", "on"].contains(
            &variable("HERMES_GATEWAY_EXTERNAL_SUPERVISOR")
                .to_lowercase()
                .as_str(),
        )
}

/// The folder that all homes of this user share.
fn folder(variable: impl Fn(&str) -> Option<String>) -> PathBuf {
    if let Some(folder) = variable("HERMES_GATEWAY_LOCK_DIR") {
        return folder.into();
    }
    variable("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|folder| folder.is_absolute())
        .unwrap_or_else(|| {
            let user = env::home_dir().unwrap_or_default();
            user.join(".local/state")
        })
        .join("hermes/gateway-locks")
}

/// Makes the folder, and closes it for other users. Who can write there can choose what a second
/// gateway believes.
fn make(folder: &Path) -> io::Result<()> {
    if let Some(parent) = folder.parent() {
        fs::create_dir_all(parent)?;
    }
    match DirBuilder::new().mode(ONLY_OWNER_FOLDER).create(folder) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
        _ => {}
    }
    let found = fs::metadata(folder)?;
    if !found.is_dir() {
        return Err(io::ErrorKind::NotADirectory.into());
    }
    if found.mode() & FOR_OTHERS != 0 {
        // The lock is of use without this too.
        fs::set_permissions(folder, Permissions::from_mode(ONLY_OWNER_FOLDER)).ok();
    }
    Ok(())
}

/// The name of this run of the computer, or of the container.
fn boot_epoch() -> String {
    let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap_or_default();
    let first_process = ownership::process_stat("1").map(|(_, start_time)| start_time);
    match (boot.trim(), first_process) {
        ("", None) => String::new(),
        (boot, None) => format!("{boot}:"),
        (boot, Some(start_time)) => format!("{boot}:{start_time}"),
    }
}

/// When the computer started, in seconds from 1970.
fn boot_time() -> Option<f64> {
    let stat = fs::read_to_string("/proc/stat").ok()?;
    stat.lines()
        .find_map(|line| line.strip_prefix("btime "))?
        .trim()
        .parse()
        .ok()
}

/// Turns clock ticks from the start of the computer into seconds from 1970.
#[expect(
    clippy::cast_precision_loss,
    reason = "the ticks of thousands of years fit in the 53 bits"
)]
fn seconds_from_1970(ticks: u64) -> Option<f64> {
    let ticks_per_second = rustix::param::clock_ticks_per_second();
    Some(ticks as f64 / ticks_per_second as f64 + boot_time()?)
}

/// The texts in a JSON list.
fn texts(list: &Value) -> Vec<String> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|text| text.as_str().map(str::to_owned))
        .collect()
}

/// Writes an error of the system as Python does.
struct PythonError<'a>(&'a io::Error, &'a Path);

impl fmt::Display for PythonError<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self(error, path) = self;
        let mut text = error.to_string();
        if let Some(number) = error.raw_os_error() {
            let reason = text.trim_end_matches(&format!(" (os error {number})"));
            let mut with_number = String::new();
            write!(with_number, "[Errno {number}] {reason}")?;
            text = with_number;
        }
        write!(formatter, "{text}: '{}'", path.display())
    }
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    #[derive(Deserialize)]
    struct Answer {
        record: String,
        is_locked: bool,
        is_alive: bool,
    }

    #[test]
    fn a_normal_file_in_the_place_of_the_folder_keeps_its_rights() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mode = || file.as_file().metadata().unwrap().mode() & 0o777;
        file.as_file()
            .set_permissions(Permissions::from_mode(0o644))
            .unwrap();
        assert!(make(file.path()).is_err());
        assert_eq!(mode(), 0o644);
    }

    /// The answers come from Hermes, see `test-kit/gateway_oracle.py`.
    #[test]
    fn a_record_names_a_gateway_that_runs_as_in_hermes() {
        let folder = tempfile::tempdir().unwrap();
        let (path, lock) = (folder.path().join("record"), folder.path().join("lock"));
        let (_, start) = ownership::process_stat("self").unwrap();
        let created = seconds_from_1970(start).unwrap();
        let answers: Vec<Answer> =
            serde_json::from_str(include_str!("../../tests/gateway/hermes/records.json")).unwrap();
        assert!(!answers.is_empty());
        for answer in answers {
            let text = answer
                .record
                .replace("PID", &std::process::id().to_string())
                .replace("NOBODY", "4194305")
                .replace("START+150", &(start + 150).to_string())
                .replace("START+250", &(start + 250).to_string())
                .replace("START", &start.to_string())
                .replace("CREATED+5", &(created + 5.0).to_string())
                .replace("CREATED", &created.to_string())
                .replace("BOOT", &boot_epoch());
            fs::write(&path, text).unwrap();
            fs::remove_file(&lock).ok();
            let holder = answer.is_locked.then(|| {
                let file = File::create(&lock).unwrap();
                file.lock().unwrap();
                file
            });
            let is_alive =
                Owner::read_from(&path, folder.path()).is_some_and(|owner| owner.is_alive(&lock));
            assert_eq!(
                is_alive, answer.is_alive,
                "{}, locked: {}",
                answer.record, answer.is_locked
            );
            drop(holder);
        }
    }
}
