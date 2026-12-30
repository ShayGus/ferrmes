//! Runtime environment hints block (host OS, user home, cwd, scratch dir, WSL, remote backends).
//!
//! Ported from `agent/prompt_builder.py` (`build_environment_hints`, `WSL_ENVIRONMENT_HINT`,
//! `RUNTIME_ENVIRONMENT_HEADING`, `RUNTIME_ENVIRONMENT_END`, `bot_screen_note`) of Hermes
//! Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    fs,
    path::{Path, PathBuf},
};

use ferrmes_yaml::Yaml;

use crate::env_probe::is_remote_backend;

/// Renderer-owned delimiter opening the runtime environment block at the end of the volatile tier.
pub const RUNTIME_ENVIRONMENT_HEADING: &str = "# ferrmes runtime environment";

/// Renderer-owned closing marker ending the runtime environment block.
pub const RUNTIME_ENVIRONMENT_END: &str = "<!-- End ferrmes runtime environment -->";

/// Legacy Hermes v1.0.8 runtime block opening delimiter, accepted when reading saved prompts.
pub const LEGACY_RUNTIME_ENVIRONMENT_HEADING: &str = "# Hermes runtime environment";

/// Legacy Hermes v1.0.8 runtime block closing marker, accepted when reading saved prompts.
pub const LEGACY_RUNTIME_ENVIRONMENT_END: &str = "<!-- End Hermes runtime environment -->";

/// WSL path translation hint (`agent/prompt_builder.py::WSL_ENVIRONMENT_HINT`).
pub const WSL_ENVIRONMENT_HINT: &str = concat!(
    "You are running inside WSL (Windows Subsystem for Linux). The Windows host filesystem is mounted under /mnt/ — ",
    "/mnt/c/ is the C: drive, /mnt/d/ is D:, etc. The user's Windows files are typically at ",
    "/mnt/c/Users/<username>/Desktop/, Documents/, Downloads/, etc. When the user references Windows paths or desktop ",
    "files, translate to the /mnt/c/ equivalent. You can list /mnt/c/Users/ to discover the Windows username if needed."
);

/// Windows bash-shell hint (`agent/prompt_builder.py::_WINDOWS_BASH_SHELL_HINT`).
pub const WINDOWS_BASH_SHELL_HINT: &str = concat!(
    "Shell: on this Windows host your `terminal` tool runs commands through bash (git-bash / MSYS), NOT PowerShell or ",
    "cmd.exe. Use POSIX shell syntax (`ls`, `$HOME`, `&&`, `|`, single-quoted strings) inside terminal calls. ",
    "MSYS-style paths like `/c/Users/<user>/...` work alongside native `C:\\Users\\<user>\\...` paths. PowerShell ",
    "builtins (`Get-ChildItem`, `$env:FOO`, `Select-String`) will NOT work — use their POSIX equivalents (`ls`, ",
    "`$FOO`, `grep`). Path arguments for NATIVE Windows programs (git, rg, node, python, ...) are NOT translated: MSYS ",
    "path conversion is disabled here, so `git -C /c/Users/x` or `node /tmp/a.js` fails with 'cannot change to'/'not ",
    "found' even though `cd /c/Users/x` (a bash builtin) works. Pass `C:/Users/x`-style forward-slash native paths to ",
    "native tools, and prefer `$LOCALAPPDATA/Temp` (or `$TMPDIR`, which ferrmes points at its own scratch dir) for scratch files a native tool must read — never a bare `/tmp`. When ",
    "answering prompts in a pty background process, use process(submit) — never process(write) with a bare trailing ",
    "newline: Enter on a Windows PTY is a carriage return, and a lone `\\n",
    "` is not delivered as a line terminator, so the child's prompt silently never returns. When a CLI offers a ",
    "non-interactive path (flags, `--with-token`, config files, an OAuth device flow polled with curl), prefer it over ",
    "driving prompts."
);

/// Fallback description for built-in remote backends when live probing is unavailable.
#[must_use]
pub fn backend_fallback_description(backend: &str) -> Option<&'static str> {
    match backend {
        "docker" => Some("a Docker container (Linux)"),
        "modal" => Some("a Modal sandbox (Linux)"),
        "managed_modal" => Some("a managed Modal sandbox (Linux)"),
        "daytona" => Some("a Daytona workspace (Linux)"),
        "vercel_sandbox" => Some("a Vercel sandbox (Linux)"),
        "ssh" => Some("a remote host reached over SSH (likely Linux)"),
        _ => None,
    }
}

/// Detect whether the current process runs inside WSL (`/proc/version` contains `microsoft`).
#[must_use]
pub fn detect_is_wsl() -> bool {
    fs::read_to_string("/proc/version").is_ok_and(|text| text.to_lowercase().contains("microsoft"))
}

/// Resolve the host OS label matching `agent/prompt_builder.py::_local_host_hints`.
#[must_use]
pub fn detect_host_label(is_wsl: bool) -> String {
    if is_wsl {
        return "WSL (Windows Subsystem for Linux)".to_owned();
    }
    #[cfg(target_os = "linux")]
    {
        let uname = rustix::system::uname();
        let sysname = uname.sysname().to_string_lossy();
        let release = uname.release().to_string_lossy();
        format!("{sysname} ({release})")
    }
    #[cfg(target_os = "macos")]
    {
        let uname = rustix::system::uname();
        let release = uname.release().to_string_lossy();
        format!("macOS ({release})")
    }
    #[cfg(target_os = "windows")]
    {
        "Windows (10)".to_owned()
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        std::env::consts::OS.to_owned()
    }
}

/// Format the one-line Bot Screen status note matching `agent/prompt_builder.py::bot_screen_note`.
#[must_use]
pub fn bot_screen_note(running: bool, display: Option<&str>, holder: &str) -> String {
    if running {
        let Some(disp) = display.filter(|d| !d.is_empty()) else {
            return String::new();
        };
        let held = match holder {
            "human" => "a human holds it — do not drive the screen; ask them or wait",
            "agent" => "you hold it",
            _ => return String::new(),
        };
        return format!(
            "Bot Screen: this profile's own headless desktop is RUNNING on display {disp} ({held}). \
             'screen N' / ':N' / 'the bot screen' / 'your screen' means THIS screen: \
             GUI apps you launch from the terminal already open there (their DISPLAY is routed \
             to it), and display introspection (xrandr/xdotool/wmctrl) targets it. It is NOT \
             the user's own display."
        );
    }
    "Bot Screen: this profile's own headless desktop is no longer running. Do not refer to \
     'the bot screen' or route GUI launches at it; GUI apps from the terminal open on the \
     user's own display again."
        .to_owned()
}

/// Format the `os=...\nkernel=...` output of a remote backend probe as `"  OS: <os> <kernel>"`.
#[must_use]
pub fn format_backend_probe_output(output: &str) -> String {
    let mut os_val: Option<&str> = None;
    let mut kernel_val: Option<&str> = None;
    for line in output.lines() {
        if let Some((key, val)) = line.split_once('=') {
            let key = key.trim();
            let val = val.trim();
            if val.is_empty() || val == "unknown" {
                continue;
            }
            match key {
                "os" => os_val = Some(val),
                "kernel" => kernel_val = Some(val),
                _ => {}
            }
        }
    }
    let parts: Vec<&str> = [os_val, kernel_val].into_iter().flatten().collect();
    if parts.is_empty() {
        String::new()
    } else {
        format!("  OS: {}", parts.join(" "))
    }
}

/// Resolve the embedder environment hint: `HERMES_ENVIRONMENT_HINT` wins over `config.yaml`
/// `agent.environment_hint`.
#[must_use]
pub fn resolve_embedder_environment_hint(env_hint: Option<&str>, cfg: Option<&Yaml>) -> String {
    if let Some(raw) = env_hint {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
    }
    cfg.and_then(|root| root.get("agent"))
        .and_then(|agent| agent.get("environment_hint"))
        .filter(|val| !matches!(val, Yaml::Null))
        .map_or_default(|val| val.to_text().trim().to_owned())
}

/// Inputs for rendering the runtime environment block (`agent/prompt_builder.py::build_environment_hints`).
#[derive(Clone, Debug)]
pub struct EnvironmentHintsInput {
    /// Active terminal backend (`"local"`, `"docker"`, `"ssh"`, etc.). Defaults to `"local"`.
    pub terminal_backend: String,
    /// True if a plugin-registered backend runs remotely.
    pub plugin_backend_is_remote: bool,
    /// Optional description for a plugin-registered remote backend.
    pub plugin_backend_description: Option<String>,
    /// Optional formatted probe output (`"  OS: Linux 6.1"`) for a remote backend.
    pub remote_probe: Option<String>,
    /// Host OS string (e.g., `"Linux (6.12.0)"`, `"macOS (15.0)"`, `"WSL (Windows Subsystem for Linux)"`).
    pub host_os: String,
    /// True on native Windows (not WSL) — appends the Windows username note and bash shell hint.
    pub is_native_windows: bool,
    /// True inside WSL — appends [`WSL_ENVIRONMENT_HINT`].
    pub is_wsl: bool,
    /// User home directory (`os.path.expanduser("~")`).
    pub user_home: PathBuf,
    /// Agent current working directory (`None` if unavailable/deleted).
    pub cwd: Option<PathBuf>,
    /// Scratch directory (`<hermes_home>/cache/scratch`).
    pub scratch_dir: Option<PathBuf>,
    /// Optional Bot Screen note (included only for local backends).
    pub bot_screen_note: Option<String>,
    /// Optional embedder environment hint (`HERMES_ENVIRONMENT_HINT` / `agent.environment_hint`).
    pub embedder_hint: Option<String>,
}

impl EnvironmentHintsInput {
    /// Construct inputs populated from the live host environment and given paths.
    #[must_use]
    pub fn from_host(
        user_home: PathBuf,
        cwd: Option<PathBuf>,
        hermes_home: &Path,
        terminal_backend: String,
    ) -> Self {
        let is_wsl = detect_is_wsl();
        let host_os = detect_host_label(is_wsl);
        Self {
            terminal_backend,
            plugin_backend_is_remote: false,
            plugin_backend_description: None,
            remote_probe: None,
            host_os,
            is_native_windows: cfg!(windows) && !is_wsl,
            is_wsl,
            user_home,
            cwd,
            scratch_dir: Some(hermes_home.join("cache").join("scratch")),
            bot_screen_note: None,
            embedder_hint: None,
        }
    }
}

fn remote_backend_hint(
    backend: &str,
    probe: Option<&str>,
    plugin_description: Option<&str>,
) -> String {
    let lead = format!(
        "Terminal backend: {backend}. Your `terminal`, `read_file`, `write_file`, `patch`, and \
         `search_files` tools all operate inside "
    );
    if let Some(probe_text) = probe.filter(|s| !s.is_empty()) {
        return format!(
            "{lead}this {backend} environment — NOT on the machine where ferrmes itself is running. \
             The host OS, home, and cwd of the ferrmes process are irrelevant; only the following backend state matters:\n\
             {probe_text}\n  The sandbox's current user, $HOME, and working directory are not listed here; \
             if you need them, probe directly with a terminal call like `whoami && pwd`."
        );
    }
    let fallback_owned;
    let description = if let Some(builtin) = backend_fallback_description(backend) {
        builtin
    } else if let Some(plugin_desc) = plugin_description.filter(|s| !s.is_empty()) {
        plugin_desc
    } else {
        fallback_owned = format!("a {backend} environment (likely Linux)");
        &fallback_owned
    };
    format!(
        "{lead}{description} — NOT on the machine where ferrmes itself runs. The backend probe didn't respond at \
         prompt-build time, so the sandbox's OS, current user, $HOME, and working directory are unknown from here. \
         If you need them, probe directly with a terminal call like `uname -a && whoami && pwd`."
    )
}

fn local_host_hints(input: &EnvironmentHintsInput) -> Vec<String> {
    let mut host_lines = vec![
        format!("Host: {}", input.host_os),
        format!("User home directory: {}", input.user_home.display()),
    ];
    if let Some(cwd) = &input.cwd {
        host_lines.push(format!("Current working directory: {}", cwd.display()));
    }
    if let Some(scratch) = &input.scratch_dir {
        host_lines.push(format!(
            "Scratch directory: {} (TMPDIR points here; write temporary files and probes there, \
             never under the system temp dir; entries idle for 24h are pruned)",
            scratch.display()
        ));
    }
    if !input.is_native_windows {
        return vec![host_lines.join("\n")];
    }
    host_lines.push(
        "Note: on Windows, the machine hostname (e.g. from `hostname` or uname) is NOT the username. \
         Use the 'User home directory' above to construct paths under C:\\Users\\<user>\\, never the hostname."
            .to_owned(),
    );
    vec![host_lines.join("\n"), WINDOWS_BASH_SHELL_HINT.to_owned()]
}

/// Build the inner execution-environment hints text (`agent/prompt_builder.py::build_environment_hints`).
#[must_use]
pub fn build_environment_hints(input: &EnvironmentHintsInput) -> String {
    let backend = {
        let trimmed = input.terminal_backend.trim().to_lowercase();
        if trimmed.is_empty() {
            "local".to_owned()
        } else {
            trimmed
        }
    };
    let remote = is_remote_backend(&backend) || input.plugin_backend_is_remote;
    let mut hints = if remote {
        vec![remote_backend_hint(
            &backend,
            input.remote_probe.as_deref(),
            input.plugin_backend_description.as_deref(),
        )]
    } else {
        local_host_hints(input)
    };
    if !remote
        && let Some(bot_screen) = input.bot_screen_note.as_deref()
        && !bot_screen.is_empty()
    {
        hints.push(bot_screen.to_owned());
    }
    if input.is_wsl {
        hints.push(WSL_ENVIRONMENT_HINT.to_owned());
    }
    if let Some(embedder) = input.embedder_hint.as_deref().map(str::trim)
        && !embedder.is_empty()
    {
        hints.push(embedder.to_owned());
    }
    hints.retain(|h| !h.is_empty());
    hints.join("\n\n")
}

/// Wrap `environment_hints` in the renderer-owned runtime boundary delimiters, escaping any
/// embedded occurrence of [`RUNTIME_ENVIRONMENT_HEADING`] (`agent/system_prompt.py`).
#[must_use]
pub fn frame_runtime_environment(environment_hints: &str) -> String {
    if environment_hints.is_empty() {
        return String::new();
    }
    let escaped = environment_hints.replace(
        RUNTIME_ENVIRONMENT_HEADING,
        &format!("> {RUNTIME_ENVIRONMENT_HEADING}"),
    );
    format!("{RUNTIME_ENVIRONMENT_HEADING}\n\n{escaped}\n\n{RUNTIME_ENVIRONMENT_END}")
}
