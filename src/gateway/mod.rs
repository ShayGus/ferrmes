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
mod server;
mod service;
mod session;
mod stopping;
mod takeover;
mod text;
mod tickets;
mod turn;
mod usage;
mod wire;

use std::{
    collections::HashMap,
    io,
    net::{Ipv4Addr, SocketAddr},
    pin::pin,
    process::ExitCode,
    sync::{Arc, Mutex, OnceLock, PoisonError},
    time::{Duration, Instant, SystemTime},
};

use tokio::{net::TcpListener, sync::Notify};
use tokio_util::{sync::CancellationToken, task::TaskTracker};

pub(crate) use home::HomeSources;
pub(crate) use host::Manner;

use config::{Config, ConfigError, Environment};
use control::{ControlError, ControlSocket};
use home::{HomeError, ProfileHome};
use host::{Declined, Host, HostRole};
use ids::{InstanceId, ProfileId, SessionId, random_hex};
use llm::LlmClient;
use ownership::{Ownership, OwnershipError};
use rpc::Refusal;
use session::{About, Session};
use stopping::{Asked, Signals, StopRequests};
use tickets::Tickets;

/// The version of Hermes that this gateway stands in for.
const HERMES_VERSION: &str = "1.0.8";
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
}

/// Why the gateway stops.
#[derive(Debug)]
enum Ending {
    /// Ctrl-C, or another program such as `hermes gateway stop`.
    Signal,
    /// Somebody asked for a restart, and no turn runs any more.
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
    /// A restart waits for the end of all turns. The log names them each time that this time is over.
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
    sessions: Mutex<HashMap<SessionId, Arc<Session>>>,
    /// The connections that are open, and the turns that run.
    connections: TaskTracker,
    turns: TaskTracker,
    /// A turn began or ended.
    turns_changed: Arc<Notify>,
    /// Someone came or left. The time without work begins again.
    used: Notify,
    ending: OnceLock<Ending>,
    patience: Patience,
    /// The gateway takes no more work, and waits for its turns.
    drain: CancellationToken,
    /// Ends the turns.
    stop: CancellationToken,
    /// Ends the connections, after the turns.
    hang_up: CancellationToken,
}

/// Serves one home. Returns the exit code when the gateway has stopped.
pub(crate) async fn run(
    sources: HomeSources,
    idle_exit: bool,
    manner: Manner,
) -> Result<ExitCode, GatewayError> {
    Ok(serve(sources, idle_exit, manner).await?)
}

async fn serve(sources: HomeSources, idle_exit: bool, manner: Manner) -> Result<ExitCode, Problem> {
    let signals = Signals::listen().map_err(Problem::Signals)?;
    let home = tokio::task::spawn_blocking(move || ProfileHome::open(sources))
        .await
        .map_err(Problem::HomeTask)??;
    let env = Environment::read(home.path()).await?;
    let config = Config::read_or_default(home.path()).await;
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
    ownership.announce(0);
    let gateway = Arc::new(Gateway {
        is_only_for_chats: manner.is_only_for_chats,
        supervisor,
        identity: Arc::new(Identity {
            instance_id: random_hex().into(),
            profile_id: home.id().clone(),
            profile_name: home.name().to_owned(),
        }),
        ownership,
        home,
        host: address,
        tickets: Tickets::default(),
        llm,
        sessions: Mutex::default(),
        connections: TaskTracker::new(),
        turns: TaskTracker::new(),
        turns_changed: Arc::default(),
        used: Notify::new(),
        ending: OnceLock::new(),
        patience: Patience {
            drain: config.drain_time(),
            restart_warning: config.restart_warning_time(),
            longest_silence: config.longest_silence(),
        },
        drain: CancellationToken::new(),
        stop: CancellationToken::new(),
        hang_up: CancellationToken::new(),
    });
    let requests = StopRequests::new(signals, &gateway.home, gateway.ownership.process());
    gateway.run(listener, role, requests, window).await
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
                tracing::error!(%error, "the network port failed");
            }
        });
        let state = tokio::spawn(Arc::clone(&self).keep_the_state());
        tracing::info!(home = %self.home.path().display(), host = self.host, "the gateway is ready");

        let end = async {
            let ending = tokio::select! {
                ending = self.asked_to_end(&mut requests) => ending,
                window = self.idle(window) => Ending::Idle(window),
            };
            tracing::info!(?ending, "the gateway stops");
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
            Ok(Err(error)) => tracing::error!(%error, "cannot write the last state"),
            Err(_) => {
                tracing::warn!(target: "gateway.run", "Timed out flushing terminal gateway runtime status");
            }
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

    /// Writes the state file when a turn begins or ends, and each minute, until the connections end.
    async fn keep_the_state(self: Arc<Self>) {
        loop {
            tokio::select! {
                () = self.hang_up.cancelled() => return,
                () = self.turns_changed.notified() => {}
                () = tokio::time::sleep(HEARTBEAT) => {}
            }
            let gateway = Arc::clone(&self);
            let write = move || gateway.ownership.announce(gateway.running_turns());
            if let Err(error) = tokio::task::spawn_blocking(write).await {
                tracing::error!(%error, "cannot write the state file");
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
    fn add_session(&self, about: About) -> Arc<Session> {
        let mut sessions = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        let session = sessions.entry(about.id.clone()).or_insert_with(|| {
            Arc::new(Session::new(
                about,
                self.drain.clone(),
                self.stop.clone(),
                Arc::clone(&self.turns_changed),
            ))
        });
        Arc::clone(session)
    }

    /// Returns when somebody wants the gateway to end. After the request for a restart, it still takes all work,
    /// and ends when no turn runs. The log lines are from Hermes (MIT, see test-kit/HERMES-LICENSE).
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
                _ = looks.tick(), if began.is_some() => {
                    if !self.has_work() {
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
        self.ending.get_or_init(|| ending);
        self.drain.cancel();
        self.ownership.drain();
        self.turns_changed.notify_one();
        self.turns.close();
        let ended = tokio::time::timeout(self.patience.drain, self.turns.wait());
        if ended.await.is_err() {
            self.stop.cancel();
            self.turns.wait().await;
        }
        self.hang_up.cancel();
        self.connections.close();
        if tokio::time::timeout(TIME_TO_SAY_GOODBYE, self.connections.wait())
            .await
            .is_err()
        {
            tracing::warn!("a client did not close its connection in time");
        }
    }
}

fn unix_seconds() -> f64 {
    SystemTime::UNIX_EPOCH
        .elapsed()
        .map_or(0.0, |since_1970| since_1970.as_secs_f64())
}
