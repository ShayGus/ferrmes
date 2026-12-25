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
mod outbox;
mod ownership;
mod privacy;
mod repetition;
mod rpc;
mod server;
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
    time::{Duration, SystemTime},
};

use tokio::{net::TcpListener, sync::Notify};
use tokio_util::{sync::CancellationToken, task::TaskTracker};

pub(crate) use home::HomeSources;

use config::{Config, ConfigError};
use control::{ControlError, ControlSocket};
use home::{HomeError, ProfileHome};
use host::{Declined, HostRole};
use ids::{InstanceId, ProfileId, SessionId, random_hex};
use llm::LlmClient;
use ownership::{Ownership, OwnershipError};
use rpc::Refusal;
use session::{About, Session};
use stopping::{Signals, StopRequests};
use tickets::Tickets;

/// The version of Hermes that this gateway stands in for.
const HERMES_VERSION: &str = "1.0.8";
/// How long the connections have to send their last events when the gateway stops.
const TIME_TO_SAY_GOODBYE: Duration = Duration::from_secs(5);

/// The gateway could not start, or it could not write its files at the end.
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
    /// Nobody used the gateway for this time.
    Idle(Duration),
}

impl Ending {
    /// The `hermes` command starts a new gateway when it sees `idle_exit`.
    fn drain_reason(&self) -> Option<&'static str> {
        match self {
            Self::Signal => None,
            Self::Idle(_) => Some("idle_exit"),
        }
    }

    /// The text for `gateway_state.json`, as in Hermes.
    fn exit_reason(&self) -> Option<String> {
        match self {
            Self::Signal => None,
            Self::Idle(window) => Some(format!(
                "auto-started gateway idle for {:.0}s (gateway.unmanaged_idle_exit_seconds)",
                window.as_secs_f64()
            )),
        }
    }
}

/// What all connections and chats share.
struct Gateway {
    home: ProfileHome,
    /// A client started it with `--sessions-only`. Hermes Desktop ends such a gateway to get a full one.
    is_only_for_chats: bool,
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
    /// Someone came or left. The time without work begins again.
    used: Notify,
    ending: OnceLock<Ending>,
    /// Ends the turns.
    stop: CancellationToken,
    /// Ends the connections, after the turns.
    hang_up: CancellationToken,
}

/// Serves one home. Returns the exit code when the gateway has stopped.
pub(crate) async fn run(
    sources: HomeSources,
    idle_exit: bool,
    is_only_for_chats: bool,
) -> Result<ExitCode, GatewayError> {
    Ok(serve(sources, idle_exit, is_only_for_chats).await?)
}

async fn serve(
    sources: HomeSources,
    idle_exit: bool,
    is_only_for_chats: bool,
) -> Result<ExitCode, Problem> {
    let signals = Signals::listen().map_err(Problem::Signals)?;
    let home = tokio::task::spawn_blocking(move || ProfileHome::open(sources))
        .await
        .map_err(Problem::HomeTask)??;
    let look = move |home: &ProfileHome| host::look_for_room(home, is_only_for_chats);
    let old = match with_other_gateways(&home, look).await? {
        Ok(old) => old,
        Err(declined) => return Ok(decline(&declined)),
    };
    // A gateway that cannot start must not end another one.
    let config = Config::read(home.path()).await?;
    if let Some(old) = old {
        let take_place = move |home: &ProfileHome| host::take_the_place_of(&old, home);
        if let Err(declined) = with_other_gateways(&home, take_place).await? {
            return Ok(decline(&declined));
        }
    }
    home.close(|name| config.variable(name));
    // Whoever watches this gateway starts it again when it ends, so it must stay.
    let window = config
        .idle_exit()
        .filter(|_| idle_exit && control::supervisor().is_none());
    let llm = Arc::new(LlmClient::new()?);
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .map_err(Problem::Port)?;
    let host = listener.local_addr().map_err(Problem::Port)?.to_string();

    let ownership = Ownership::claim(&home)?;
    let process = ownership.process().clone();
    let claim = move |home: &ProfileHome| HostRole::claim(home, &process);
    let role = match with_other_gateways(&home, claim).await? {
        Ok(role) => role,
        Err(declined) => {
            ownership.remove_process()?;
            return Ok(decline(&declined));
        }
    };
    ownership.announce()?;
    let gateway = Arc::new(Gateway {
        is_only_for_chats,
        identity: Arc::new(Identity {
            instance_id: random_hex().into(),
            profile_id: home.id().clone(),
            profile_name: home.name().to_owned(),
        }),
        ownership,
        home,
        host,
        tickets: Tickets::default(),
        llm,
        sessions: Mutex::default(),
        connections: TaskTracker::new(),
        turns: TaskTracker::new(),
        used: Notify::new(),
        ending: OnceLock::new(),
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
        println!("{}", declined.message);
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
                self.ownership.release("stopped", Some(error.to_string()))?;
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
        tracing::info!(home = %self.home.path().display(), host = self.host, "the gateway is ready");

        let end = async {
            let ending = tokio::select! {
                () = requests.first() => Ending::Signal,
                window = self.idle(window) => Ending::Idle(window),
            };
            tracing::info!(?ending, "the gateway stops");
            let mut stopped = pin!(self.stop(ending));
            loop {
                tokio::select! {
                    () = &mut stopped => break,
                    // A second signal can come from somebody else.
                    () = requests.next() => {}
                }
            }
        };
        tokio::select! {
            never = control.serve(&self) => never,
            () = end => {}
        }
        drop(control);
        self.leave(requests.was_unexpected())
    }

    /// Writes the last state. The log lines are those of Hermes (MIT, see test-kit/HERMES-LICENSE).
    fn leave(&self, was_unexpected: bool) -> Result<ExitCode, Problem> {
        let exit_reason = self.ending.get().and_then(Ending::exit_reason);
        if !was_unexpected {
            self.ownership.release("stopped", exit_reason)?;
            return Ok(ExitCode::SUCCESS);
        }
        tracing::info!(
            target: "gateway.run",
            "Gateway stopped by an unexpected signal — persisting gateway_state=running so container_boot \
             auto-starts on the next boot (issue #42675)"
        );
        self.ownership.release("running", exit_reason)?;
        tracing::info!(
            target: "gateway.run",
            "Exiting with code 1 (signal-initiated shutdown without restart request) so the service \
             manager can revive the gateway."
        );
        Ok(ExitCode::FAILURE)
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

    /// Adds a chat, or returns the chat that has the same name.
    fn add_session(&self, about: About) -> Arc<Session> {
        let mut sessions = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        let session = sessions
            .entry(about.id.clone())
            .or_insert_with(|| Arc::new(Session::new(about, self.stop.clone())));
        Arc::clone(session)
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

    /// Ends the turns, lets the clients see how they ended, and closes the connections.
    async fn stop(&self, ending: Ending) {
        self.ending.get_or_init(|| ending);
        self.stop.cancel();
        self.turns.close();
        self.turns.wait().await;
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
