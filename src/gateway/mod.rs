//! The gateway: the background program that the `hermes` command talks to.
//!
//! One gateway serves one home. [`run`] takes the home, opens the control socket and the WebSocket,
//! and serves chats until a signal comes or, if a client started it, until nobody uses it.

#[cfg(test)]
mod bridge;
mod config;
mod control;
mod home;
mod ids;
mod llm;
mod ownership;
mod repetition;
mod rpc;
mod server;
mod session;
mod text;
mod tickets;
mod turn;
mod usage;
mod wire;

use std::{
    collections::HashMap,
    io,
    net::Ipv4Addr,
    sync::{Arc, Mutex, OnceLock, PoisonError},
    time::{Duration, SystemTime},
};

use tokio::{
    net::TcpListener,
    signal::unix::{SignalKind, signal},
    sync::Notify,
};
use tokio_util::{sync::CancellationToken, task::TaskTracker};

pub(crate) use home::HomeSources;

use config::{Config, ConfigError};
use control::{ControlError, ControlSocket};
use home::{HomeError, ProfileHome};
use ids::{InstanceId, ProfileId, SessionId, random_hex};
use llm::LlmClient;
use ownership::{Ownership, OwnershipError};
use rpc::Refusal;
use session::{About, Session};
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

/// Serves one home. Returns when the gateway has stopped.
pub(crate) async fn run(sources: HomeSources, idle_exit: bool) -> Result<(), GatewayError> {
    Ok(serve(sources, idle_exit).await?)
}

async fn serve(sources: HomeSources, idle_exit: bool) -> Result<(), Problem> {
    let mut terminate = signal(SignalKind::terminate()).map_err(Problem::Signals)?;
    let mut interrupt = signal(SignalKind::interrupt()).map_err(Problem::Signals)?;
    let home = tokio::task::spawn_blocking(move || ProfileHome::open(sources))
        .await
        .map_err(Problem::HomeTask)??;
    let config = Config::read(home.path()).await?;
    // Whoever watches this gateway starts it again when it ends, so it must stay.
    let window = config
        .idle_exit()
        .filter(|_| idle_exit && control::supervisor().is_none());
    let llm = Arc::new(LlmClient::new()?);
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .map_err(Problem::Port)?;
    let host = listener.local_addr().map_err(Problem::Port)?.to_string();

    let gateway = Arc::new(Gateway {
        identity: Arc::new(Identity {
            instance_id: random_hex().into(),
            profile_id: home.id().clone(),
            profile_name: home.name().to_owned(),
        }),
        ownership: Ownership::claim(&home)?,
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
    let control = match ControlSocket::open(&gateway.home).await {
        Ok(control) => control,
        Err(error) => {
            gateway.ownership.release(Some(error.to_string()))?;
            return Err(error.into());
        }
    };
    let server = axum::serve(listener, server::router(Arc::clone(&gateway)))
        .with_graceful_shutdown(gateway.hang_up.clone().cancelled_owned());
    tokio::spawn(async move {
        if let Err(error) = server.await {
            tracing::error!(%error, "the network port failed");
        }
    });
    tracing::info!(home = %gateway.home.path().display(), host = gateway.host, "the gateway is ready");

    let end = async {
        let ending = tokio::select! {
            _ = terminate.recv() => Ending::Signal,
            _ = interrupt.recv() => Ending::Signal,
            window = gateway.idle(window) => Ending::Idle(window),
        };
        tracing::info!(?ending, "the gateway stops");
        gateway.stop(ending).await;
    };
    tokio::select! {
        never = control.serve(&gateway) => never,
        () = end => {}
    }
    drop(control);
    let exit_reason = gateway.ending.get().and_then(Ending::exit_reason);
    Ok(gateway.ownership.release(exit_reason)?)
}

impl Gateway {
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
