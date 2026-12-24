//! Brings a missing package. It is `pm/client.py`: the worker of the package tool does the work.

use std::path::Path;

use serde_json::{Value, json};

use crate::{
    Step,
    environments::{refuse_change, runs_from_selected},
    installed::{is_installed, may_install, refusal, variables_for},
    near::{install_error, repo_root, variables},
    packages::{package, walk},
    python::repr,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{for_python, inner},
        values::{AnyPath, Object, Plain},
    },
    runtime::{PYTHON, is_runtime},
    target,
    worker::{Caller, Task, request},
};

const MODULE: &str = "pm.client";

macro_rules! named {
    ($name:literal) => {
        concat!("pm.client:", $name)
    };
}

pub(super) const RULES: &[Rule] = &[
    inner!(named!("_missing_or_refuse"), |call, name: String| async {
        missing(&Live::name(call, MODULE), &name).await
    })
    .alone(),
    inner!(
        named!("ensure"),
        |call, name: String, base_env: Option<Plain>, explicit: bool, verify: bool| async {
            let near = Live::name(call, MODULE);
            bring(&near, &name, explicit, verify).await?;
            let base = match base_env {
                Some(Plain(Value::Object(base))) => base,
                _ => variables(&near).await?,
            };
            let all = variables_for(&near, &[&name], base).await?;
            near.made_by("pm.package:Runner", (name, Plain(all.into())))
                .await
        }
    )
    .keeps(&["progress", "download_progress", "pause_event"])
    .alone(),
    inner!(
        named!("sync_venv"),
        |call,
         extras: Option<Plain>,
         explicit: bool,
         plugins: Option<Object>,
         repair: bool,
         project_root: Option<AnyPath>,
         evict_incompatible_plugins: bool,
         automatic: Option<Vec<String>>,
         carried: Option<Vec<String>>| async {
            let near = Live::name(call, MODULE);
            may_ask(&near).await?;
            refuse_change(&near).await?;
            let extras = extras.map_or(Value::Null, |Plain(extras)| extras);
            let project = project_root.map(|AnyPath(project)| project);
            let is_lazy = !explicit && !repair;
            if is_lazy && extras.as_array().is_some_and(|extras| !extras.is_empty()) {
                may_extend(&near, &extras, project.as_deref()).await?;
            }
            let plugins = match plugins {
                None => Value::Null,
                Some(_) => encoded(&near).await?,
            };
            let arguments = json!({
                "extras": extras,
                "explicit": explicit,
                "repair": repair,
                "plugins": plugins,
                "evict_incompatible_plugins": evict_incompatible_plugins,
                "automatic": automatic,
                "carried": carried,
            });
            let caller = Caller::default();
            let done = request(
                &near,
                Task::SyncVenv,
                arguments,
                &caller,
                project.as_deref(),
            );
            done.await.map(drop)
        }
    )
    .keeps(&["plugins"])
    .alone(),
];

/// Brings a package when it is not there. `is_asked` means that the user wants it now, so the worker looks again.
pub(crate) async fn bring(near: &Live<'_>, name: &str, is_asked: bool, check: bool) -> Step<()> {
    may_ask(near).await?;
    if !is_asked && !package(name)?.is_state && missing(near, name).await?.is_empty() {
        return Ok(());
    }
    let caller = Caller {
        progress: near.given_or_none("progress"),
        download_progress: near.given_or_none("download_progress"),
        pause: near.given_or_none("pause_event"),
    };
    if caller.is_paused().await? {
        let class = "pm.downloader:DownloadPaused";
        return Err(HermesError::new(class, "install paused"));
    }
    let mut arguments = json!({"name": name, "explicit": is_asked});
    if !check {
        arguments["verify"] = false.into();
    }
    let done = request(near, Task::Ensure(name), arguments, &caller, None);
    done.await.map(drop)
}

/// The worker itself, and a pass with many requests that shares one worker, stay in Python.
async fn may_ask(near: &Live<'_>) -> Step<()> {
    let shared = near
        .other("pm.client:_worker_session")
        .make("get", ())
        .await?;
    if shared.is_some() || is_runtime(near).await? {
        return Err(for_python());
    }
    Ok(())
}

/// The packages that must come first. It is an error when nobody can bring them.
async fn missing(near: &Live<'_>, name: &str) -> Step<Vec<String>> {
    let mut missing = Vec::new();
    for package in walk(&[name])? {
        if !is_installed(near, &package.name).await? {
            missing.push(package);
        }
    }
    if missing.is_empty() {
        return Ok(Vec::new());
    }
    let target = target::current(near).await?;
    for package in &missing {
        let reason = package.missing_reason(&target).map(str::to_owned);
        if let Some(reason) = reason.or_else(|| package.abi_reason(&target)) {
            let cause = format!("unavailable on {target}: {reason}");
            return Err(install_error(&package.name, &cause, "none"));
        }
    }
    let missing: Vec<_> = missing.iter().map(|package| package.name.clone()).collect();
    if !may_install(near).await? {
        return Err(refusal(near, name, &missing.join(", ")).await?);
    }
    Ok(missing)
}

/// An environment that this Hermes does not use must not become the one of all later processes.
async fn may_extend(near: &Live<'_>, extras: &Value, project: Option<&Path>) -> Step<()> {
    let own = repo_root(near).await?;
    if runs_from_selected(near, project.unwrap_or(&own)).await? {
        return Ok(());
    }
    let prefix: String = near.other(PYTHON).field("prefix").await?;
    let what = format!(
        "{}: this process is not running from the install's dependency environment ({prefix}); \
         only an explicit install may change what later processes boot into",
        repr(extras)
    );
    Err(refusal(near, "venv", &what).await?)
}

/// The plugins in the form of the worker. A new selection changes settings first, and that is a part of the plugins.
async fn encoded(near: &Live<'_>) -> Step<Value> {
    let plugins = near.given("plugins");
    if plugins.is_one_of(&["pm.plugin_inputs:Selection"]).await? {
        return Err(for_python());
    }
    let Plain(plugins) = near.function("pm.plugin_inputs:encode", [plugins]).await?;
    Ok(plugins)
}
