//! The control socket: a Unix socket found through the home. It takes one JSON line and sends one back.
//!
//! The `hermes` command finds the gateway here, and gets a ticket for the WebSocket here.

use std::{
    env, fmt, fs,
    fs::{DirBuilder, Permissions},
    io::{self, Read, Write},
    os::{
        fd::{AsRawFd, RawFd},
        unix::{
            ffi::OsStrExt,
            fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt},
        },
    },
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use ferrmes_approval::{
    OsFamily,
    python_path::{expanduser, realpath},
};
use ferrmes_channels::python_text;
use ferrmes_tools::is_truthy_value;
use rustix::{fs::OFlags, io::Errno};
use serde::{Deserialize, Serialize};
use serde_json::{
    Map, Value, json,
    value::{RawValue, to_raw_value},
};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{UnixListener, UnixStream},
    runtime::Handle,
};

use tokio_util::task::TaskTracker;

use super::{
    Gateway, Identity,
    home::ProfileHome,
    ids::{InstanceId, ProfileId},
    ownership::replace_file,
    plugins::Plugins,
    privacy, python_gate,
    settings_reads::Moment,
    tickets,
};

const PROTOCOL: u32 = 1;
/// As in Hermes, `session-ticket` is not in the list.
const VERBS: [&str; 7] = [
    "active-work",
    "identify",
    "reconcile-platforms",
    "relay-link",
    "reload-plugins",
    "rescan-profiles",
    "status",
];
/// The system cuts longer paths of sockets. Hermes uses the same limit.
const LONGEST_PATH: usize = 100;
const LONGEST_REQUEST: u64 = 64 * 1024;
pub(super) const LONGEST_ANSWER: usize = 512 * 1024;
/// A longer name of a request does not come back with the news that the answer is too long.
const LONGEST_ID: usize = 128;
const LONGEST_POINTER: u64 = 4096;
/// The name of a socket that is not in the home.
const SOCKET_ELSEWHERE: &str = "control.sock";
const TIMEOUT: Duration = Duration::from_secs(2);
const ONLY_OWNER: u32 = 0o600;
const ONLY_OWNER_FOLDER: u32 = 0o700;
const FOR_OTHERS: u32 = 0o077;

#[derive(Debug, thiserror::Error)]
#[error("cannot open the control socket {path}", path = .path.display())]
pub(crate) struct ControlError {
    pub(super) path: PathBuf,
    pub(super) source: io::Error,
}

/// The open socket and its files. The files are removed when this value is dropped.
pub(super) struct ControlSocket {
    listener: Option<UnixListener>,
    connections: TaskTracker,
    files: Vec<PathBuf>,
    /// The folder of a socket that is not in the home.
    _folder: Option<TempDir>,
}

impl ControlSocket {
    /// Opens the socket. The caller must own the home, because an old socket is replaced.
    pub(super) async fn open(home: &ProfileHome) -> Result<Self, ControlError> {
        Self::open_with(home, &short_folders(), listen).await
    }

    /// Opens the socket in the home, or in one of the folders `short` if the home cannot hold it:
    /// its path is too long, or its file system has no private sockets.
    async fn open_with(
        home: &ProfileHome,
        short: &[PathBuf],
        listen: impl AsyncFn(&Path) -> io::Result<UnixListener>,
    ) -> Result<Self, ControlError> {
        let direct = home.path().join("gateway.sock");
        if fits(&direct) {
            match listen(&direct).await {
                Ok(listener) => {
                    say_where(&direct);
                    return Ok(Self {
                        listener: Some(listener),
                        connections: TaskTracker::new(),
                        files: vec![direct],
                        _folder: None,
                    });
                }
                Err(error) if is_not_supported(&error) => {
                    tracing::warn!(
                        target: "gateway.control_socket",
                        "Control socket cannot be used in {} ({error}); listening in a private temp directory",
                        home.path().display()
                    );
                }
                Err(source) => {
                    return Err(ControlError {
                        path: direct,
                        source,
                    });
                }
            }
        }
        let pointer = home.path().join("gateway.sock.path");
        Self::open_elsewhere(home, short, &pointer, listen)
            .await
            .map_err(|source| ControlError {
                path: pointer,
                source,
            })
    }

    /// Opens the socket in a folder with a short path, and writes the path in the home.
    async fn open_elsewhere(
        home: &ProfileHome,
        short: &[PathBuf],
        pointer: &Path,
        listen: impl AsyncFn(&Path) -> io::Result<UnixListener>,
    ) -> io::Result<Self> {
        // The client finds the socket only if the folder and the socket have these names.
        let name = name_elsewhere(home.path());
        let path_in = |parent: &Path| parent.join(&name).join(SOCKET_ELSEWHERE);
        let parent = short
            .iter()
            .find(|parent| fits(&path_in(parent)))
            .ok_or(io::ErrorKind::InvalidFilename)?;
        make_private_folder(&parent.join(&name))?;
        // Another user can make a folder with this name first. Then a folder with a new name is used.
        let new_folder = if is_private_folder(&parent.join(&name))? {
            None
        } else {
            let folder = tempfile::Builder::new().prefix("hgw-").tempdir_in(parent)?;
            make_private_folder(&folder.path().join(&name))?;
            Some(folder)
        };
        let path = path_in(new_folder.as_ref().map_or(parent, TempDir::path));
        if !fits(&path) {
            return Err(io::ErrorKind::InvalidFilename.into());
        }
        let listener = listen(&path).await?;
        say_where(&path);
        let mut socket = Self {
            listener: Some(listener),
            connections: TaskTracker::new(),
            files: vec![path.clone()],
            _folder: new_folder,
        };
        replace_file(pointer, |file| file.write_all(path.as_os_str().as_bytes()))?;
        socket.files.push(pointer.to_owned());
        Ok(socket)
    }

    /// Answers requests until the future is dropped.
    pub(super) async fn serve(&self, gateway: &Arc<Gateway>, plugins: &Arc<Plugins>) -> ! {
        let listener = match &self.listener {
            Some(listener) => listener,
            None => std::future::pending().await,
        };
        loop {
            match listener.accept().await {
                Ok((stream, _)) => {
                    let (gateway, plugins) = (Arc::clone(gateway), Arc::clone(plugins));
                    self.connections.spawn(async move {
                        // As in Hermes, a client that is slow or goes away gets no line in the log.
                        converse(stream, gateway, plugins).await.ok();
                    });
                }
                Err(error) => {
                    // For example, too many files are open. That can pass.
                    tracing::error!(target: "asyncio", "socket.accept() out of system resource: {error}");
                    tokio::time::sleep(TIMEOUT).await;
                }
            }
        }
    }

    pub(super) fn stop_accepting(&mut self) {
        self.listener.take();
        self.connections.close();
    }

    pub(super) async fn wait_for_connections(&self) {
        self.connections.wait().await;
    }
}

impl Drop for ControlSocket {
    fn drop(&mut self) {
        for path in &self.files {
            // As in Hermes, a file that stays is no problem: the next gateway puts its own file there.
            fs::remove_file(path).ok();
        }
    }
}

/// The name of the folder for a socket that is not in the home.
fn name_elsewhere(home: &Path) -> String {
    let digest = base16ct::lower::encode_string(&Sha256::digest(home.as_os_str().as_bytes()));
    format!("hermes-gw-{}", &digest[..16])
}

/// The socket that the file in this home names. Other users must not be able to choose it: the file, the
/// folder and the socket belong to this user, and only this user can use them.
pub(super) fn private_socket_elsewhere(home: &Path) -> Option<PathBuf> {
    // `NONBLOCK`: another kind of file could let this wait for ever.
    let flags = OFlags::NOFOLLOW | OFlags::NONBLOCK;
    let pointer = fs::OpenOptions::new()
        .read(true)
        .custom_flags(flags.bits().cast_signed())
        .open(home.join("gateway.sock.path"))
        .ok()?;
    let found = pointer.metadata().ok()?;
    if !found.is_file() || !is_mine(&found) || found.mode() & FOR_OTHERS != 0 {
        return None;
    }
    let mut text = String::new();
    pointer
        .take(LONGEST_POINTER + 1)
        .read_to_string(&mut text)
        .ok()
        .filter(|length| *length as u64 <= LONGEST_POINTER)?;
    let path = PathBuf::from(text.trim());
    let folder = path.parent()?;
    let has_our_names = path.is_absolute()
        && path.ends_with(Path::new(&name_elsewhere(home)).join(SOCKET_ELSEWHERE));
    let is_private = || is_private_folder(folder).unwrap_or(false) && check_private(&path).is_ok();
    (privacy::is_private(home) && has_our_names && is_private()).then_some(path)
}

fn fits(path: &Path) -> bool {
    path.as_os_str().len() <= LONGEST_PATH
}

/// The folders for the socket of a home that cannot hold it, the best one first.
fn short_folders() -> Vec<PathBuf> {
    short_folders_with(
        env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from),
        env::temp_dir(),
    )
}

fn short_folders_with(of_user: Option<PathBuf>, temporary: PathBuf) -> Vec<PathBuf> {
    let of_user =
        of_user.filter(|folder| folder.is_absolute() && is_private_folder(folder).unwrap_or(false));
    of_user
        .into_iter()
        .chain([temporary, "/tmp".into()])
        .collect()
}

fn make_private_folder(path: &Path) -> io::Result<()> {
    match DirBuilder::new().mode(ONLY_OWNER_FOLDER).create(path) {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        made => made,
    }
}

fn is_private_folder(path: &Path) -> io::Result<bool> {
    let found = fs::symlink_metadata(path)?;
    Ok(found.is_dir() && is_mine(&found) && found.mode() & FOR_OTHERS == 0)
}

/// Whether the file system cannot have the socket. Some systems have two numbers for this.
fn is_not_supported(error: &io::Error) -> bool {
    Errno::from_io_error(error)
        .is_some_and(|number| [Errno::OPNOTSUPP, Errno::NOTSUP].contains(&number))
}

fn is_mine(found: &fs::Metadata) -> bool {
    found.uid() == rustix::process::getuid().as_raw()
}

fn say_where(path: &Path) {
    let path = path.display();
    tracing::info!(target: "gateway.control_socket", "Gateway control socket listening at {path}");
}

/// Opens a socket that only this user can use, in the place of an old one.
async fn listen(path: &Path) -> io::Result<UnixListener> {
    listen_with(
        path,
        |path| fs::symlink_metadata(path),
        |path| fs::set_permissions(path, Permissions::from_mode(ONLY_OWNER)),
        |path| fs::remove_file(path),
    )
    .await
}

async fn listen_with(
    path: &Path,
    metadata: impl Fn(&Path) -> io::Result<fs::Metadata>,
    chmod: impl Fn(&Path) -> io::Result<()>,
    remove: impl Fn(&Path) -> io::Result<()>,
) -> io::Result<UnixListener> {
    match metadata(path) {
        Ok(old) if old.is_symlink() || !is_mine(&old) => {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        // A gateway that was killed left it.
        Ok(old) => remove(path).map_err(|error| match Errno::from_io_error(&error) {
            Some(Errno::INVAL) if old.file_type().is_socket() => Errno::OPNOTSUPP.into(),
            _ => error,
        })?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let listener = match UnixListener::bind(path) {
        // Some shared folders do not show an old socket.
        Err(error) if error.kind() == io::ErrorKind::AddrInUse && nobody_listens(path).await => {
            remove(path)?;
            UnixListener::bind(path)?
        }
        listener => listener?,
    };
    // `converse` checks the user too, so nobody can use the moment before this line. Some file
    // systems refuse this or ignore it. `check_private` finds both.
    chmod(path).ok();
    if let Err(problem) = check_private(path) {
        drop(listener);
        remove(path).ok();
        return Err(problem);
    }
    Ok(listener)
}

async fn nobody_listens(path: &Path) -> bool {
    match UnixStream::connect(path).await {
        Ok(_) => false,
        Err(error) => matches!(
            error.kind(),
            io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound
        ),
    }
}

/// Checks that the file system keeps the socket private.
fn check_private(path: &Path) -> io::Result<()> {
    let found = fs::symlink_metadata(path)?;
    if !found.file_type().is_socket() || !is_mine(&found) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    if found.mode() & FOR_OTHERS != 0 {
        return Err(Errno::OPNOTSUPP.into());
    }
    Ok(())
}

async fn converse(
    mut stream: UnixStream,
    gateway: Arc<Gateway>,
    plugins: Arc<Plugins>,
) -> io::Result<()> {
    if stream.peer_cred()?.uid() != rustix::process::getuid().as_raw() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    python_gate::wait().await;
    let mut line = Vec::new();
    let mut reader = BufReader::new((&mut stream).take(LONGEST_REQUEST + 1));
    tokio::time::timeout(TIMEOUT, reader.read_until(b'\n', &mut line)).await??;
    // As in Hermes, such a client gets no answer.
    if line.is_empty() || line.len() as u64 > LONGEST_REQUEST {
        return Ok(());
    }
    // The check of the home can ask the system about its accounts, and a plugin takes all the time that it wants. So the
    // answer has no time limit, as in Hermes.
    python_gate::wait().await;
    let connection = stream.as_raw_fd();
    let answered =
        tokio::task::spawn_blocking(move || answer(&gateway, &plugins, connection, &line));
    if let Some(mut reply) = answered.await? {
        python_gate::wait().await;
        reply.push('\n');
        tokio::time::timeout(TIMEOUT, stream.write_all(reply.as_bytes())).await??;
    }
    Ok(())
}

/// The fields of a request. Only `session-ticket` refuses others.
type Request = Map<String, Value>;
const REQUEST_FIELDS: [&str; 4] = ["protocol", "verb", "id", "params"];

/// The parameters of `session-ticket`. A client that asks for more than this gateway has is refused.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TicketParams {
    profile_id: ProfileId,
    instance_id: InstanceId,
    purpose: String,
    #[serde(default = "whole_profile")]
    scope: String,
    /// What to do when the gateway waits for a restart. This gateway never waits for one.
    #[serde(default = "no_wait")]
    restart_wait: String,
}

fn whole_profile() -> String {
    "profile".to_owned()
}

fn no_wait() -> String {
    "refuse".to_owned()
}

#[derive(Serialize)]
struct Reply<'a> {
    ok: bool,
    #[serde(flatten)]
    problem: Request,
    protocol: u32,
    /// Plugins can have names that only Python can hold. The JSON of Python then stays as it is.
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Box<RawValue>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<&'a Value>,
}

impl<'a> Reply<'a> {
    fn new(answer: Result<Box<RawValue>, Request>, id: Option<&'a Value>) -> Self {
        let ok = answer.is_ok();
        let (result, problem) = match answer {
            Ok(result) => (Some(result), Request::new()),
            Err(problem) => (None, problem),
        };
        Self {
            ok,
            problem,
            protocol: PROTOCOL,
            result,
            id,
        }
    }
}

impl fmt::Display for Reply<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&serde_json::to_string(self).map_err(|_| fmt::Error)?)
    }
}

/// The answer about the plugins. It says no for a home of another gateway.
#[derive(Deserialize)]
struct Reload {
    reloaded: bool,
}

/// Why a request has no result.
enum Failure {
    /// The fields that explain the problem.
    Problem(Request),
    /// A plugin raised an error that is no `Exception`, and the client gets no answer.
    Unanswered,
}

impl From<String> for Failure {
    fn from(error: String) -> Self {
        Self::Problem(Request::from_iter([("error".to_owned(), error.into())]))
    }
}

/// Returns nothing when a plugin raised an error that leaves the client without an answer. `connection` is the number of
/// the socket.
fn answer(
    gateway: &Arc<Gateway>,
    plugins: &Plugins,
    connection: RawFd,
    line: &[u8],
) -> Option<String> {
    let (id, answer) = match serde_json::from_slice::<Request>(line) {
        Ok(request) => (
            request.get("id").cloned(),
            handle(gateway, plugins, connection, request),
        ),
        Err(error) => (None, Err(format!("ValueError: {error}").into())),
    };
    let answer = match answer {
        Ok(result) => Ok(result),
        Err(Failure::Problem(problem)) => Err(problem),
        Err(Failure::Unanswered) => return None,
    };
    let id = id.filter(|id| !id.is_null());
    let text = Reply::new(answer, id.as_ref()).to_string();
    if text.len() <= LONGEST_ANSWER {
        return Some(text);
    }
    let is_short = |id: &&Value| match id {
        Value::String(name) => name.chars().count() <= LONGEST_ID,
        Value::Number(number) => number.to_string().len() <= LONGEST_ID,
        _ => false,
    };
    let refusal = Request::from_iter([
        ("error".to_owned(), "response_too_large".into()),
        ("code".to_owned(), "response_too_large".into()),
        ("limit".to_owned(), LONGEST_ANSWER.into()),
    ]);
    Some(Reply::new(Err(refusal), id.as_ref().filter(is_short)).to_string())
}

fn handle(
    gateway: &Arc<Gateway>,
    plugins: &Plugins,
    connection: RawFd,
    request: Request,
) -> Result<Box<RawValue>, Failure> {
    let params = request.get("params").filter(|params| params.is_object());
    let profile = params
        .and_then(|params| params["profile"].as_str())
        .filter(|profile| !profile.is_empty());
    let verb = request.get("verb").unwrap_or(&Value::Null);
    let result = match verb.as_str() {
        Some("identify") => identify(gateway),
        Some("active-work") => active_work(gateway, profile),
        Some("rescan-profiles") => rescan(gateway),
        Some("status") => status(gateway).map_err(|error| error.to_string())?,
        Some("session-ticket") => {
            ticket(gateway, request).map_err(|reason| format!("PermissionError: {reason}"))?
        }
        Some("reconcile-platforms") => reconcile(gateway, params)?,
        Some("relay-link") => {
            let linked = gateway
                .bots
                .link(gateway.home.path(), params.unwrap_or(&Value::Null));
            Handle::current().block_on(linked)
        }
        Some("reload-plugins") => {
            let params = params.map_or_else(|| "{}".to_owned(), Value::to_string);
            let answer = plugins.reload(&params, gateway.platforms().len(), connection);
            let answer = answer.ok_or(Failure::Unanswered)??;
            if serde_json::from_str(answer.get()).is_ok_and(|Reload { reloaded }| reloaded) {
                gateway.reads.now(Moment::Reload);
            }
            return Ok(answer);
        }
        _ => {
            return Err(Failure::Problem(Request::from_iter([
                ("error".to_owned(), format!("unknown verb: {verb}").into()),
                ("supported_verbs".to_owned(), json!(VERBS)),
            ])));
        }
    };
    to_raw_value(&result).map_err(|error| error.to_string().into())
}

/// Takes changed settings of the chat apps at once (`reconcile_platforms_verb` in `gateway/run_platform_reconcile.py`).
fn reconcile(gateway: &Arc<Gateway>, params: Option<&Value>) -> Result<Value, String> {
    let asked = params.map_or(&Value::Null, |params| &params["home"]);
    if is_truthy_value(asked) {
        let user = env::home_dir().unwrap_or_default();
        let asked = expanded(&python_text(asked), &user.to_string_lossy())
            .ok_or("RuntimeError: Could not determine home directory.")?;
        let here = env::current_dir().unwrap_or_default();
        let key = |home: &str| realpath(home, &here.to_string_lossy(), OsFamily::current());
        if key(&asked) != key(&gateway.home.path().to_string_lossy()) {
            return Ok(json!({
                "applied": false,
                "error": "home is not served by this gateway",
                "home": asked,
            }));
        }
    }
    if let Some(app) = gateway.bots.mistake() {
        return Ok(json!({
            "applied": false,
            "error": format!(
                "the settings of {app} had a mistake when this gateway started; restart the gateway"
            ),
        }));
    }
    Handle::current()
        .block_on(gateway.bots.answer_to_changes(gateway))
        .map_err(|problem| problem.to_string())
}

/// `str(Path(path).expanduser())` of Python. `None`: nobody knows the home that the path names.
fn expanded(path: &str, user: &str) -> Option<String> {
    let root = match path.bytes().take_while(|sign| *sign == b'/').count() {
        0 => "",
        2 => "//",
        _ => "/",
    };
    let parts = path
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".");
    let plain = format!("{root}{}", parts.collect::<Vec<_>>().join("/"));
    if plain.is_empty() {
        return Some(".".to_owned());
    }
    let expanded = expanduser(&plain, user, OsFamily::current());
    (!expanded.starts_with('~')).then_some(expanded)
}

/// The program that started this gateway and starts it again when it ends. `None` means a person or
/// a client. The names are those of Hermes.
pub(super) fn supervisor(variable: impl Fn(&str) -> Option<String>) -> Option<&'static str> {
    let is_launchd_job = || {
        ["XPC_SERVICE_NAME", "HERMES_LAUNCHD_LABEL"]
            .into_iter()
            .filter_map(&variable)
            .any(|label| label.starts_with("ai.hermes"))
            || variable("LAUNCHD_SOCKET").is_some()
    };
    // systemd sets this variable for each service that it starts.
    if variable("INVOCATION_ID").is_some() {
        Some("systemd")
    } else if cfg!(target_os = "macos") && is_launchd_job() {
        Some("launchd")
    } else if variable("HERMES_DESKTOP_MANAGED").is_some() {
        Some("desktop")
    } else {
        None
    }
}

fn identify(gateway: &Gateway) -> Value {
    let process = gateway.ownership.process();
    let profile_id = &gateway.identity.profile_id;
    let supervisor = gateway.supervisor;
    let mut identity = json!({
        "protocol": PROTOCOL,
        "kind": process.kind,
        "pid": process.pid,
        "start_time": process.start_time,
        "hermes_home": process.hermes_home,
        "profile": gateway.identity.profile_name,
        // Hermes says `none` here for the desktop app too.
        "supervisor": supervisor.filter(|name| *name != "desktop").unwrap_or("none"),
        "launch_supervisor": supervisor.unwrap_or("manual"),
        "code_sha": null,
        "code_version": super::HERMES_VERSION,
        "instance_id": gateway.identity.instance_id,
        "runtime_protocol": PROTOCOL,
        "authority_epoch": gateway.identity.epoch,
        "api_origin": gateway.origin(),
        "served_profiles": [{"profile_id": profile_id, "home": profile_id}],
        "parked_profiles": {},
    });
    if gateway.is_only_for_chats {
        identity["sessions_only"] = true.into();
    }
    let state = gateway.runtime_state();
    identity["state"] = state.into();
    identity["capabilities"] = if state == "ready" {
        json!(["session-authority-v1"])
    } else {
        json!([])
    };
    if let Some(reason) = gateway.ending.get().and_then(super::Ending::drain_reason) {
        identity["drain_reason"] = reason.into();
    }
    identity
}

/// The turns that a stop would interrupt, of one profile or of all. `hermes gateway stop` shows them.
fn active_work(gateway: &Gateway, profile: Option<&str>) -> Value {
    let pid = gateway.ownership.process().pid;
    let is_ours = profile.is_none_or(|profile| profile == gateway.identity.profile_name);
    let turns = if is_ours {
        turns_of(gateway)
    } else {
        Vec::new()
    };
    let mut work = json!({"active_agents": turns.len(), "active_work": turns, "pid": pid});
    if let Some(profile) = profile {
        work["profile"] = profile.into();
    }
    work
}

/// The turns that run, the ones of the oldest chats first.
pub(super) fn turns_of(gateway: &Gateway) -> Vec<Value> {
    let pid = gateway.ownership.process().pid;
    let mut sessions = gateway.sessions();
    sessions.sort_by(|one, other| one.started_at().total_cmp(&other.started_at()));
    sessions
        .into_iter()
        .filter_map(|session| {
            let (elapsed, idle) = session.running_for()?;
            Some(json!({
                "kind": "chat",
                "session": session.route(),
                "pid": pid,
                "elapsed_s": in_tenths(elapsed),
                "model": session.model(),
                "current_tool": null,
                "idle_s": in_tenths(idle),
            }))
        })
        .chain(std::iter::repeat_n(
            json!({"kind": "api", "pid": pid}),
            gateway.requests_of_programs(),
        ))
        .collect()
}

fn in_tenths(time: Duration) -> f64 {
    (time.as_secs_f64() * 10.0).round() / 10.0
}

/// Another gateway asks this one to look for new profiles. This one always serves only its own, so the
/// other one can run beside it.
fn rescan(gateway: &Gateway) -> Value {
    json!({
        "multiplex": false,
        "added": [],
        "removed": [],
        "rescanned": [],
        "parked": [],
        "reason": "control-socket",
        "served_profiles": [gateway.identity.profile_name],
    })
}

fn status(gateway: &Gateway) -> serde_json::Result<Value> {
    let mut status = serde_json::to_value(gateway.status())?;
    status["protocol"] = PROTOCOL.into();
    status["answered_at"] = super::unix_seconds().into();
    status["answering_pid"] = gateway.ownership.process().pid.into();
    if gateway.is_only_for_chats {
        status["sessions_only"] = true.into();
    }
    Ok(status)
}

/// The texts of the refusals are those of Hermes, because the `hermes` command compares them.
fn ticket(gateway: &Gateway, mut request: Request) -> Result<Value, String> {
    if !privacy::is_private(gateway.home.path()) {
        return Err("authenticated runtime bootstrap unavailable".to_owned());
    }
    let is_known = |field: &String| REQUEST_FIELDS.contains(&field.as_str());
    if request.get("protocol") != Some(&PROTOCOL.into()) || !request.keys().all(is_known) {
        return Err("invalid bootstrap envelope".to_owned());
    }
    let params = request
        .remove("params")
        .and_then(|params| serde_json::from_value::<TicketParams>(params).ok())
        .filter(|params| params.restart_wait == no_wait())
        .ok_or("invalid bootstrap parameters")?;
    let Identity {
        instance_id,
        profile_id,
        ..
    } = &*gateway.identity;
    if params.instance_id != *instance_id {
        return Err("stale runtime instance".to_owned());
    }
    if params.profile_id != *profile_id
        || params.purpose != "interactive"
        || params.scope != "profile"
    {
        return Err("bootstrap binding rejected".to_owned());
    }
    let ticket = gateway.tickets.issue().map_err(|error| error.to_string())?;
    // The client is here, so the time without work begins again.
    gateway.used.notify_one();
    Ok(json!({
        "ticket": ticket,
        "expires_in_seconds": tickets::LIFETIME.as_secs(),
        "instance_id": instance_id,
        "profile_id": profile_id,
        "runtime_protocol": PROTOCOL,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gateway::home::HomeSources;
    use std::{cell::Cell, os::unix::fs::symlink};

    fn home_in(folder: &Path) -> ProfileHome {
        ProfileHome::open(HomeSources {
            profile: None,
            hermes_home: Some(folder.join("home")),
            user_home: None,
        })
        .unwrap()
    }

    fn mode(path: &Path) -> u32 {
        fs::symlink_metadata(path).unwrap().mode() & 0o777
    }

    /// Opens sockets, but not in this home. Such a file system is hard to have in a test.
    fn except_in(home: &ProfileHome) -> impl AsyncFn(&Path) -> io::Result<UnixListener> + Copy {
        async |path| {
            if path.starts_with(home.path()) {
                Err(Errno::OPNOTSUPP.into())
            } else {
                listen(path).await
            }
        }
    }

    /// The case of `test_home_refusing_sockets_listens_on_private_fallback_both_clients_reach` in
    /// Hermes.
    #[tokio::test]
    async fn a_home_without_sockets_has_its_socket_in_a_private_folder() {
        let folder = tempfile::tempdir().unwrap();
        let home = home_in(folder.path());
        let short = [folder.path().to_owned()];
        let pointer = home.path().join("gateway.sock.path");
        for _ in 0..2 {
            let socket = ControlSocket::open_with(&home, &short, except_in(&home))
                .await
                .unwrap();
            let path = PathBuf::from(fs::read_to_string(&pointer).unwrap());
            assert!(path.ends_with("control.sock") && !path.starts_with(home.path()));
            assert_eq!(mode(&path), ONLY_OWNER);
            assert_eq!(mode(path.parent().unwrap()), ONLY_OWNER_FOLDER);
            assert_eq!(mode(&pointer), ONLY_OWNER);
            UnixStream::connect(&path).await.unwrap();
            // Another gateway finds it only while no other user can choose or use it.
            assert_eq!(private_socket_elsewhere(home.path()), Some(path.clone()));
            for shared in [&path, path.parent().unwrap(), &pointer] {
                let private = fs::metadata(shared).unwrap().permissions();
                fs::set_permissions(shared, Permissions::from_mode(0o777)).unwrap();
                assert_eq!(private_socket_elsewhere(home.path()), None);
                fs::set_permissions(shared, private).unwrap();
            }
            drop(socket);
            assert!(!path.exists() && !pointer.exists());
        }

        let other = async |_: &Path| Err(io::ErrorKind::PermissionDenied.into());
        let refused = ControlSocket::open_with(&home, &short, other).await.err();
        assert!(refused.unwrap().path.ends_with("gateway.sock"));
    }

    #[tokio::test]
    async fn a_folder_that_others_can_use_does_not_get_the_socket() {
        let folder = tempfile::tempdir().unwrap();
        let home = home_in(folder.path());
        let short = [folder.path().to_owned()];
        let pointer = home.path().join("gateway.sock.path");

        drop(
            ControlSocket::open_with(&home, &short, except_in(&home))
                .await
                .unwrap(),
        );
        let known = fs::read_dir(folder.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| path != home.path())
            .unwrap();
        fs::set_permissions(&known, Permissions::from_mode(0o755)).unwrap();
        let socket = ControlSocket::open_with(&home, &short, except_in(&home))
            .await
            .unwrap();
        let path = PathBuf::from(fs::read_to_string(&pointer).unwrap());
        assert!(!path.starts_with(&known), "{}", path.display());
        assert_eq!(
            path.parent().unwrap().file_name(),
            known.file_name(),
            "the client needs this name"
        );
        assert_eq!(mode(path.parent().unwrap()), ONLY_OWNER_FOLDER);
        drop(socket);
        assert!(!path.parent().unwrap().parent().unwrap().exists());
    }

    /// The task asked that `reconcile-platforms` refuses another home as in Hermes, which names the path that it read.
    /// The values are those of `str(Path(path).expanduser())` in Python.
    #[test]
    fn a_path_of_a_client_reads_as_in_python() {
        for (path, python) in [
            ("~", Some("/users/ada")),
            ("~/work//a/./b/", Some("/users/ada/work/a/b")),
            ("/a//b", Some("/a/b")),
            ("//a/b", Some("//a/b")),
            ("///a", Some("/a")),
            ("/a/../b", Some("/a/../b")),
            (".", Some(".")),
            ("./a", Some("a")),
            ("a/~", Some("a/~")),
            ("//", Some("//")),
            ("~nobody-has-this-name/a", None),
        ] {
            assert_eq!(expanded(path, "/users/ada").as_deref(), python, "{path}");
        }
    }

    /// The case of `test_unprivate_socket_falls_back_and_recovers_on_restart` in Hermes.
    #[test]
    fn a_socket_that_others_can_use_is_a_file_system_without_sockets() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("socket");
        let _listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        fs::set_permissions(&path, Permissions::from_mode(0o755)).unwrap();
        let problem = check_private(&path).unwrap_err();
        assert!(is_not_supported(&problem));
        fs::set_permissions(&path, Permissions::from_mode(ONLY_OWNER)).unwrap();
        check_private(&path).unwrap();
        let file = folder.path().join("file");
        fs::write(&file, "").unwrap();
        assert!(check_private(&file).is_err());
    }

    /// The case of `test_unprivate_socket_falls_back_and_recovers_on_restart` in Hermes.
    #[tokio::test]
    async fn unprivate_sockets_close_and_fall_back_even_when_the_inode_stays() {
        for refuses_chmod in [false, true] {
            for retained_inode in [false, true] {
                let folder = tempfile::tempdir().unwrap();
                let home = home_in(folder.path());
                let direct = home.path().join("gateway.sock");
                let pointer = home.path().join("gateway.sock.path");
                let chmod_attempts = Cell::new(0);
                let mut retained_identity = None;
                let listen = async |path: &Path| {
                    listen_with(
                        path,
                        |path| fs::symlink_metadata(path),
                        |path| {
                            if path == direct {
                                chmod_attempts.set(chmod_attempts.get() + 1);
                                fs::set_permissions(path, Permissions::from_mode(0o755))?;
                                if refuses_chmod {
                                    return Err(Errno::INVAL.into());
                                }
                                Ok(())
                            } else {
                                fs::set_permissions(path, Permissions::from_mode(ONLY_OWNER))
                            }
                        },
                        |path| {
                            if path == direct && retained_inode && chmod_attempts.get() > 0 {
                                Err(Errno::INVAL.into())
                            } else {
                                fs::remove_file(path)
                            }
                        },
                    )
                    .await
                };
                for _ in 0..2 {
                    let socket =
                        ControlSocket::open_with(&home, &[folder.path().to_owned()], &listen)
                            .await
                            .unwrap();
                    let path = PathBuf::from(fs::read_to_string(&pointer).unwrap());
                    assert_ne!(path, direct);
                    assert_eq!(mode(&path), ONLY_OWNER);
                    assert_eq!(mode(path.parent().unwrap()), ONLY_OWNER_FOLDER);
                    assert_eq!(mode(&pointer), ONLY_OWNER);
                    let mut client = UnixStream::connect(&path).await.unwrap();
                    let (mut accepted, _) =
                        socket.listener.as_ref().unwrap().accept().await.unwrap();
                    client.write_all(b"private").await.unwrap();
                    let mut message = [0; 7];
                    accepted.read_exact(&mut message).await.unwrap();
                    assert_eq!(&message, b"private");
                    tokio::time::timeout(TIMEOUT, async {
                        while !nobody_listens(&direct).await {
                            tokio::task::yield_now().await;
                        }
                    })
                    .await
                    .unwrap();
                    if retained_inode {
                        let found = fs::symlink_metadata(&direct).unwrap();
                        let identity = (found.dev(), found.ino());
                        assert_eq!(*retained_identity.get_or_insert(identity), identity);
                    }
                    drop(socket);
                    assert!(!path.exists() && !pointer.exists());
                    assert_eq!(direct.exists(), retained_inode);
                }
                assert_eq!(chmod_attempts.get(), if retained_inode { 1 } else { 2 });
            }
        }
    }

    /// The case of `test_unstatable_socket_in_home_is_replaced_only_when_stale` in Hermes.
    #[tokio::test]
    async fn a_hidden_socket_is_replaced_only_when_nobody_listens() {
        for live in [false, true] {
            let folder = tempfile::tempdir().unwrap();
            let home = home_in(folder.path());
            let direct = home.path().join("gateway.sock");
            let old = UnixListener::bind(&direct).unwrap();
            let inode = fs::symlink_metadata(&direct).unwrap().ino();
            let old = if live {
                Some(old)
            } else {
                drop(old);
                // Another test can start a program now. For a moment, that one has the socket too.
                while !nobody_listens(&direct).await {
                    tokio::task::yield_now().await;
                }
                None
            };
            let hidden = Cell::new(true);
            let listen = async |path: &Path| {
                listen_with(
                    path,
                    |path| {
                        if path == direct && hidden.get() {
                            Err(io::ErrorKind::NotFound.into())
                        } else {
                            fs::symlink_metadata(path)
                        }
                    },
                    |path| fs::set_permissions(path, Permissions::from_mode(ONLY_OWNER)),
                    |path| {
                        fs::remove_file(path)?;
                        hidden.set(false);
                        Ok(())
                    },
                )
                .await
            };
            let opened = ControlSocket::open_with(&home, &[folder.path().to_owned()], listen).await;
            if live {
                let error = opened.err().unwrap();
                assert_eq!(error.path, direct);
                assert_eq!(error.source.kind(), io::ErrorKind::AddrInUse);
                assert_eq!(fs::symlink_metadata(&direct).unwrap().ino(), inode);
                UnixStream::connect(&direct).await.unwrap();
            } else {
                let socket = opened.unwrap();
                assert_eq!(mode(&direct), ONLY_OWNER);
                UnixStream::connect(&direct).await.unwrap();
                drop(socket);
                assert!(!direct.exists());
            }
            assert_eq!(hidden.get(), live);
            assert!(!home.path().join("gateway.sock.path").exists());
            drop(old);
        }
    }

    /// The case of `test_long_home_prefers_the_private_runtime_dir` in Hermes.
    #[tokio::test]
    async fn only_a_private_runtime_directory_is_preferred_for_a_long_home() {
        let folder = tempfile::tempdir().unwrap();
        let home = home_in(&folder.path().join("long".repeat(40)));
        let runtime = folder.path().join("runtime");
        let temporary = folder.path().join("temp");
        fs::create_dir(&runtime).unwrap();
        fs::create_dir(&temporary).unwrap();
        for (permissions, expected) in [(0o700, &runtime), (0o755, &temporary)] {
            fs::set_permissions(&runtime, Permissions::from_mode(permissions)).unwrap();
            let short = short_folders_with(Some(runtime.clone()), temporary.clone());
            let socket = ControlSocket::open_with(&home, &short, listen)
                .await
                .unwrap();
            let pointer = home.path().join("gateway.sock.path");
            let path = PathBuf::from(fs::read_to_string(&pointer).unwrap());
            assert_eq!(path.parent().unwrap().parent().unwrap(), expected);
            assert_eq!(mode(&path), ONLY_OWNER);
            UnixStream::connect(&path).await.unwrap();
            drop(socket);
            assert!(!path.exists() && !pointer.exists());
        }
    }

    /// The case of `test_stale_socket_file_is_replaced_on_bind` in Hermes, and the checks before it.
    #[tokio::test]
    async fn an_old_file_is_replaced_and_a_link_is_not() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("gateway.sock");
        fs::write(&path, "").unwrap();
        drop(listen(&path).await.unwrap());
        assert!(path.exists(), "a killed gateway leaves its socket");
        let listener = listen(&path).await.unwrap();
        assert_eq!(mode(&path), ONLY_OWNER);
        assert!(!nobody_listens(&path).await);
        drop(listener);
        // A program that another test starts can hold a copy of the socket for a moment.
        let closed = async {
            while !nobody_listens(&path).await {
                tokio::task::yield_now().await;
            }
        };
        tokio::time::timeout(TIMEOUT, closed).await.unwrap();

        let link = folder.path().join("link");
        symlink(folder.path().join("target"), &link).unwrap();
        assert_eq!(
            listen(&link).await.unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        assert!(link.is_symlink());
    }
}
