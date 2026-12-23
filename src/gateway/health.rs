//! What the gateway tells other programs about its health.
//!
//! `gateway_state.json` says what the gateway does. It is written again each minute, so an old time
//! in it means that the gateway hangs. `state/gateway.heartbeat` has the memory of the process, and
//! names a socket that answers each connection with one byte. An answer proves that the gateway works.

use std::{
    collections::HashMap,
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use chrono::{DateTime, Utc};
use rustix::process::Pid;
use serde::Serialize;
use serde_json::{Map, Value, json};
use tokio::{
    io::AsyncWriteExt,
    net::{TcpListener, UnixListener},
    sync::watch,
};

use super::{
    HERMES_VERSION,
    home::ProfileHome,
    ownership::{ProcessRecord, replace_file},
    socket_path_fits, unix_seconds,
};

/// Hermes warns when the file is two times older than this.
const RENEW_AFTER: Duration = Duration::from_mins(1);
const TIME_BETWEEN_BEATS: Duration = Duration::from_secs(30);
/// How long the end of the gateway waits for a slow disk.
const TIME_FOR_THE_LAST_WRITE: Duration = Duration::from_secs(2);

/// The names are those of Hermes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum GatewayState {
    Starting,
    Running,
    /// The gateway stops, or waits for the end of its work to start again.
    Draining,
    Stopped,
    StartupFailed,
}

/// The content of `gateway_state.json` that comes from this gateway.
#[derive(Clone, Debug, Serialize)]
pub(super) struct RuntimeStatus {
    #[serde(flatten)]
    process: ProcessRecord,
    pub(super) gateway_state: GatewayState,
    pub(super) exit_reason: Option<String>,
    pub(super) restart_requested: bool,
    /// How many turns run.
    pub(super) active_agents: usize,
    /// What the gateway waits for. Hermes writes it only while the gateway drains.
    pub(super) active_work: Option<Vec<Work>>,
    session_store: SessionStore,
    /// Only a gateway for more than one profile fills these two.
    served_profiles: [ProfileOfHost; 0],
    parked_profiles: Map<String, Value>,
    /// Why this gateway serves only one profile.
    multiplex_standalone_reason: &'static str,
    updated_at: DateTime<Utc>,
    code_sha: Option<String>,
    code_version: &'static str,
}

/// One piece of work that runs.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(super) struct Work {
    pub(super) kind: &'static str,
    /// The way of the chat into the gateway. Hermes names a running turn by it.
    pub(super) session: String,
    pub(super) pid: u32,
    pub(super) elapsed_s: f64,
    pub(super) model: Option<String>,
    /// This port has no tools.
    pub(super) current_tool: Option<String>,
    /// How long nothing came from the model.
    pub(super) idle_s: f64,
}

#[derive(Clone, Debug, Serialize)]
struct SessionStore {
    status: &'static str,
}

#[derive(Clone, Debug, Serialize)]
struct ProfileOfHost;

impl RuntimeStatus {
    pub(super) fn new(process: ProcessRecord, has_named_profiles: bool) -> Self {
        Self {
            process,
            gateway_state: GatewayState::Starting,
            exit_reason: None,
            restart_requested: false,
            active_agents: 0,
            active_work: None,
            // A gateway that cannot open the saved chats does not start.
            session_store: SessionStore { status: "ok" },
            served_profiles: [],
            parked_profiles: Map::new(),
            multiplex_standalone_reason: if has_named_profiles {
                "this version of the gateway serves only its own profile"
            } else {
                // From Hermes (MIT, see test-kit/HERMES-LICENSE).
                "only one profile exists (nothing to multiplex)"
            },
            updated_at: Utc::now(),
            code_sha: None,
            code_version: HERMES_VERSION,
        }
    }

    /// Lays the status over what the file has now. The fields of other programs stay, such as
    /// `desired_state`: `hermes gateway stop` says there that a person wants the gateway to be off.
    fn over(&self, file: Option<Map<String, Value>>) -> serde_json::Result<Map<String, Value>> {
        let mut merged = file.unwrap_or_default();
        // The chat apps. This port has none, and Hermes keeps what the last gateway said about them.
        merged
            .entry("platforms")
            .or_insert_with(|| Map::new().into());
        if let Value::Object(own) = serde_json::to_value(self)? {
            merged.extend(own);
        }
        Ok(merged)
    }
}

/// The JSON object in a file. `None` if there is no file, or if it holds something else.
pub(super) fn read_object(path: &Path) -> Option<Map<String, Value>> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

/// The status of this gateway, and the file with it.
pub(super) struct Health {
    path: PathBuf,
    status: watch::Sender<RuntimeStatus>,
    /// One write at a time, so that an old status never replaces a new one.
    writing: Mutex<()>,
}

impl Health {
    pub(super) fn new(home: &ProfileHome, process: ProcessRecord) -> Self {
        Self {
            path: home.path().join("gateway_state.json"),
            status: watch::Sender::new(RuntimeStatus::new(process, home.has_named_profiles())),
            writing: Mutex::default(),
        }
    }

    /// Changes the status. [`Health::keep_written`] writes it soon.
    pub(super) fn update(&self, change: impl FnOnce(&mut RuntimeStatus)) {
        self.status.send_modify(|status| {
            change(status);
            status.updated_at = Utc::now();
        });
    }

    /// The status as another program sees it, with the fields that others wrote.
    pub(super) fn merged(&self) -> serde_json::Result<Map<String, Value>> {
        let file = read_object(&self.path);
        self.status.borrow().over(file)
    }

    /// Writes the newest status.
    fn write(&self) -> io::Result<()> {
        let _one_at_a_time = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        let merged = self.merged()?;
        replace_file(&self.path, |file| Ok(serde_json::to_writer(file, &merged)?))
    }

    async fn write_aside(self: &Arc<Self>) -> io::Result<()> {
        let health = Arc::clone(self);
        tokio::task::spawn_blocking(move || health.write()).await?
    }

    /// Writes each change, and writes the same status again after a minute without a change.
    /// A status that comes during a write takes the place of the one that waits.
    pub(super) async fn keep_written(self: Arc<Self>) {
        let mut changes = self.status.subscribe();
        let mut has_failed = false;
        loop {
            changes.mark_unchanged();
            match self.write_aside().await {
                Ok(()) if has_failed => {
                    tracing::info!("the status of the gateway can be written again");
                    has_failed = false;
                }
                Err(error) if !has_failed => {
                    tracing::warn!(%error, "cannot write the status of the gateway");
                    has_failed = true;
                }
                Ok(()) | Err(_) => {}
            }
            if tokio::time::timeout(RENEW_AFTER, changes.changed())
                .await
                .is_err()
            {
                self.update(|_| {});
            }
        }
    }

    /// Writes the last status. A disk that hangs does not hold the end of the gateway.
    pub(super) async fn finish(self: &Arc<Self>, change: impl FnOnce(&mut RuntimeStatus)) {
        self.update(change);
        match tokio::time::timeout(TIME_FOR_THE_LAST_WRITE, self.write_aside()).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::warn!(%error, "cannot write the last status of the gateway"),
            Err(_) => tracing::warn!("the disk is too slow for the last status of the gateway"),
        }
    }
}

pub(super) fn beat_path(home: &Path) -> PathBuf {
    home.join("state/gateway.heartbeat")
}

/// Proves that the gateway works, until the future is dropped.
pub(super) async fn beat(home: PathBuf, started_at: f64) -> ! {
    let folder = home.join("state");
    let pid = std::process::id();
    let socket = folder.join(format!("gateway.loop-tick.{pid}.sock"));
    let ping = Ping::open(&folder, socket).await;
    if let Err(error) = &ping {
        tracing::warn!(%error, "other programs cannot ask if the gateway still works");
    }
    let ping = ping.ok();
    let write = async {
        loop {
            let path = beat_path(&home);
            let record = json!({
                "pid": pid,
                "updated_at": Utc::now(),
                "monotonic": seconds_since_boot(),
                "start_time": started_at,
                "mem": memory(),
                "oom": OomKills::now(),
                "loop_tick_socket": ping.is_some(),
                "loop_tick_tcp_port": ping.as_ref().and_then(Ping::port),
            });
            let written = tokio::task::spawn_blocking(move || {
                replace_file(&path, |file| Ok(serde_json::to_writer(file, &record)?))
            });
            if let Err(error) = written.await.map_err(io::Error::from).flatten() {
                tracing::debug!(%error, "cannot write the heartbeat of the gateway");
            }
            tokio::time::sleep(TIME_BETWEEN_BEATS).await;
        }
    };
    match &ping {
        Some(ping) => tokio::select! {
            never = ping.answer() => never,
            never = write => never,
        },
        None => write.await,
    }
}

/// The socket that answers each connection with one byte.
enum Ping {
    /// The file is removed at the end.
    Unix(UnixListener, PathBuf),
    /// For a home with a path that is too long for a socket.
    Port(TcpListener),
}

impl Ping {
    async fn open(folder: &Path, socket: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(folder)?;
        if !socket_path_fits(&socket) {
            return Ok(Self::Port(TcpListener::bind(("127.0.0.1", 0)).await?));
        }
        for old in fs::read_dir(folder)?.filter_map(Result::ok) {
            let is_left_over = old
                .file_name()
                .to_str()
                .and_then(|name| name.strip_prefix("gateway.loop-tick."))
                .and_then(|name| name.strip_suffix(".sock"))
                .is_some_and(|pid| old.path() == socket || !is_a_process(pid));
            if is_left_over {
                fs::remove_file(old.path())?;
            }
        }
        Ok(Self::Unix(UnixListener::bind(&socket)?, socket))
    }

    fn port(&self) -> Option<u16> {
        match self {
            Self::Unix(..) => None,
            Self::Port(listener) => Some(listener.local_addr().ok()?.port()),
        }
    }

    async fn answer(&self) -> ! {
        loop {
            let answered = match self {
                Self::Unix(listener, _) => match listener.accept().await {
                    Ok((mut stream, _)) => stream.write_all(b"1").await,
                    Err(error) => Err(error),
                },
                Self::Port(listener) => match listener.accept().await {
                    Ok((mut stream, _)) => stream.write_all(b"1").await,
                    Err(error) => Err(error),
                },
            };
            if let Err(error) = answered {
                tracing::debug!(%error, "a program that asked if the gateway works got no answer");
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
    }
}

impl Drop for Ping {
    fn drop(&mut self) {
        if let Self::Unix(_, path) = self
            && let Err(error) = fs::remove_file(&*path)
        {
            tracing::debug!(%error, path = %path.display(), "cannot remove a file");
        }
    }
}

fn is_a_process(pid: &str) -> bool {
    pid.parse()
        .ok()
        .and_then(Pid::from_raw)
        .is_some_and(|pid| rustix::process::test_kill_process(pid).is_ok())
}

/// The clock that Python calls `monotonic`. On Linux it counts from the start of the computer.
fn seconds_since_boot() -> f64 {
    let now = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    Duration::try_from(now).map_or(0.0, |time| time.as_secs_f64())
}

/// The memory of this process and of the computer in KiB, on Linux. Hermes warns about too little.
pub(super) fn memory() -> Map<String, Value> {
    let own = sizes(&fs::read_to_string("/proc/self/status").unwrap_or_default());
    let all = sizes(&fs::read_to_string("/proc/meminfo").unwrap_or_default());
    let swap = |total: u64, free: u64| total.checked_sub(free);
    [
        ("rss_kib", own.get("VmRSS").copied()),
        ("mem_total_kib", all.get("MemTotal").copied()),
        ("mem_available_kib", all.get("MemAvailable").copied()),
        (
            "swap_used_kib",
            all.get("SwapTotal")
                .zip(all.get("SwapFree"))
                .and_then(|(total, free)| swap(*total, *free)),
        ),
    ]
    .into_iter()
    .filter_map(|(name, size)| Some((name.to_owned(), size?.into())))
    .collect()
}

/// The numbers of a file with lines such as `VmRSS:  1234 kB` or `oom_kill 0`.
fn sizes(text: &str) -> HashMap<String, u64> {
    text.lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let name = words.next()?.trim_end_matches(':').to_owned();
            Some((name, words.next()?.parse().ok()?))
        })
        .collect()
}

/// How often Linux killed a program because no memory was left. Two samples show if that happened
/// between them, but not to which program.
#[derive(Debug, Default, Serialize)]
#[expect(clippy::struct_field_names, reason = "the names are those of Hermes")]
pub(super) struct OomKills {
    #[serde(skip_serializing_if = "Option::is_none")]
    boot_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    host_oom_kills: Option<u64>,
    /// The same for the group of programs that this one is in, for example a container.
    #[serde(skip_serializing_if = "Option::is_none")]
    cgroup_oom_kills: Option<u64>,
    /// A new group counts from zero again.
    #[serde(skip_serializing_if = "Option::is_none")]
    cgroup_id: Option<u64>,
}

impl OomKills {
    fn now() -> Self {
        let read = |path: &Path| fs::read_to_string(path).unwrap_or_default();
        let boot_id = read(Path::new("/proc/sys/kernel/random/boot_id"));
        let groups = read(Path::new("/proc/self/cgroup"));
        let group = groups
            .lines()
            .find_map(|line| line.strip_prefix("0::/"))
            .map(|path| Path::new("/sys/fs/cgroup").join(path.trim()));
        let kills = |path: &Path| sizes(&read(path)).get("oom_kill").copied();
        let in_group = group.and_then(|group| {
            let kills = kills(&group.join("memory.events"))?;
            Some((kills, fs::metadata(&group).ok()?.ino()))
        });
        Self {
            boot_id: Some(boot_id.trim().to_owned()).filter(|id| !id.is_empty()),
            host_oom_kills: kills(Path::new("/proc/vmstat")),
            cgroup_oom_kills: in_group.map(|(kills, _)| kills),
            cgroup_id: in_group.map(|(_, id)| id),
        }
    }

    /// The sample from the last heartbeat of a gateway. `life` is its note about itself.
    ///
    /// An old sample, or one of another gateway, says nothing about its end.
    pub(super) fn before(life: &Map<String, Value>, beat: &Map<String, Value>) -> Option<Self> {
        const NEWEST: f64 = 900.0;
        let pid = beat.get("pid").filter(|pid| pid.is_u64())?;
        let written = beat.get("updated_at")?.as_str()?;
        let written = written.parse::<DateTime<Utc>>().ok()?;
        #[expect(clippy::cast_precision_loss, reason = "a time of today fits")]
        let written = written.timestamp_millis() as f64 / 1000.0;
        let began = life.get("start_time")?.as_f64()?;
        let age = unix_seconds() - written;
        if life.get("pid") != Some(pid) || written < began || !(0.0..=NEWEST).contains(&age) {
            return None;
        }
        let sample = beat.get("oom")?.as_object()?;
        let number = |name| sample.get(name).and_then(Value::as_u64);
        Some(Self {
            boot_id: Some(sample.get("boot_id")?.as_str()?.to_owned()),
            host_oom_kills: number("host_oom_kills"),
            cgroup_oom_kills: number("cgroup_oom_kills"),
            cgroup_id: number("cgroup_id"),
        })
    }

    /// Where Linux killed a program since this sample, or `None` if it did not.
    pub(super) fn grew(&self) -> Option<&'static str> {
        let now = Self::now();
        if self.boot_id != now.boot_id {
            return None;
        }
        let is_same_group = self.cgroup_id.is_some() && self.cgroup_id == now.cgroup_id;
        let (before, after, scope) = if is_same_group {
            (self.cgroup_oom_kills, now.cgroup_oom_kills, "cgroup")
        } else {
            (self.host_oom_kills, now.host_oom_kills, "host")
        };
        (after? > before?).then_some(scope)
    }
}
