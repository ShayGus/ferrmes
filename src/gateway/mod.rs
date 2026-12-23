//! The gateway: the background program that the `hermes` command talks to.
//!
//! One gateway serves one home. [`run`] takes the home, opens the control socket and the WebSocket,
//! and serves chats until a signal comes or, if a client started it, until nobody uses it. Its exit
//! code tells a service manager, such as systemd, if it must start the gateway again.

mod access;
mod agent;
mod apps;
mod automation;
#[cfg(test)]
mod bridge;
mod busy;
mod commands;
mod config;
mod control;
mod delivery;
mod files;
mod health;
mod home;
mod ids;
mod life;
mod marker;
mod ownership;
mod profiles;
mod python;
mod rights;
mod rpc;
mod rules;
mod server;
mod session;
mod stop;
mod store;
mod text;
mod tickets;
mod verbs;
mod wire;

use std::{
    collections::HashMap,
    io,
    net::Ipv4Addr,
    path::Path,
    process::ExitCode,
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
    time::{Duration, Instant, SystemTime},
};

use rusqlite::Transaction;
use serde_json::json;
use tokio::{net::TcpListener, sync::watch};
use tokio_util::{sync::CancellationToken, task::TaskTracker};

pub(crate) use home::HomeSources;
pub(crate) use rules::log::{is_in_a_call, layer as lines_for_hermes};

use agent::{Agent, ClientId, News};
use config::{Config, ConfigError};
use control::{ControlError, ControlSocket};
use health::{GatewayState, Health, Work};
use home::{HomeError, ProfileHome};
use ids::{InstanceId, PrincipalId, ProfileId, SessionId, random_hex};
use life::Life;
use marker::Markers;
use ownership::{Ownership, OwnershipError};
use rpc::Refusal;
use session::{Host, Outbox, Session};
use stop::{Ending, Restart, Signals, forget_clean_end};
use store::{
    Store, StoreError,
    chats::{self, NewChat, StoredChat},
    queue,
};
use tickets::Tickets;

/// The version of Hermes that this gateway stands in for.
const HERMES_VERSION: &str = "1.0.8";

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
    #[error("cannot open the saved chats")]
    Store(#[from] StoreError),
}

/// Who this gateway is. It does not change while it runs.
struct Identity {
    instance_id: InstanceId,
    profile_id: ProfileId,
    profile_name: String,
    /// The user of each client that connects to this computer.
    principal_id: PrincipalId,
}

/// What all connections and chats share.
struct Gateway {
    home: ProfileHome,
    identity: Arc<Identity>,
    ownership: Ownership,
    health: Arc<Health>,
    markers: Markers,
    life: Life,
    /// The address of the WebSocket, for example `127.0.0.1:50123`.
    host: String,
    tickets: Tickets,
    /// The chats that a client or a waiting message used since the start. The others are in the database.
    sessions: Mutex<HashMap<SessionId, Arc<Session>>>,
    /// Whoever adds a chat to `sessions` holds this from the look into the database on. So the first one that
    /// makes a chat decides its settings.
    arrivals: tokio::sync::Mutex<()>,
    /// The way to each client that is connected.
    clients: Mutex<HashMap<ClientId, Outbox>>,
    /// The connections that are open, and the turns that run.
    connections: TaskTracker,
    turns: TaskTracker,
    /// When the last client came or left.
    last_use: Mutex<Instant>,
    /// Whoever adds work or closes the gateway holds this, so that no message comes in between.
    door: Mutex<()>,
    /// The restart that waits for the end of the work.
    restart: watch::Sender<Option<Restart>>,
    ending: OnceLock<Ending>,
    host_of_chats: Host,
    /// Ends the connections, after the turns.
    hang_up: CancellationToken,
}

impl Gateway {
    /// Claims the home and opens its chats. `host` is where the gateway listens.
    async fn new(home: ProfileHome, host: String) -> Result<Arc<Self>, Problem> {
        let ownership = Ownership::claim(&home)?;
        let instance_id = random_hex().into();
        let store = Store::open(home.path(), &instance_id).await?;
        let process = ownership.process().clone();
        let health = Arc::new(Health::new(&home, process.clone()));
        let agent = Agent::new(agent::Home {
            path: home.path().to_owned(),
            profile: home.id().clone(),
            instance: instance_id.clone(),
            epoch: store.epoch(),
        });
        let gateway = Arc::new(Self {
            identity: Arc::new(Identity {
                instance_id,
                profile_id: home.id().clone(),
                profile_name: home.name().to_owned(),
                principal_id: format!("uid:{}", rustix::process::getuid().as_raw()).into(),
            }),
            ownership,
            life: Life::new(home.path(), process.clone()),
            markers: Markers::new(&home, process),
            home,
            host,
            tickets: Tickets::default(),
            sessions: Mutex::default(),
            arrivals: tokio::sync::Mutex::default(),
            clients: Mutex::default(),
            connections: TaskTracker::new(),
            turns: TaskTracker::new(),
            last_use: Mutex::new(Instant::now()),
            door: Mutex::default(),
            restart: watch::Sender::new(None),
            ending: OnceLock::new(),
            host_of_chats: Host {
                store: Arc::new(store),
                agent: Arc::new(agent),
                health: Arc::clone(&health),
                closing: CancellationToken::new(),
                runs_dry: Arc::default(),
            },
            health,
            hang_up: CancellationToken::new(),
        });
        let listener = Arc::downgrade(&gateway);
        gateway.agent().listen(move |news| {
            if let Some(gateway) = listener.upgrade() {
                gateway.hear(news);
            }
        });
        Ok(gateway)
    }
}

/// Serves one home. Returns when the gateway has stopped.
pub(crate) async fn run(sources: HomeSources, idle_exit: bool) -> Result<ExitCode, GatewayError> {
    match serve(sources, idle_exit).await {
        // The home is served. A service manager that sees an error would start this program again and again.
        Err(Problem::Ownership(error @ OwnershipError::AlreadyRunning(_))) => {
            eprintln!("ferrmes: {error}");
            Ok(ExitCode::SUCCESS)
        }
        served => Ok(served?),
    }
}

async fn serve(sources: HomeSources, idle_exit: bool) -> Result<ExitCode, Problem> {
    let started_at = unix_seconds();
    let signals = Signals::listen().map_err(Problem::Signals)?;
    let home = tokio::task::spawn_blocking(move || ProfileHome::open(sources))
        .await
        .map_err(Problem::HomeTask)??;
    let config = Config::read(home.path()).await?;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .map_err(Problem::Port)?;
    let host = listener.local_addr().map_err(Problem::Port)?.to_string();
    let gateway = Gateway::new(home, host).await?;
    gateway.life.begin();
    // A crash after this line is then no clean end.
    forget_clean_end(gateway.home.path());
    let helpers = CancellationToken::new();
    let writer = Arc::clone(&gateway.health).keep_written();
    tokio::spawn(helpers.clone().run_until_cancelled_owned(writer));
    let served = serve_home(&gateway, listener, signals, &config, idle_exit, started_at).await;
    helpers.cancel();
    if let Err(problem) = &served {
        let reason = crate::with_causes(problem);
        gateway
            .health
            .finish(|status| {
                status.gateway_state = GatewayState::StartupFailed;
                status.exit_reason = Some(reason);
            })
            .await;
        gateway.life.end(1);
    }
    gateway.ownership.release()?;
    served
}

/// Opens the sockets of the home, and serves chats until the gateway has a reason to stop.
async fn serve_home(
    gateway: &Arc<Gateway>,
    listener: TcpListener,
    signals: Signals,
    config: &Config,
    idle_exit: bool,
    started_at: f64,
) -> Result<ExitCode, Problem> {
    let control = ControlSocket::open(&gateway.home).await?;
    let server = axum::serve(listener, server::router(Arc::clone(gateway)))
        .with_graceful_shutdown(gateway.hang_up.clone().cancelled_owned());
    tokio::spawn(async move {
        if let Err(error) = server.await {
            tracing::error!(%error, "the network port failed");
        }
    });
    gateway
        .health
        .update(|status| status.gateway_state = GatewayState::Running);
    tracing::info!(home = %gateway.home.path().display(), host = gateway.host, "the gateway is ready");
    gateway.resume_work().await;

    let end = async {
        // Whoever watches this gateway starts it again when it ends, so it must stay.
        let can_be_idle = idle_exit && verbs::supervisor().is_none();
        let ending = gateway.reason_to_stop(signals, config, can_be_idle).await;
        tracing::info!(?ending, "the gateway stops");
        gateway.stop(ending, config.drain_time()).await
    };
    let exit_code = tokio::select! {
        never = control.serve(gateway) => never,
        never = health::beat(gateway.home.path().to_owned(), started_at) => never,
        exit_code = end => exit_code,
    };
    Ok(exit_code)
}

impl Gateway {
    fn origin(&self) -> String {
        format!("http://{}", self.host)
    }

    fn store(&self) -> &Arc<Store> {
        &self.host_of_chats.store
    }

    fn clients(&self) -> MutexGuard<'_, HashMap<ClientId, Outbox>> {
        self.clients.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn agent(&self) -> &Arc<Agent> {
        &self.host_of_chats.agent
    }

    /// Takes what the agent says. The agent waits for the end of this call, so it does nothing that takes long.
    fn hear(self: &Arc<Self>, news: News) {
        match news {
            News::Event(chat, event) => {
                if let Some(session) = self.known_session(&chat) {
                    session.hear(&event);
                }
            }
            News::Asks(chat, asks) => {
                if let Some(session) = self.known_session(&chat) {
                    session.keep_asks(asks);
                }
            }
            News::Frame(client, frame) => {
                if let Some(outbox) = self.clients().get(&client) {
                    outbox.send(frame.get().into());
                }
            }
            News::New(number, chat, kind) => {
                let gateway = Arc::clone(self);
                tokio::spawn(async move { gateway.save_chat(number, *chat, kind).await });
            }
            News::Queue(chat, is_held) => {
                if let Some(session) = self.known_session(&chat) {
                    session.hold(is_held);
                    tokio::spawn(async move { session.reload().await });
                }
            }
            News::Work(chat) => {
                let gateway = Arc::clone(self);
                let _door = self.hold_door();
                if !self.is_closing() {
                    self.turns
                        .spawn(async move { gateway.work_on(&chat).await });
                }
            }
            News::Gone(chat) => {
                let mut sessions = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
                sessions.remove(&chat);
            }
            // The clients connect again, as after a crash of the whole gateway of Hermes. Then they learn
            // which turn is lost.
            News::Broke => self.clients().values().for_each(Outbox::hang_up),
        }
    }

    async fn save_chat(&self, number: u64, chat: NewChat, kind: Option<String>) {
        let profile = self.identity.profile_name.clone();
        let job =
            move |change: &Transaction<'_>| chats::create(change, &chat, kind.as_deref(), &profile);
        let answer = match self.store().write(job).await {
            Ok(is_new) => json!({"created": is_new}),
            Err(refusal) => refusal.for_the_agent(),
        };
        self.agent().saved(number, &answer);
    }

    /// Runs the waiting messages of a chat. The agent can have added one.
    async fn work_on(&self, chat: &SessionId) {
        match self.session(chat).await {
            Ok(session) => {
                session.reload().await;
                session.work().await;
            }
            Err(refusal) => {
                let error = crate::with_causes(&refusal);
                tracing::error!(%chat, error, "a chat with waiting messages cannot be read");
            }
        }
    }

    fn known_session(&self, id: &SessionId) -> Option<Arc<Session>> {
        let sessions = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        sessions.get(id).cloned()
    }

    /// Finds a chat, also by its short name, and loads it from the database if no one used it until now.
    async fn session(&self, name: &SessionId) -> Result<Arc<Session>, Refusal> {
        if let Some(session) = self.known_session(name) {
            return Ok(session);
        }
        let _arrivals = self.arrivals.lock().await;
        let name = name.clone();
        let chat = self
            .store()
            .read(move |base| match chats::full_name(base, &name)? {
                Some(id) => chats::load(base, &id),
                None => Ok(None),
            })
            .await?;
        let chat = chat.ok_or(Refusal::NotFound)?;
        match self.known_session(&chat.id) {
            Some(session) => Ok(session),
            None => Ok(self.add_session(chat)),
        }
    }

    /// Goes on with the messages that waited when the last gateway stopped.
    async fn resume_work(self: &Arc<Self>) {
        let waiting = match self.store().read(|base| queue::chats_with_work(base)).await {
            Ok(waiting) => waiting,
            Err(error) => {
                let error = crate::with_causes(&error);
                tracing::error!(error, "the waiting messages cannot be read");
                return;
            }
        };
        for chat in waiting {
            let gateway = Arc::clone(self);
            let _door = self.hold_door();
            self.turns
                .spawn(async move { gateway.work_on(&chat).await });
        }
    }

    fn sessions(&self) -> Vec<Arc<Session>> {
        let sessions = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        sessions.values().cloned().collect()
    }

    /// Adds a chat from the database. The caller holds `arrivals`.
    fn add_session(&self, chat: StoredChat) -> Arc<Session> {
        let id = chat.id.clone();
        let gateway = Arc::clone(&self.identity);
        let session = Arc::new(Session::new(chat, gateway, self.host_of_chats.clone()));
        let mut sessions = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        sessions.insert(id, Arc::clone(&session));
        session
    }

    /// Holds the door. Nobody can add work until the caller drops the value.
    fn hold_door(&self) -> MutexGuard<'_, ()> {
        self.door.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes no more work from now on. The caller holds the door.
    fn close(&self, _door: &MutexGuard<'_, ()>) {
        self.host_of_chats.closing.cancel();
    }

    /// Closes the gateway if `is_idle` still holds. No work can come between the two.
    fn close_if(&self, is_idle: impl FnOnce() -> bool) -> bool {
        let door = self.hold_door();
        let is_idle = is_idle();
        if is_idle {
            self.close(&door);
        }
        is_idle
    }

    fn is_closing(&self) -> bool {
        self.host_of_chats.closing.is_cancelled()
    }

    /// A client came or left. The time without work begins again.
    fn note_use(&self) {
        *self.last_use.lock().unwrap_or_else(PoisonError::into_inner) = Instant::now();
    }

    fn is_used(&self, window: Duration) -> bool {
        let last_use = *self.last_use.lock().unwrap_or_else(PoisonError::into_inner);
        !self.connections.is_empty()
            || !self.turns.is_empty()
            || self.tickets.any_open()
            || last_use.elapsed() < window
    }

    /// The turns that run.
    fn work(&self) -> Vec<Work> {
        let sessions = self.sessions();
        sessions
            .iter()
            .filter_map(|session| session.running_work())
            .collect()
    }
}

/// Whether the system can open a socket with this path. The limit is the one of Hermes.
fn socket_path_fits(path: &Path) -> bool {
    const LONGEST_SOCKET_PATH: usize = 100;
    path.as_os_str().len() <= LONGEST_SOCKET_PATH
}

fn unix_seconds() -> f64 {
    SystemTime::UNIX_EPOCH
        .elapsed()
        .map_or(0.0, |since_1970| since_1970.as_secs_f64())
}
