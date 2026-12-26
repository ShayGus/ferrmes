//! The gateway: the background program that the `hermes` command talks to.
//!
//! One gateway serves one home. [`run`] takes the home, opens the control socket and the WebSocket,
//! and serves chats until a signal comes or, if a client started it, until nobody uses it.

#[cfg(test)]
mod bridge;
mod config;
mod control;
mod home;
mod host;
mod ids;
mod limits;
mod llm;
mod network;
#[cfg(test)]
mod outages;
mod outbox;
mod ownership;
mod privacy;
mod recovery;
mod repetition;
mod rpc;
mod saved;
mod server;
mod service;
mod session;
mod stopping;
mod storage;
mod takeover;
mod text;
mod thoughts;
mod tickets;
mod turn;
mod usage;
mod wire;

use std::{
    collections::{HashMap, HashSet},
    env, io,
    net::{Ipv4Addr, SocketAddr},
    path::{Path, PathBuf},
    pin::pin,
    process::ExitCode,
    sync::{Arc, Mutex, OnceLock, PoisonError},
    time::{Duration, Instant, SystemTime},
};

use ferrmes_storage::{Store, StoreOptions};
use ferrmes_types::{Route as SavedRoute, Session as SavedSession, SessionId as SavedId, Source};
use serde_json::Value;
use tokio::{net::TcpListener, sync::Notify};
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use tracing::level_filters::LevelFilter;

use crate::logging::Log;

pub(crate) use home::HomeSources;
pub(crate) use host::Manner;

use config::{Config, ConfigError, Environment};
use control::{ControlError, ControlSocket};
use home::{HomeError, ProfileHome};
use host::{Declined, Host, HostRole};
use ids::{InstanceId, ProfileId, SessionId, random_hex};
use llm::LlmClient;
use ownership::{Ownership, OwnershipError, RuntimeStatus, SessionStore};
use rpc::Refusal;
use session::{About, Halt, Part, Request, Session};
use stopping::{Asked, Signals, StopRequests};
use storage::{Storage, StorageError};
use tickets::Tickets;

use ferrmes_channels::HERMES_VERSION;
/// The exit code that asks a supervisor to start the gateway again.
const RESTART_ME: u8 = 75;
/// How long the connections have to send their last events when the gateway stops.
const TIME_TO_SAY_GOODBYE: Duration = Duration::from_secs(5);
/// How long the gateway waits for a disk that does not answer when it stops, as in Hermes.
const TIME_TO_WRITE: Duration = Duration::from_secs(2);
/// How often a gateway that waits for a restart looks if it can end, and the shortest time between two warnings.
const A_MOMENT: Duration = Duration::from_millis(100);
const STATUS_TIME: Duration = Duration::from_secs(30);
/// How often the state file gets a new time. `hermes gateway status` warns when it is two minutes old.
const HEARTBEAT: Duration = Duration::from_secs(60);

/// The first part of a chat with a person at this computer. `None` for a chat of a chat app, and for a chat from before
/// the gateway. Hermes takes over such an old chat, and saves its settings with the new route. Without these settings
/// it could not open the chat any more, so ferrmes leaves the chat alone (ferrmes-9ac.4).
fn first_part(session: &SavedSession) -> Option<SavedId> {
    session.details.route.chat_id.clone()?.try_into().ok()
}

/// Where a chat works if nobody named a folder.
fn home_of_the_person() -> Option<String> {
    Some(env::home_dir()?.to_string_lossy().into_owned())
}

/// `display_hermes_home` of Hermes.
fn shown_path(path: &Path) -> String {
    let person = env::home_dir();
    let short = person.and_then(|person| Some(path.strip_prefix(person).ok()?.to_owned()));
    short.map_or_else(
        || path.display().to_string(),
        |short| format!("~/{}", short.display()),
    )
}

/// The gateway could not start.
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct GatewayError(#[from] Problem);

#[derive(Debug, thiserror::Error)]
enum Problem {
    #[error(transparent)]
    Home(#[from] HomeError),
    #[error("cannot finish checking the Hermes home")]
    HomeTask(#[source] tokio::task::JoinError),
    #[error("cannot finish looking for another gateway")]
    HostTask(#[source] tokio::task::JoinError),
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Ownership(#[from] OwnershipError),
    #[error(transparent)]
    Control(#[from] ControlError),
    #[error("cannot open the log files")]
    Log(#[source] io::Error),
    #[error("{} did not open", path.display())]
    Storage { path: PathBuf, source: StorageError },
    #[error("cannot open a network port on this computer")]
    Port(#[source] io::Error),
    #[error("cannot listen for the signals that stop a program")]
    Signals(#[source] io::Error),
    #[error("cannot prepare the connection to model servers")]
    Llm(#[from] reqwest::Error),
}

/// Who this gateway is. It does not change while it runs.
struct Identity {
    instance_id: InstanceId,
    profile_id: ProfileId,
    profile_name: String,
    /// The name of the person for the chats: `uid:` and the number of the user.
    user: String,
    home: PathBuf,
    /// The path of the home for a person, with `~` for the folder of the person.
    shown_home: String,
}

/// Why the gateway stops.
#[derive(Debug)]
enum Ending {
    /// Ctrl-C, or another program such as `hermes gateway stop`.
    Signal,
    /// A restart was requested and no turn still holds it up.
    Restart,
    /// Nobody used the gateway for this time.
    Idle(Duration),
}

impl Ending {
    /// The `hermes` command starts a new gateway when it sees `idle_exit`.
    fn drain_reason(&self) -> Option<&'static str> {
        match self {
            Self::Signal | Self::Restart => None,
            Self::Idle(_) => Some("idle_exit"),
        }
    }

    /// The text for `gateway_state.json`, as in Hermes.
    fn exit_reason(&self) -> Option<String> {
        match self {
            Self::Signal | Self::Restart => None,
            Self::Idle(window) => Some(format!(
                "auto-started gateway idle for {:.0}s (gateway.unmanaged_idle_exit_seconds)",
                window.as_secs_f64()
            )),
        }
    }
}

/// How long the gateway waits for its turns.
struct Patience {
    /// A stop ends the turns after this time.
    drain: Duration,
    /// Delay before the first warning about turns holding up a restart.
    restart_warning: Duration,
    /// A restart does not wait for a turn that heard nothing for so long.
    longest_silence: Option<Duration>,
}

/// What all connections and chats share.
struct Gateway {
    home: ProfileHome,
    /// A client started it with `--sessions-only`. Hermes Desktop ends such a gateway to get a full one.
    is_only_for_chats: bool,
    /// The program that starts this gateway again, see [`control::supervisor`].
    supervisor: Option<&'static str>,
    identity: Arc<Identity>,
    ownership: Ownership,
    /// The address of the WebSocket, for example `127.0.0.1:50123`.
    host: String,
    tickets: Tickets,
    llm: Arc<LlmClient>,
    storage: Arc<Storage>,
    sessions: Mutex<HashMap<SessionId, Arc<Session>>>,
    /// Two requests with the same name must not both make their chat.
    creates: tokio::sync::Mutex<()>,
    /// The connections that are open, and the turns that run.
    connections: TaskTracker,
    turns: TaskTracker,
    /// A turn began or ended.
    turns_changed: Arc<Notify>,
    /// Someone came or left. The time without work begins again.
    used: Notify,
    /// The methods that a client used without a subscription. The log has one warning for each.
    refused: Mutex<HashSet<String>>,
    ending: OnceLock<Ending>,
    patience: Patience,
    /// The gateway takes no more work, and waits for its turns.
    drain: CancellationToken,
    halt: Arc<Halt>,
    /// Ends the connections, after the turns.
    hang_up: CancellationToken,
}

/// Serves one home, and begins the log of the process. Returns the exit code when the gateway has stopped.
pub(crate) async fn run(
    sources: HomeSources,
    level_of_stderr: LevelFilter,
    idle_exit: bool,
    manner: Manner,
) -> Result<ExitCode, GatewayError> {
    Ok(serve(sources, level_of_stderr, idle_exit, manner).await?)
}

async fn serve(
    sources: HomeSources,
    level_of_stderr: LevelFilter,
    idle_exit: bool,
    manner: Manner,
) -> Result<ExitCode, Problem> {
    let signals = Signals::listen().map_err(Problem::Signals)?;
    let home = tokio::task::spawn_blocking(move || ProfileHome::open(sources))
        .await
        .map_err(Problem::HomeTask)??;
    let (config, mistake) = match Config::read(home.path()).await {
        Ok(config) => (config, None),
        Err(mistake) => (Config::without_files(), Some(mistake)),
    };
    let is_managed = privacy::is_managed(home.path(), |name| env::var(name).ok());
    let mut log = Log::start(home.path(), is_managed, config.log(), level_of_stderr);
    let env = Environment::read(home.path()).await?;
    let host = Host::new(&home, config.is_standalone(), |name| env.get(name));
    let make_room = {
        let host = host.clone();
        move |home: &ProfileHome| host.make_room(home, manner)
    };
    if let Err(declined) = with_other_gateways(&home, make_room).await? {
        return Ok(decline(&declined));
    }
    home.close(|name| env.get(name));
    let supervisor = control::supervisor(|name| env.get(name));
    // Whoever watches this gateway starts it again when it ends, so it must stay.
    let window = config
        .idle_exit()
        .filter(|_| idle_exit && supervisor.is_none());
    let llm = Arc::new(LlmClient::new()?);
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .map_err(Problem::Port)?;
    let address = listener.local_addr().map_err(Problem::Port)?.to_string();

    let ownership = Ownership::claim(&home)?;
    ownership.announce_the_start();
    let process = ownership.process().clone();
    let claim = move |home: &ProfileHome| HostRole::claim(host, home, &process, manner.is_forced);
    let role = match with_other_gateways(&home, claim).await? {
        Ok(role) => role,
        Err(declined) => {
            ownership.remove_process();
            return Ok(decline(&declined));
        }
    };
    if let Err(error) = log.add_gateway() {
        ownership.remove_process();
        return Err(Problem::Log(error));
    }
    if let Some(mistake) = mistake {
        warn_of_mistake(&home, &mistake);
    }
    if idle_exit {
        announce_idle_exit(supervisor, window);
    }
    let storage = match open_storage(&home, &config).await {
        Ok(storage) => storage,
        Err(problem) => {
            ownership.announce_the_session_store(SessionStore::Unavailable);
            ownership.remove_process();
            return Err(problem);
        }
    };
    ownership.announce_the_session_store(SessionStore::Ok);
    ownership.publish(&ownership.status(0));
    let gateway = Arc::new(Gateway {
        is_only_for_chats: manner.is_only_for_chats,
        supervisor,
        identity: Arc::new(Identity {
            instance_id: random_hex().into(),
            profile_id: home.id().clone(),
            profile_name: home.name().to_owned(),
            user: format!("uid:{}", rustix::process::getuid().as_raw()),
            home: home.path().to_owned(),
            shown_home: shown_path(home.path()),
        }),
        ownership,
        home,
        host: address,
        tickets: Tickets::default(),
        llm,
        storage: Arc::new(storage),
        sessions: Mutex::default(),
        creates: tokio::sync::Mutex::default(),
        connections: TaskTracker::new(),
        turns: TaskTracker::new(),
        turns_changed: Arc::default(),
        used: Notify::new(),
        refused: Mutex::default(),
        ending: OnceLock::new(),
        patience: Patience {
            drain: config.drain_time(),
            restart_warning: config.restart_warning_time(),
            longest_silence: config.longest_silence(),
        },
        drain: CancellationToken::new(),
        halt: Arc::default(),
        hang_up: CancellationToken::new(),
    });
    let requests = StopRequests::new(signals, &gateway.home, gateway.ownership.process());
    gateway.run(listener, role, requests, window).await
}

fn warn_of_mistake(home: &ProfileHome, mistake: &ConfigError) {
    tracing::warn!(
        target: "gateway.config",
        "Failed to process config.yaml — falling back to .env / gateway.json values. Check {} for syntax \
         errors. Error: {}",
        home.path().join("config.yaml").display(),
        crate::with_causes(mistake)
    );
}

fn announce_idle_exit(supervisor: Option<&str>, window: Option<Duration>) {
    let ends = match (supervisor, window) {
        (Some(supervisor), _) => format!(" idle exit not armed: supervised by {supervisor}"),
        (None, None) => " idle exit disabled (gateway.unmanaged_idle_exit_seconds=0)".to_owned(),
        (None, Some(window)) => format!(
            ": exits after {:.0}s with no clients (gateway.unmanaged_idle_exit_seconds)",
            window.as_secs_f64()
        ),
    };
    tracing::info!(target: "gateway.run", "Auto-started gateway{ends}");
}

/// Opens `state.db`, which has the chats. As in Hermes, a gateway without it does not start. The texts are from Hermes
/// (MIT, see test-kit/HERMES-LICENSE).
async fn open_storage(home: &ProfileHome, config: &Config) -> Result<Storage, Problem> {
    let path = home.path().join("state.db");
    let options = StoreOptions {
        profile: Some(home.name().to_owned()),
        home: Some(home.path().to_owned()),
        database: config.database(home.path()),
        opened_by: Some("open_storage"),
    };
    Storage::open(path.clone(), options).await.map_err(|source| {
        tracing::warn!(target: "gateway.run", "SQLite session store not available: {source}");
        host::say(&format!(
            "[gateway] Warning: SQLite session store unavailable, falling back to JSONL: {source}"
        ));
        Problem::Storage { path, source }
    })
}

/// Looks at the other gateways of this user. That can take seconds.
async fn with_other_gateways<T: Send + 'static>(
    home: &ProfileHome,
    work: impl FnOnce(&ProfileHome) -> T + Send + 'static,
) -> Result<T, Problem> {
    let home = home.clone();
    tokio::task::spawn_blocking(move || work(&home))
        .await
        .map_err(Problem::HostTask)
}

/// Tells the person why no gateway starts. Hermes writes it to stdout.
fn decline(declined: &Declined) -> ExitCode {
    if !declined.message.is_empty() {
        host::say(&declined.message);
    }
    declined.exit_code.into()
}

impl Gateway {
    /// Serves the home until the gateway has to stop. Returns the exit code.
    async fn run(
        self: Arc<Self>,
        listener: TcpListener,
        mut role: Option<HostRole>,
        mut requests: StopRequests,
        window: Option<Duration>,
    ) -> Result<ExitCode, Problem> {
        let control = match ControlSocket::open(&self.home).await {
            Ok(control) => control,
            Err(error) => {
                self.ownership
                    .announce_the_end("stopped", Some(error.to_string()));
                self.ownership.remove_process();
                return Err(error.into());
            }
        };
        if let Some(role) = &mut role {
            role.serve(self.home.name());
        }
        let clients =
            server::router(Arc::clone(&self)).into_make_service_with_connect_info::<SocketAddr>();
        let server = axum::serve(listener, clients)
            .with_graceful_shutdown(self.hang_up.clone().cancelled_owned());
        tokio::spawn(async move {
            if let Err(error) = server.await {
                tracing::error!(target: "gateway.run", "The network port failed: {error}");
            }
        });
        let state = tokio::spawn(Arc::clone(&self).keep_the_state());
        if self.is_only_for_chats {
            tracing::info!(
                target: "gateway.run_sessions_only",
                "Sessions-only gateway: messaging platforms and the cron ticker stay off (manual Run now still \
                 works)"
            );
        }
        tracing::info!(target: "gateway.run", "Starting Hermes Gateway...");
        tracing::info!(
            target: "gateway.run",
            "Session storage: {}",
            self.home.path().join("sessions").display()
        );
        tracing::info!(target: "gateway.run", "Press Ctrl+C to stop");

        let end = async {
            let ending = tokio::select! {
                ending = self.asked_to_end(&mut requests) => ending,
                window = self.idle(window) => Ending::Idle(window),
            };
            let mut stopped = pin!(self.stop(ending));
            loop {
                tokio::select! {
                    () = &mut stopped => break,
                    // A second signal can come from somebody else.
                    asked = requests.next() => {
                        if asked == Asked::Restart {
                            self.ownership.request_restart();
                        }
                    }
                }
            }
        };
        tokio::select! {
            never = control.serve(&self) => never,
            () = end => {}
        }
        drop(control);
        let wants_restart = self.ownership.wants_restart();
        let was_unexpected = requests.was_unexpected() && !wants_restart;
        let gateway = Arc::clone(&self);
        let last = async {
            // No older state can come after the last one.
            state.await?;
            tokio::task::spawn_blocking(move || gateway.announce_the_end(was_unexpected)).await
        };
        match tokio::time::timeout(TIME_TO_WRITE, last).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => {
                tracing::error!(target: "gateway.run", "Writing the last runtime status failed: {error}");
            }
            Err(_) => {
                tracing::warn!(target: "gateway.run", "Timed out flushing terminal gateway runtime status");
            }
        }
        self.storage.close().await;
        // Other parts of the program can still have a store. No lock may stay after the end of the gateway.
        if let Ok(closed @ 1..) = tokio::task::spawn_blocking(Store::close_all).await {
            tracing::debug!(target: "gateway.run", "Closed {closed} shared store(s) at shutdown");
        }
        self.ownership.remove_process();
        if wants_restart {
            return Ok(RESTART_ME.into());
        }
        if !was_unexpected {
            return Ok(ExitCode::SUCCESS);
        }
        tracing::info!(
            target: "gateway.run",
            "Exiting with code 1 (signal-initiated shutdown without restart request) so the service \
             manager can revive the gateway."
        );
        Ok(ExitCode::FAILURE)
    }

    /// What the gateway says about itself, in the state file and on the control socket.
    fn status(&self) -> RuntimeStatus {
        let mut status = self.ownership.status(self.running_turns());
        if self.ownership.is_draining() {
            status.active_work = Some(control::turns_of(self)).filter(|turns| !turns.is_empty());
        }
        status
    }

    /// Writes the state file when a turn begins or ends, and each minute, until the connections end. A gateway
    /// that waits for its turns writes it more often.
    async fn keep_the_state(self: Arc<Self>) {
        loop {
            let pause = if self.ownership.is_draining() {
                STATUS_TIME
            } else {
                HEARTBEAT
            };
            tokio::select! {
                () = self.hang_up.cancelled() => return,
                () = self.turns_changed.notified() => {}
                () = tokio::time::sleep(pause) => {}
            }
            let gateway = Arc::clone(&self);
            let write = move || gateway.ownership.publish(&gateway.status());
            if let Err(error) = tokio::task::spawn_blocking(write).await {
                tracing::error!(target: "gateway.run", "Writing the runtime status failed: {error}");
            }
        }
    }

    /// Writes the last state. The log line is from Hermes (MIT, see test-kit/HERMES-LICENSE).
    fn announce_the_end(&self, was_unexpected: bool) {
        if was_unexpected {
            tracing::info!(
                target: "gateway.run",
                "Gateway stopped by an unexpected signal — persisting gateway_state=running so container_boot \
                 auto-starts on the next boot (issue #42675)"
            );
        }
        let state = if was_unexpected { "running" } else { "stopped" };
        let exit_reason = self.ending.get().and_then(Ending::exit_reason);
        let restart = || "Gateway restart requested".to_owned();
        let exit_reason = exit_reason.or_else(|| self.ownership.wants_restart().then(restart));
        self.ownership.announce_the_end(state, exit_reason);
    }

    fn origin(&self) -> String {
        format!("http://{}", self.host)
    }

    fn session(&self, id: &SessionId) -> Result<Arc<Session>, Refusal> {
        let sessions = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        sessions.get(id).cloned().ok_or(Refusal::NotFound)
    }

    /// Finds a chat, also one from an earlier run of the gateway or from another program of Hermes on this computer.
    async fn open_session(&self, id: &SessionId) -> Result<Arc<Session>, Refusal> {
        match self.session(id) {
            Ok(session) => Ok(session),
            Err(_) => self.open_saved_session(id).await,
        }
    }

    /// The same, but a chat that is open must also still belong to the person in the file.
    async fn open_saved_session(&self, id: &SessionId) -> Result<Arc<Session>, Refusal> {
        let saved_id = id.to_string().try_into().map_err(|_| Refusal::NotFound)?;
        let is_open = self.session(id).is_ok();
        let found = self.storage.read(move |reader| {
            let Some(session) = reader.session(&saved_id)? else {
                // Another program can remove a chat that is open here.
                return Ok(Err(if is_open {
                    Refusal::Unavailable
                } else {
                    Refusal::NotFound
                }));
            };
            // A client can name a later part, for example from the list of the chats.
            let Some(first) = first_part(&session) else {
                return Ok(Err(Refusal::NotFound));
            };
            Ok(match reader.parts(&first)? {
                Some(parts) if parts.is_empty() => Err(Refusal::NotFound),
                // A row that only says that it is a part of the chat is none.
                Some(parts) if parts.iter().any(|part| part.id == saved_id) => Ok(parts),
                _ => Err(Refusal::Unavailable),
            })
        });
        self.add_saved_session(found.await??).await
    }

    /// Adds a chat that is in the file, with all its parts.
    async fn add_saved_session(
        &self,
        mut parts: Vec<SavedSession>,
    ) -> Result<Arc<Session>, Refusal> {
        let newest = parts.last().ok_or(Refusal::Unavailable)?;
        let profile = self.identity.profile_name.clone();
        let id = parts[0].id.clone();
        let user = self.identity.user.clone();
        let loaded = self.storage.read(move |reader| {
            let receipt = reader.local_receipt(&id)?;
            let lineage = receipt
                .as_deref()
                .map(|text| reader.lineage_warning(text))
                .transpose()?;
            Ok((receipt, lineage.flatten()))
        });
        let (receipt, lineage) = loaded.await?;
        if let Some(reason) = refused_receipt(&parts, &profile, receipt.as_deref(), lineage) {
            // The end of the line is the raise site in Hermes v1.0.8, not a line of this program.
            let id = &parts[0].id;
            tracing::warn!(
                target: "gateway.session_local_recovery",
                "Local session {id} receipt refused: {reason}"
            );
            return Err(Refusal::Unavailable);
        }
        if !receipt
            .as_deref()
            .is_some_and(|text| same_owner(text, &user))
        {
            return Err(Refusal::NotTheOwner);
        }
        let part = Part {
            id: newest.id.clone(),
            started_at: newest.started_at.as_secs_f64(),
        };
        // The first row can have another folder, only for the lists.
        let cwd = newest.details.cwd.clone();
        // Hermes goes on in another chat after this end.
        if newest.end_reason.as_deref() == Some("compression") {
            return Err(Refusal::NotFound);
        }
        let session = parts.swap_remove(0);
        if let Ok(open) = self.session(&session.id.to_string().into()) {
            return Ok(open);
        }
        let source = session.source.as_ref().map_or("", Source::as_str);
        let source = match (source, &session.created_source) {
            ("local", Some(created)) => created.as_str(),
            (source, _) => source,
        };
        // An older Hermes had another name for its desktop app.
        let source = if source == "desktop" { "gui" } else { source }.to_owned();
        let model = session.details.model;
        // A person can read a chat also when the settings have a mistake.
        let route = match Config::read(self.home.path()).await {
            Ok(config) => config
                .route(model.as_deref())
                .map_err(|error| error.to_string()),
            Err(error) => Err(error.to_string()),
        };
        let about = About {
            id: session.id.to_string().into(),
            saved_id: session.id,
            part,
            request: Request::FromFile {
                source: source.clone(),
                model,
                cwd: session.details.cwd,
            },
            gateway: Arc::clone(&self.identity),
            source,
            cwd: cwd.or_else(home_of_the_person),
            route,
        };
        Ok(self.add_session(about, session.generation, session.revision))
    }

    fn is_first_refusal(&self, method: &str) -> bool {
        let mut refused = self.refused.lock().unwrap_or_else(PoisonError::into_inner);
        refused.insert(method.to_owned())
    }

    fn sessions(&self) -> Vec<Arc<Session>> {
        let sessions = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        sessions.values().cloned().collect()
    }

    fn running_turns(&self) -> usize {
        let sessions = self.sessions().into_iter();
        sessions
            .filter(|session| session.running_for().is_some())
            .count()
    }

    /// Adds a chat, or returns the chat that has the same name.
    fn add_session(&self, about: About, generation: i64, revision: i64) -> Arc<Session> {
        let mut sessions = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        let session = sessions.entry(about.id.clone()).or_insert_with(|| {
            Arc::new(Session::new(
                about,
                (generation.into(), revision.into()),
                Arc::clone(&self.storage),
                self.drain.clone(),
                Arc::clone(&self.halt),
                Arc::clone(&self.turns_changed),
            ))
        });
        Arc::clone(session)
    }

    /// Returns when somebody wants the gateway to end. After the request for a restart, it still takes all work,
    /// and waits until `has_work` returns false. The log lines are from Hermes (MIT, see test-kit/HERMES-LICENSE).
    async fn asked_to_end(&self, requests: &mut StopRequests) -> Ending {
        let patience = &self.patience;
        let mut began: Option<Instant> = None;
        let mut warnings = tokio::time::interval(patience.restart_warning.max(STATUS_TIME));
        let mut looks = tokio::time::interval(A_MOMENT);
        loop {
            tokio::select! {
                biased;
                asked = requests.first() => match asked {
                    Asked::Stop => return Ending::Signal,
                    Asked::Restart if began.is_none() => {
                        began = Some(Instant::now());
                        self.ownership.request_restart();
                        self.ownership.drain();
                        self.turns_changed.notify_one();
                        warnings.reset_after(patience.restart_warning);
                        if self.has_work() {
                            tracing::info!(
                                target: "gateway.run",
                                "Restart requested; waiting for idle while serving normally (warn after {:.0}s): {}",
                                patience.restart_warning.as_secs_f64(),
                                self.names_of_turns()
                            );
                        }
                    }
                    Asked::Restart => {}
                },
                _ = looks.tick() => {
                    if let Some(began) = began && !self.has_work() {
                        tracing::info!(
                            target: "gateway.run",
                            "Restart wait complete after {:.1}s: gateway idle; restarting",
                            began.elapsed().as_secs_f64()
                        );
                        return Ending::Restart;
                    }
                }
                _ = warnings.tick(), if began.is_some() => {
                    tracing::warn!(
                        target: "gateway.run",
                        "Restart still waiting after {:.0}s; live work is NOT interrupted (only a forced restart \
                         stops it). Waiting on: {}",
                        began.map_or(0.0, |began| began.elapsed().as_secs_f64()),
                        self.names_of_turns()
                    );
                }
            }
        }
    }

    /// Whether a restart has to wait.
    fn has_work(&self) -> bool {
        let is_stuck = |silence| {
            self.patience
                .longest_silence
                .is_some_and(|most| silence >= most)
        };
        self.sessions()
            .iter()
            .any(|session| session.has_work(is_stuck))
    }

    fn names_of_turns(&self) -> String {
        let pid = self.ownership.process().pid;
        let sessions = self.sessions().into_iter();
        let names: Vec<_> = sessions
            .filter(|session| session.running_for().is_some())
            .map(|session| {
                format!(
                    "chat(session=agent:main:local:dm:{}, pid={pid})",
                    session.id()
                )
            })
            .collect();
        if names.is_empty() {
            "nothing".to_owned()
        } else {
            names.join("; ")
        }
    }

    /// Returns when nobody used the gateway for the time `window`. Without a `window`, never returns.
    async fn idle(&self, window: Option<Duration>) -> Duration {
        let Some(window) = window else {
            return std::future::pending().await;
        };
        loop {
            tokio::select! {
                () = self.used.notified() => {}
                () = tokio::time::sleep(window) => {
                    if self.connections.is_empty() && self.turns.is_empty() && !self.tickets.any_open() {
                        return window;
                    }
                }
            }
        }
    }

    /// Gives the turns some time, ends them, lets the clients see how they ended, and closes the connections.
    async fn stop(&self, ending: Ending) {
        let began = Instant::now();
        if let Some(reason) = ending.exit_reason() {
            tracing::info!(target: "gateway.run", "Exiting: {reason}; the next client starts a fresh gateway");
        }
        let what_for = if matches!(ending, Ending::Restart) {
            " for restart"
        } else {
            ""
        };
        tracing::info!(target: "gateway.run", "Stopping gateway{what_for}...");
        self.ending.get_or_init(|| ending);
        self.drain.cancel();
        self.ownership.drain();
        self.turns_changed.notify_one();
        self.turns.close();
        let ended = tokio::time::timeout(self.patience.drain, self.turns.wait());
        if ended.await.is_err() {
            tracing::warn!(
                target: "gateway.run",
                "Gateway drain timed out after {:.1}s with {} active agent(s); interrupting remaining work.",
                began.elapsed().as_secs_f64(),
                self.running_turns()
            );
            self.halt.end_turns(self.ownership.wants_restart());
            self.turns.wait().await;
        }
        self.hang_up.cancel();
        self.connections.close();
        // A client that does not close its connection does not hold up the end.
        tokio::time::timeout(TIME_TO_SAY_GOODBYE, self.connections.wait())
            .await
            .ok();
        tracing::info!(
            target: "gateway.run",
            "Gateway stopped (total teardown {:.2}s)",
            began.elapsed().as_secs_f64()
        );
    }
}

/// Why Hermes refuses the open record, as the warning names the check. `None` when the record matches.
fn refused_receipt(
    parts: &[SavedSession],
    profile: &str,
    receipt: Option<&str>,
    lineage: Option<&str>,
) -> Option<String> {
    const MISSING: &str = "storage_unavailable at local_receipt:137";
    const DAMAGED: &str = "storage_unavailable at local_receipt:144, caused by JSONDecodeError: Expecting property name enclosed in double quotes: line 1 column 2 (char 1) at raw_decode:361";
    const IDENTITY: &str = "ValueError: identity mismatch at owned_receipt:175";
    const ROUTE: &str = "ValueError: route mismatch at _checked_entry:146";
    const ENTRY_NONE: &str = "ValueError: entry mismatch at _checked_entry:152";
    const ENTRY: &str = "ValueError: entry mismatch at _checked_entry:157";
    const STORED: &str = "ValueError: stored identity mismatch at _checked_entry:160";
    const CREATED: &str = "KeyError: 'created_at' at from_dict:636";
    const POLICY: &str = "storage_unavailable[config_json]: the stored policy has no value for this required field at _stored_policy:1191";
    let sid = parts.first()?.id.as_str();
    let Some(text) = receipt else {
        return Some(MISSING.to_owned());
    };
    let receipt = match serde_json::from_str::<Value>(text) {
        Ok(value) if value.is_object() => value,
        _ if text == "{" => return Some(DAMAGED.to_owned()),
        _ => {
            return Some("storage_unavailable at local_receipt:144".to_owned());
        }
    };
    if let Some(missing) = missing_binding(&receipt) {
        return Some(missing);
    }
    let Some(chat_id) = identity_chat(sid, &receipt) else {
        return Some(IDENTITY.to_owned());
    };
    let chat_id = chat_id.to_owned();
    let Some(principal) = receipt.get("principal_id").and_then(Value::as_str) else {
        return Some(IDENTITY.to_owned());
    };
    let principal = principal.to_owned();
    let generated = format!("agent:main:local:dm:{chat_id}");
    if receipt.get("route").and_then(Value::as_str) != Some(generated.as_str()) {
        return Some(ROUTE.to_owned());
    }
    let Some(entry) = receipt.get("entry").filter(|entry| entry.is_object()) else {
        return Some(ENTRY_NONE.to_owned());
    };
    if entry.get("created_at").and_then(Value::as_str).is_none()
        || entry.get("updated_at").and_then(Value::as_str).is_none()
    {
        return Some(CREATED.to_owned());
    }
    let Some(origin) = entry.get("origin").filter(|origin| origin.is_object()) else {
        return Some(ENTRY_NONE.to_owned());
    };
    let session_key = entry
        .get("session_key")
        .and_then(Value::as_str)
        .unwrap_or("");
    let stored_origin = origin_as_stored(origin, profile);
    let expected = local_origin(&chat_id, &principal, profile);
    if session_key != generated || stored_origin != Some(expected) {
        return Some(ENTRY.to_owned());
    }
    // Hermes checks the row `entry.session_id` names. A reset moves that field to the new part.
    let target = entry
        .get("session_id")
        .and_then(Value::as_str)
        .unwrap_or("");
    let Some(row) = parts.iter().find(|part| part.id.as_str() == target) else {
        return Some(STORED.to_owned());
    };
    let matches = row.details.route.session_key.as_deref() == Some(generated.as_str())
        && row.details.route.chat_id.as_deref() == Some(chat_id.as_str())
        && row.details.route.user_id.as_deref() == Some(principal.as_str());
    if !matches {
        return Some(STORED.to_owned());
    }
    if !policy_restores(receipt.get("policy")) {
        return Some(POLICY.to_owned());
    }
    lineage.map(str::to_owned)
}

/// The chat id the receipt must be, or `None` when it is not this chat.
fn identity_chat<'a>(sid: &'a str, receipt: &'a Value) -> Option<&'a str> {
    let session_id = receipt.get("session_id").and_then(Value::as_str)?;
    if session_id != sid {
        return None;
    }
    if receipt.get("legacy_session_id").is_some() {
        let legacy = receipt.get("legacy_session_id").and_then(Value::as_str)?;
        return (sid == legacy).then_some(legacy);
    }
    let profile = receipt.get("profile_id").and_then(Value::as_str)?;
    let principal = receipt.get("principal_id").and_then(Value::as_str)?;
    let request = receipt.get("request_id").and_then(Value::as_str)?;
    (sid == rpc::local_session_id(profile, principal, request)).then_some(sid)
}

/// The launch profile Hermes puts on an origin. The default profile has none.
fn served_profile(profile: &str) -> Option<&str> {
    if profile.is_empty() || profile == "default" {
        None
    } else {
        Some(profile)
    }
}

fn local_origin(chat_id: &str, user: &str, profile: &str) -> Value {
    let mut origin = serde_json::json!({
        "platform": "local",
        "chat_id": chat_id,
        "chat_name": null,
        "chat_type": "dm",
        "user_id": user,
        "user_name": null,
        "thread_id": null,
        "chat_topic": null,
    });
    if let Some(profile) = served_profile(profile) {
        origin["profile"] = Value::String(profile.to_owned());
    }
    origin
}

/// The origin Hermes would store again, after `SessionSource.from_dict` and `to_dict`.
fn origin_as_stored(origin: &Value, profile: &str) -> Option<Value> {
    let origin = origin.as_object()?;
    let platform = origin.get("platform").and_then(Value::as_str)?;
    let chat_id = json_text(origin.get("chat_id")?)?;
    let mut stored = serde_json::json!({
        "platform": platform,
        "chat_id": chat_id,
        "chat_name": text_or_null(origin.get("chat_name")),
        "chat_type": origin.get("chat_type").and_then(Value::as_str).unwrap_or("dm"),
        "user_id": text_or_null(origin.get("user_id")),
        "user_name": text_or_null(origin.get("user_name")),
        "thread_id": text_or_null(origin.get("thread_id")),
        "chat_topic": text_or_null(origin.get("chat_topic")),
    });
    for name in ["user_id_alt", "chat_id_alt"] {
        if let Some(text) = origin
            .get(name)
            .and_then(json_text)
            .filter(|text| !text.is_empty())
        {
            stored[name] = Value::String(text);
        }
    }
    let scope = origin
        .get("scope_id")
        .or_else(|| origin.get("guild_id"))
        .and_then(json_text)
        .filter(|text| !text.is_empty());
    if let Some(scope) = scope {
        stored["scope_id"] = Value::String(scope.clone());
        stored["guild_id"] = Value::String(scope);
    }
    for name in ["parent_chat_id", "message_id"] {
        if let Some(text) = origin
            .get(name)
            .and_then(json_text)
            .filter(|text| !text.is_empty())
        {
            stored[name] = Value::String(text);
        }
    }
    let marked = origin.get("profile").and_then(json_text);
    let profile = marked.filter(|text| !text.is_empty()).or_else(|| {
        origin
            .get("profile")
            .is_none()
            .then(|| served_profile(profile))
            .flatten()
            .map(str::to_owned)
    });
    if let Some(profile) = profile.filter(|text| !text.is_empty()) {
        stored["profile"] = Value::String(profile);
    }
    if origin.get("auto_thread_created").and_then(Value::as_bool) == Some(true) {
        stored["auto_thread_created"] = Value::Bool(true);
    }
    for name in ["auto_thread_initial_name", "prospective_thread_id"] {
        if let Some(text) = origin
            .get(name)
            .and_then(json_text)
            .filter(|text| !text.is_empty())
        {
            stored[name] = Value::String(text);
        }
    }
    if origin.get("shared_session").and_then(Value::as_bool) == Some(true) {
        stored["shared_session"] = Value::Bool(true);
    }
    Some(stored)
}

fn json_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

fn text_or_null(value: Option<&Value>) -> Value {
    value
        .and_then(json_text)
        .filter(|text| !text.is_empty())
        .map_or(Value::Null, Value::String)
}

fn missing_binding(receipt: &Value) -> Option<String> {
    if receipt.get("session_id").and_then(Value::as_str).is_none() {
        return Some(
            "storage_unavailable at binding_record:158, caused by KeyError: 'session_id' at binding_record:151"
                .to_owned(),
        );
    }
    for (field, line) in [
        ("profile_id", 153),
        ("principal_id", 153),
        ("request_id", 153),
        ("route", 154),
        ("entry", 154),
        ("policy", 155),
    ] {
        if receipt.get(field).is_none() {
            return Some(format!(
                "storage_unavailable at binding_record:158, caused by KeyError: '{field}' at binding_record:{line}"
            ));
        }
    }
    None
}

fn policy_restores(policy: Option<&Value>) -> bool {
    let Some(policy) = policy.and_then(Value::as_object) else {
        return false;
    };
    let required = [
        "config_json",
        "cwd",
        "model",
        "platform",
        "request_json",
        "source",
        "terminal_json",
        "toolsets",
    ];
    if required.iter().any(|name| !policy.contains_key(*name)) {
        return false;
    }
    let (Some(source), Some(platform)) = (
        policy.get("source").and_then(Value::as_str),
        policy.get("platform").and_then(Value::as_str),
    ) else {
        return false;
    };
    if platform_of(source) != Some(platform) && !local_surface(source, platform) {
        return false;
    }
    let Some(cwd) = policy
        .get("cwd")
        .and_then(Value::as_str)
        .filter(|cwd| is_absolute(cwd))
    else {
        return false;
    };
    if !model_name(policy.get("model")) {
        return false;
    }
    let Some(toolsets) = policy.get("toolsets").and_then(Value::as_array) else {
        return false;
    };
    if toolsets.iter().any(|name| name.as_str().is_none()) {
        return false;
    }
    for name in [
        "safe_mode",
        "ignore_user_config",
        "coding_posture",
        "client_env_remote",
    ] {
        if policy.get(name).is_some_and(|value| !value.is_boolean()) {
            return false;
        }
    }
    if !json_object_text(policy.get("config_json"))
        || !json_object_text(policy.get("request_json"))
        || !json_object_text(policy.get("terminal_json"))
    {
        return false;
    }
    let terminal = policy
        .get("terminal_json")
        .and_then(Value::as_str)
        .and_then(|text| serde_json::from_str::<Value>(text).ok());
    let Some(terminal) = terminal else {
        return false;
    };
    let backend = terminal
        .get("TERMINAL_ENV")
        .and_then(Value::as_str)
        .unwrap_or("local");
    !(backend == "local" && terminal.get("TERMINAL_CWD").and_then(Value::as_str) != Some(cwd))
}

fn platform_of(source: &str) -> Option<&'static str> {
    match source {
        "cli" | "tool" | "oneshot" | "kanban" => Some("cli"),
        "tui" => Some("tui"),
        "gui" => Some("desktop"),
        "acp" => Some("acp"),
        "cron" => Some("cron"),
        "bot_room" => Some("bot_room"),
        _ => None,
    }
}

fn local_surface(source: &str, platform: &str) -> bool {
    source == "local" && matches!(platform, "cli" | "tui" | "desktop" | "acp")
}

fn is_absolute(path: &str) -> bool {
    path.starts_with('/') || path.as_bytes().get(1) == Some(&b':')
}

fn model_name(model: Option<&Value>) -> bool {
    match model {
        Some(Value::Null) => true,
        Some(Value::String(text)) => text.is_empty() || !text.trim().is_empty(),
        _ => false,
    }
}

fn json_object_text(value: Option<&Value>) -> bool {
    value
        .and_then(Value::as_str)
        .and_then(|text| serde_json::from_str::<Value>(text).ok())
        .is_some_and(|parsed| parsed.is_object())
}

/// Whether the saved owner is the person who runs the gateway, by Hermes `same_owner`.
fn same_owner(receipt: &str, subject: &str) -> bool {
    let Ok(value) = serde_json::from_str::<Value>(receipt) else {
        return false;
    };
    let Some(stored) = value.get("principal_id").and_then(Value::as_str) else {
        return false;
    };
    owners_match(stored, subject)
}

fn owners_match(stored: &str, subject: &str) -> bool {
    if stored == subject {
        return true;
    }
    if stored.is_empty() || subject.is_empty() {
        return false;
    }
    if login_label(subject).as_deref() == Some(stored) {
        return true;
    }
    subject.starts_with("uid:") && (login_subject(stored) || login_stamp(stored, subject))
}

fn login_label(subject: &str) -> Option<String> {
    let (provider, issuer, user) = auth_subject(subject)?;
    if !issuer.is_empty()
        || provider.trim().is_empty()
        || user.trim().is_empty()
        || provider.contains(':')
    {
        return None;
    }
    let label = format!("{}:{}", provider.trim(), user.trim());
    (!label.starts_with("auth:")).then_some(label)
}

fn login_subject(stored: &str) -> bool {
    auth_subject(stored)
        .is_some_and(|(provider, _, user)| !user.trim().is_empty() && is_login(&provider))
}

fn login_stamp(stored: &str, host: &str) -> bool {
    let Some((provider, user)) = stored.split_once(':') else {
        return false;
    };
    if user.trim().is_empty() || provider == "nous" {
        return false;
    }
    if provider == "local" {
        return user.trim() == host;
    }
    is_login(provider)
}

fn is_login(provider: &str) -> bool {
    matches!(
        provider,
        "basic" | "nous" | "self-hosted" | "session-token" | "server-internal"
    )
}

fn auth_subject(subject: &str) -> Option<(String, String, String)> {
    let rest = subject.strip_prefix("auth:v1:")?;
    let parts = serde_json::from_str::<Vec<String>>(rest).ok()?;
    let [provider, issuer, user] = parts.try_into().ok()?;
    Some((provider, issuer, user))
}

fn unix_seconds() -> f64 {
    SystemTime::UNIX_EPOCH
        .elapsed()
        .map_or(0.0, |since_1970| since_1970.as_secs_f64())
}
