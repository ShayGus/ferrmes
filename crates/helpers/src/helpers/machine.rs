//! Where Hermes runs: in a container, in the Linux of Windows (WSL) or in Termux. It is
//! `hermes_platform/host/runtime.py`.

use std::{fs, path::Path, sync::LazyLock};

use serde_json::Value;

use super::{env::var, homes::MODULE};
use crate::{
    python::{pattern, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
    },
    step::Step,
};

const FACTS: &str = "hermes_platform.host.runtime:__dict__";

pub(super) const RULES: &[Rule] = &[
    flow!("hermes_constants:is_wsl", |call| async {
        is_wsl(&Live::name(call, MODULE)).await
    })
    .alone(),
    flow!("hermes_platform.host.runtime:is_wsl", |call| async {
        is_wsl(&Live::name(call, MODULE)).await
    })
    .alone(),
    flow!("hermes_constants:is_container", |call| async {
        is_container(&Live::name(call, MODULE)).await
    })
    .alone(),
    flow!("hermes_platform.host.runtime:is_container", |call| async {
        is_container(&Live::name(call, MODULE)).await
    })
    .alone(),
    flow!("hermes_constants:_detect_container", |call| async {
        has_container(&Live::name(call, MODULE)).await
    })
    .alone(),
    flow!("hermes_constants:is_termux", |call| async {
        let near = Live::name(call, MODULE);
        let prefix = var(&near, "PREFIX").await?.unwrap_or_default();
        let is_named = var(&near, "TERMUX_VERSION")
            .await?
            .is_some_and(|version| !version.is_empty());
        Ok::<_, crate::rules::HermesError>(is_named || prefix.contains("com.termux/files/usr"))
    })
    .alone(),
    plain!(
        "hermes_constants:windows_path_to_wsl",
        &[],
        |call, path: Option<String>| { from_windows(&path.unwrap_or_default()) }
    ),
    plain!(
        "hermes_constants:wsl_unc_path_to_posix",
        &[],
        |call, path: Option<String>| { from_share(&path.unwrap_or_default()) }
    ),
    flow!(
        "hermes_constants:translate_cwd_for_wsl_backend",
        |call, cwd: String| async {
            if !is_wsl(&Live::name(call, MODULE)).await? {
                return Ok(cwd);
            }
            Ok::<_, crate::rules::HermesError>(
                from_share(&cwd)
                    .or_else(|| from_windows(&cwd))
                    .unwrap_or(cwd),
            )
        }
    )
    .alone(),
];

/// The answer that the module keeps after the first question.
async fn kept(near: &Live<'_>, name: &str) -> Step<Option<bool>> {
    near.other(FACTS).call("get", [name]).await
}

async fn is_wsl(near: &Live<'_>) -> Step<bool> {
    if let Some(known) = kept(near, "_wsl_detected").await? {
        return Ok(known);
    }
    let version = fs::read_to_string("/proc/version").unwrap_or_default();
    let is_wsl = version.to_lowercase().contains("microsoft");
    near.other(FACTS).put("", "_wsl_detected", is_wsl).await?;
    Ok(is_wsl)
}

pub(super) async fn is_container(near: &Live<'_>) -> Step<bool> {
    if let Some(known) = kept(near, "_container_detected").await? {
        return Ok(known);
    }
    let is_container = has_container(near).await?;
    near.other(FACTS)
        .put("", "_container_detected", is_container)
        .await?;
    Ok(is_container)
}

/// The same without the kept answer.
pub(super) async fn has_container(near: &Live<'_>) -> Step<bool> {
    let host: Value = near
        .other("os:environ")
        .call("get", ["KUBERNETES_SERVICE_HOST"])
        .await?;
    Ok(host.as_str().is_some_and(|host| !host.is_empty()) || has_files())
}

fn has_files() -> bool {
    let names = [
        "docker",
        "podman",
        "/lxc/",
        "kubepods",
        "containerd",
        "crio",
    ];
    let group = fs::read_to_string("/proc/1/cgroup").unwrap_or_default();
    if Path::new("/.dockerenv").exists()
        || Path::new("/run/.containerenv").exists()
        || names.iter().any(|name| group.contains(name))
    {
        return true;
    }
    // Only the line of the root says it. The others can belong to containers that this computer runs.
    let mounts = fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
    let mut roots = mounts
        .lines()
        .filter(|line| line.split_whitespace().nth(4) == Some("/"));
    roots.any(|line| {
        ["kubepods", "containerd", "crio"]
            .iter()
            .any(|name| line.contains(name))
    })
}

/// `C:\work` is `/mnt/c/work`.
fn from_windows(path: &str) -> Option<String> {
    static PATH: LazyLock<regex::Regex> = LazyLock::new(|| pattern(r"^([A-Za-z]):[\\/]([^\n]*)$"));
    let parts = PATH.captures(strip(path))?;
    Some(format!(
        "/mnt/{}/{}",
        parts[1].to_lowercase(),
        parts[2].replace('\\', "/")
    ))
}

/// `\\wsl$\Ubuntu\home` is `/home`.
fn from_share(path: &str) -> Option<String> {
    static SHARE: LazyLock<regex::Regex> =
        LazyLock::new(|| pattern(r"(?i)^\\\\wsl(?:\.localhost|\$)\\[^\\]+\\([^\n]*)$"));
    let path = strip(path).replace('/', "\\");
    let parts = SHARE.captures(&path)?;
    Some(format!("/{}", parts[1].replace('\\', "/")))
}
