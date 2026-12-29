//! Local Python toolchain probe for the system prompt.
//!
//! Ported from `agent/environment_probe.py` of Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    env,
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
    process::{Command, Stdio},
    sync::{Arc, Condvar, Mutex},
    thread,
    time::{Duration, Instant},
};

/// Remote terminal backends whose host toolchain probe is skipped.
pub const REMOTE_TERMINAL_BACKENDS: [&str; 6] = [
    "docker",
    "modal",
    "daytona",
    "ssh",
    "managed_modal",
    "vercel_sandbox",
];

const DEFAULT_SUBPROCESS_TIMEOUT: Duration = Duration::from_secs(3);
const DEFAULT_WAIT_TIMEOUT: Duration = Duration::from_secs(10);
const SUBSEQUENT_PEEK_TIMEOUT: Duration = Duration::from_millis(50);

/// Observed local Python toolchain facts fed into [`format_probe_line`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToolchainSnapshot {
    pub python3_version: Option<String>,
    pub python_version: Option<String>,
    pub python3_has_pip: bool,
    pub pip_bound_to: Option<String>,
    pub python3_pep668: bool,
    pub has_uv: bool,
}

/// Format the one-line Python toolchain summary matching `agent/environment_probe.py::_build_probe_line`.
///
/// Returns an empty string when the environment is clean (`python3` present with `-m pip`,
/// no version mismatch with `pip`, and either no PEP 668 marker or `uv` installed).
#[must_use]
pub fn format_probe_line(snap: &ToolchainSnapshot) -> String {
    let mismatch = match (&snap.pip_bound_to, &snap.python3_version) {
        (Some(bound), Some(py3)) => !py3.starts_with(bound.as_str()),
        _ => false,
    };

    if snap.python3_version.is_some()
        && snap.python3_has_pip
        && !mismatch
        && (!snap.python3_pep668 || snap.has_uv)
    {
        return String::new();
    }

    let mut bits: Vec<String> = Vec::new();
    if let Some(py3) = &snap.python3_version {
        let suffix = if snap.python3_has_pip {
            ""
        } else {
            " (no pip module)"
        };
        bits.push(format!("python3={py3}{suffix}"));
    } else {
        bits.push("python3=missing".to_owned());
    }

    match (&snap.python_version, &snap.python3_version) {
        (Some(py), py3) if py3.as_deref() != Some(py.as_str()) => {
            bits.push(format!("python={py}"));
        }
        (None, Some(_)) => {
            bits.push("python=missing (use python3)".to_owned());
        }
        _ => {}
    }

    if let Some(bound) = &snap.pip_bound_to {
        if mismatch {
            bits.push(format!("pip→python{bound} (mismatch)"));
        } else if !snap.python3_has_pip {
            bits.push(format!("pip→python{bound}"));
        }
    } else if !snap.python3_has_pip {
        bits.push("pip=missing".to_owned());
    }

    if snap.python3_pep668 {
        bits.push("PEP 668=yes (use venv or uv)".to_owned());
    }
    if snap.has_uv {
        bits.push("uv=installed".to_owned());
    }

    format!("Python toolchain: {}.", bits.join(", "))
}

/// Parse the trailing `(python X.Y)` version from `pip --version` output.
#[must_use]
pub fn parse_pip_python_version(output: &str) -> Option<String> {
    let trimmed = output.trim();
    if !trimmed.ends_with(')') {
        return None;
    }
    let (_, tail) = trimmed.rsplit_once("(python ")?;
    let ver = tail.strip_suffix(')')?.trim();
    if ver.is_empty() {
        None
    } else {
        Some(ver.to_owned())
    }
}

/// Whether `backend` is a known built-in remote terminal backend.
#[must_use]
pub fn is_remote_backend(backend: &str) -> bool {
    let normalized = backend.trim().to_lowercase();
    REMOTE_TERMINAL_BACKENDS.contains(&normalized.as_str())
}

fn find_in_path(binary: &str) -> Option<std::path::PathBuf> {
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        let candidate = dir.join(binary);
        if is_executable_file(&candidate) {
            return Some(candidate);
        }
    }
    None
}

#[cfg(unix)]
fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|meta| meta.is_file() && (meta.permissions().mode() & 0o111) != 0)
}

#[cfg(not(unix))]
fn is_executable_file(path: &Path) -> bool {
    path.is_file()
}

/// Run a short subprocess capturing stdout/stderr via temporary files (not pipes) so a
/// grandchild inheriting handles cannot wedge the wait past `timeout`.
fn run_bounded(program: &Path, args: &[&str], timeout: Duration) -> Option<String> {
    let mut out_file = temp_unlinked_file().ok()?;
    let err_file = temp_unlinked_file().ok()?;
    let out_dup = out_file.try_clone().ok()?;

    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::from(out_dup))
        .stderr(Stdio::from(err_file))
        .spawn()
        .ok()?;

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    drop(child.kill());
                    drop(child.wait());
                    return None;
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(_) => return None,
        }
    };

    if !status.success() {
        return None;
    }

    out_file.seek(SeekFrom::Start(0)).ok()?;
    let mut bytes = Vec::new();
    out_file.read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).trim().to_owned())
}

fn temp_unlinked_file() -> std::io::Result<File> {
    let dir = env::temp_dir();
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let pid = std::process::id();
    let tid = thread::current().id();
    let path = dir.join(format!("ferrmes-env-probe-{pid}-{tid:?}-{nonce}.tmp"));
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path)?;
    // Unlink immediately on POSIX so no temp file leaks even if the process exits abruptly.
    drop(std::fs::remove_file(&path));
    Ok(file)
}

fn py_out(binary: &str, args: &[&str]) -> Option<String> {
    let program = find_in_path(binary)?;
    run_bounded(&program, args, DEFAULT_SUBPROCESS_TIMEOUT)
}

/// Probe the live local host for Python toolchain issues.
#[must_use]
pub fn probe_local_toolchain() -> ToolchainSnapshot {
    let ver_code = "import sys; print('.'.join(map(str, sys.version_info[:3])))";
    let python3_version = py_out("python3", &["-c", ver_code]).filter(|s| !s.is_empty());
    let py_alias_version = py_out("python", &["-c", ver_code]).filter(|s| !s.is_empty());
    let python3_has_pip =
        python3_version.is_some() && py_out("python3", &["-m", "pip", "--version"]).is_some();
    let pip_bound_to = py_out("pip", &["--version"]).and_then(|out| parse_pip_python_version(&out));
    let pep668_code = "import os; print('yes' if os.path.exists(os.path.join(os.path.dirname(os.__file__), 'EXTERNALLY-MANAGED')) else 'no')";
    let python3_pep668 = python3_version.is_some()
        && py_out("python3", &["-c", pep668_code])
            .as_deref()
            .map(str::trim)
            == Some("yes");
    let has_uv = find_in_path("uv").is_some();

    ToolchainSnapshot {
        python3_version,
        python_version: py_alias_version,
        python3_has_pip,
        pip_bound_to,
        python3_pep668,
        has_uv,
    }
}

struct ProbeState {
    cached: Option<String>,
    running: bool,
    generation: u64,
    timed_out_once: bool,
}

/// Bounded background cache for the host Python toolchain probe (`agent/environment_probe.py`).
///
/// Runs at most one background probe thread, bounds the first caller wait to `wait_timeout`
/// (default 10s), peeks for 50ms on subsequent calls after a timeout, and fails open with `""`.
#[derive(Clone)]
pub struct EnvironmentProbeCache {
    inner: Arc<(Mutex<ProbeState>, Condvar)>,
    wait_timeout: Duration,
    probe_fn: Arc<dyn Fn() -> String + Send + Sync>,
}

impl std::fmt::Debug for EnvironmentProbeCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EnvironmentProbeCache")
            .field("wait_timeout", &self.wait_timeout)
            .finish_non_exhaustive()
    }
}

impl Default for EnvironmentProbeCache {
    fn default() -> Self {
        Self::new()
    }
}

impl EnvironmentProbeCache {
    /// Create a cache backed by [`probe_local_toolchain`] with Hermes's 10-second wait bound.
    #[must_use]
    pub fn new() -> Self {
        Self::with_probe(DEFAULT_WAIT_TIMEOUT, || {
            format_probe_line(&probe_local_toolchain())
        })
    }

    /// Create a cache with a custom wait timeout and probe function (useful for deterministic tests).
    #[must_use]
    pub fn with_probe<F>(wait_timeout: Duration, probe_fn: F) -> Self
    where
        F: Fn() -> String + Send + Sync + 'static,
    {
        Self {
            inner: Arc::new((
                Mutex::new(ProbeState {
                    cached: None,
                    running: false,
                    generation: 0,
                    timed_out_once: false,
                }),
                Condvar::new(),
            )),
            wait_timeout,
            probe_fn: Arc::new(probe_fn),
        }
    }

    /// Start the probe worker in the background without blocking (idempotent).
    pub fn warm_async(&self) {
        let (lock, _) = &*self.inner;
        let mut guard = lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.cached.is_some() || guard.running {
            return;
        }
        guard.running = true;
        let gen_id = guard.generation;
        drop(guard);

        let inner = Arc::clone(&self.inner);
        let probe_fn = Arc::clone(&self.probe_fn);
        let spawned = thread::Builder::new()
            .name("env-probe".to_owned())
            .spawn(move || {
                let line = probe_fn();
                let (lock, cvar) = &*inner;
                let mut guard = lock
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if guard.generation == gen_id {
                    guard.cached = Some(line);
                    guard.running = false;
                    cvar.notify_all();
                }
            });
        if spawned.is_err() {
            let (lock, cvar) = &*self.inner;
            let mut guard = lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if guard.generation == gen_id {
                guard.running = false;
                cvar.notify_all();
            }
        }
    }

    /// Return the cached probe line for `terminal_backend` (or `""` for remote backends or timeout).
    #[must_use]
    pub fn get_line(&self, terminal_backend: &str, plugin_is_remote: bool) -> String {
        if is_remote_backend(terminal_backend) || plugin_is_remote {
            return String::new();
        }
        {
            let (lock, _) = &*self.inner;
            let guard = lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(line) = &guard.cached {
                return line.clone();
            }
        }

        self.warm_async();

        let (lock, cvar) = &*self.inner;
        let mut guard = lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let budget = if guard.timed_out_once {
            SUBSEQUENT_PEEK_TIMEOUT.min(self.wait_timeout)
        } else {
            self.wait_timeout
        };
        let deadline = Instant::now() + budget;
        while guard.cached.is_none() {
            let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                break;
            };
            if remaining.is_zero() {
                break;
            }
            let (new_guard, wait_result) = cvar
                .wait_timeout(guard, remaining)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard = new_guard;
            if wait_result.timed_out() {
                break;
            }
        }
        if let Some(line) = &guard.cached {
            return line.clone();
        }
        if !guard.timed_out_once {
            guard.timed_out_once = true;
            tracing::warn!(
                target: "agent.environment_probe",
                "env_probe did not finish within {:.0}s; building the system prompt without the Python toolchain line",
                self.wait_timeout.as_secs_f64()
            );
        }
        String::new()
    }

    /// Clear cached state (superseding any in-flight worker).
    pub fn reset(&self) {
        let (lock, cvar) = &*self.inner;
        let mut guard = lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.cached = None;
        guard.running = false;
        guard.generation = guard.generation.wrapping_add(1);
        guard.timed_out_once = false;
        cvar.notify_all();
    }
}
