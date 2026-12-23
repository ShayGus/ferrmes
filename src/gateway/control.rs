//! The control socket: a Unix socket found through the home. It takes one JSON line and sends one back.
//!
//! The `hermes` command finds the gateway here, and gets a ticket for the WebSocket here.

use std::{
    env, fs,
    fs::{DirBuilder, Permissions},
    io::{self, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, FileTypeExt, PermissionsExt},
    },
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use serde::Deserialize;
use serde_json::{Value, json, value::RawValue};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{UnixListener, UnixStream},
};

use super::{
    Gateway, Identity,
    home::ProfileHome,
    ids::{InstanceId, ProfileId},
    ownership::replace_file,
    tickets,
    wire::AUTHORITY_EPOCH,
};

const PROTOCOL: u32 = 1;
/// The system cuts longer paths of sockets. Hermes uses the same limit.
const LONGEST_PATH: usize = 100;
const LONGEST_REQUEST: u64 = 64 * 1024;
const TIMEOUT: Duration = Duration::from_secs(2);
const ONLY_OWNER: u32 = 0o600;
const ONLY_OWNER_FOLDER: u32 = 0o700;

#[derive(Debug, thiserror::Error)]
#[error("cannot open the control socket {path}", path = .path.display())]
pub(crate) struct ControlError {
    path: PathBuf,
    source: io::Error,
}

/// The open socket and its files. The files are removed when this value is dropped.
pub(super) struct ControlSocket {
    listener: UnixListener,
    files: Vec<PathBuf>,
    /// The folder of a socket that is not in the home.
    _folder: Option<TempDir>,
}

impl ControlSocket {
    /// Opens the socket. The caller must own the home, because an old socket is replaced.
    pub(super) fn open(home: &ProfileHome) -> Result<Self, ControlError> {
        let direct = home.path().join("gateway.sock");
        if fits(&direct) {
            let listener = bind(&direct).map_err(|source| ControlError {
                path: direct.clone(),
                source,
            })?;
            return Ok(Self {
                listener,
                files: vec![direct],
                _folder: None,
            });
        }
        let pointer = home.path().join("gateway.sock.path");
        Self::open_elsewhere(home, &pointer).map_err(|source| ControlError {
            path: pointer,
            source,
        })
    }

    /// Opens the socket in a new folder with a short path, and writes the path in the home.
    fn open_elsewhere(home: &ProfileHome, pointer: &Path) -> io::Result<Self> {
        // The client finds the socket only if the folder and the socket have these names.
        let digest =
            base16ct::lower::encode_string(&Sha256::digest(home.path().as_os_str().as_bytes()));
        let name = format!("hermes-gw-{}/control.sock", &digest[..16]);
        let new_folder = |parent: &Path| tempfile::Builder::new().prefix("hgw-").tempdir_in(parent);
        let mut folder = new_folder(&env::temp_dir())?;
        if !fits(&folder.path().join(&name)) {
            folder = new_folder(Path::new("/tmp"))?;
        }
        let path = folder.path().join(&name);
        if let Some(parent) = path.parent() {
            DirBuilder::new().mode(ONLY_OWNER_FOLDER).create(parent)?;
        }
        let listener = bind(&path)?;
        replace_file(pointer, |file| file.write_all(path.as_os_str().as_bytes()))?;
        Ok(Self {
            listener,
            files: vec![pointer.to_owned(), path],
            _folder: Some(folder),
        })
    }

    /// Answers requests until the future is dropped.
    pub(super) async fn serve(&self, gateway: &Arc<Gateway>) -> ! {
        loop {
            match self.listener.accept().await {
                Ok((stream, _)) => {
                    let gateway = Arc::clone(gateway);
                    // The task ends by itself after the timeout.
                    tokio::spawn(async move {
                        match tokio::time::timeout(TIMEOUT, converse(stream, &gateway)).await {
                            Ok(Ok(())) => {}
                            Ok(Err(error)) => tracing::debug!(%error, "a control request failed"),
                            Err(_) => tracing::debug!("a control request was too slow"),
                        }
                    });
                }
                Err(error) => {
                    // For example, too many files are open. That can pass.
                    tracing::warn!(%error, "the control socket cannot take a connection");
                    tokio::time::sleep(TIMEOUT).await;
                }
            }
        }
    }
}

impl Drop for ControlSocket {
    fn drop(&mut self) {
        for path in &self.files {
            if let Err(error) = fs::remove_file(path) {
                tracing::warn!(%error, path = %path.display(), "cannot remove a file");
            }
        }
    }
}

fn fits(path: &Path) -> bool {
    path.as_os_str().len() <= LONGEST_PATH
}

fn bind(path: &Path) -> io::Result<UnixListener> {
    match fs::symlink_metadata(path) {
        // A gateway that was killed left it.
        Ok(old) if old.file_type().is_socket() => fs::remove_file(path)?,
        Ok(_) => return Err(io::ErrorKind::AlreadyExists.into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let listener = UnixListener::bind(path)?;
    // `converse` checks the user too, so nobody can use the moment before this line.
    fs::set_permissions(path, Permissions::from_mode(ONLY_OWNER))?;
    Ok(listener)
}

async fn converse(mut stream: UnixStream, gateway: &Gateway) -> io::Result<()> {
    if stream.peer_cred()?.uid() != rustix::process::getuid().as_raw() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let mut line = Vec::new();
    BufReader::new((&mut stream).take(LONGEST_REQUEST))
        .read_until(b'\n', &mut line)
        .await?;
    let mut reply = answer(gateway, &line).to_string();
    reply.push('\n');
    stream.write_all(reply.as_bytes()).await
}

#[derive(Deserialize)]
struct Request<'a> {
    protocol: Option<Value>,
    verb: Value,
    id: Option<Value>,
    #[serde(borrow)]
    params: Option<&'a RawValue>,
}

/// The parameters of `session-ticket`. A client that asks for more than this gateway has is refused.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TicketParams {
    profile_id: ProfileId,
    instance_id: InstanceId,
    purpose: String,
    #[serde(default = "whole_profile")]
    scope: String,
    /// What to do when the gateway waits for a restart. This gateway never does that.
    #[expect(
        dead_code,
        reason = "the client can send it, so it must not be refused"
    )]
    restart_wait: Option<String>,
}

fn whole_profile() -> String {
    "profile".to_owned()
}

fn answer(gateway: &Gateway, line: &[u8]) -> Value {
    let (id, answer) = match serde_json::from_slice::<Request<'_>>(line) {
        Ok(mut request) => (request.id.take(), handle(gateway, &request)),
        Err(error) => (None, Err(json!({"error": format!("ValueError: {error}")}))),
    };
    let mut reply = match answer {
        Ok(result) => json!({"ok": true, "result": result}),
        Err(mut problem) => {
            problem["ok"] = false.into();
            problem
        }
    };
    reply["protocol"] = PROTOCOL.into();
    if let Some(id) = id {
        reply["id"] = id;
    }
    reply
}

/// Returns the result, or the fields that explain the problem.
fn handle(gateway: &Gateway, request: &Request<'_>) -> Result<Value, Value> {
    match request.verb.as_str() {
        Some("identify") => Ok(identify(gateway)),
        Some("status") => status(gateway).map_err(|error| json!({"error": error.to_string()})),
        Some("session-ticket") => ticket(gateway, request)
            .map_err(|reason| json!({"error": format!("PermissionError: {reason}")})),
        _ => Err(json!({
            "error": format!("unknown verb: {}", request.verb),
            "supported_verbs": ["identify", "status"],
        })),
    }
}

fn identify(gateway: &Gateway) -> Value {
    let process = gateway.ownership.process();
    let profile_id = &gateway.identity.profile_id;
    // systemd sets this variable for each service that it starts.
    let has_systemd = env::var_os("INVOCATION_ID").is_some_and(|id| !id.is_empty());
    let mut identity = json!({
        "protocol": PROTOCOL,
        "kind": process.kind,
        "pid": process.pid,
        "start_time": process.start_time,
        "hermes_home": process.hermes_home,
        "profile": gateway.identity.profile_name,
        "supervisor": if has_systemd { "systemd" } else { "none" },
        "launch_supervisor": if has_systemd { "systemd" } else { "manual" },
        "code_sha": null,
        "code_version": super::HERMES_VERSION,
        "sessions_only": true,
        "instance_id": gateway.identity.instance_id,
        "runtime_protocol": PROTOCOL,
        "authority_epoch": AUTHORITY_EPOCH,
        "api_origin": gateway.origin(),
        "served_profiles": [{"profile_id": profile_id, "home": profile_id}],
        "parked_profiles": {},
    });
    match gateway.ending.get() {
        None => {
            identity["state"] = "ready".into();
            identity["capabilities"] = json!(["session-authority-v1"]);
        }
        Some(ending) => {
            identity["state"] = "draining".into();
            identity["capabilities"] = json!([]);
            identity["drain_reason"] = ending.drain_reason().into();
        }
    }
    identity
}

fn status(gateway: &Gateway) -> serde_json::Result<Value> {
    let mut status = serde_json::to_value(gateway.ownership.status())?;
    status["protocol"] = PROTOCOL.into();
    status["answered_at"] = super::unix_seconds().into();
    status["answering_pid"] = gateway.ownership.process().pid.into();
    status["sessions_only"] = true.into();
    Ok(status)
}

/// The texts of the refusals are those of Hermes, because the `hermes` command compares them.
fn ticket(gateway: &Gateway, request: &Request<'_>) -> Result<Value, String> {
    if request.protocol != Some(PROTOCOL.into()) {
        return Err("invalid bootstrap envelope".to_owned());
    }
    let params = request.params.map_or("null", RawValue::get);
    let params: TicketParams =
        serde_json::from_str(params).map_err(|_| "invalid bootstrap parameters".to_owned())?;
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
