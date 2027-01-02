//! The gateway: the background program that the `hermes` command talks to.
//!
//! One gateway serves one home. [`run`] takes the home, opens the control socket and the WebSocket,
//! and serves chats until a signal comes or, if a client started it, until nobody uses it.

mod active_sessions;
mod agent;
mod api_server;
mod auxiliary;
#[cfg(test)]
mod bridge;
mod catalog;
mod chat_apps;
mod command;
mod config;
mod control;
mod dialect;
mod disk;
mod failure_reasons;
mod home;
mod host;
mod ids;
mod last_models;
mod limits;
mod live_settings;
mod llm;
mod loop_guard;
pub mod media_extract;
mod message_times;
mod network;
#[cfg(test)]
mod outages;
mod outbox;
mod ownership;
mod plugin_hooks;
mod plugins;
mod privacy;
mod profiles;
mod python_gate;
mod rate_limits;
mod reasoning;
mod recovery;
mod repetition;
mod rpc;
mod saved;
mod server;
mod servers;
mod service;
mod session;
mod settings_reads;
mod stopping;
mod storage;
pub mod stream_consumer;
mod takeover;
mod text;
mod thoughts;
mod tickets;
mod titles;
mod tool_calls;
mod turn;
mod usage;
mod windows;
mod wire;

use std::{
    collections::{HashMap, HashSet},
    env, io,
    net::Ipv4Addr,
    path::{Path, PathBuf},
    pin::pin,
    sync::{Arc, Mutex, OnceLock, PoisonError},
    time::{Duration, Instant, SystemTime},
};

use ferrmes_approval::reconcile_prompts_at_boot;
use ferrmes_storage::{LocalChat, LostTurn, Reader, Store, StoreOptions};
use ferrmes_types::{Session as SavedSession, Source, Timestamp};
use serde_json::Value;
use tokio::{
    net::TcpListener,
    signal::unix::{Signal, SignalKind, signal},
    sync::{Notify, SetOnce, mpsc::UnboundedReceiver, oneshot},
    task::JoinHandle,
};
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use tracing::level_filters::LevelFilter;

use crate::logging::Log;

pub(crate) use agent::{hides_keys_at_boot, prompt_size};
pub(crate) use chat_apps::{PairingError, PairingStore};
pub(crate) use command::{CommandHome, start_log};
pub(crate) use home::{HomeSources, root_of};
pub(crate) use host::Manner;
pub(crate) use host::describe_gateway;
pub(crate) use ownership::replace_lifecycle_file;
pub use plugins::end_gateway;
pub(crate) use plugins::program_folder;
pub(crate) use profiles::Profiles;

use active_sessions::ActiveSessions;
use agent::{Agent, ChatAgent, Start};
use catalog::Catalog;
use chat_apps::Bots;
use config::{Config, ConfigError, Environment};
use control::{ControlError, ControlSocket};
use home::{HomeError, ProfileHome};
use host::{Declined, Host, HostRole};
use ids::{Epoch, Generation, InstanceId, ProfileId, Revision, SessionId, random_hex};
use llm::LlmClient;
use loop_guard::LoopGuard;
use ownership::{Ownership, OwnershipError, RuntimeStatus, SessionStore};
use plugins::{Plugins, Prepared, PythonEnd, PythonError, Search, Variables};
use rpc::Refusal;
use session::{About, Halt, Part, Request, Session, Shared};
use settings_reads::{Moment, SettingsReads};
use stopping::{Asked, Signals, StopRequests};
use storage::{Storage, StorageError};
use tickets::Tickets;

use ferrmes_channels::HERMES_VERSION;
use ferrmes_plugins::LoopLimits;
/// The exit code that asks a supervisor to start the gateway again.
pub(crate) const RESTART_ME: u8 = 75;
/// How long the connections have to send their last events when the gateway stops.
const TIME_TO_SAY_GOODBYE: Duration = Duration::from_secs(5);
/// How long the gateway waits for a disk that does not answer when it stops, as in Hermes.
const TIME_TO_WRITE: Duration = Duration::from_secs(2);
/// How often a gateway that waits for a restart looks if it can end, and the shortest time between two warnings.
const A_MOMENT: Duration = Duration::from_millis(100);
const STATUS_TIME: Duration = Duration::from_secs(30);
/// How often the state file gets a new time. `hermes gateway status` warns when it is two minutes old.
const HEARTBEAT: Duration = Duration::from_secs(60);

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
#[derive(Debug)]
pub struct GatewayError {
    problem: Problem,
    home: Option<PathBuf>,
}

impl std::fmt::Display for GatewayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.problem.fmt(f)
    }
}

impl std::error::Error for GatewayError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.problem.source()
    }
}

#[derive(Debug, thiserror::Error)]
enum Problem {
    #[error(transparent)]
    Home(#[from] HomeError),
    #[error("cannot finish checking the ferrmes home")]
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
    Log { folder: PathBuf, source: io::Error },
    #[error("{} did not open", path.display())]
    Storage { path: PathBuf, source: StorageError },
    #[error(transparent)]
    Python(#[from] PythonError),
    #[error("cannot open a network port on this computer")]
    Port(#[source] io::Error),
    #[error("cannot listen for the signals that stop a program")]
    Signals(#[source] io::Error),
    #[error("cannot prepare the connection to model servers")]
    Llm(#[from] reqwest::Error),
    #[error("cannot prepare the tools")]
    Tools(#[source] ferrmes_tools::RegistryError),
    #[error("{0}")]
    Recovery(String),
}

impl GatewayError {
    /// Use the CLI's one-line full-disk diagnostic for an unhandled operating system write refusal.
    #[must_use]
    pub fn command_disk_notice(&self) -> Option<String> {
        use ferrmes_storage::disk_space::{disk_notice, no_space_error};
        let (folder, error) = match &self.problem {
            Problem::Home(HomeError::Unusable { path, source })
            | Problem::Config(ConfigError::Read { path, source })
            | Problem::Ownership(OwnershipError::Write { path, source })
            | Problem::Control(ControlError { path, source }) => (path.parent(), source),
            Problem::Log { folder, source } => (Some(folder.as_path()), source),
            _ => return None,
        };
        if !no_space_error(error) {
            return None;
        }
        let home = self.home.as_deref()?;
        Some(disk_notice(
            home,
            "This command could not finish.",
            folder.filter(|path| !path.as_os_str().is_empty()),
        ))
    }
}

/// Who this gateway is. It does not change while it runs.
struct Identity {
    instance_id: InstanceId,
    epoch: Epoch,
    profile_id: ProfileId,
    profile_name: String,
    /// The name of the person for the chats: `uid:` and the number of the user.
    user: String,
    home: PathBuf,
    /// The path of the home for a person, with `~` for the folder of the person.
    shown_home: String,
}

impl Identity {
    fn new(home: &ProfileHome, instance_id: InstanceId, epoch: Epoch) -> Self {
        Self {
            instance_id,
            epoch,
            profile_id: home.id().clone(),
            profile_name: home.name().to_owned(),
            user: format!("uid:{}", rustix::process::getuid().as_raw()),
            home: home.path().to_owned(),
            shown_home: shown_path(home.path()),
        }
    }
}

/// Why the gateway stops.
#[derive(Debug)]
enum Ending {
    /// Ctrl-C, or another program such as `hermes gateway stop`.
    Signal,
    /// Another gateway takes the place of this one.
    Takeover,
    /// A restart was requested and no turn still holds it up.
    Restart,
    /// Nobody used the gateway for this time.
    Idle(Duration),
    /// Code in Python ended the program: a hook, or a plugin that raised `SystemExit` or `KeyboardInterrupt` at a reload.
    /// The code of the exit is not in the state file, as in Hermes.
    Python,
    /// The bot of a chat app cannot run, and a second gateway has it.
    Bot(BotEnd),
}

/// Why a chat app ends the gateway.
#[derive(Clone, Debug)]
struct BotEnd {
    reason: String,
    /// The last state in `gateway_state.json`.
    state: &'static str,
    exit_code: u8,
}

impl Ending {
    /// The `hermes` command starts a new gateway when it sees `idle_exit`.
    fn drain_reason(&self) -> Option<&'static str> {
        match self {
            Self::Signal | Self::Takeover | Self::Restart | Self::Python | Self::Bot(_) => None,
            Self::Idle(_) => Some("idle_exit"),
        }
    }

    /// Set only when the chat app is what ended the gateway, and not when it failed during another end.
    fn bot_end(&self) -> Option<&BotEnd> {
        match self {
            Self::Bot(end) => Some(end),
            Self::Signal | Self::Takeover | Self::Restart | Self::Python | Self::Idle(_) => None,
        }
    }

    /// The text for `gateway_state.json`, as in Hermes.
    fn exit_reason(&self) -> Option<String> {
        match self {
            Self::Signal | Self::Takeover | Self::Restart | Self::Python => None,
            Self::Bot(end) => Some(end.reason.clone()),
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
    /// A program that waits for its answer gets this longer time (`cron_drain_timeout` in Hermes). Zero: it does not.
    programs: Duration,
    /// Delay before the first warning about turns holding up a restart.
    restart_warning: Duration,
    /// A restart does not wait for a turn that heard nothing for so long.
    longest_silence: Option<Duration>,
}

impl Patience {
    fn of(config: &Config) -> Self {
        Self {
            drain: config.drain_time(),
            programs: config.drain_time_of_programs(),
            restart_warning: config.restart_warning_time(),
            longest_silence: config.longest_silence(),
        }
    }

    /// How long a stop that began `elapsed` ago waits for the requests of programs. The program that watches over a stop
    /// ends it after a minute, and the rest of the stop needs some of that (`resolve_cron_drain_budget`).
    fn wait_for_programs(&self, elapsed: Duration) -> Duration {
        const WATCH: Duration = Duration::from_mins(1);
        const REST_OF_THE_STOP: Duration = Duration::from_secs(10);
        if self.programs.is_zero() {
            return self.drain;
        }
        let most = self.drain.saturating_add(WATCH);
        let most = most
            .saturating_sub(elapsed)
            .saturating_sub(REST_OF_THE_STOP);
        self.drain.max(self.programs.min(most))
    }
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
    catalog: Arc<Catalog>,
    agent: Arc<Agent>,
    storage: Arc<Storage>,
    sessions: Mutex<HashMap<SessionId, Arc<Session>>>,
    /// When the first chat of this computer came.
    local_since: OnceLock<Instant>,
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
    runtime_ready: SetOnce<()>,
    reads: Arc<SettingsReads>,
    patience: Patience,
    /// The gateway takes no more work, and waits for its turns.
    drain: CancellationToken,
    halt: Arc<Halt>,
    /// Ends the connections, after the turns.
    hang_up: CancellationToken,
    /// `None`: the loop of the hooks has no watchdog while the gateway runs.
    loop_limits: Option<LoopLimits>,
    /// The turns of all chats, also in other programs.
    active: Arc<ActiveSessions>,
    bots: Bots,
    bot_end: SetOnce<BotEnd>,
    api: api_server::ApiTurns,
    last_models: last_models::LastModels,
}

/// Serves one home, and begins the log of the process. Returns the exit code when the gateway has stopped.
pub(crate) async fn run(
    sources: HomeSources,
    level_of_stderr: LevelFilter,
    idle_exit: bool,
    manner: Manner,
) -> Result<u8, GatewayError> {
    let home = sources.gateway_path();
    serve(sources, level_of_stderr, idle_exit, manner)
        .await
        .map_err(|problem| GatewayError { problem, home })
}

/// The settings, and the mistake if the file has one. When the file has a mistake, the gateway
/// takes stop/silence times, idle exit, startup watchdog, log settings, and database from the newest
/// good copy (or an empty user layer when none exists) with the administrator overlay on top, while
/// keeping loop watchdog and `gateway.standalone` at defaults (as Hermes v1.0.8 does).
async fn read_config(
    home: &Path,
    fallback: Option<&ferrmes_yaml::Yaml>,
) -> (Config, Option<ConfigError>) {
    match Config::read_before_log(home).await {
        Ok(config) => (config, None),
        Err(mistake) => {
            let base = fallback.cloned().unwrap_or(ferrmes_yaml::Yaml::Null);
            let config = Config::from_fallback(home, base)
                .await
                .unwrap_or_else(|_| Config::without_files());
            (config, Some(mistake))
        }
    }
}

/// Startup config read before logging begins: uses `read_root` (`load_user_config_effective`)
/// so a non-mapping YAML such as a list reads as empty and takes no backup copy, while keeping
/// plugin reader state warm via `read_before_the_log`.
async fn read_startup_config(home: &Path) -> (Config, Option<ConfigError>) {
    let fallback = plugins::live_settings().read_root(home);
    plugins::live_settings().read_before_the_log(home);
    read_config(home, fallback.as_deref()).await
}

async fn serve(
    sources: HomeSources,
    level_of_stderr: LevelFilter,
    idle_exit: bool,
    manner: Manner,
) -> Result<u8, Problem> {
    let names = (sources.gateway_path(), sources.named_home());
    let home = tokio::task::spawn_blocking(move || ProfileHome::open(sources))
        .await
        .map_err(Problem::HomeTask)??;
    let (config, mistake) = read_startup_config(home.path()).await;
    let is_managed = privacy::is_managed(home.path(), |name| env::var(name).ok());
    let mut log = Log::start(home.path(), is_managed, config.log(), level_of_stderr);
    let env = Arc::new(config::read_env(home.path()).await?);
    let level = log.level_for_python();
    let (search, from_python, mut interrupts) =
        prepare_plugins_and_interrupts(names, &home, &env, level, is_managed).await?;
    let supervisor = control::supervisor(|name| env.get(name));
    // Whoever watches this gateway starts it again when it ends, so it must stay.
    let can_end = idle_exit && supervisor.is_none();
    let window = config.idle_exit().filter(|_| can_end);
    let reads = Arc::new(SettingsReads {
        home: home.path().to_owned(),
        env: Arc::clone(&env),
        is_only_for_chats: manner.is_only_for_chats,
        has_idle_exit: idle_exit,
        window,
    });
    if let Some(exit_code) = end_without_hooks(from_python.hooks_path, &reads).await {
        return Ok(exit_code);
    }
    let host = Host::new(&home, config.is_standalone(), |name| env.get(name));
    if let Some(exit_code) = make_room(host.clone(), &home, manner, &mut interrupts).await? {
        return Ok(exit_code);
    }
    home.close(|name| env.get(name));
    let plugins = match search.end(&mut interrupts).await? {
        Ok(plugins) => plugins,
        Err(end) => return Ok(end_by_python(end).await),
    };
    // Not before the plugins: one of them can take all the time that it wants, and until then SIGTERM has to end the
    // process.
    let signals = Signals::listen(interrupts, from_python.signals).map_err(Problem::Signals)?;
    reads.at(Moment::Variables).await;
    reads.at(Moment::Log).await;
    let llm = Arc::new(LlmClient::new()?);
    let (listener, address) = listen().await.map_err(Problem::Port)?;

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
    config.configure_watchdog(home.path(), &env);
    // Hermes reads the settings of the chat apps before it opens this log, so its warnings about them are not in it.
    let bots = open_bots(&home, manner).await?;
    open_gateway_log(&home, &ownership, &mut log)?;
    plugins::live_settings().reset_expanded_cache(home.path());
    ferrmes_settings::reset_managed_warning();
    mistake.inspect(|mistake| warn_of_mistake(&home, mistake));
    announce_idle_exit(idle_exit, supervisor, window);
    reads.at(Moment::Runtime).await;
    let storage = open_storage(&home, &config, &ownership).await?;
    let (instance_id, epoch) = begin_epoch(&storage, &home, &env, &ownership).await?;
    let gateway = Arc::new(Gateway {
        is_only_for_chats: manner.is_only_for_chats,
        supervisor,
        identity: Arc::new(Identity::new(&home, instance_id, epoch)),
        ownership,
        catalog: Arc::new(Catalog::new(home.path(), Arc::clone(&llm))),
        active: Arc::new(ActiveSessions::new(home.path(), config.most_sessions())),
        agent: start_agent(&home, log.redactor())?,
        home,
        host: address,
        tickets: Tickets::default(),
        llm,
        storage: Arc::new(storage),
        sessions: Mutex::default(),
        local_since: OnceLock::new(),
        creates: tokio::sync::Mutex::default(),
        connections: TaskTracker::new(),
        turns: TaskTracker::new(),
        turns_changed: Arc::default(),
        used: Notify::new(),
        refused: Mutex::default(),
        ending: OnceLock::new(),
        runtime_ready: SetOnce::new(),
        reads,
        patience: Patience::of(&config),
        drain: CancellationToken::new(),
        halt: Arc::default(),
        hang_up: CancellationToken::new(),
        loop_limits: config.loop_limits(),
        bots,
        bot_end: SetOnce::new(),
        api: api_server::ApiTurns::default(),
        last_models: last_models::LastModels::default(),
    });
    let requests = StopRequests::new(signals, &gateway.home, gateway.ownership.process());
    gateway
        .run(listener, role, requests, window, plugins, from_python.ends)
        .await
}

fn start_agent(
    home: &ProfileHome,
    redactor: Arc<ferrmes_redact::Redactor>,
) -> Result<Arc<Agent>, Problem> {
    let agent = Agent::with_redactor(home.path(), redactor).map_err(Problem::Tools)?;
    agent.warm_up();
    Ok(Arc::new(agent))
}

async fn open_bots(home: &ProfileHome, manner: Manner) -> Result<Bots, Problem> {
    let home = home.path().to_owned();
    tokio::task::spawn_blocking(move || Bots::open(&home, manner))
        .await
        .map_err(Problem::HomeTask)
}

/// The exit code when nobody can use the folder of the hooks.
async fn end_without_hooks(
    checked: Option<oneshot::Receiver<Result<(), ferrmes_plugins::PluginError>>>,
    reads: &Arc<SettingsReads>,
) -> Option<u8> {
    let error = checked?.await.ok()?.err()?;
    reads.at(Moment::Variables).await;
    host::banner();
    Some(end_by_python(PythonEnd::Failure(error)).await)
}

async fn listen() -> io::Result<(TcpListener, String)> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let address = listener.local_addr()?.to_string();
    Ok((listener, address))
}

fn open_gateway_log(
    home: &ProfileHome,
    ownership: &Ownership,
    log: &mut Log,
) -> Result<(), Problem> {
    log.add_gateway().map_err(|source| {
        ownership.remove_process();
        Problem::Log {
            folder: home.path().join("logs"),
            source,
        }
    })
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

fn announce_idle_exit(idle_exit: bool, supervisor: Option<&str>, window: Option<Duration>) {
    if !idle_exit {
        return;
    }
    let ends = match (supervisor, window) {
        (Some(supervisor), _) => format!(" idle exit not armed: supervised by {supervisor}"),
        (None, None) => " idle exit disabled (gateway.unmanaged_idle_exit_seconds=0)".to_owned(),
        (None, Some(window)) => format!(
            ": exits after {:.0}s with no clients, adapters, cron/kanban work or admissions \
             (gateway.unmanaged_idle_exit_seconds)",
            window.as_secs_f64()
        ),
    };
    tracing::info!(target: "gateway.run", "Auto-started gateway{ends}");
}

/// Opens `state.db`, which has the chats. As in Hermes, a gateway without it does not start. The texts are from Hermes
/// (MIT, see test-kit/HERMES-LICENSE).
async fn open_storage(
    home: &ProfileHome,
    config: &Config,
    ownership: &Ownership,
) -> Result<Storage, Problem> {
    let path = home.path().join("state.db");
    let options = StoreOptions {
        profile: Some(home.name().to_owned()),
        home: Some(home.path().to_owned()),
        database: config.database(home.path()),
        opened_by: Some("open_storage"),
    };
    let storage = Storage::open(path.clone(), options).await.map_err(|source| {
        tracing::warn!(
            target: "gateway.run",
            "SQLite session store not available: {}",
            source.log_message()
        );
        host::say(&format!(
            "[gateway] Warning: SQLite session store unavailable, falling back to JSONL: {source}"
        ));
        ownership.announce_the_session_store(SessionStore::Unavailable);
        ownership.remove_process();
        Problem::Storage { path, source }
    })?;
    ownership.announce_the_session_store(SessionStore::Ok);
    Ok(storage)
}

/// Counts this start in the file. The questions of an earlier run are void from now on.
///
/// Hermes: `register_runtime_authority` and `restore_session_prompts`.
async fn begin_epoch(
    storage: &Storage,
    home: &ProfileHome,
    env: &Environment,
    ownership: &Ownership,
) -> Result<(InstanceId, Epoch), Problem> {
    let id = random_hex();
    let instance_id = InstanceId::from(id.clone());
    let epoch = storage.write(move |store| store.begin_epoch(&id)).await;
    let epoch = epoch.map_err(|source| Problem::Storage {
        path: home.path().join("state.db"),
        source,
    })?;
    let voids = async {
        let records = storage.read(Reader::all_prompts).await?;
        let now = Timestamp::now().as_secs_f64();
        for (chat, saved) in records {
            if let Some(record) = reconcile_prompts_at_boot(&saved, epoch, now) {
                storage
                    .write(move |store| store.save_prompts(&chat, &record))
                    .await?;
            }
        }
        Ok::<_, StorageError>(())
    };
    voids
        .await
        .unwrap_or_else(|problem| session::warn_unsaved(&problem));
    session::look_at_lost_turns(storage, &home.id().to_string(), epoch).await;
    if let Err(problem) = chat_apps::startup_recovery(storage, home.path(), env).await {
        ownership.remove_process();
        return Err(Problem::Recovery(problem));
    }
    Ok((instance_id, epoch.into()))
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

/// Looks at the other gateways of the user, and ends them if this one takes their place. Returns an exit code when this
/// one does not start.
async fn make_room(
    host: Host,
    home: &ProfileHome,
    manner: Manner,
    interrupts: &mut Signal,
) -> Result<Option<u8>, Problem> {
    let room = tokio::select! {
        _ = interrupts.recv() => return Ok(Some(end_as_after_an_interrupt())),
        room = with_other_gateways(home, move |home| host.make_room(home, manner)) => room?,
    };
    Ok(room.err().map(|declined| decline(&declined)))
}

/// Tells the person that the gateway ended, as Hermes does after a `KeyboardInterrupt`. Returns the exit code.
fn end_as_after_an_interrupt() -> u8 {
    host::say("\nGateway stopped.");
    0
}

/// The exit code of a gateway that no code in Python ended. A service manager starts it again after each code but 0.
fn exit_code(wants_restart: bool, was_unexpected: bool) -> u8 {
    if wants_restart {
        return RESTART_ME;
    }
    if !was_unexpected {
        return 0;
    }
    tracing::info!(
        target: "gateway.run",
        "Exiting with code 1 (signal-initiated shutdown without restart request) so the service \
         manager can revive the gateway."
    );
    1
}

/// Tells the person how code in Python ended the gateway, as Python does. Returns the exit code.
async fn end_by_python(end: PythonEnd) -> u8 {
    match end {
        PythonEnd::Exit(exit) if exit.is_interrupt => end_as_after_an_interrupt(),
        PythonEnd::Exit(exit) => exit.code,
        PythonEnd::Failure(error) => {
            let print = move || plugins::print_error(&error);
            if let Err(error) = tokio::task::spawn_blocking(print).await {
                tracing::error!(target: "gateway.run", "Printing the error of a plugin or a hook failed: {error}");
            }
            1
        }
    }
}

/// Tells the person why no gateway starts. Hermes writes it to stdout.
fn decline(declined: &Declined) -> u8 {
    if !declined.message.is_empty() {
        host::say(&declined.message);
    }
    declined.exit_code
}

/// Starts Python and waits for package recovery before Tokio installs its SIGINT handler, so Ctrl-C during
/// lost-package repair stops the process at once as in Hermes.
async fn prepare_plugins_and_interrupts(
    (shown_home, named_home): (Option<PathBuf>, Option<PathBuf>),
    home: &ProfileHome,
    env: &Environment,
    log_level: u8,
    is_managed: bool,
) -> Result<(Search, plugins::FromPython, Signal), Problem> {
    let check_hooks_path = !is_managed && home.path().join("hooks").is_file();
    let started = Search::begin(
        shown_home.unwrap_or_else(|| home.path().to_owned()),
        named_home,
        Variables {
            built_in: env.get("HERMES_BUNDLED_PLUGINS").map(Into::into),
            safe_mode: env.get("HERMES_SAFE_MODE"),
        },
        log_level,
        check_hooks_path,
    )?;
    let allow_discovery = match started.prepared.await.unwrap_or(Err(PythonError::Ended))? {
        Prepared::Ready(allow) => allow,
        Prepared::Interrupted(re_raise) => {
            crate::logging::close();
            re_raise.send(()).ok();
            match std::future::pending::<std::convert::Infallible>().await {}
        }
    };
    let interrupts = signal(SignalKind::interrupt()).map_err(Problem::Signals)?;
    allow_discovery.send(()).ok();
    Ok((started.search, started.from_python, interrupts))
}

impl Gateway {
    /// Serves the home until the gateway has to stop. Returns the exit code.
    async fn run(
        self: Arc<Self>,
        listener: TcpListener,
        mut role: Option<HostRole>,
        mut requests: StopRequests,
        window: Option<Duration>,
        plugins: Arc<Plugins>,
        mut python_ends: UnboundedReceiver<PythonEnd>,
    ) -> Result<u8, Problem> {
        let mut control = match ControlSocket::open(&self.home).await {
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
        session::finish_old_closes(&self.storage).await;
        let server = server::start(Arc::clone(&self), Arc::clone(&plugins), listener);
        crate::startup_watchdog::disarm();
        let (ready, is_ready) = oneshot::channel();
        let state = tokio::spawn(Arc::clone(&self).keep_the_state(ready));
        tokio::spawn(Arc::clone(&self).keep_house());
        self.reads.at(Moment::Listening).await;
        self.say_that_it_starts();
        let hook_events = TaskTracker::new();
        let loop_guard = LoopGuard::new(&self);
        self.start_the_hooks_and_the_bots(&plugins, &hook_events, &loop_guard, is_ready);

        let mut python_end = None;
        let end = async {
            let ending = tokio::select! {
                ending = self.asked_to_end(&mut requests) => ending,
                window = self.idle(window) => Ending::Idle(window),
                end = self.bot_end.wait() => Ending::Bot(end.clone()),
                Some(end) = python_ends.recv() => {
                    python_end = Some(end);
                    Ending::Python
                }
            };
            python_gate::wait().await;
            loop_guard.begin_the_stop(&plugins);
            let mut stop = pin!(self.stop(ending, server));
            loop {
                tokio::select! {
                    stopped = &mut stop => break stopped,
                    // A second signal can come from somebody else.
                    asked = requests.next() => {
                        if asked == Asked::Restart {
                            self.ownership.request_restart();
                        }
                    }
                }
            }
        };
        let stopped = tokio::select! {
            never = control.serve(&self, &plugins) => never,
            stopped = end => stopped,
        };
        control.stop_accepting();
        let wants_restart = self.ownership.wants_restart();
        let was_unexpected = requests.was_unexpected() && !wants_restart;
        let bot_end = self.ending.get().and_then(Ending::bot_end);
        let last_state = if let Some(end) = bot_end {
            end.state
        } else if was_unexpected {
            "running"
        } else if python_end.is_some() && !plugins.are_hooks_loaded() {
            // In Hermes, the start is not over before the hooks are there.
            "starting"
        } else {
            "stopped"
        };
        self.storage.close().await;
        // Other parts of the program can still have a store. No lock may stay after the end of the gateway.
        if let Ok(closed @ 1..) = tokio::task::spawn_blocking(Store::close_all).await {
            tracing::debug!(target: "gateway.run", "Closed {closed} shared store(s) at shutdown");
        }
        log_phase("SessionDB close done", stopped.began);
        self.mark_the_stop(&stopped);
        self.write_the_last_state(state, last_state).await;
        let seconds = stopped.began.elapsed().as_secs_f64();
        tracing::info!(target: "gateway.run", "Gateway stopped (total teardown {seconds:.2}s)");
        LoopGuard::end_the_stop(&plugins);
        // As in Hermes, a handler of an event that runs now holds up the end of the process, and can change the exit code.
        hook_events.close();
        hook_events.wait().await;
        // The Unix server in Hermes waits for its open control connections before post-teardown cleanup begins.
        // A client that gives up reading a reload does not cancel the unload callback or close the server's writer.
        let settled = control.wait_for_connections();
        tokio::pin!(settled);
        loop {
            tokio::select! {
                () = &mut settled => break,
                _ = requests.next() => {}
            }
        }
        self.ownership.remove_process();
        if let Some(end) = python_end.or_else(|| python_ends.try_recv().ok()) {
            return Ok(end_by_python(end).await);
        }
        if let Some(end) = bot_end.filter(|_| !wants_restart) {
            return Ok(end.exit_code);
        }
        Ok(exit_code(wants_restart, was_unexpected))
    }

    fn start_the_hooks_and_the_bots(
        self: &Arc<Self>,
        plugins: &Arc<Plugins>,
        hook_events: &TaskTracker,
        loop_guard: &Arc<LoopGuard>,
        is_ready: oneshot::Receiver<()>,
    ) {
        let gateway = Arc::clone(self);
        let (plugins, events) = (Arc::clone(plugins), hook_events.clone());
        let guard = Arc::clone(loop_guard);
        let runtime = tokio::runtime::Handle::current();
        tokio::task::spawn_blocking(move || {
            gateway.reads.now(Moment::Starting);
            guard.start(&plugins, gateway.loop_limits);
            // Python keeps the function until the process ends.
            let channels = Arc::downgrade(&gateway);
            let count_channels = move || {
                channels
                    .upgrade()
                    .map_or(0, |gateway| gateway.platforms().len())
            };
            plugins.start(
                &events,
                || runtime.block_on(gateway.bots.start(&gateway)),
                || gateway.write_started_state(is_ready),
                || gateway.bots.tell_of_retry(),
                || gateway.publish_runtime_ready(),
                count_channels,
            );
        });
    }

    /// Ends the gateway because of its chat app.
    fn end_for_the_bot(&self, end: BotEnd) {
        self.bot_end.set(end).ok();
    }

    /// The work beside the chats. It begins when the start is over.
    async fn keep_house(self: Arc<Self>) {
        tokio::select! {
            () = self.drain.cancelled() => return,
            () = self.runtime_ready.wait() => {}
        }
        let reads = Arc::clone(&self.reads);
        tokio::join!(
            Arc::clone(&reads).go_on(self.drain.clone()),
            disk::keep_reserve(reads, self.hang_up.clone()),
            self.bots.watch_settings(&self)
        );
    }

    fn say_that_it_starts(&self) {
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
        say_redaction_status(self.home.path());
    }

    /// What the gateway says about itself, in the state file and on the control socket.
    fn status(&self) -> RuntimeStatus {
        let work = self.running_turns() + self.requests_of_programs();
        let mut status = self.ownership.status(work);
        if self.ownership.is_draining() {
            status.active_work = Some(control::turns_of(self)).filter(|turns| !turns.is_empty());
        }
        status
    }

    /// The state file says `running` before hooks receive `gateway:startup`. The session listener does not yet admit
    /// clients at that point.
    fn write_started_state(&self, is_ready: oneshot::Receiver<()>) -> bool {
        self.ownership.end_the_start();
        self.turns_changed.notify_one();
        is_ready.blocking_recv().is_ok() && !self.drain.is_cancelled()
    }

    fn publish_runtime_ready(&self) {
        if !self.drain.is_cancelled() {
            self.runtime_ready.set(()).ok();
        }
    }

    fn runtime_state(&self) -> &'static str {
        if self.ending.get().is_some() {
            "draining"
        } else if self.runtime_ready.initialized() {
            "ready"
        } else {
            "starting"
        }
    }

    /// Writes the state file when a turn begins or ends, and each minute, until the connections end. A gateway
    /// that waits for its turns writes it more often. `ready` gets its message when the file has the first state after the
    /// start.
    async fn keep_the_state(self: Arc<Self>, ready: oneshot::Sender<()>) {
        let mut ready = Some(ready);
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
            let is_ready = self.ownership.is_ready();
            let gateway = Arc::clone(&self);
            let write = move || gateway.ownership.publish(&gateway.status());
            if let Err(error) = tokio::task::spawn_blocking(write).await {
                tracing::error!(target: "gateway.run", "Writing the runtime status failed: {error}");
            }
            if is_ready && let Some(ready) = ready.take() {
                ready.send(()).ok();
            }
        }
    }

    /// Waits for the task `older`, which writes the other states, and then writes the last one. A disk that does not
    /// answer does not hold up the end. The log lines are from Hermes (MIT, see test-kit/HERMES-LICENSE).
    async fn write_the_last_state(self: &Arc<Self>, older: JoinHandle<()>, state: &'static str) {
        if state == "running" {
            tracing::info!(
                target: "gateway.run",
                "Gateway stopped by an unexpected signal — persisting gateway_state=running so container_boot \
                 auto-starts on the next boot (issue #42675)"
            );
        }
        let gateway = Arc::clone(self);
        // A task of its own: a disk that answers late can still take the last state before the program ends.
        let last = tokio::spawn(async move {
            // No older state can come after the last one.
            older.await?;
            tokio::task::spawn_blocking(move || gateway.announce_the_end(state)).await
        });
        let last = tokio::time::timeout(TIME_TO_WRITE, last).await;
        match last.map(Result::flatten) {
            Ok(Ok(true)) => {}
            Ok(Err(error)) => {
                tracing::error!(target: "gateway.run", "Writing the last runtime status failed: {error}");
            }
            // Hermes has one line for a state that is late and for one that cannot be written.
            Ok(Ok(false)) | Err(_) => {
                tracing::warn!(target: "gateway.run", "Timed out flushing terminal gateway runtime status");
            }
        }
    }

    /// Writes the last state. Returns whether the file has it.
    fn announce_the_end(&self, state: &'static str) -> bool {
        let exit_reason = self.ending.get().and_then(Ending::exit_reason);
        let restart = || "Gateway restart requested".to_owned();
        let exit_reason = exit_reason.or_else(|| self.ownership.wants_restart().then(restart));
        self.ownership.announce_the_end(state, exit_reason)
    }

    fn origin(&self) -> String {
        format!("http://{}", self.host)
    }

    fn session(&self, id: &SessionId) -> Result<Arc<Session>, Refusal> {
        let session = self.any_session(id);
        // A client of this computer cannot write in the chat of a chat app.
        session
            .filter(|session| !session.is_of_a_chat_app())
            .ok_or(Refusal::NotFound)
    }

    fn any_session(&self, id: &SessionId) -> Option<Arc<Session>> {
        let sessions = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        sessions.get(id).cloned()
    }

    fn remove_session(&self, id: &SessionId) {
        let mut sessions = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        sessions.remove(id);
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
        let read = move |reader: &Reader| {
            Ok((
                reader.open_local(&saved_id)?,
                reader.lost_turns(Some(&saved_id))?,
            ))
        };
        let (found, lost) = self.storage.read(read).await?;
        let (parts, receipt, lineage) = match found {
            LocalChat::Gone => {
                // Another program can remove a chat that is open here.
                return Err(if is_open {
                    Refusal::Unavailable
                } else {
                    Refusal::NotFound
                });
            }
            LocalChat::NotLocal => return Err(Refusal::NotFound),
            LocalChat::Broken => return Err(Refusal::Unavailable),
            LocalChat::Found {
                parts,
                receipt,
                lineage,
            } => (parts, receipt, lineage),
        };
        self.add_saved_session(parts, receipt, lineage, lost).await
    }

    /// Adds a chat that is in the file, with all its parts and the open record read in the same transaction.
    async fn add_saved_session(
        &self,
        mut parts: Vec<SavedSession>,
        receipt: Option<String>,
        lineage: Option<&'static str>,
        lost: Vec<LostTurn>,
    ) -> Result<Arc<Session>, Refusal> {
        let newest = parts.last().ok_or(Refusal::Unavailable)?;
        // Hermes goes on in another chat after this end; ferrmes does not open shortened chats yet.
        if newest.end_reason.as_deref() == Some("compression") {
            return Err(Refusal::NotFound);
        }
        let user = &self.identity.user;
        if let Some(reason) = refused_receipt(&parts, receipt.as_deref(), lineage) {
            // The end of the line is the raise site in Hermes v1.0.8, not a line of this program.
            let id = &parts[0].id;
            tracing::warn!(
                target: "gateway.session_local_recovery",
                "Local session {id} receipt refused: {reason}"
            );
            return Err(Refusal::Unavailable);
        }
        let Some(owner) = receipt
            .as_deref()
            .and_then(|text| authorized_owner(text, user, user))
        else {
            return Err(Refusal::NotTheOwner);
        };
        let part = Part {
            id: newest.id.clone(),
            started_at: newest.started_at.as_secs_f64(),
        };
        // The first row can have another folder, only for the lists.
        let cwd = newest.details.cwd.clone();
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
        let route = match self.read_settings().await {
            Ok(config) => config
                .route(model.as_deref())
                .map_err(|error| error.to_string()),
            Err(error) => Err(error.to_string()),
        };
        let cwd = cwd.or_else(home_of_the_person);
        let policy = receipt.and_then(|text| serde_json::from_str::<Value>(&text).ok());
        let policy = policy.and_then(|mut receipt| Some(receipt.get_mut("policy")?.take()));
        let start = Start::Saved(policy.unwrap_or_default());
        let agent = self.chat_agent(session.id.clone(), &source, cwd.clone(), start);
        // Nobody asks for tools, so there is nothing to refuse.
        let agent = agent.await.ok();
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
            owner,
            source,
            cwd,
            route,
            agent,
        };
        let turns = (session.generation.into(), session.revision.into());
        Ok(self.add_local_session(about, turns, lost))
    }

    /// The tools of a chat. The error says why it cannot have the ones that the client wants.
    async fn chat_agent(
        &self,
        chat: ferrmes_types::SessionId,
        source: &str,
        cwd: Option<String>,
        start: Start,
    ) -> Result<Arc<ChatAgent>, String> {
        let (agent, source) = (Arc::clone(&self.agent), source.to_owned());
        let cwd = cwd.map(PathBuf::from);
        let new = move || ChatAgent::new(agent, chat, &source, cwd, start);
        match tokio::task::spawn_blocking(new).await {
            Ok(agent) => Ok(Arc::new(agent?)),
            Err(problem) => Err(problem.to_string()),
        }
    }

    fn is_first_refusal(&self, method: &str) -> bool {
        let mut refused = self.refused.lock().unwrap_or_else(PoisonError::into_inner);
        refused.insert(method.to_owned())
    }

    fn sessions(&self) -> Vec<Arc<Session>> {
        let sessions = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        sessions.values().cloned().collect()
    }

    /// The connected platforms in the order in which they came. From the first chat of this computer on, Hermes has one
    /// for these chats too.
    fn platforms(&self) -> Vec<&'static str> {
        let local = self.local_since.get().map(|since| (*since, "local"));
        let mut platforms = self.bots.connected();
        platforms.extend(local);
        platforms.sort_by_key(|(since, _)| *since);
        platforms.into_iter().map(|(_, name)| name).collect()
    }

    /// The settings for a chat, as they are now.
    async fn read_settings(&self) -> Result<Config, ConfigError> {
        Config::read(self.home.path()).await
    }

    /// The routes of the turns of chat apps and of programs.
    fn active_routes(&self) -> Vec<String> {
        let sessions = self.sessions();
        let of_programs = sessions.iter().filter(|session| session.is_observed());
        let of_programs = of_programs.filter(|session| session.running_for().is_some());
        let mut routes = self.bots.active_routes();
        routes.extend(of_programs.map(|session| session.route()));
        routes
    }

    fn running_turns(&self) -> usize {
        let sessions = self.sessions().into_iter();
        sessions
            .filter(|session| session.running_for().is_some())
            .count()
    }

    fn add_local_session(
        &self,
        about: About,
        turns: (Generation, Revision),
        lost: Vec<LostTurn>,
    ) -> Arc<Session> {
        self.local_since.get_or_init(Instant::now);
        self.add_session(about, turns, lost)
    }

    /// Adds a chat, or returns the chat that has the same name.
    fn add_session(
        &self,
        about: About,
        turns: (Generation, Revision),
        lost: Vec<LostTurn>,
    ) -> Arc<Session> {
        let mut sessions = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        let session = sessions.entry(about.id.clone()).or_insert_with(|| {
            Arc::new(Session::new(
                about,
                turns,
                lost,
                Shared {
                    storage: Arc::clone(&self.storage),
                    drain: self.drain.clone(),
                    halt: Arc::clone(&self.halt),
                    turns_changed: Arc::clone(&self.turns_changed),
                    active: Arc::clone(&self.active),
                },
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
                    Asked::Stop if requests.is_takeover() => return Ending::Takeover,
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
        self.requests_of_programs() > 0
            || self
                .sessions()
                .iter()
                .any(|session| session.has_work(is_stuck))
    }

    /// How many requests of the API server wait for their turn or its end.
    fn requests_of_programs(&self) -> usize {
        self.api.work().active_agent_work_count()
    }

    fn names_of_turns(&self) -> String {
        let pid = self.ownership.process().pid;
        let sessions = self.sessions().into_iter();
        let sessions = sessions.filter(|session| session.running_for().is_some());
        let chats = sessions.map(|session| format!("chat(session={}, pid={pid})", session.route()));
        let requests = std::iter::repeat_n(format!("api(pid={pid})"), self.requests_of_programs());
        let names: Vec<_> = chats.chain(requests).collect();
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
        self.runtime_ready.wait().await;
        loop {
            tokio::select! {
                () = self.used.notified() => {}
                () = tokio::time::sleep(window) => {
                    // As in Hermes, a message that waits behind a lost turn holds the gateway. The lost turn does not.
                    let has_queue = || self.sessions().iter().any(|session| session.has_queue());
                    if self.connections.is_empty()
                        && self.turns.is_empty()
                        && !self.tickets.any_open()
                        && !has_queue()
                        && self.requests_of_programs() == 0
                        && !self.bots.holds_the_gateway(self.is_only_for_chats)
                    {
                        return window;
                    }
                }
            }
        }
    }

    fn has_claims(&self) -> bool {
        self.sessions().iter().any(|session| session.has_claim()) || self.bots.has_in_flight_turns()
    }

    /// Gives the chats and the requests of programs their time to end.
    async fn turns_settled(&self, for_chats: Duration, for_programs: Duration) {
        let began = Instant::now();
        while (self.has_claims() && began.elapsed() < for_chats)
            || (self.requests_of_programs() > 0 && began.elapsed() < for_programs)
        {
            tokio::time::sleep(A_MOMENT).await;
        }
    }

    /// Gives the turns some time, ends them, lets the clients see how they ended, and closes the connections. The log
    /// lines are from Hermes (MIT, see test-kit/HERMES-LICENSE).
    async fn stop(self: &Arc<Self>, ending: Ending, server: impl Future<Output = ()>) -> Stopped {
        let began = Instant::now();
        if matches!(ending, Ending::Idle(_))
            && let Some(reason) = ending.exit_reason()
        {
            tracing::info!(target: "gateway.run", "Exiting: {reason}; the next client starts a fresh gateway");
        }
        let what_for = if matches!(ending, Ending::Restart) {
            " for restart"
        } else {
            ""
        };
        tracing::info!(target: "gateway.run", "Stopping gateway{what_for}...");
        // Hermes reads the settings for the message about its stop. A gateway that another one replaces sends none.
        let sends_a_message = !matches!(ending, Ending::Takeover);
        self.ending.get_or_init(|| ending);
        self.drain.cancel();
        self.ownership.drain();
        self.turns_changed.notify_one();
        self.api.mark_the_stop().await;
        let active_chats = self.active_routes();
        let resume_reason = if self.ownership.wants_restart() {
            "restart_timeout"
        } else {
            "shutdown_timeout"
        };
        let pre_marked =
            chat_apps::mark_active_sessions_resume_pending(self, &active_chats, resume_reason)
                .await;
        self.turns.close();
        if sends_a_message {
            // A new file gets its copy from Python, which a plugin can hold.
            tokio::time::timeout(TIME_TO_WRITE, self.reads.at(Moment::Stop))
                .await
                .ok();
        }
        let (wait_began, at_start) = (Instant::now(), self.running_turns());
        let programs_at_start = self.requests_of_programs();
        let for_chats = self.patience.drain;
        let for_programs = self.patience.wait_for_programs(began.elapsed());
        if programs_at_start > 0 && for_programs > for_chats {
            tracing::info!(
                target: "gateway.run",
                "Shutdown drain: 0 in-flight cron job(s), {programs_at_start} api_server run(s), 0 background \
                 delegation(s) — waiting up to {:.0}s for them (cron_drain_timeout={:.0}s, restart_drain_timeout={:.0}s)",
                for_programs.as_secs_f64(),
                self.patience.programs.as_secs_f64(),
                for_chats.as_secs_f64(),
            );
        }
        self.turns_settled(for_chats, for_programs).await;
        // Hermes looks at the turns after the wait, and not at how the wait ended.
        let mut stuck_routes = Vec::new();
        let (now, programs_now) = (self.running_turns(), self.requests_of_programs());
        let (took, is_too_late) = (
            wait_began.elapsed().as_secs_f64(),
            self.has_claims() || programs_now > 0,
        );
        let name = if is_too_late { "True" } else { "False" };
        tracing::info!(
            target: "gateway.run",
            "Shutdown phase: drain done at +{:.2}s (drain took {took:.2}s, timed_out={name}, \
             active_at_start={at_start}, active_now={now}, cron_at_start=0, cron_now=0, \
             api_at_start={programs_at_start}, api_now={programs_now}, deferred_at_start=0, deferred_now=0, deleg_at_start=0, deleg_now=0)",
            began.elapsed().as_secs_f64()
        );
        if is_too_late {
            tracing::warn!(
                target: "gateway.run",
                "Gateway drain timed out after {took:.1}s with {now} active agent(s), 0 in-flight cron job(s), \
                 {programs_now} api_server run(s), and 0 deferred agent worker(s); interrupting remaining work."
            );
            stuck_routes = self.active_routes();
            let _ =
                chat_apps::mark_active_sessions_resume_pending(self, &stuck_routes, resume_reason)
                    .await;
            self.api.interrupt_runs().await;
        }
        // Also without a claim: from here on, no task of a chat may hold up the end.
        self.halt.end_turns(self.ownership.wants_restart());
        self.turns.wait().await;
        self.api.close();
        if is_too_late {
            log_phase("post-interrupt tool kill done", began);
        }
        // Only Hermes has a connection of its own to end for the chats of this computer.
        let end_local = || tracing::info!(target: "gateway.run", "✓ local disconnected (0.00s)");
        let rest = || self.patience.drain.saturating_sub(began.elapsed());
        self.bots
            .stop(self, &self.platforms(), rest, end_local)
            .await;
        log_phase("all adapters disconnected", began);
        self.count_stuck_turns(is_too_late, &pre_marked, &stuck_routes)
            .await;
        self.hang_up.cancel();
        self.connections.close();
        // A client that does not close its connection does not hold up the end.
        tokio::time::timeout(TIME_TO_SAY_GOODBYE, async {
            self.connections.wait().await;
            server.await;
        })
        .await
        .ok();
        Stopped { began, is_too_late }
    }

    /// Three stops in a row that end the same turn take it out of the next start.
    async fn count_stuck_turns(&self, is_too_late: bool, pre_marked: &[String], stuck: &[String]) {
        if is_too_late {
            chat_apps::record_shutdown_stuck_strikes(self, stuck).await;
            return;
        }
        chat_apps::clear_pre_drain_resume_pending(self, pre_marked).await;
        chat_apps::record_shutdown_stuck_strikes(self, &[]).await;
    }

    /// Tells the next start whether all turns ended by themselves.
    fn mark_the_stop(&self, stopped: &Stopped) {
        if stopped.is_too_late {
            tracing::info!(
                target: "gateway.run",
                "Skipping .clean_shutdown marker — drain timed out with interrupted agents; \
                 next startup will recover their interrupted turns."
            );
            return;
        }
        let marker = chat_apps::clean_shutdown_marker_path(self.home.path());
        if let Err(problem) = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&marker)
        {
            tracing::debug!(
                target: "gateway.run",
                "Failed to write .clean_shutdown marker: {problem}"
            );
        }
    }
}

/// How the turns ended when the gateway stopped.
struct Stopped {
    began: Instant,
    /// Some turns still ran at the end of the wait.
    is_too_late: bool,
}

fn log_phase(phase: &str, began: Instant) {
    let seconds = began.elapsed().as_secs_f64();
    tracing::info!(target: "gateway.run", "Shutdown phase: {phase} at +{seconds:.2}s");
}

/// Why Hermes refuses the open record, as the warning names the check. `None` when the record matches.
fn refused_receipt(
    parts: &[SavedSession],
    receipt: Option<&str>,
    lineage: Option<&str>,
) -> Option<String> {
    const MISSING: &str = "storage_unavailable at local_receipt:137";
    const NOT_OBJECT: &str = "storage_unavailable at local_receipt:144, caused by ValueError: invalid receipt at local_receipt:141";
    const IDENTITY: &str = "ValueError: identity mismatch at owned_receipt:175";
    const ROUTE: &str = "ValueError: route mismatch at _checked_entry:146";
    const ENTRY_NONE: &str = "ValueError: entry mismatch at _checked_entry:152";
    const ENTRY: &str = "ValueError: entry mismatch at _checked_entry:157";
    const STORED: &str = "ValueError: stored identity mismatch at _checked_entry:160";
    let sid = parts.first()?.id.as_str();
    let Some(text) = receipt else {
        return Some(MISSING.to_owned());
    };
    let receipt = match ferrmes_types::Json::parse(text) {
        Ok(_) => match serde_json::from_str::<Value>(text) {
            Ok(value) if value.is_object() => value,
            _ => return Some(NOT_OBJECT.to_owned()),
        },
        Err(error) => {
            return Some(format!(
                "storage_unavailable at local_receipt:144, caused by {}",
                json_decode_cause(&error.to_string())
            ));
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
    if let Some(reason) = entry_from_dict_refusal(entry) {
        return Some(reason);
    }
    let Some(origin) = entry.get("origin").filter(|origin| origin.is_object()) else {
        return Some(ENTRY_NONE.to_owned());
    };
    let session_key = entry
        .get("session_key")
        .and_then(Value::as_str)
        .unwrap_or("");
    if session_key != generated || !origin_matches(origin, &chat_id, &principal) {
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
    if let Some(reason) = policy_refusal(receipt.get("policy")) {
        return Some(reason);
    }
    lineage.map(str::to_owned)
}

fn json_decode_cause(message: &str) -> String {
    let site = if message.starts_with("Expecting value") {
        "raw_decode:363"
    } else if message.starts_with("Extra data") {
        "decode:348"
    } else {
        "raw_decode:361"
    };
    format!("JSONDecodeError: {message} at {site}")
}

fn python_type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(number) if number.is_i64() || number.is_u64() => "int",
        Value::Number(_) => "float",
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(_) => "dict",
    }
}

fn entry_from_dict_refusal(entry: &Value) -> Option<String> {
    for field in ["session_key", "session_id"] {
        if !entry.get(field).is_some_and(Value::is_string) {
            return Some(format!("KeyError: '{field}' at from_dict:620"));
        }
    }
    for (field, line) in [("created_at", 636), ("updated_at", 637)] {
        let Some(value) = entry.get(field) else {
            return Some(format!("KeyError: '{field}' at from_dict:{line}"));
        };
        let Some(text) = value.as_str() else {
            return Some(format!(
                "TypeError: fromisoformat: argument must be str at from_dict:{line}"
            ));
        };
        if !is_iso_datetime(text) {
            return Some(format!(
                "ValueError: Invalid isoformat string: '{text}' at from_dict:{line}"
            ));
        }
    }
    None
}

fn is_iso_datetime(text: &str) -> bool {
    chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S%.f").is_ok()
        || chrono::DateTime::parse_from_rfc3339(text).is_ok()
        || chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S%.f").is_ok()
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

/// Whether `origin` matches the launch profile's local `SessionSource` after `from_dict` and `to_dict`.
/// Hermes converts only `chat_id` with `str(...)`, keeps the other seven fixed fields as stored, and
/// refuses any set optional field (including `profile`, which is `None` for the launch profile).
fn origin_matches(origin: &Value, chat_id: &str, principal: &str) -> bool {
    const OPTIONALS: &[&str] = &[
        "user_id_alt",
        "chat_id_alt",
        "scope_id",
        "guild_id",
        "parent_chat_id",
        "message_id",
        "profile",
        "auto_thread_created",
        "auto_thread_initial_name",
        "prospective_thread_id",
        "shared_session",
    ];
    let Some(map) = origin.as_object() else {
        return false;
    };
    let chat_matches = match map.get("chat_id") {
        Some(Value::String(text)) => text == chat_id,
        Some(Value::Number(number)) => number.to_string() == chat_id,
        Some(Value::Bool(flag)) => flag.to_string() == chat_id,
        _ => false,
    };
    let fixed = map.get("platform").and_then(Value::as_str) == Some("local")
        && chat_matches
        && map
            .get("chat_type")
            .is_none_or(|value| value.as_str() == Some("dm"))
        && map.get("user_id").and_then(Value::as_str) == Some(principal)
        && ["chat_name", "user_name", "thread_id", "chat_topic"]
            .into_iter()
            .all(|name| map.get(name).is_none_or(Value::is_null));
    fixed
        && OPTIONALS
            .iter()
            .all(|name| !map.get(*name).is_some_and(is_python_truthy))
}

fn is_python_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().is_some_and(|n| n != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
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

/// Marker stored in `policy` for local chats created by ferrmes (one-way migration,
/// `ferrmes-mma.30`). ferrmes still validates owner, origin, route, and lineage on open, and still
/// enforces every Hermes `restore_policy` check on receipts created by Hermes v1.0.8.
pub(super) const UNFROZEN_POLICY_KEY: &str = "ferrmes_unfrozen";

/// Whether ferrmes wrote this `policy`. Beside the marker, it can have what [`Launch::to_policy`](agent::Launch) keeps.
fn is_own_policy(policy: &serde_json::Map<String, Value>) -> bool {
    let is_object = |value: &Value| {
        let text = value.as_str();
        text.is_some_and(|text| serde_json::from_str::<serde_json::Map<_, Value>>(text).is_ok())
    };
    policy.get(UNFROZEN_POLICY_KEY) == Some(&Value::Bool(true))
        && policy.iter().all(|(name, value)| match name.as_str() {
            UNFROZEN_POLICY_KEY | "coding_posture" => value.is_boolean(),
            "config_json" | "request_json" => is_object(value),
            "toolsets" => value
                .as_array()
                .is_some_and(|names| names.iter().all(Value::is_string)),
            _ => false,
        })
}

/// Checks `policy` in the exact order and wording of Hermes `restore_policy` (`gateway/session_policy.py:1184`).
fn policy_refusal(policy: Option<&Value>) -> Option<String> {
    const REQUIRED: &[&str] = &[
        "config_json",
        "cwd",
        "model",
        "platform",
        "request_json",
        "source",
        "terminal_json",
        "toolsets",
    ];
    let Some(policy) = policy.and_then(Value::as_object) else {
        return Some(
            "storage_unavailable[policy]: the stored policy is not an object at _stored_policy:1187"
                .to_owned(),
        );
    };
    if is_own_policy(policy) {
        return None;
    }
    for name in REQUIRED {
        if !policy.contains_key(*name) {
            return Some(format!(
                "storage_unavailable[{name}]: the stored policy has no value for this required field at _stored_policy:1191"
            ));
        }
    }
    let (Some(source), Some(platform)) = (
        policy.get("source").and_then(Value::as_str),
        policy.get("platform").and_then(Value::as_str),
    ) else {
        return Some(
            "storage_unavailable[source]: the stored source/platform is not a pair of names at _check_stored_surface:1200"
                .to_owned(),
        );
    };
    if platform_of(source) != Some(platform) && !local_surface(source, platform) {
        return Some(format!(
            "storage_unavailable[source]: stored source/platform {source}/{platform} is not a known surface pair at _check_stored_surface:1208"
        ));
    }
    let Some(cwd) = policy
        .get("cwd")
        .and_then(Value::as_str)
        .filter(|cwd| is_absolute(cwd))
    else {
        return Some(
            "storage_unavailable[cwd]: the stored working directory is missing or not absolute at restore_policy:1225"
                .to_owned(),
        );
    };
    if !model_name(policy.get("model")) {
        return Some(
            "storage_unavailable[model]: the stored model is not a model name at restore_policy:1231"
                .to_owned(),
        );
    }
    let Some(toolsets) = policy.get("toolsets").and_then(Value::as_array) else {
        return Some(
            "storage_unavailable[toolsets]: the stored toolsets are not a list of names at restore_policy:1234"
                .to_owned(),
        );
    };
    if toolsets.iter().any(|name| name.as_str().is_none()) {
        return Some(
            "storage_unavailable[toolsets]: the stored toolsets are not a list of names at restore_policy:1234"
                .to_owned(),
        );
    }
    if let Some(reason) = policy_flags_refusal(policy, source, platform) {
        return Some(reason);
    }
    policy_json_refusal(policy, cwd)
}

fn policy_flags_refusal(
    policy: &serde_json::Map<String, Value>,
    source: &str,
    platform: &str,
) -> Option<String> {
    let safe_mode = match policy.get("safe_mode") {
        None => false,
        Some(Value::Bool(flag)) => *flag,
        Some(_) => {
            return Some(
                "storage_unavailable[safe_mode]: the stored flag is not a boolean at restore_policy:1236"
                    .to_owned(),
            );
        }
    };
    let ignore_user_config = match policy.get("ignore_user_config") {
        None => false,
        Some(Value::Bool(flag)) => *flag,
        Some(_) => {
            return Some(
                "storage_unavailable[ignore_user_config]: the stored flag is not a boolean at restore_policy:1236"
                    .to_owned(),
            );
        }
    };
    if policy
        .get("skills_prompt")
        .is_some_and(|value| !value.is_null() && !value.is_string())
    {
        return Some(
            "storage_unavailable[skills_prompt]: the stored skills prompt is not a string at restore_policy:1239"
                .to_owned(),
        );
    }
    if policy
        .get("coding_posture")
        .is_some_and(|value| !value.is_boolean())
    {
        return Some(
            "storage_unavailable[coding_posture]: the stored flag is not a boolean at restore_policy:1241"
                .to_owned(),
        );
    }
    if !valid_client_env(policy.get("client_env_json"), false) {
        return Some(
            "storage_unavailable[client_env_json]: the stored client environment map is malformed at restore_policy:1243"
                .to_owned(),
        );
    }
    if policy
        .get("client_env_remote")
        .is_some_and(|value| !value.is_boolean())
    {
        return Some(
            "storage_unavailable[client_env_remote]: the stored flag is not a boolean at restore_policy:1245"
                .to_owned(),
        );
    }
    if !valid_client_env(policy.get("client_env_rules_json"), true) {
        return Some(
            "storage_unavailable[client_env_rules_json]: the stored client environment rules are malformed at restore_policy:1247"
                .to_owned(),
        );
    }
    let edit_policy = match policy.get("edit_approval_policy") {
        None => "ask",
        Some(Value::String(text))
            if matches!(text.as_str(), "ask" | "workspace_session" | "session") =>
        {
            text.as_str()
        }
        Some(_) => {
            return Some(
                "storage_unavailable[edit_approval_policy]: the stored edit approval policy is unknown at restore_policy:1251"
                    .to_owned(),
            );
        }
    };
    if edit_policy != "ask" && !matches!((source, platform), ("acp" | "local", "acp")) {
        return Some(
            "storage_unavailable[edit_approval_policy]: only an acp receipt may store a non-ask edit approval policy at restore_policy:1254"
                .to_owned(),
        );
    }
    if safe_mode && !ignore_user_config {
        return Some(
            "storage_unavailable[safe_mode]: safe mode requires ignore_user_config at restore_policy:1257"
                .to_owned(),
        );
    }
    None
}

fn policy_json_refusal(policy: &serde_json::Map<String, Value>, cwd: &str) -> Option<String> {
    let mut terminal = None;
    for name in ["config_json", "request_json", "terminal_json"] {
        let Some(raw_val) = policy.get(name) else {
            return Some(format!(
                "storage_unavailable[{name}]: the stored policy object is not valid JSON at restore_policy:1263"
            ));
        };
        let Some(text) = raw_val.as_str() else {
            let py_type = python_type_name(raw_val);
            return Some(format!(
                "storage_unavailable[{name}]: the stored policy object is not valid JSON at restore_policy:1263, caused by TypeError: the JSON object must be str, bytes or bytearray, not {py_type} at loads:345"
            ));
        };
        if let Err(error) = ferrmes_types::Json::parse(text) {
            return Some(format!(
                "storage_unavailable[{name}]: the stored policy object is not valid JSON at restore_policy:1263, caused by {}",
                json_decode_cause(&error.to_string())
            ));
        }
        let Ok(parsed) = serde_json::from_str::<Value>(text) else {
            return Some(format!(
                "storage_unavailable[{name}]: the stored policy object is not valid JSON at restore_policy:1263"
            ));
        };
        if !parsed.is_object() {
            return Some(format!(
                "storage_unavailable[{name}]: the stored policy object is not a JSON object at restore_policy:1265"
            ));
        }
        if name == "terminal_json" {
            terminal = Some(parsed);
        }
    }
    let terminal = terminal?;
    let backend = terminal
        .get("TERMINAL_ENV")
        .and_then(Value::as_str)
        .map_or("local", str::trim);
    let mounts = terminal
        .get("TERMINAL_DOCKER_MOUNT_CWD_TO_WORKSPACE")
        .and_then(Value::as_str)
        .is_some_and(|val| {
            matches!(
                val.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        });
    let uses_host_cwd =
        backend.eq_ignore_ascii_case("local") || (backend.eq_ignore_ascii_case("docker") && mounts);
    if uses_host_cwd && terminal.get("TERMINAL_CWD").and_then(Value::as_str) != Some(cwd) {
        return Some(
            "storage_unavailable[terminal_json]: TERMINAL_CWD does not match the stored cwd at restore_policy:1268"
                .to_owned(),
        );
    }
    None
}

fn valid_client_env(value: Option<&Value>, rules: bool) -> bool {
    let Some(value) = value else {
        return true;
    };
    if value.is_null() {
        return true;
    }
    let Some(text) = value.as_str() else {
        return false;
    };
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(text) else {
        return false;
    };
    if rules {
        map.values().all(|entry| {
            entry
                .as_array()
                .is_some_and(|items| items.iter().all(Value::is_string))
        })
    } else {
        map.values().all(Value::is_string)
    }
}

pub(super) fn platform_of(source: &str) -> Option<&'static str> {
    match source {
        "cli" | "tool" | "oneshot" | "kanban" => Some("cli"),
        "tui" => Some("tui"),
        "gui" => Some("desktop"),
        "acp" => Some("acp"),
        "cron" => Some("cron"),
        "bot_room" => Some("bot_room"),
        "local" => None,
        _ => ferrmes_channels::Platform::from_name(source).map(ferrmes_channels::Platform::as_str),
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

/// Returns the saved owner (`principal_id`) when it belongs to `subject` under Hermes
/// `same_owner` (`session_rules/legacy_local.py`).
fn authorized_owner(receipt: &str, subject: &str, host: &str) -> Option<String> {
    let value: Value = serde_json::from_str(receipt).ok()?;
    let stored = value.get("principal_id").and_then(Value::as_str)?;
    owners_match(stored, subject, host).then(|| stored.to_owned())
}

fn owners_match(stored: &str, subject: &str, host: &str) -> bool {
    if stored == subject {
        return true;
    }
    if stored.is_empty() || subject.is_empty() || subject != host {
        return false;
    }
    login_subject(stored, host) || login_stamp(stored, host)
}

fn owner_login(provider: &str, user: &str, host: &str) -> bool {
    if provider == "local" {
        return user.trim() == host;
    }
    matches!(
        provider,
        "basic" | "nous" | "self-hosted" | "session-token" | "server-internal"
    )
}

fn login_subject(stored: &str, host: &str) -> bool {
    auth_subject(stored).is_some_and(|(provider, _, user)| {
        !user.trim().is_empty() && owner_login(&provider, &user, host)
    })
}

fn login_stamp(stored: &str, host: &str) -> bool {
    let Some((provider, user)) = stored.split_once(':') else {
        return false;
    };
    !user.trim().is_empty() && provider != "nous" && owner_login(provider, user, host)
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

/// Logs the startup secret-redaction status (`gateway/run_startup.py:953-965` after
/// `gateway/run.py:1886-1887`, where `security.redact_secrets` overrides `HERMES_REDACT_SECRETS`).
fn say_redaction_status(home: &Path) {
    let raw = startup_redact_raw(home);
    if matches!(raw.to_lowercase().as_str(), "1" | "true" | "yes" | "on") {
        tracing::info!(
            target: "gateway.run",
            "Secret redaction: ENABLED (tool output, logs, and chat responses are scrubbed before delivery)"
        );
    } else {
        tracing::warn!(
            target: "gateway.run",
            "Secret redaction: DISABLED (HERMES_REDACT_SECRETS={raw}). API keys and tokens may appear verbatim in chat output, session JSONs, and logs. Set security.redact_secrets: true in config.yaml to re-enable."
        );
    }
}

fn startup_redact_raw(home: &Path) -> String {
    let live = plugins::live_settings();
    let from_config = live
        .all(home)
        .to_json()
        .pointer("/security/redact_secrets")
        .filter(|value| !value.is_null())
        .map(|value| ferrmes_channels::python_text(value).to_lowercase());
    from_config
        .or_else(|| live.variables(home).value("HERMES_REDACT_SECRETS"))
        .unwrap_or_else(|| "true".to_owned())
}

#[cfg(test)]
pub(in crate::gateway) fn capture_logs<T>(work: impl FnOnce() -> T) -> (T, String) {
    use std::io;
    use std::sync::{Arc, Mutex};

    struct LogBuf(Arc<Mutex<Vec<u8>>>);
    impl io::Write for LogBuf {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let bytes = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&bytes);
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(move || LogBuf(Arc::clone(&sink)))
        .finish();
    let result = tracing::subscriber::with_default(subscriber, work);
    let logged = String::from_utf8(bytes.lock().unwrap().clone()).unwrap();
    (result, logged)
}

#[cfg(test)]
mod receipt_tests {
    use std::collections::BTreeMap;

    use ferrmes_types::{
        JsonObject, ModelConfig, Route, SessionDetails, SessionId as SavedId, SessionUsage,
        Timestamp,
    };
    use serde_json::{Value, json};

    use super::*;

    type Mutator = fn(&mut Value);

    fn sample_part(id: &str, user: &str) -> SavedSession {
        let sid = SavedId::new(id).unwrap();
        SavedSession {
            id: sid.clone(),
            source: Some(Source::new("local").unwrap()),
            created_source: Some(Source::new("cli").unwrap()),
            started_at: Timestamp::from_secs_f64(1000.0),
            ended_at: None,
            end_reason: None,
            details: SessionDetails {
                route: Route::local(&sid, user),
                cwd: Some("/".to_owned()),
                model: Some("small".to_owned()),
                ..SessionDetails::default()
            },
            model_config: ModelConfig::Known(JsonObject::default()),
            usage: SessionUsage::default(),
            message_count: Some(0),
            tool_call_count: Some(0),
            generation: 0,
            revision: 0,
            unusual: BTreeMap::new(),
        }
    }

    fn receipt_fixtures() -> (Value, Value, Value, [SavedSession; 1]) {
        let fixture: Value =
            serde_json::from_str(include_str!("../../tests/gateway/hermes/receipt.json")).unwrap();
        let expected: Value = serde_json::from_str(include_str!(
            "../../tests/gateway/hermes/receipt_refusals.json"
        ))
        .unwrap();
        let sid = fixture["session_id"].as_str().unwrap();
        let user = fixture["principal_id"].as_str().unwrap();
        let base: Value =
            serde_json::from_str(fixture["create_state_meta"].as_str().unwrap()).unwrap();
        let parts = [sample_part(sid, user)];
        (fixture, expected, base, parts)
    }

    /// Binding and entry refusal lines match the recorded Hermes v1.0.8 lines.
    #[test]
    fn refused_receipt_matches_hermes_binding_and_entry_refusals() {
        let (_fixture, expected, base, parts) = receipt_fixtures();
        assert_eq!(refused_receipt(&parts, Some(&base.to_string()), None), None);
        assert_eq!(
            refused_receipt(&parts, None, None).as_deref(),
            expected["missing_receipt"].as_str()
        );
        for (key, raw) in [
            ("damaged_brace", "{"),
            ("damaged_cut", r#"{"a":"#),
            ("damaged_empty", ""),
            ("damaged_extra", "{}{}"),
            ("not_object", "123"),
        ] {
            assert_eq!(
                refused_receipt(&parts, Some(raw), None).as_deref(),
                expected[key].as_str(),
                "{key}"
            );
        }
        for (key, field) in [
            ("missing_session_id", "session_id"),
            ("missing_profile_id", "profile_id"),
            ("missing_principal_id", "principal_id"),
            ("missing_request_id", "request_id"),
            ("missing_route", "route"),
            ("missing_entry", "entry"),
            ("missing_policy", "policy"),
        ] {
            let mut rec = base.clone();
            rec.as_object_mut().unwrap().remove(field);
            assert_eq!(
                refused_receipt(&parts, Some(&rec.to_string()), None).as_deref(),
                expected[key].as_str(),
                "{key}"
            );
        }
        let entry_cases: [(&str, Mutator); 6] = [
            ("entry_missing_session_key", |e| {
                e.as_object_mut().unwrap().remove("session_key");
            }),
            ("entry_missing_session_id", |e| {
                e.as_object_mut().unwrap().remove("session_id");
            }),
            ("entry_missing_created_at", |e| {
                e.as_object_mut().unwrap().remove("created_at");
            }),
            ("entry_missing_updated_at", |e| {
                e.as_object_mut().unwrap().remove("updated_at");
            }),
            ("entry_bad_created_at", |e| e["created_at"] = json!("bad")),
            ("entry_bad_updated_at", |e| e["updated_at"] = json!("bad")),
        ];
        for (key, mutate) in entry_cases {
            let mut rec = base.clone();
            mutate(&mut rec["entry"]);
            assert_eq!(
                refused_receipt(&parts, Some(&rec.to_string()), None).as_deref(),
                expected[key].as_str(),
                "{key}"
            );
        }
    }

    /// Every `restore_policy` refusal line matches the recorded Hermes v1.0.8 lines.
    #[test]
    fn refused_receipt_matches_hermes_policy_refusals() {
        let (_fixture, expected, base, parts) = receipt_fixtures();
        let policy_cases: [(&str, Mutator); 22] = [
            ("policy_not_dict", |p| *p = json!("x")),
            ("policy_missing_config_json", |p| {
                p.as_object_mut().unwrap().remove("config_json");
            }),
            ("policy_missing_cwd", |p| {
                p.as_object_mut().unwrap().remove("cwd");
            }),
            ("policy_bad_source_type", |p| p["source"] = json!(1)),
            ("policy_bad_surface", |p| {
                p["source"] = json!("cli");
                p["platform"] = json!("tui");
            }),
            ("policy_rel_cwd", |p| p["cwd"] = json!("rel")),
            ("policy_bad_model", |p| p["model"] = json!("   ")),
            ("policy_bad_toolsets", |p| p["toolsets"] = json!([1])),
            ("policy_bad_safe_mode", |p| p["safe_mode"] = json!(1)),
            ("policy_bad_ignore_user_config", |p| {
                p["ignore_user_config"] = json!("no");
            }),
            ("policy_bad_skills_prompt", |p| {
                p["skills_prompt"] = json!(123);
            }),
            ("policy_bad_coding_posture", |p| {
                p["coding_posture"] = json!(0);
            }),
            ("policy_bad_client_env_json", |p| {
                p["client_env_json"] = json!("{");
            }),
            ("policy_bad_client_env_remote", |p| {
                p["client_env_remote"] = json!(0);
            }),
            ("policy_bad_client_env_rules_json", |p| {
                p["client_env_rules_json"] = json!(r#"{"A": 1}"#);
            }),
            ("policy_unknown_edit_policy", |p| {
                p["edit_approval_policy"] = json!("bogus");
            }),
            ("policy_non_ask_non_acp", |p| {
                p["edit_approval_policy"] = json!("session");
            }),
            ("policy_safe_without_ignore", |p| {
                p["safe_mode"] = json!(true);
                p["ignore_user_config"] = json!(false);
            }),
            ("policy_bad_config_json", |p| p["config_json"] = json!("{")),
            ("policy_non_str_config_json", |p| {
                p["config_json"] = json!(123);
            }),
            ("policy_non_obj_request_json", |p| {
                p["request_json"] = json!("[]");
            }),
            ("policy_cwd_mismatch", |p| {
                p["terminal_json"] = json!(r#"{"TERMINAL_ENV": "local", "TERMINAL_CWD": "/tmp"}"#);
            }),
        ];
        for (key, mutate) in policy_cases {
            let mut rec = base.clone();
            mutate(&mut rec["policy"]);
            assert_eq!(
                refused_receipt(&parts, Some(&rec.to_string()), None).as_deref(),
                expected[key].as_str(),
                "{key}"
            );
        }
        // Only the exact single-key unfrozen marker is exempt from Hermes restore_policy checks.
        for bad_policy in [
            json!({"other": true}),
            json!({UNFROZEN_POLICY_KEY: true, "extra": 1}),
        ] {
            let mut rec = base.clone();
            rec["policy"] = bad_policy;
            assert_eq!(
                refused_receipt(&parts, Some(&rec.to_string()), None).as_deref(),
                expected["policy_missing_config_json"].as_str(),
            );
        }
    }

    /// Valid receipts from other Hermes surfaces (tui, gui/desktop, acp, cron, `bot_room`),
    /// keyless/null-model chats, non-mounted Docker sandboxes, and legacy adopted receipts open;
    /// a legacy receipt under another session id is refused.
    #[test]
    fn accepted_hermes_surfaces_null_model_docker_and_legacy_receipts_open() {
        let (_fixture, _expected, base, parts) = receipt_fixtures();

        for (source, platform) in [
            ("tui", "tui"),
            ("gui", "desktop"),
            ("acp", "acp"),
            ("cron", "cron"),
            ("bot_room", "bot_room"),
        ] {
            let mut rec = base.clone();
            rec["policy"]["source"] = json!(source);
            rec["policy"]["platform"] = json!(platform);
            assert_eq!(
                refused_receipt(&parts, Some(&rec.to_string()), None),
                None,
                "{source}/{platform}"
            );
        }

        let mut null_model = base.clone();
        null_model["policy"]["model"] = Value::Null;
        assert_eq!(
            refused_receipt(&parts, Some(&null_model.to_string()), None),
            None
        );

        let mut docker = base.clone();
        docker["policy"]["terminal_json"] = json!(
            r#"{"TERMINAL_ENV": "docker", "TERMINAL_DOCKER_MOUNT_CWD_TO_WORKSPACE": "False", "TERMINAL_CWD": "/workspace"}"#
        );
        assert_eq!(
            refused_receipt(&parts, Some(&docker.to_string()), None),
            None
        );

        let mut legacy = base.clone();
        legacy["legacy_session_id"] = json!(parts[0].id.as_str());
        assert_eq!(
            refused_receipt(&parts, Some(&legacy.to_string()), None),
            None
        );

        let mut wrong_legacy = base;
        wrong_legacy["legacy_session_id"] = json!("other-chat");
        assert_eq!(
            refused_receipt(&parts, Some(&wrong_legacy.to_string()), None).as_deref(),
            Some("ValueError: identity mismatch at owned_receipt:175")
        );
    }

    /// The ten contract cases of Hermes `test_owner_rule_contract.py` (lines 32 to 41), tested
    /// for both the host owner and another caller.
    #[test]
    fn owner_rule_matches_hermes_contract_cases() {
        const OWNER: &str = "uid:501";
        const STRANGER: &str = "uid:999999";
        let cases = [
            ("basic:admin", true),
            ("local:uid:501", true),
            (r#"auth:v1:["self-hosted","https://idp","sub"]"#, true),
            (r#"auth:v1:["local","","uid:501"]"#, true),
            ("local:uid:999999", false),
            (r#"auth:v1:["local","","uid:999999"]"#, false),
            ("telegram:42", false),
            ("uid:999999", false),
            ("nous:account", false),
            (r#"auth:v1:["","","x"]"#, false),
        ];
        for (stamp, owned) in cases {
            assert_eq!(owners_match(stamp, OWNER, OWNER), owned, "owner: {stamp}");
            assert_eq!(
                owners_match(stamp, STRANGER, OWNER),
                stamp == STRANGER,
                "stranger: {stamp}"
            );
        }
    }

    /// `origin_matches` follows Hermes `SessionSource.from_dict` for the launch profile.
    #[test]
    fn origin_matches_follows_hermes_session_source_from_dict() {
        let base = json!({
            "platform": "local",
            "chat_id": "42",
            "chat_name": null,
            "chat_type": "dm",
            "user_id": "uid:1",
            "user_name": null,
            "thread_id": null,
            "chat_topic": null,
        });
        assert!(origin_matches(&base, "42", "uid:1"));

        // Numeric chat_id is stringified by Hermes `str(data["chat_id"])`.
        let mut numeric_chat = base.clone();
        numeric_chat["chat_id"] = json!(42);
        assert!(origin_matches(&numeric_chat, "42", "uid:1"));

        // Absent optional/nullable fields such as chat_topic are accepted.
        let mut absent_topic = base.clone();
        absent_topic.as_object_mut().unwrap().remove("chat_topic");
        assert!(origin_matches(&absent_topic, "42", "uid:1"));

        // Empty string is NOT null and is refused.
        let mut empty_topic = base.clone();
        empty_topic["chat_topic"] = json!("");
        assert!(!origin_matches(&empty_topic, "42", "uid:1"));

        // Numeric user_id is NOT stringified and is refused.
        let mut numeric_user = base.clone();
        numeric_user["user_id"] = json!(1);
        assert!(!origin_matches(&numeric_user, "42", "1"));

        // Stored profile name is refused for the launch profile (whose source has profile=None).
        let mut with_profile = base.clone();
        with_profile["profile"] = json!("work");
        assert!(!origin_matches(&with_profile, "42", "uid:1"));

        // Extra set optional fields are refused.
        let mut with_scope = base.clone();
        with_scope["scope_id"] = json!("guild-1");
        assert!(!origin_matches(&with_scope, "42", "uid:1"));
    }

    #[test]
    fn startup_redact_raw_follows_hermes_config_then_env_precedence() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        assert_eq!(startup_redact_raw(home), "true");

        std::fs::write(home.join(".env"), "HERMES_REDACT_SECRETS=OFF\n").unwrap();
        assert_eq!(startup_redact_raw(home), "OFF");

        std::fs::write(
            home.join("config.yaml"),
            "security:\n  redact_secrets: false\n",
        )
        .unwrap();
        assert_eq!(startup_redact_raw(home), "false");

        std::fs::write(home.join(".env"), "HERMES_REDACT_SECRETS=false\n").unwrap();
        std::fs::write(
            home.join("config.yaml"),
            "security:\n  redact_secrets: true\n",
        )
        .unwrap();
        assert_eq!(startup_redact_raw(home), "true");
    }
}
