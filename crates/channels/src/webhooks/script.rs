//! Route transforms run only from the selected profile's scripts folder.
//! No shell interpolation is performed on the path or provider payload.

use super::{WebhookRuntime, filters::LOG, pattern};
use crate::{python::strip, web_client::json::parse, wire_json};
use serde_json::Value;
use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    io,
    path::{Path, PathBuf},
    process::Stdio,
    sync::LazyLock,
    time::Duration,
};
use tokio::{fs, io::AsyncWriteExt as _, process::Command, time::timeout};
use tracing::{info, warn};

static VARIABLE: LazyLock<regex::Regex> =
    LazyLock::new(|| pattern(r"\$(?:\{([^}]+)\}|([A-Za-z0-9_]+))"));

pub(super) fn resolve(
    home: &Path,
    variables: &HashMap<String, String>,
    path: &str,
    script: bool,
) -> PathBuf {
    let expanded = VARIABLE.replace_all(strip(path), |m: &regex::Captures<'_>| {
        let key = m.get(1).or_else(|| m.get(2)).map_or("", |m| m.as_str());
        if key == "HERMES_HOME" {
            return home.to_string_lossy().into_owned();
        }
        variables.get(key).unwrap_or(&m[0].to_owned()).clone()
    });
    if expanded == "~/.hermes" {
        return home.to_path_buf();
    }
    if let Some(relative) = expanded.strip_prefix("~/.hermes/") {
        return home.join(relative);
    }
    if let Some(relative) = expanded.strip_prefix("~/")
        && let Some(parent) = std::env::var_os("HOME")
    {
        return PathBuf::from(parent).join(relative);
    }
    let base = if script {
        home.join("scripts")
    } else {
        home.to_path_buf()
    };
    base.join(expanded.as_ref())
}

async fn script_path(
    home: &Path,
    variables: &HashMap<String, String>,
    script: &Value,
) -> Result<PathBuf, String> {
    let input = script
        .as_str()
        .map(strip)
        .filter(|p| !p.is_empty())
        .ok_or("script path is empty")?;
    let root = home.join("scripts");
    let root = fs::canonicalize(&root).await.or_else(|err| {
        if err.kind() == io::ErrorKind::NotFound {
            Ok(root)
        } else {
            Err(err.to_string())
        }
    })?;
    let input = resolve(home, variables, input, true);
    let path = match fs::canonicalize(&input).await {
        Ok(p) => p,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let expanded = std::path::absolute(&input).map_err(|err| err.to_string())?;
            let mut clean = PathBuf::new();
            for c in expanded.components() {
                if c == std::path::Component::ParentDir {
                    clean.pop();
                } else {
                    clean.push(c);
                }
            }
            if !clean.starts_with(&root) {
                return Err(format!("script path resolves outside {}", root.display()));
            }
            return Err(format!("script not found: {}", clean.display()));
        }
        Err(e) => return Err(e.to_string()),
    };
    if !path.starts_with(root.as_path()) {
        return Err(format!("script path resolves outside {}", root.display()));
    }
    let metadata = fs::metadata(&path).await.map_err(|err| err.to_string())?;
    if !metadata.is_file() {
        return Err(format!("script path is not a file: {}", path.display()));
    }
    Ok(path)
}

fn bash() -> io::Result<OsString> {
    use rustix::fs::{Access, access};
    let path = std::env::var_os("PATH").unwrap_or_default();
    let user = std::env::var("USER").unwrap_or_default();
    let dirs = std::env::split_paths(&path)
        .chain(
            [
                "/usr/bin",
                "/bin",
                "/run/current-system/sw/bin",
                &format!("/etc/profiles/per-user/{user}/bin"),
            ]
            .map(PathBuf::from),
        )
        .chain(std::env::home_dir().map(|p| p.join(".nix-profile/bin")))
        .chain([PathBuf::from("/nix/var/nix/profiles/default/bin")]);
    dirs.map(|p|p.join("bash")).chain(std::env::var_os("SHELL").map(PathBuf::from).filter(|p|p.ends_with("bash")))
        .find(|p|p.is_file() && access(p.as_path(), Access::EXEC_OK).is_ok())
        .map(PathBuf::into_os_string).ok_or_else(||io::Error::other("No shell found. Hermes needs bash (Git for Windows on Windows). Run `hermes pm install` or reinstall the bundle."))
}

async fn execute(
    runtime: &dyn WebhookRuntime,
    home: &Path,
    path: &Path,
    interpreter: &OsStr,
    input: &str,
) -> io::Result<std::process::Output> {
    let mut process = Command::new(interpreter);
    process
        .env_clear()
        .envs(runtime.script_environment(home)?)
        .arg(path)
        .current_dir(path.parent().unwrap_or(home))
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = process.spawn()?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| io::Error::other("no script stdin"))?;
    // Drain both output streams concurrently with a potentially large input.
    let write = async move {
        match stdin.write_all(input.as_bytes()).await {
            Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
            result => result,
        }
    };
    let ((), output) = tokio::try_join!(write, child.wait_with_output())?;
    Ok(output)
}

pub(super) async fn run(
    runtime: &dyn WebhookRuntime,
    home: &Path,
    limit: Duration,
    script: &Value,
    payload: &mut Value,
) -> bool {
    let path = match script_path(home, &runtime.variables(), script).await {
        Ok(path) => path,
        Err(reason) => {
            warn!(target:LOG,"[webhook] script ignored webhook: {reason}");
            return false;
        }
    };
    let is_shell = path
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("sh") || x.eq_ignore_ascii_case("bash"));
    let interpreter = match is_shell.then(bash) {
        Some(Err(problem)) => {
            warn!(target:LOG,"[webhook] script ignored webhook: {problem}");
            return false;
        }
        Some(Ok(bash)) => bash,
        None => runtime.script_python(),
    };
    let input = wire_json::ascii(payload);
    let run = execute(runtime, home, &path, &interpreter, &input);
    let output = match timeout(limit, run).await {
        Ok(Ok(output)) => output,
        Ok(Err(e)) => {
            warn!(target:LOG,"[webhook] script execution failed: {e}");
            return false;
        }
        Err(_) => {
            warn!(target:LOG,"[webhook] script timed out: {}",path.display());
            return false;
        }
    };
    let redact = |bytes: &[u8]| {
        runtime.redact_script_output(strip(
            &String::from_utf8_lossy(bytes)
                .replace("\r\n", "\n")
                .replace('\r', "\n"),
        ))
    };
    let (stdout, stderr) =
        match redact(&output.stdout).and_then(|out| Ok((out, redact(&output.stderr)?))) {
            Ok(values) => values,
            Err(e) => {
                warn!(target:LOG,"[webhook] Failed to redact script output: {e}");
                let fallback = "[REDACTED - redaction failed]";
                (fallback.to_owned(), fallback.to_owned())
            }
        };
    if !output.status.success() {
        use std::os::unix::process::ExitStatusExt as _;
        let code = output
            .status
            .code()
            .unwrap_or_else(|| -output.status.signal().unwrap_or_default());
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let error: String = stderr.chars().take(200).collect();
        let message =
            format!("[webhook] script ignored webhook path={name} code={code} stderr={error}");
        if stdout.is_empty() && stderr.is_empty() {
            warn!(target:LOG,"{message}");
        } else {
            info!(target:LOG,"{message}");
        }
        return false;
    }
    if stdout.is_empty() || stdout == "[SILENT]" {
        return false;
    }
    match parse(&stdout) {
        Ok(Value::Object(data)) if data.is_empty() => return true,
        Ok(Value::Object(data)) => {
            *payload = Value::Object(data);
        }
        Ok(_) => {
            warn!(target:LOG,"[webhook] script stdout must be a JSON object or text");
            return false;
        }
        Err(_) => {
            let Some(data) = payload.as_object_mut() else {
                return false;
            };
            data.insert("script_output".to_owned(), Value::String(stdout));
        }
    }
    payload["[SILENT]"] != true && payload["__hermes_ignore__"] != true
}
