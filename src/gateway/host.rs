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
    io::{self, IsTerminal as _, Write as _},
    iter,
    os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use chrono::Utc;
use ferrmes_storage::profile_lock::{boot_time, read_record};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::UnixStream,
    runtime::Handle,
};

use super::{
    config::is_yes,
    control,
    home::{self, ProfileHome},
    ownership::{self, Ownership, ProcessRecord, RunningGateway, is_locked, replace_file},
    service::Service,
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

use crate::brand::{ColorMode, GATEWAY_BOX};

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
    /// The settings of this profile say that it runs beside the gateway of the user.
    is_standalone: bool,
    service: Option<Service>,
}

/// How a person started this gateway.
#[derive(Clone, Copy)]
pub(crate) struct Manner {
    /// `--sessions-only`: it serves chats and nothing else.
    pub(crate) is_only_for_chats: bool,
    /// `--replace`: it takes the place of the gateway that runs.
    pub(crate) replaces: bool,
    /// `--force`: it does not ask the gateway of the user.
    pub(crate) is_forced: bool,
}

/// What to do about the gateway of the user.
enum Decision {
    Start,
    Replace(FirstGateway),
    Decline(Declined),
}

impl Decision {
    /// Nobody serves the profile now, so the log of the profile says why. The line is from Hermes (MIT, see
    /// test-kit/HERMES-LICENSE).
    fn refuse_split(message: String, log_message: &str, exit_code: u8) -> Self {
        tracing::warn!(target: "hermes_cli.gateway", "gateway run refused (exit {exit_code}): {log_message}");
        Self::Decline(Declined { message, exit_code })
    }
}

/// Why this program does not start a gateway.
pub(super) struct Declined {
    /// The text for the person, on stdout. It can be empty.
    pub(super) message: String,
    pub(super) exit_code: u8,
}

impl Declined {
    /// The reason is in the log.
    fn without_text(exit_code: u8) -> Self {
        Self {
            message: String::new(),
            exit_code,
        }
    }
}

impl Host {
    pub(super) fn new(
        home: &ProfileHome,
        is_standalone: bool,
        variable: impl Fn(&str) -> Option<String>,
    ) -> Self {
        let root = home::root_of(home.path());
        let is_default = is_same_folder(home.path(), &root);
        if is_standalone && is_default {
            tracing::warn!(
                target: "hermes_cli.profiles",
                "gateway.standalone is ignored on the default profile: it is the host gateway"
            );
        }
        Self {
            folder: folder(&variable),
            root,
            is_supervised: is_supervised(&variable),
            is_standalone: is_standalone && !is_default,
            service: Service::find(home.path(), &variable),
        }
    }

    fn record_path(&self) -> PathBuf {
        self.folder.join(format!("host-{ROLE}.json"))
    }

    fn lock_path(&self) -> PathBuf {
        self.folder.join(format!("host-{ROLE}.lock"))
    }

    /// For a program that starts no gateway.
    fn to_look_at(home: &Path) -> Self {
        Self {
            folder: folder(|name| env::var(name).ok()),
            root: home::root_of(home),
            is_supervised: false,
            is_standalone: false,
            service: None,
        }
    }

    /// The gateway of the user, if it is the process with this number and says that it serves the profile of this home.
    ///
    /// The number comes before the question, because the answer of another gateway proves nothing and can take seconds. Hermes
    /// asks first, but it keeps the answer, so it waits only once for all profiles.
    fn served_by(&self, pid: i64, home: &ProfileHome) -> Option<FirstGateway> {
        let owner = self.owner().filter(|owner| owner.pid == pid)?;
        FirstGateway::of_owner(owner, self, Duration::ZERO)
            .filter(|first| first.serves(home.name()))
    }

    /// The gateway that the record names, also when it has ended.
    fn owner(&self) -> Option<Owner> {
        Owner::read_from(&self.record_path(), &self.root)
    }

    /// Makes room for this gateway, or says why it must not start. Tells the person what happens.
    ///
    /// A gateway that a client started with `--sessions-only` gives its place to one that serves all, if
    /// it has no work.
    pub(super) fn make_room(&self, home: &ProfileHome, manner: Manner) -> Result<(), Declined> {
        let mut replaces = manner.replaces;
        if !manner.replaces
            && !manner.is_only_for_chats
            && RunningGateway::find(home).is_some_and(|old| old.gives_way)
        {
            if has_work(home).unwrap_or(true) {
                say(
                    "ℹ The dashboard's sessions-only gateway has live work (a chat turn or a job), so it was left \
                     running. Start the full gateway once that work ends, or end it first: hermes gateway stop",
                );
            } else {
                replaces = true;
            }
        }
        let mut first = None;
        if !manner.is_forced {
            match self.decide(home, replaces) {
                Decision::Start => {}
                Decision::Replace(found) => first = Some(found),
                Decision::Decline(declined) => return Err(declined),
            }
            let service = self.service.as_ref().filter(|_| !self.is_supervised);
            if let Some(service) = service.filter(|service| service.is_running()) {
                return Err(Declined {
                    message: with_red_sign(&service.refusal()),
                    exit_code: 1,
                });
            }
        }
        if !replaces
            && !self.is_supervised
            && let Some(RunningGateway { pid, .. }) = RunningGateway::find(home)
        {
            return Err(Declined {
                message: with_red_sign(&format!(
                    "A gateway is already running (PID {pid}), so your bots are most likely online already.\n  \
                     Check with `hermes gateway status`.\n  \
                     To restart it: `hermes gateway restart`. To stop it: `hermes gateway stop`.\n  \
                     To replace it from here: `ferrmes gateway run --replace`."
                )),
                exit_code: 1,
            });
        }
        banner();
        if manner.is_forced {
            tracing::warn!(target: "gateway.run", "--force: starting a gateway without asking the host owner.");
        }
        if let Some(first) = first {
            self.replace(&RunningGateway::of(first.pid), home)?;
        }
        match RunningGateway::find(home) {
            None => Ok(()),
            Some(old) if replaces => self.replace(&old, home),
            Some(RunningGateway { pid, .. }) => {
                tracing::error!(
                    target: "gateway.run",
                    "Another gateway instance is already running (PID {pid}, HERMES_HOME={}) and did not publish \
                     a host record this process could attach to.",
                    home.path().display()
                );
                Err(Declined {
                    message: format!(
                        "\n❌ A gateway already owns this host (PID {pid}).\n   \
                         One gateway per host serves every profile, so there is nothing to start here.\n   \
                         Attach is impossible: PID {pid} published no usable host record\n   \
                         (an older build, or an unwritable lock directory).\n   \
                         Take the host over:  ferrmes gateway run --replace\n   \
                         Or stop it first:    hermes gateway stop\n"
                    ),
                    exit_code: 1,
                })
            }
        }
    }

    /// Ends another gateway, if something proves that it is the one of this profile.
    fn replace(&self, old: &RunningGateway, home: &ProfileHome) -> Result<(), Declined> {
        let pid = old.pid;
        if let Some(first) = self.served_by(pid, home) {
            let profiles = first.profiles.unwrap_or_default();
            tracing::warn!(
                target: "gateway.run",
                "--replace target PID {pid} is the host gateway serving {} profile(s) ({}); replacing it restarts \
                 the host process for all of them.",
                profiles.len(),
                profiles.join(", ")
            );
        } else if let Err(reason) = ownership::prove_the_gateway(pid, home) {
            tracing::warn!(target: "gateway.run", "Refusing --replace: {reason}");
            tracing::error!(
                target: "gateway.run",
                "Refusing --replace: PID {pid} cannot be proven to belong to this profile's gateway \
                 (HERMES_HOME {}). Remove the stale PID record or stop the owning profile explicitly.",
                home.path().display()
            );
            Ownership::announce_a_failed_start(home, "gateway_replace_ownership_unproven");
            return Err(Declined::without_text(1));
        }
        takeover::end(old, home)
            .then_some(())
            .ok_or_else(|| Declined::without_text(1))
    }

    /// Looks for the gateway of the user, and asks it about this profile. Waits some seconds if it does not
    /// answer.
    fn decide(&self, home: &ProfileHome, replaces: bool) -> Decision {
        let profile = home.name();
        let first = FirstGateway::find(self, Duration::ZERO)
            .filter(|first| !is_of_another_install(&first.home, home.path()));
        let Some(mut first) = first else {
            return self.stand_alone(home, None).unwrap_or(Decision::Start);
        };
        // Another gateway may end only one that serves this profile. `replace` looks again.
        if replaces && (first.serves(profile) || first.profiles.is_none()) {
            return Decision::Replace(first);
        }
        if first.profiles.is_none() {
            match FirstGateway::find(self, SOCKET_TIME) {
                Some(now) => first = now,
                None => return Decision::Start,
            }
        }
        if let Some(decision) = self.stand_alone(home, Some(&first)) {
            return decision;
        }
        match first.ask_to_serve(profile) {
            Answer::ServesOnlyItself => Decision::Start,
            Answer::Serves(first) => Decision::Decline(Declined {
                message: first.serves_already(profile),
                exit_code: if self.is_supervised { TRY_AGAIN } else { 0 },
            }),
            Answer::DoesNotServe(first) if first.profiles.is_none() => {
                let (shown, log) = first.does_not_answer_with_log(profile);
                Decision::refuse_split(shown, &log, TRY_AGAIN)
            }
            Answer::DoesNotServe(first) => {
                let (shown, log) = first.will_not_serve_with_log(profile);
                Decision::refuse_split(shown, &log, NEVER)
            }
        }
    }

    /// Whether a profile with `gateway.standalone` can start. Each other gateway of the install must say that it
    /// does not serve the profile. `None` when the profile has no such setting.
    fn stand_alone(&self, home: &ProfileHome, first: Option<&FirstGateway>) -> Option<Decision> {
        if !self.is_standalone {
            return None;
        }
        let profile = home.name();
        let this = i64::from(std::process::id());
        let others = homes_in(&self.root).into_iter().filter_map(|home| {
            let pid = RunningGateway::find_of(&home)?.pid;
            let is_new = pid != this && first.is_none_or(|first| first.pid != pid);
            is_new.then(|| FirstGateway::of_home(pid, home.path()))
        });
        let ask = |other: &FirstGateway| {
            if other.profiles.is_none() {
                return Some(other.does_not_answer_with_log(profile));
            }
            other.serves(profile).then(|| {
                let text = format!(
                    "The host gateway still serves profile '{profile}'; gateway.standalone is not live yet. Wait \
                     for the host gateway to rescan (<=30s), or send the rescan-profiles control verb to the host \
                     gateway before starting this profile's gateway."
                );
                (text.clone(), text)
            })
        };
        let problem = first
            .and_then(ask)
            .or_else(|| others.into_iter().find_map(|other| ask(&other)));
        if let Some((message, log_message)) = problem {
            return Some(Decision::refuse_split(message, &log_message, TRY_AGAIN));
        }
        tracing::info!(
            target: "gateway.host_attach",
            "Profile '{profile}' is standalone by config; starting beside the host multiplexer"
        );
        Some(Decision::Start)
    }
}

pub(super) fn banner() {
    let color = ColorMode::of_stdout();
    let painted = GATEWAY_BOX
        .lines()
        .map(|line| color.paint_primary(line))
        .collect::<Vec<_>>()
        .join("\n");
    say(&format!("{painted}\n"));
}

/// Tells something to the person, on stdout as in Hermes. The gateway also works when nobody reads it.
pub(super) fn say(text: &str) {
    writeln!(io::stdout(), "{text}").ok();
}

/// All homes of an install that exist.
fn homes_in(root: &Path) -> Vec<ProfileHome> {
    let profiles = fs::read_dir(root.join("profiles"));
    let profiles = profiles.into_iter().flatten().flatten();
    [root.to_owned()]
        .into_iter()
        .chain(profiles.map(|entry| entry.path()))
        .filter(|path| path.is_dir())
        .filter_map(|path| ProfileHome::existing(&path))
        .collect()
}

/// Adds the sign of an error. It and the first line are red on a terminal, as in Hermes.
fn with_red_sign(text: &str) -> String {
    let (first, rest) = text.split_at(text.find('\n').unwrap_or(text.len()));
    let has_colors = env::var_os("NO_COLOR").is_none()
        && env::var_os("TERM").is_none_or(|terminal| terminal != "dumb")
        && io::stdout().is_terminal();
    if has_colors {
        format!("\x1b[31m✗ {first}\x1b[0m{rest}")
    } else {
        format!("✗ {text}")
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
        is_forced: bool,
    ) -> Result<Option<Self>, Declined> {
        // Another gateway can still serve this profile when nobody holds the lock.
        if !is_forced && let Some(Decision::Decline(declined)) = host.stand_alone(home, None) {
            return Err(declined);
        }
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
        if is_forced {
            tracing::warn!(
                target: "gateway.run",
                "--force: starting a second gateway although {} owns this host.",
                name().unwrap_or_else(|| "another process".to_owned())
            );
            return Ok(None);
        }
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
        if host.is_standalone {
            let first = FirstGateway::find(&host, SOCKET_TIME);
            match host.stand_alone(home, first.as_ref()) {
                Some(Decision::Decline(declined)) => return Err(declined),
                _ => return Ok(None),
            }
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
                 Or start one anyway (skips the host-lock check):  ferrmes gateway run --force\n   \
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
            create_time: ownership::process_stat("self").and_then(|stat| stat.created()),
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

/// Whether this process is the gateway of the user, and it says that it serves the profile of this home.
pub(super) fn serves(pid: i64, home: &ProfileHome) -> bool {
    Host::to_look_at(home.path()).served_by(pid, home).is_some()
}

/// The gateway of the user in a text for the person, if one runs and has this home or another one of its install.
///
/// The words are those of `gateway/host_topology.py` of Hermes.
pub(crate) fn describe_gateway(home: &Path) -> Option<String> {
    let host = Host::to_look_at(home);
    let owner = host
        .owner()
        .filter(|owner| owner.create_time.is_some() && owner.is_alive(&host.lock_path()))
        .filter(|owner| !is_of_another_install(&owner.home, home));
    let (pid, profiles) = if let Some(owner) = owner {
        (owner.pid, owner.profiles)
    } else {
        // A gateway of an older Hermes has no record for the user.
        let root = ProfileHome::existing(&host.root)?;
        let pid = RunningGateway::find_of(&root)?.pid;
        let state = read_record(&root.path().join("gateway_state.json"));
        let served = state.map(|state| texts(&state["served_profiles"]));
        let others = served
            .into_iter()
            .flatten()
            .filter(|name| name.trim().to_lowercase() != home::DEFAULT_PROFILE);
        let first = home::DEFAULT_PROFILE.to_owned();
        (pid, iter::once(first).chain(others).collect())
    };
    let profiles = if profiles.is_empty() {
        "an unknown profile set".to_owned()
    } else {
        profiles.join(", ")
    };
    Some(format!(
        "the host gateway (PID {pid}) serving profiles {profiles}"
    ))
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
        let Some(process) = ownership::process_stat(&self.pid.to_string()) else {
            return false;
        };
        let is_same = match (self.start_time, self.create_time) {
            (Some(recorded), _) => recorded.abs_diff(process.start_time) <= CLOCK_DRIFT_TICKS,
            (None, Some(recorded)) => process
                .created()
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
        process.state != "Z"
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
}

impl FirstGateway {
    /// Finds the gateway of the user, and waits for its answer for this time.
    fn find(host: &Host, patience: Duration) -> Option<Self> {
        Self::of_owner(host.owner()?, host, patience)
    }

    fn of_owner(owner: Owner, host: &Host, patience: Duration) -> Option<Self> {
        if !owner.is_alive(&host.lock_path()) {
            return None;
        }
        let end = Instant::now() + patience;
        let profiles = loop {
            let identity = ask(&owner.home, "identify", ANSWER_TIME)
                .filter(|identity| is_from(identity, owner.pid, &owner.home));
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

    /// Asks the gateway of one home which profiles it serves.
    fn of_home(pid: i64, home: &Path) -> Self {
        let identity =
            ask(home, "identify", ANSWER_TIME).filter(|identity| is_from(identity, pid, home));
        Self {
            pid,
            home: home.to_owned(),
            profiles: identity.map(|identity| served_profiles(&identity)),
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

    fn does_not_answer_with_log(&self, profile: &str) -> (String, String) {
        let desc = self.describe();
        let build = |bin: &str| {
            format!(
                "⏳ A gateway already owns this host and has not published its served set yet.\n   \
                 {desc}\n   \
                 Whether it will serve profile '{profile}' is unknown, so starting a second gateway\n   \
                 now could double-bind this profile's platforms. Nothing was started; this is a\n   \
                 transient state and a service supervisor will retry.\n   \
                 Take the host over (only from the home that launched it):  {bin} gateway run --replace\n   \
                 Start anyway:  {bin} gateway run --force"
            )
        };
        (build("ferrmes"), build("hermes"))
    }

    fn will_not_serve_with_log(&self, profile: &str) -> (String, String) {
        let desc = self.describe();
        let build = |bin: &str| {
            format!(
                "❌ A gateway already owns this host and will not serve profile '{profile}'.\n   \
                 {desc}\n   \
                 Exactly one gateway per host serves every profile, so starting a second one\n   \
                 would double-bind this profile's platforms.\n   \
                 Fold this profile into it:   hermes gateway migrate --multiplex\n   \
                 Or start one anyway:         {bin} gateway run --force\n   \
                 (--replace only replaces an owner that serves this profile, so it would not take this one over.)"
            )
        };
        (build("ferrmes"), build("hermes"))
    }
}

/// Whether the answer comes from the gateway with this number and home.
fn is_from(identity: &Value, pid: i64, home: &Path) -> bool {
    identity["pid"] == pid
        && match identity["hermes_home"].as_str() {
            None | Some("") => true,
            Some(named) => is_same_folder(Path::new(named), home),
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
        || is_yes(&variable("HERMES_GATEWAY_EXTERNAL_SUPERVISOR"))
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
    // Without `/proc`, Hermes has no name for the run.
    let first_process = ownership::process_stat("1").filter(|_| cfg!(target_os = "linux"));
    let first_process = first_process.map(|stat| stat.start_time);
    match (boot.trim(), first_process) {
        ("", None) => String::new(),
        (boot, None) => format!("{boot}:"),
        (boot, Some(start_time)) => format!("{boot}:{start_time}"),
    }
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
pub(super) struct PythonError<'a>(pub(super) &'a io::Error, pub(super) &'a Path);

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
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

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
        let this = ownership::process_stat("self").unwrap();
        let (start, created) = (this.start_time, this.created().unwrap());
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

    /// `_host_gateway_serves_home` of Hermes: `record_names_live_owner` comes before the question to the control socket, so
    /// the answer of a gateway proves nothing while its record is old or nobody holds the lock of the user. And nobody waits
    /// for the answer of a gateway with another number: Hermes asks it only once for all profiles (`HOST_GATEWAY_CACHE_TTL_S`).
    #[tokio::test(flavor = "multi_thread")]
    async fn only_the_live_gateway_of_the_user_says_which_profiles_it_serves() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().join("home");
        let named = root.join("profiles/ops");
        fs::create_dir_all(&named).unwrap();
        let pid = i64::from(std::process::id());
        let identity = json!({"pid": pid, "served_profiles": ["default", "ops"]});
        let socket = tokio::net::UnixListener::bind(root.join("gateway.sock")).unwrap();
        fs::set_permissions(root.join("gateway.sock"), Permissions::from_mode(0o600)).unwrap();
        let questions = Arc::new(AtomicUsize::new(0));
        let asked = Arc::clone(&questions);
        tokio::spawn(async move {
            while let Ok((mut client, _)) = socket.accept().await {
                asked.fetch_add(1, Ordering::Relaxed);
                let mut question = String::new();
                let mut reader = BufReader::new(&mut client);
                reader.read_line(&mut question).await.ok();
                let answer = json!({"ok": true, "result": identity});
                client
                    .write_all(format!("{answer}\n").as_bytes())
                    .await
                    .ok();
            }
        });
        let host = Host {
            folder: folder.path().to_owned(),
            ..Host::to_look_at(&root)
        };
        let start = ownership::process_stat("self").unwrap().start_time;
        let record = |start: u64| {
            let record = json!({
                "role": ROLE, "home": root, "pid": pid, "startTime": start, "bootEpoch": boot_epoch(),
                "protocolVersion": PROTOCOL,
            });
            fs::write(host.record_path(), record.to_string()).unwrap();
        };
        let lock = File::create(host.lock_path()).unwrap();
        let home = ProfileHome::existing(&named).unwrap();
        let serves = |pid| tokio::task::block_in_place(|| host.served_by(pid, &home).is_some());
        record(start);
        assert!(!serves(pid));
        lock.lock().unwrap();
        assert!(!serves(pid + 1));
        assert_eq!(questions.load(Ordering::Relaxed), 0);
        assert!(serves(pid));
        record(start + 250);
        assert!(!serves(pid));
        assert_eq!(questions.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn refusal_messages_show_ferrmes_and_log_hermes() {
        use std::sync::Mutex;

        struct Buf(Arc<Mutex<Vec<u8>>>);
        impl io::Write for Buf {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(bytes);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }

        let owner = FirstGateway {
            pid: 4242,
            home: PathBuf::from("/tmp/ferrmes-home"),
            profiles: None,
        };
        let (shown_wait, log_wait) = owner.does_not_answer_with_log("default");
        let expected_wait_shown = format!(
            "⏳ A gateway already owns this host and has not published its served set yet.\n   \
             {}\n   \
             Whether it will serve profile 'default' is unknown, so starting a second gateway\n   \
             now could double-bind this profile's platforms. Nothing was started; this is a\n   \
             transient state and a service supervisor will retry.\n   \
             Take the host over (only from the home that launched it):  ferrmes gateway run --replace\n   \
             Start anyway:  ferrmes gateway run --force",
            owner.describe(),
        );
        let expected_wait_log = format!(
            "⏳ A gateway already owns this host and has not published its served set yet.\n   \
             {}\n   \
             Whether it will serve profile 'default' is unknown, so starting a second gateway\n   \
             now could double-bind this profile's platforms. Nothing was started; this is a\n   \
             transient state and a service supervisor will retry.\n   \
             Take the host over (only from the home that launched it):  hermes gateway run --replace\n   \
             Start anyway:  hermes gateway run --force",
            owner.describe(),
        );
        assert_eq!(shown_wait, expected_wait_shown);
        assert_eq!(log_wait, expected_wait_log);

        let (shown_refuse, log_refuse) = owner.will_not_serve_with_log("ops");
        let expected_refuse_shown = format!(
            "❌ A gateway already owns this host and will not serve profile 'ops'.\n   \
             {}\n   \
             Exactly one gateway per host serves every profile, so starting a second one\n   \
             would double-bind this profile's platforms.\n   \
             Fold this profile into it:   hermes gateway migrate --multiplex\n   \
             Or start one anyway:         ferrmes gateway run --force\n   \
             (--replace only replaces an owner that serves this profile, so it would not take this one over.)",
            owner.describe(),
        );
        let expected_refuse_log = format!(
            "❌ A gateway already owns this host and will not serve profile 'ops'.\n   \
             {}\n   \
             Exactly one gateway per host serves every profile, so starting a second one\n   \
             would double-bind this profile's platforms.\n   \
             Fold this profile into it:   hermes gateway migrate --multiplex\n   \
             Or start one anyway:         hermes gateway run --force\n   \
             (--replace only replaces an owner that serves this profile, so it would not take this one over.)",
            owner.describe(),
        );
        assert_eq!(shown_refuse, expected_refuse_shown);
        assert_eq!(log_refuse, expected_refuse_log);

        let bytes = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&bytes);
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(move || Buf(Arc::clone(&sink)))
            .finish();
        let decision = tracing::subscriber::with_default(subscriber, || {
            Decision::refuse_split(shown_wait.clone(), &log_wait, 1)
        });
        let Decision::Decline(declined) = decision else {
            panic!("expected Decision::Decline");
        };
        assert_eq!(declined.message, expected_wait_shown);
        let logged = String::from_utf8(bytes.lock().unwrap().clone()).unwrap();
        assert!(logged.contains(&expected_wait_log), "{logged}");
        assert!(!logged.contains("ferrmes gateway run"), "{logged}");
    }
}
