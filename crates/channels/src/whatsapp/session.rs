//! On-disk files visible to the CLI, dashboard and standalone senders.
//! The library's private store moves together with this session on re-pair.
use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    net::{Ipv4Addr, TcpListener},
    path::{Component, Path, PathBuf},
    sync::Arc,
};

use base64::{Engine as _, prelude::BASE64_URL_SAFE_NO_PAD};
use serde_json::{Value, json};
use tempfile::NamedTempFile;
use tracing::{debug, warn};

use super::{LOG, WhatsAppSettings};
use crate::{ConnectError, python};

const PORT_FILE: &str = "platforms/whatsapp/bridge_port";
pub(super) const DATABASE: &str = "whatsapp.db";
pub(super) const TOKEN_FILE: &str = ".bridge-token";
pub(super) const FINGERPRINT_FILE: &str = "bridge.env-fingerprint";
const LOG_LIMIT: u64 = 5 * 1024 * 1024;

pub(super) fn fatal(
    code: &'static str,
    text: impl Into<String>,
    is_retryable: bool,
) -> ConnectError {
    ConnectError::Fatal {
        code,
        text: text.into(),
        is_retryable,
    }
}

pub(super) fn not_paired() -> ConnectError {
    fatal(
        "whatsapp_not_paired",
        "WhatsApp enabled but not paired — pair from the dashboard or run `ferrmes whatsapp`.",
        false,
    )
}

pub(super) fn storage_error(reason: impl std::fmt::Display) -> ConnectError {
    fatal(
        "whatsapp_bridge_exited",
        format!("Failed to start bridge: {reason}"),
        true,
    )
}

fn conflict(reason: impl std::fmt::Display) -> ConnectError {
    fatal(
        "whatsapp_bridge_conflict",
        format!(
            "{reason}. Set platforms.whatsapp.extra.bridge_port to a distinct free port; or stop the process holding it."
        ),
        false,
    )
}

fn occupied(path: &Path) -> bool {
    match fs::read_dir(path) {
        Ok(mut entries) => entries.next().is_some(),
        Err(error) => error.kind() != io::ErrorKind::NotFound,
    }
}

/// The folder of an older Hermes if it is there and has something in it, and the one of today otherwise.
#[must_use]
pub fn legacy_or(home: &Path, legacy: &str, today: &str) -> PathBuf {
    let legacy = home.join(legacy);
    if occupied(&legacy) {
        legacy
    } else {
        home.join(today)
    }
}

pub(super) fn directory(
    home: &Path,
    custom: Option<&str>,
    user: Option<&str>,
) -> Result<PathBuf, ConnectError> {
    let path = match custom {
        Some(name) => match (name, user) {
            ("~", Some(base)) => PathBuf::from(base),
            (s, Some(base)) if s.starts_with("~/") => Path::new(base).join(&s[2..]),
            ("", _) => PathBuf::from("."),
            _ => PathBuf::from(name),
        },
        None => legacy_or(home, "whatsapp/session", "platforms/whatsapp/session"),
    };
    // abspath removes '..' but does not resolve symlinks.
    let mut normalized = PathBuf::new();
    for part in std::path::absolute(path)
        .map_err(storage_error)?
        .components()
    {
        match part {
            Component::ParentDir => {
                normalized.pop();
            }
            Component::CurDir => (),
            _ => normalized.push(part),
        }
    }
    Ok(normalized)
}

fn port_value(text: &str, record: Option<&Path>) -> Result<u16, String> {
    let text = python::strip(text.trim_start_matches('\u{feff}'));
    let n = python::parse_int(text).map_err(|error| {
        record.map_or(error, |path| {
            format!(
                "Bridge port record {} is not a port number; delete it to allocate a new port",
                path.display()
            )
        })
    })?;
    n.parse()
        .ok()
        .filter(|n| *n != 0)
        .ok_or_else(|| format!("Invalid bridge port {n}"))
}

fn recorded_port(home: &Path) -> Result<Option<u16>, String> {
    let record = home.join(PORT_FILE);
    match fs::read_to_string(&record) {
        Ok(text) => port_value(&text, Some(&record)).map(Some),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

pub(super) fn standalone_port(home: &Path, explicit: Option<&Value>) -> Result<u16, String> {
    if let Some(value) = explicit.filter(|v| !v.is_null()) {
        return port_value(&python::json_str(value), None);
    }
    Ok(recorded_port(home)?.unwrap_or(3000))
}

fn allocate(home: &Path) -> Result<TcpListener, ConnectError> {
    let mut claimed = BTreeSet::new();
    let parent = home
        .parent()
        .ok_or_else(|| conflict("Missing profile directory"))?;
    for sibling in fs::read_dir(parent).map_err(conflict)? {
        let other = sibling.map_err(conflict)?.path();
        if other != home
            && let Ok(Some(port)) = recorded_port(&other)
        {
            claimed.insert(port);
        }
    }
    for port in 3001..=3999 {
        if !claimed.contains(&port)
            && let Ok(listener) = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
        {
            if !home.is_dir() {
                return Err(conflict(format!("{} does not exist", home.display())));
            }
            ferrmes_storage::make_profile_dir(&home.join("platforms/whatsapp"), Some(home))
                .map_err(conflict)?;
            atomic_file(&home.join(PORT_FILE), port.to_string().as_bytes()).map_err(conflict)?;
            return Ok(listener);
        }
    }
    Err(conflict("No free bridge port in 3001..3999"))
}

/// The listener remains bound after allocation, so a second starting
/// profile cannot race the first one between its probe and its bind.
pub(super) fn bind(
    settings: &WhatsAppSettings,
) -> Result<TcpListener, (Option<u16>, ConnectError)> {
    let mut port = settings.port;
    if settings.is_secondary() {
        if let Some(error) = &settings.port_error {
            return Err((None, conflict(error)));
        }
        if settings.port_source == super::settings::PortSource::Profile {
            let Some(recorded) =
                recorded_port(&settings.home).map_err(|error| (None, conflict(error)))?
            else {
                return allocate(&settings.home).map_err(|error| (None, error));
            };
            port = recorded;
        }
    }
    TcpListener::bind((Ipv4Addr::LOCALHOST, port)).map_err(|error| {
        if error.kind() != io::ErrorKind::AddrInUse {
            return (None,conflict(error));
        }
        if settings.is_secondary() {
            return (owner(&settings.session,port).map(|_|port),conflict(format!("Bridge port {port} is bound by a process this profile does not own")));
        }
        (Some(port),fatal("whatsapp_bridge_foreign_session", format!(
            "Port {port} is held by a WhatsApp bridge (or another process) that cannot prove this session's token, most likely another profile's bridge; nothing on port {port} was stopped. Give this profile its own port via platforms.whatsapp.extra.bridge_port (one distinct bridge_port per profile)."
        ), false))
    })
}

pub(super) fn private(settings: &WhatsAppSettings) -> bool {
    let read = &settings.source.read;
    crate::atomic::managed(&settings.home, read("HERMES_MANAGED")).is_none()
        && ![
            "HERMES_CONTAINER",
            "HERMES_SKIP_CHMOD",
            "KUBERNETES_SERVICE_HOST",
        ]
        .iter()
        .any(|name| read(name).is_some_and(|s| !s.is_empty()))
        && !crate::atomic::container()
}

fn append(path: &Path, private: bool) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    if private {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let file = options.open(path)?;
    #[cfg(unix)]
    if private {
        use std::os::unix::fs::PermissionsExt as _;
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    Ok(file)
}

pub(super) fn protect(dir: &Path, private: bool) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    if private {
        use std::os::unix::fs::DirBuilderExt as _;
        builder.mode(0o700);
    }
    builder.create(dir)?;
    #[cfg(unix)]
    if private {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

pub(super) fn prepare(dir: &Path, private: bool) -> io::Result<()> {
    protect(dir, private)?;
    // SQLite creates journal and WAL files with the mode of the database.
    drop(append(&dir.join(DATABASE), private)?);
    Ok(())
}

pub(super) fn atomic_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("missing session path"))?;
    let mut temp = NamedTempFile::new_in(parent)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

pub(super) fn record_account(dir: &Path, id: &str, name: &str, account: &Value) -> io::Result<()> {
    let creds = json!({"me":{"id": id, "name":name}, "account": account});
    atomic_file(&dir.join("creds.json"), &serde_json::to_vec(&creds)?)
}

pub(super) fn record_mapping(dir: &Path, phone: &str, lid: &str) -> io::Result<()> {
    for value in [phone, lid] {
        if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Invalid WhatsApp identity mapping",
            ));
        }
    }
    for (name, value) in [
        (format!("lid-mapping-{phone}.json"), lid),
        (format!("lid-mapping-{lid}_reverse.json"), phone),
    ] {
        let path = dir.join(name);
        let bytes = serde_json::to_vec(value)?;
        if !fs::read(&path).is_ok_and(|s| s == bytes) {
            atomic_file(&path, &bytes)?;
        }
    }
    Ok(())
}

/// A legacy bridge's credentials alone cannot open the native key store.
pub(super) fn paired(dir: &Path) -> bool {
    if !dir.join(DATABASE).metadata().is_ok_and(|m| m.len() > 0) {
        return false;
    }
    let Ok(text) = fs::read_to_string(dir.join("creds.json")) else {
        return false;
    };
    serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}'))
        .is_ok_and(|v| v["me"]["id"].as_str().is_some_and(|id| !id.is_empty()))
}

fn token(dir: &Path) -> io::Result<String> {
    let lock = append(&dir.join(".bridge-token.lock"), true)?;
    lock.lock()?;
    let value = BASE64_URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>());
    atomic_file(&dir.join(TOKEN_FILE), value.as_bytes())?;
    Ok(value)
}

fn tighten_log(dir: &Path, private: bool) -> io::Result<()> {
    let path = dir.with_file_name("bridge.log");
    if path.exists() && private {
        drop(append(&path, true)?);
    }
    Ok(())
}

pub(super) fn protect_existing(settings: &WhatsAppSettings) -> io::Result<()> {
    if private(settings) {
        protect(&settings.session, true)?;
        tighten_log(&settings.session, true)?;
    }
    Ok(())
}

fn log_file(dir: &Path, private: bool) -> io::Result<File> {
    tighten_log(dir, private)?;
    let path = dir.with_file_name("bridge.log");
    if path.metadata().is_ok_and(|m| m.len() > LOG_LIMIT)
        && let Err(error) = fs::rename(&path, path.with_file_name("bridge.log.1"))
    {
        debug!(target: LOG, "WhatsApp log rotation: {error}");
    }
    append(&path, private)
}

fn owner(dir: &Path, port: u16) -> Option<(i32, String)> {
    let identity = fs::read_to_string(dir.join("bridge.pid")).ok()?;
    let mut lines = identity.trim_start_matches('\u{feff}').lines();
    let pid = lines.next()?.trim().parse::<i32>().ok()?;
    let recorded_ticks = lines.next()?.trim().parse::<u64>().ok()?;
    if pid <= 0 || lines.next()?.trim().parse::<u16>().ok()? != port {
        return None;
    }
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    (stat
        .rsplit_once(") ")?
        .1
        .split_whitespace()
        .nth(19)?
        .parse::<u64>()
        .ok()?
        == recorded_ticks)
        .then_some((pid, identity))
}

fn pid(port: u16) -> String {
    let pid = std::process::id();
    if let Ok(stat) = fs::read_to_string("/proc/self/stat")
        && let Some((_, fields)) = stat.rsplit_once(") ")
        && let Some(ticks) = fields.split_whitespace().nth(19)
    {
        return format!("{pid}\n{ticks}\n{port}");
    }
    pid.to_string()
}

#[cfg(target_os = "linux")]
pub(super) fn retire_legacy(dir: &Path, port: u16) -> Option<()> {
    use rustix::event::{PollFd, PollFlags, poll};
    use rustix::process::{Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal};
    use std::os::unix::fs::MetadataExt as _;
    let path = dir.join("bridge.pid");
    let (pid, identity) = owner(dir, port)?;
    if pid <= 1 || pid.cast_unsigned() == std::process::id() {
        return None;
    }
    let handle = pidfd_open(Pid::from_raw(pid)?, PidfdFlags::empty()).ok()?;
    let root = PathBuf::from(format!("/proc/{pid}"));
    if root.metadata().ok()?.uid() != rustix::process::geteuid().as_raw()
        || fs::read_link(root.join("ns/net")).ok()? != fs::read_link("/proc/self/ns/net").ok()?
        || fs::read_link(root.join("exe")).ok()?.file_name()? != "node"
        || owner(dir, port)?.1 != identity
    {
        return None;
    }
    let args = fs::read_to_string(root.join("cmdline")).ok()?;
    let mut args = args.split('\0').skip(1);
    if !Path::new(args.next()?).ends_with("whatsapp-bridge/bridge.js")
        || args.next()? != "--port"
        || args.next()?.parse::<u16>().ok()? != port
        || args.next()? != "--session"
        || Path::new(args.next()?) != dir
    {
        return None;
    }
    let local = format!("0100007F:{port:04X}");
    let sockets = fs::read_to_string(root.join("net/tcp")).ok()?;
    let mut listeners = sockets.lines().filter_map(|line| {
        let mut fields = line.split_whitespace();
        (fields.nth(1)? == local && fields.nth(1)? == "0A")
            .then(|| fields.nth(5))
            .flatten()
    });
    let socket = format!("socket:[{}]", listeners.next()?);
    if listeners.next().is_some()
        || !fs::read_dir(root.join("fd"))
            .ok()?
            .flatten()
            .any(|fd| fs::read_link(fd.path()).is_ok_and(|link| link == Path::new(&socket)))
    {
        return None;
    }
    let mut fds = [PollFd::new(&handle, PollFlags::IN)];
    pidfd_send_signal(&handle, Signal::TERM).ok()?;
    let timeout = std::time::Duration::from_secs(5).try_into().ok()?;
    if poll(&mut fds, Some(&timeout)).ok()? == 0 || !fds[0].revents().contains(PollFlags::IN) {
        return None;
    }
    if fs::read_to_string(&path).ok()? == identity {
        fs::remove_file(path).ok()?;
    }
    Some(())
}

pub(super) struct Files {
    pub(super) token: String,
    pub(super) log: Arc<File>,
    pid: PathBuf,
}

impl Files {
    pub(super) fn start(settings: &WhatsAppSettings, port: u16) -> io::Result<Self> {
        Self::open(settings, port, private(settings))
    }

    fn open(settings: &WhatsAppSettings, port: u16, private: bool) -> io::Result<Self> {
        let dir = &settings.session;
        prepare(dir, private)?;
        let log = log_file(dir, private)?;
        let token = token(dir)?;
        let pid_path = dir.join("bridge.pid");
        atomic_file(
            &dir.join(FINGERPRINT_FILE),
            settings.fingerprint()?.as_bytes(),
        )?;
        atomic_file(&pid_path, pid(port).as_bytes())?;
        Ok(Self {
            token,
            log: Arc::new(log),
            pid: pid_path,
        })
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_file(&self.pid)
            && error.kind() != io::ErrorKind::NotFound
        {
            warn!(target: LOG, "Could not remove WhatsApp bridge.pid: {error}");
        }
    }
}

#[cfg(test)]
#[path = "tests/session.rs"]
mod tests;
