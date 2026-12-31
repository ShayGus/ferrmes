//! Cross-profile reservations in `gateway/status.py` and `status_scoped_locks.py`.
//! Text from Hermes Agent v1.0.8, copyright 2025 Nous Research, MIT
//! (test-kit/HERMES-LICENSE). The gateway, not an adapter, owns replacement.

use std::env;
use std::fs::{self, File};
use std::io::{self, Write as _};
use std::os::unix::fs::{DirBuilderExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};
use std::process;
use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicBool, Ordering},
};

use chrono::{SecondsFormat, Utc};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use tempfile::NamedTempFile;
use tokio::task::spawn_blocking;
use tracing::warn;

use crate::{ConnectError, Platform, python::strip};

/// A live local process named by a cross-profile lock. The gateway must
/// establish that its PID file, process start time, command and home all
/// agree before replacing it. A lock file alone is insufficient authority.
#[derive(Debug)]
pub struct ScopedLockOwner {
    pub pid: u32,
    pub start_time: u64,
    pub home: PathBuf,
}

type Replace = Box<dyn Fn(&ScopedLockOwner) -> bool + Send + Sync>;

#[derive(Default)]
struct Permission {
    replace: OnceLock<Replace>,
    used: AtomicBool,
}

/// One per adapter. Copies share the one-shot `--replace` permission.
#[derive(Clone)]
pub(crate) struct PlatformLock {
    pub(crate) process_owner: bool,
    directory: Option<PathBuf>,
    user_home: Option<PathBuf>,
    suffix: String,
    permission: Arc<Permission>,
}

struct Resource {
    name: &'static str,
    description: &'static str,
    code: &'static str,
    platform: Platform,
    hash: String,
}

pub(crate) struct Lease(Option<PathBuf>);

fn fatal(code: &'static str, text: impl Into<String>) -> ConnectError {
    ConnectError::Fatal {
        code,
        text: text.into(),
        is_retryable: true,
    }
}

impl PlatformLock {
    pub(crate) fn read(variable: &dyn Fn(&str) -> Option<String>) -> Self {
        let path = |name| variable(name).filter(|s| !s.is_empty()).map(PathBuf::from);
        let user_home = path("HOME").or_else(env::home_dir);
        let state = path("XDG_STATE_HOME")
            .filter(|p| p.is_absolute())
            .or_else(|| user_home.as_ref().map(|p| p.join(".local/state")));
        let directory = path("HERMES_GATEWAY_LOCK_DIR")
            .or_else(|| state.map(|p| p.join("hermes/gateway-locks")));
        let suffix = variable("HERMES_DATA_DIR_SUFFIX").unwrap_or_default();
        Self {
            process_owner: false,
            directory,
            user_home,
            suffix,
            permission: Arc::default(),
        }
    }

    pub(crate) fn allow_takeover(
        &self,
        replace: impl Fn(&ScopedLockOwner) -> bool + Send + Sync + 'static,
    ) {
        self.permission.replace.get_or_init(|| Box::new(replace));
    }

    pub(crate) async fn acquire(
        &self,
        platform: Platform,
        home: &Path,
        identity: &str,
    ) -> Result<Lease, ConnectError> {
        let (name, description, code) = match platform {
            Platform::Telegram => (
                "telegram-bot-token",
                "Telegram bot token",
                "telegram-bot-token_lock",
            ),
            Platform::WhatsApp => (
                "whatsapp-session",
                "WhatsApp session",
                "whatsapp-session_lock",
            ),
            _ => return Err(fatal("platform_lock", "Unknown scoped lock")),
        };
        let hash = base16ct::lower::encode_string(&Sha256::digest(identity.as_bytes())[..8]);
        let resource = Resource {
            name,
            description,
            code,
            platform,
            hash,
        };
        let manager = self.clone();
        let home = home.to_owned();
        spawn_blocking(move || manager.reserve(&resource, &home))
            .await
            .map_err(|err| fatal(code, err.to_string()))?
    }

    fn reserve(&self, resource: &Resource, home: &Path) -> Result<Lease, ConnectError> {
        let home = canonical(home);
        let directory = self
            .directory
            .clone()
            .ok_or_else(|| fatal(resource.code, "Cannot determine the user home directory"))?;
        let file = directory.join(format!("{}-{}.lock", resource.name, resource.hash));
        let profiles = LockProfiles::new(Some(&home), self.user_home.as_deref(), &self.suffix);
        let mut record = profiles.record(resource);
        if self.process_owner {
            record["metadata"]["owner_kind"] = json!("process");
        }
        let name = resource.platform.log_name();
        let desc = resource.description;
        let reserve = || {
            try_acquire(&file, &record)
                .inspect(|holder| {
                    if holder.is_none() {
                        reports().remove(&directory);
                    }
                })
                .map_err(|err| resource.error(&directory, &err))
        };
        let Some(mut holder) = reserve()? else {
            return Ok(Lease(Some(file)));
        };
        if self.permission.replace_once(&holder) {
            let pid = holder["pid"].clone();
            warn!(target:crate::channel::LOG,"[{name}] {desc} was held by gateway PID {pid} — explicit --replace handoff completed");
            let Some(new_holder) = reserve()? else {
                tracing::info!(target:crate::channel::LOG,"[{name}] Acquired {desc} after taking over PID {pid}");
                return Ok(Lease(Some(file)));
            };
            holder = new_holder;
        }
        let (message, log_message, own) = profiles.conflict_with_log(&holder, desc);
        if own {
            warn!(target:crate::channel::LOG,"[{name}] {log_message}");
        } else {
            tracing::error!(target:crate::channel::LOG,"[{name}] {log_message}");
        }
        Err(fatal(resource.code, message))
    }
}

/// The end of the text about a lock that another process of the same home holds.
const UNTIL_RELEASED: &str = "retrying until it is released.";

impl ConnectError {
    /// Whether another process of this home still holds the lock of the bot. It is most often the gateway that this one
    /// replaces, so a gateway that starts must try again and not give up.
    #[must_use]
    pub fn is_lock_of_our_home(&self) -> bool {
        matches!(self, Self::Fatal { code, text, .. } if code.ends_with("_lock") && text.ends_with(UNTIL_RELEASED))
    }
}

/// Homes used to label the owner of a machine-wide channel lock.
/// A lock can be older than the field that records its owner's profile.
pub struct LockProfiles {
    launch: Option<PathBuf>,
    native: Option<PathBuf>,
    root: Option<PathBuf>,
    user: Option<PathBuf>,
}

impl LockProfiles {
    /// Resolve the process home independently from a named profile being served.
    #[must_use]
    pub fn new(launch: Option<&Path>, user: Option<&Path>, suffix: &str) -> Self {
        let native = user.map(|path| canonical(&path.join(format!(".hermes{suffix}"))));
        let launch = launch.map(canonical).or_else(|| native.clone());
        let root = launch.as_deref().map(|home| {
            if let Some(base) = &native
                && home.starts_with(base)
            {
                return base.clone();
            }
            home.parent()
                .filter(|path| path.ends_with("profiles"))
                .and_then(Path::parent)
                .unwrap_or(home)
                .to_owned()
        });
        Self {
            launch,
            native,
            root,
            user: user.map(Path::to_owned),
        }
    }

    fn resolve(&self, path: &Path) -> PathBuf {
        if let Some(user) = &self.user
            && let Ok(rest) = path.strip_prefix("~")
        {
            return canonical(&user.join(rest));
        }
        canonical(path)
    }

    fn label<'a>(&self, owner: &'a Path) -> Option<&'a str> {
        profile_label(owner).or_else(|| {
            (self.native.as_deref() == Some(owner) || self.root.as_deref() == Some(owner))
                .then_some("default")
        })
    }

    /// The label used for an older lock with a home and no profile field.
    #[cfg(feature = "test-kit")]
    #[must_use]
    pub fn for_home(&self, owner: &Path) -> Option<String> {
        self.label(&self.resolve(owner)).map(str::to_owned)
    }

    fn owner_home(&self, existing: &Value) -> Option<PathBuf> {
        existing["hermes_home"]
            .as_str()
            .filter(|s| !strip(s).is_empty() && !s.contains('\0'))
            .map(|s| self.resolve(Path::new(s)))
    }

    fn owner<'a>(&self, existing: &'a Value, path: Option<&'a Path>) -> Option<&'a str> {
        existing["profile"]
            .as_str()
            .map(strip)
            .filter(|s| valid_profile(s))
            .or_else(|| path.and_then(|owner| self.label(owner)))
    }

    /// Prefer a valid stored profile, then infer it from the recorded home.
    #[cfg(feature = "test-kit")]
    #[must_use]
    pub fn owner_label(&self, existing: &Value) -> Option<String> {
        self.owner(existing, self.owner_home(existing).as_deref())
            .map(str::to_owned)
    }

    fn record(&self, resource: &Resource) -> Value {
        let home = self.launch.as_deref();
        let pid = process::id();
        let mut record = json!({
            "pid":pid,"kind":"hermes-gateway",
            "argv":env::args_os().map(|arg|arg.to_string_lossy().into_owned()).collect::<Vec<_>>(),
            "start_time":process_stat(pid).ok().map(|(time,_)|time),
            "hermes_home":home,"pidns":pid_namespace(),
            "scope":resource.name,"identity_hash":resource.hash,
            "metadata":{"platform":resource.platform.as_str()},
            "updated_at":Utc::now().to_rfc3339_opts(SecondsFormat::Micros,false),
        });
        if let Some(profile) = home.and_then(|path| self.label(path)) {
            record["profile"] = json!(profile);
        }
        record
    }
}

impl Permission {
    fn replace_once(&self, record: &Value) -> bool {
        let Some(replace) = self.replace.get() else {
            return false;
        };
        if !record.is_object() || self.used.swap(true, Ordering::AcqRel) {
            return false;
        }
        let Some((pid, start_time, home)) = local_owner(record) else {
            return false;
        };
        replace(&ScopedLockOwner {
            pid,
            start_time,
            home,
        })
    }
}

fn local_owner(record: &Value) -> Option<(u32, u64, PathBuf)> {
    if !local_namespace(record) {
        return None;
    }
    let pid = owner_pid(record)?;
    let start_time = record["start_time"].as_u64()?;
    let home = Path::new(record["hermes_home"].as_str()?);
    if pid == process::id() || !home.is_absolute() || process_stat(pid).ok()?.0 != start_time {
        return None;
    }
    Some((pid, start_time, canonical(home)))
}

impl LockProfiles {
    /// Give a stop command for a different profile only. A process from
    /// the same home can still be releasing the channel during shutdown.
    #[cfg(any(test, feature = "test-kit"))]
    #[must_use]
    pub fn conflict(&self, existing: &Value, desc: &str) -> (String, bool) {
        let (shown, _, own) = self.conflict_with_log(existing, desc);
        (shown, own)
    }

    /// Returns `(user_message, hermes_log_message, is_same_home)` so log lines keep Hermes parity
    /// (`ferrmes-3fk`) while user-facing errors use ferrmes branding.
    #[must_use]
    pub(crate) fn conflict_with_log(&self, existing: &Value, desc: &str) -> (String, String, bool) {
        let pid = owner_pid(existing).map_or_else(String::new, |p| format!(" (PID {p})"));
        let owner_home = self.owner_home(existing);
        if owner_home.is_some() && owner_home == self.launch {
            let shown = format!(
                "{desc} is still held by another process of this ferrmes home{pid}, usually the previous gateway shutting down; {UNTIL_RELEASED}"
            );
            let log = format!(
                "{desc} is still held by another process of this Hermes home{pid}, usually the previous gateway shutting down; retrying until it is released."
            );
            return (shown, log, true);
        }
        let profile = self.owner(existing, owner_home.as_deref());
        let text = match profile {
            Some(label) => format!(
                "{desc} already in use by the '{label}' profile gateway{pid}. Stop that gateway first (hermes --profile {label} gateway stop)."
            ),
            None => format!("{desc} already in use{pid}. Stop the other gateway first."),
        };
        (text.clone(), text, false)
    }
}

fn reports() -> std::sync::MutexGuard<'static, std::collections::BTreeSet<PathBuf>> {
    static REPORTED: std::sync::Mutex<std::collections::BTreeSet<PathBuf>> =
        std::sync::Mutex::new(std::collections::BTreeSet::new());
    REPORTED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Resource {
    fn error(&self, directory: &Path, error: &io::Error) -> ConnectError {
        if error.kind() != io::ErrorKind::PermissionDenied {
            return fatal(self.code, error.to_string());
        }
        let dir = directory.display();
        let message = format!(
            "Gateway lock directory {dir} is not usable by this process ({error}); it was likely created by an elevated (administrator) Hermes. Platforms that need a token lock stay down until it is repaired. To repair, run: sudo chown -R \"$(id -un)\" \"{dir}\""
        );
        if reports().insert(directory.to_owned()) {
            warn!(target:"gateway.status","{message}");
        } else {
            tracing::debug!(target:"gateway.status","{message}");
        }
        fatal(
            "lock_dir_unusable",
            format!(
                "{} lock cannot be taken: the gateway lock directory {dir} is not usable by this user (likely created by an elevated ferrmes). To repair, run: sudo chown -R \"$(id -un)\" \"{dir}\"; the gateway retries on its own.",
                self.description
            ),
        )
    }
}

fn valid_profile(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name.bytes().enumerate().all(|(index, c)| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || index > 0 && matches!(c, b'-' | b'_')
        })
}

fn profile_label(home: &Path) -> Option<&str> {
    if home.parent()?.file_name()? != "profiles" {
        return None;
    }
    home.file_name()?
        .to_str()
        .filter(|name| valid_profile(name))
}

fn canonical(path: &Path) -> PathBuf {
    path.canonicalize()
        .or_else(|_| std::path::absolute(path))
        .unwrap_or_else(|_| path.to_owned())
}

fn pid_namespace() -> Option<String> {
    let link = fs::read_link("/proc/self/ns/pid").ok()?;
    Some(
        link.to_str()?
            .strip_prefix("pid:[")?
            .strip_suffix(']')?
            .to_owned(),
    )
}

fn local_namespace(record: &Value) -> bool {
    record["pidns"]
        .as_str()
        .is_none_or(|ns| pid_namespace().as_deref() == Some(ns))
}

fn owner_pid(record: &Value) -> Option<u32> {
    record["pid"]
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .filter(|pid| *pid > 0)
}

/// Linux `stat` fields 3 (state) and 22 (start ticks). The executable name
/// inside the parentheses may itself contain whitespace and parentheses.
#[cfg(target_os = "linux")]
fn process_stat(pid: u32) -> io::Result<(u64, bool)> {
    let text = fs::read_to_string(format!("/proc/{pid}/stat"))?;
    let malformed = || io::Error::from(io::ErrorKind::InvalidData);
    let mut fields = text
        .rsplit_once(')')
        .ok_or_else(malformed)?
        .1
        .split_whitespace();
    let stopped = matches!(fields.next(), Some("t" | "T"));
    let time = fields
        .nth(18)
        .and_then(|s| s.parse().ok())
        .ok_or_else(malformed)?;
    Ok((time, stopped))
}

#[cfg(target_os = "macos")]
fn process_stat(pid: u32) -> io::Result<(u64, bool)> {
    use libproc::libproc::{bsd_info::BSDInfo, proc_pid::pidinfo};
    use rustix::process::{Pid, test_kill_process};
    let raw = i32::try_from(pid).map_err(|_| io::ErrorKind::NotFound)?;
    let pid = Pid::from_raw(raw).ok_or(io::ErrorKind::NotFound)?;
    let info = pidinfo::<BSDInfo>(raw, 0).map_err(|err| {
        if test_kill_process(pid) == Err(rustix::io::Errno::SRCH) {
            io::ErrorKind::NotFound.into()
        } else {
            io::Error::other(err)
        }
    })?;
    let units = info.pbi_start_tvusec;
    let whole = info.pbi_start_tvsec * 100 + units / 10000;
    let remainder = units % 10000;
    Ok((
        whole + u64::from(remainder > 5000 || (remainder == 5000 && whole % 2 != 0)),
        matches!(info.pbi_status, 4 | 5),
    ))
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn process_stat(pid: u32) -> io::Result<(u64, bool)> {
    let result = process::Command::new("ps")
        .env("LC_ALL", "C")
        .env("TZ", "UTC")
        .args(["-p", &pid.to_string(), "-o", "lstart=,stat="])
        .output()?;
    if result.status.code() == Some(1) && result.stdout.is_empty() {
        return Err(io::ErrorKind::NotFound.into());
    }
    let text = String::from_utf8_lossy(&result.stdout);
    let (started, status) = text
        .trim()
        .rsplit_once(char::is_whitespace)
        .ok_or(io::ErrorKind::InvalidData)?;
    let stamp = chrono::NaiveDateTime::parse_from_str(started.trim(), "%a %b %e %H:%M:%S %Y")
        .map_err(io::Error::other)?;
    Ok((
        stamp.and_utc().timestamp().cast_unsigned() * 100,
        status.starts_with(['T', 'Z']),
    ))
}

fn runtime_owner(record: &Value) -> bool {
    let Some(home) = record["hermes_home"]
        .as_str()
        .filter(|h| !crate::python::strip(h).is_empty())
    else {
        return true;
    };
    if record["metadata"]["owner_kind"] == "process" {
        return true;
    }
    let path = Path::new(home).join("gateway.lock");
    let file = match File::open(&path) {
        Ok(file) => file,
        Err(err) => return err.kind() != io::ErrorKind::NotFound,
    };
    match file.try_lock() {
        Ok(()) => return false,
        Err(fs::TryLockError::WouldBlock) => (),
        Err(fs::TryLockError::Error(_)) => return true,
    }
    let Ok(owner) = read_record(&path) else {
        return true;
    };
    owner_pid(&owner).is_none()
        || (owner_pid(&owner) == owner_pid(record)
            && owner["pidns"] == record["pidns"]
            && !start_conflict(record, owner["start_time"].as_u64()))
}

fn start_conflict(record: &Value, time: Option<u64>) -> bool {
    record["start_time"]
        .as_u64()
        .zip(time)
        .is_some_and(|(old, now)| old != now)
}

fn inline_source(words: &[&str]) -> Option<usize> {
    let mut index = 1;
    while let Some(&word) = words.get(index) {
        index += 1;
        match word {
            "--" | "-" => return None,
            "--jit" | "--check-hash-based-pycs" => index += 1,
            _ if word.starts_with("--") => (),
            _ => {
                let flags = word.strip_prefix('-')?;
                for (i, c) in flags.char_indices() {
                    match c {
                        'c' => return Some(index),
                        'X' | 'W' | 'Q' => {
                            index += usize::from(i + 1 == flags.len());
                            break;
                        }
                        _ => (),
                    }
                }
            }
        }
    }
    None
}

fn launcher(source: &str, args: &[&str]) -> Option<String> {
    use base64::{Engine as _, prelude::BASE64_STANDARD};
    let mut source = source.trim().replace(r"\n", "\n");
    if let Some(encoded) = source
        .strip_prefix("import base64; exec(base64.b64decode(")
        .and_then(|s| s.strip_suffix("))"))
    {
        source = String::from_utf8(
            BASE64_STANDARD
                .decode(encoded.trim_matches(['\'', '"', '\\']))
                .ok()?,
        )
        .ok()?;
    }
    let mut launch_args = args;
    let entry = if source.starts_with("import os, re, sys")
        && source.trim_end().ends_with("sys.exit(main())")
        && source.contains("from hermes_cli.main import main")
    {
        if let ["--run-module", module, tail @ ..] = args {
            launch_args = tail;
            *module
        } else {
            "hermes_cli.main"
        }
    } else if source.starts_with("import os, sys, runpy;")
        || source.starts_with("import sys, runpy; sys.path.insert(")
    {
        let target=regex::Regex::new(r#"runpy\.run_(?:module|path)\(['"]([^'"]+)['"], run_name=['"]__main__['"](?:, alter_sys=True)?\)$"#).ok()?;
        target.captures(&source)?.get(1)?.as_str()
    } else if source.starts_with("import os, site, sys;") {
        let payload=regex::Regex::new(r#"^import os, site, sys;\s*sys\.argv\[0\]\s*=\s*['"][\w.-]+['"];\s*site\.addsitedir\(os\.environ\[['"]HERMES_SITE['"]\]\);\s*from hermes_cli\.main import main;\s*sys\.exit\(main\(\)\)$"#).ok()?;
        if !payload.is_match(&source) {
            return None;
        }
        "hermes_cli.main"
    } else {
        return None;
    };
    let entry = if entry == "gateway.run" {
        "gateway/run.py"
    } else {
        entry
    };
    Some(format!("{entry}\0{}", launch_args.join("\0")))
}

fn bootstrap(words: &[&str]) -> Option<String> {
    if !words.first()?.starts_with("import") {
        return None;
    }
    let mut source = String::new();
    for (index, word) in words.iter().enumerate() {
        if index > 0 {
            source.push(' ');
        }
        source.push_str(word);
        if !word.trim_end().ends_with(')') {
            continue;
        }
        if source.starts_with("import sys, runpy; sys.path.insert(")
            && let Some((values, body)) = source
                .split_once("sys.argv = [")
                .and_then(|(_, s)| s.split_once("]; "))
        {
            let args = values
                .split(',')
                .skip(1)
                .map(|s| s.trim().trim_matches(['\'', '"']))
                .collect::<Vec<_>>();
            if let Some(inner) = body.strip_prefix("exec(").and_then(|s| s.strip_suffix(')')) {
                return launcher(inner.trim_matches(['\'', '"']), &args);
            }
            return launcher(&source, &args);
        }
        if let Some(command) = launcher(&source, &words[index + 1..]) {
            return Some(command);
        }
    }
    None
}

/// The command that a process runs itself, with `\0` between its words. The words after the source text of an inline
/// Python program are only its data, such as the gateway that a watcher starts later. A launcher of Hermes runs them in
/// its own process. For another inline program, this is `None`.
#[must_use]
pub fn own_command(words: &[&str]) -> Option<String> {
    match inline_source(words) {
        Some(start) => bootstrap(&words[start..]),
        None => Some(words.join("\0")),
    }
}

fn gateway_command(input: &[u8]) -> bool {
    let raw = String::from_utf8_lossy(input);
    let words = raw.split('\0').collect::<Vec<_>>();
    let Some(command) = own_command(&words) else {
        return false;
    };
    let args = command.replace('\\', "/").to_lowercase();
    let words: Vec<_> = args
        .split('\0')
        .map(|s| s.trim_matches(['"', '\'']))
        .filter(|s| !s.is_empty())
        .collect();
    if words
        .first()
        .is_some_and(|s| s.rsplit('/').next() == Some("osascript"))
    {
        return false;
    }
    if words.iter().any(|word| {
        matches!(
            word.rsplit('/').next(),
            Some("hermes-gateway" | "hermes-gateway.exe" | "desktop-gateway.py")
        ) || *word == "gateway/run.py"
            || word.ends_with("/gateway/run.py")
    }) || words.windows(2).any(|parts| parts == ["-m", "gateway.run"])
    {
        return true;
    }
    let entry = words.iter().any(|word| {
        matches!(
            word.rsplit('/').next(),
            Some("hermes" | "hermes.exe" | "ferrmes" | "hermes_cli.main")
        ) || word.ends_with("hermes_cli/main.py")
    });
    let mut operand = false;
    let words: Vec<_> = words
        .into_iter()
        .filter(|word| {
            let skip = operand;
            operand = matches!(*word, "-p" | "--profile");
            !skip && !operand && !word.starts_with("--profile=") && !word.starts_with("-p=")
        })
        .collect();
    let Some(position) = words.iter().position(|&word| word == "gateway") else {
        return false;
    };
    let after = &words[position + 1..];
    entry
        && !after.iter().any(|&s| matches!(s, "-h" | "--help"))
        && after
            .iter()
            .find(|s| !s.starts_with('-'))
            .is_none_or(|name| *name == "run")
}

fn live(record: &Value, pid: u32) -> bool {
    if !local_namespace(record) {
        if !runtime_owner(record) {
            return false;
        }
        let scope = record["scope"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("?");
        let ns = record["pidns"].as_str().unwrap_or("None");
        let home = record["hermes_home"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("an unrecorded home");
        warn!(target:"gateway.status","Scoped lock for {scope} is held by PID {pid} in another PID namespace ({ns}), whose gateway.lock in {home} is held or cannot be checked; treating it as live.");
        return true;
    }
    match process_stat(pid) {
        Ok((time, stopped)) => {
            if stopped {
                return false;
            }
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            if start_conflict(record, Some(time)) {
                return false;
            }
            #[cfg(not(any(target_os = "linux", target_os = "macos")))]
            if record["start_time"]
                .as_u64()
                .is_some_and(|old| !(time..=time + 100).contains(&old))
            {
                return false;
            }
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return false;
        }
        Err(_) => return true,
    }
    if record["metadata"]["owner_kind"] == "process" {
        return true;
    }
    #[cfg(target_os = "linux")]
    let args = fs::read(format!("/proc/{pid}/cmdline"));
    #[cfg(not(target_os = "linux"))]
    let args = process::Command::new("ps")
        .args(["-ww", "-p", &pid.to_string(), "-o", "command="])
        .output()
        .map(|out| {
            String::from_utf8_lossy(&out.stdout)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join("\0")
                .into_bytes()
        });
    match args {
        Ok(args) => args.is_empty() || gateway_command(&args),
        Err(err) => err.kind() != io::ErrorKind::NotFound,
    }
}

fn read_record(path: &Path) -> io::Result<Value> {
    match fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes).unwrap_or(Value::Null)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(Value::Null),
        Err(err) => Err(err),
    }
}

/// Publish a complete JSON document with create-new semantics. A reconnect
/// by this process refreshes its record even when the old timestamp is null.
fn try_acquire(file: &Path, record: &Value) -> io::Result<Option<Value>> {
    let dir = file.parent().unwrap_or(Path::new("."));
    fs::DirBuilder::new()
        .mode(0o700)
        .recursive(true)
        .create(dir)?;
    let _guard = lock_directory(dir)?;
    let existing = read_record(file)?;
    let pid = owner_pid(&existing);
    let owned = pid == Some(process::id()) && local_namespace(&existing);
    if !owned && pid.is_some_and(|id| live(&existing, id)) {
        return Ok(Some(existing));
    }
    if !owned && file.exists() {
        if read_record(file)? != existing {
            return Ok(Some(read_record(file)?));
        }
        if let Err(err) = fs::remove_file(file)
            && err.kind() != io::ErrorKind::NotFound
        {
            return Err(err);
        }
    }
    let published = if owned {
        let mut temp = NamedTempFile::new_in(dir)?;
        serde_json::to_writer(&mut temp, record)?;
        temp.as_file()
            .set_permissions(fs::metadata(file)?.permissions())?;
        temp.persist(file)
    } else {
        let mut temp = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o777))
            .tempfile_in(dir)?;
        temp.write_all(crate::wire_json::ascii(record).as_bytes())?;
        temp.persist_noclobber(file)
    };
    match published {
        Ok(_) => Ok(None),
        Err(err) if err.error.kind() == io::ErrorKind::AlreadyExists => {
            Ok(Some(read_record(file)?))
        }
        Err(err) => Err(err.error),
    }
}

fn lock_directory(dir: &Path) -> io::Result<File> {
    let guard = File::open(dir)?;
    guard.lock()?;
    Ok(guard)
}

fn release(file: &Path) {
    let Ok(_guard) = lock_directory(file.parent().unwrap_or(Path::new("."))) else {
        return;
    };
    let Ok(record) = read_record(file) else {
        return;
    };
    if owner_pid(&record) == Some(process::id())
        && local_namespace(&record)
        && let Err(err) = fs::remove_file(file)
        && err.kind() != io::ErrorKind::NotFound
    {
        warn!("Could not release scoped lock: {err}");
    }
}

impl Lease {
    pub(crate) async fn release(mut self) {
        if let Some(path) = self.0.take()
            && let Err(err) = spawn_blocking(move || release(&path)).await
        {
            warn!("Scoped-lock worker stopped: {err}");
        }
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        // A cancelled startup still has to let go. The normal disconnect
        // path above waits for release before re-opening the channel.
        if let Some(path) = self.0.take() {
            if let Ok(runtime) = tokio::runtime::Handle::try_current() {
                runtime.spawn_blocking(move || release(&path));
            } else {
                release(&path);
            }
        }
    }
}

#[cfg(test)]
mod tests;
