//! The cleaning of old working folders of git every six hours, in a thread of its own.

use std::{collections::BTreeSet, path::Path, time::Duration};

use ferrmes_access::access::ask::{Done, ask, except, must};
use ferrmes_base::{
    files, python,
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
        values::{Items, Truth, Tuple},
    },
};
use serde_json::{Map, Value, json};
use tokio::{process::Command, time};

use super::{due, get};

const INTERVAL: f64 = 6.0 * 3600.0;
const GIT_WAIT: Duration = Duration::from_secs(5);
const CLEAN: &str = "cron.scheduler:_maybe_run_worktree_maintenance.<locals>._run";

/// `_worktree_maintenance_repos()`: the repositories that have working folders of Hermes.
async fn repos(near: &Live<'_>) -> Done<Vec<String>> {
    let mut repos = BTreeSet::new();
    let known = ask::<Items<String>>(
        near,
        "hermes_cli.worktree_registry:registered_repos",
        json!([]),
    )
    .await;
    if let Ok(Items(known)) = except(known)? {
        repos.extend(known);
    }
    if let Ok(root) =
        except(ask::<String>(near, "cron.scheduler:project_root_str", json!([])).await)?
        && Path::new(&root).join(".git").exists()
    {
        repos.insert(root);
    }
    let of_jobs = async {
        let git: Value = ask(
            near,
            "hermes_platform.resolver.git:resolve_usable_git",
            json!([]),
        )
        .await?;
        if !python::is_true(&git) {
            return Ok(Vec::new());
        }
        let git = python::str_of(&git);
        let jobs = due::jobs_of(near, "cron.jobs:load_jobs").await?;
        let folders = jobs.iter().map(|job| get(job, "workdir"));
        let folders = folders
            .filter(|folder| python::is_true(folder))
            .map(python::str_of);
        let mut tops = Vec::new();
        for folder in folders {
            tops.extend(top_of(&git, python::strip(&folder)).await);
        }
        Ok(tops)
    };
    if let Ok(found) = except(of_jobs.await)? {
        repos.extend(found);
    }
    let has_folders = |repo: &String| Path::new(repo).join(".worktrees").is_dir();
    Ok(repos.into_iter().filter(has_folders).collect())
}

/// The top folder of the repository of a job. A program that hangs is stopped after five seconds.
async fn top_of(git: &str, folder: &str) -> Option<String> {
    if folder.is_empty() || !Path::new(folder).is_dir() {
        return None;
    }
    let mut command = Command::new(git);
    command
        .args(["-C", folder, "rev-parse", "--show-toplevel"])
        .kill_on_drop(true);
    let output = time::timeout(GIT_WAIT, command.output()).await.ok()?.ok()?;
    let top = String::from_utf8_lossy(&output.stdout);
    let top = python::strip(&top);
    (output.status.success() && !top.is_empty()).then(|| top.to_owned())
}

/// `_maybe_run_worktree_maintenance()`.
async fn start(near: &Live<'_>) -> Done<()> {
    const LAST: &str = "_last_worktree_maintenance_at";
    let home: Value = ask(near, "hermes_constants:get_hermes_home", json!([])).await?;
    let home: String = ask(near, "builtins:str", json!([home])).await?;
    let now: f64 = ask(near, "time:monotonic", json!([])).await?;
    let lock = near.other("cron.scheduler:_worktree_maintenance_lock");
    let is_due = lock.hold("", async {
        let times: Option<Map<String, Value>> = near
            .other(&format!("cron.scheduler:{LAST}"))
            .field("")
            .await?;
        let mut times = times.unwrap_or_default();
        let last = times.get(&home).and_then(Value::as_f64);
        if last.is_some_and(|last| now - last < INTERVAL) {
            return Ok(false);
        }
        times.insert(home, json!(now));
        near.other("cron.scheduler:__dict__")
            .put("", LAST, times)
            .await?;
        Ok(true)
    });
    if !is_due.await? {
        return Ok(());
    }
    let clean = must(near.callback(CLEAN, json!({}), &[]).await?)?;
    let context = near
        .other("contextvars:copy_context")
        .part_of("", ())
        .await?;
    let how = json!({
        "target": context.child("run").await?, "args": Tuple { items: (clean,) },
        "name": "cron-worktree-prune", "daemon": true,
    });
    let thread = near
        .other("cron.scheduler:threading.Thread")
        .part_of_named("", (), how)
        .await?;
    thread.call::<Value>("start", ()).await.map(drop)
}

/// `claim_due_worktree_repos(repos, interval)`.
async fn claim(near: &Live<'_>, repos: Vec<String>, interval: f64) -> Done<Vec<String>> {
    let now: f64 = ask(near, "time:monotonic", json!([])).await?;
    let times = near.other("cron.scheduler_worktree_maintenance:_last_worktree_prune_at");
    let lock = near.other("cron.scheduler_worktree_maintenance:_lock");
    lock.hold("", async {
        let mut due = Vec::new();
        for repo in repos {
            let key = files::resolve(Path::new(&repo))
                .to_string_lossy()
                .into_owned();
            let last: Option<f64> = times.call("get", [&key]).await?;
            if last.is_none_or(|last| now - last >= interval) {
                times.put("", &key, now).await?;
                due.push(repo);
            }
        }
        Ok(due)
    })
    .await
}

/// `run_sweep(discover, interval_seconds=…, wait_seconds=…)`.
async fn sweep(near: &Live<'_>, discover: &Live<'_>, interval: f64, wait: Option<f64>) -> Done<()> {
    let module = "cron.scheduler_worktree_maintenance";
    let claim_slot = format!("{module}:claim_sweep_slot");
    if !ask::<Truth>(near, &claim_slot, json!([wait])).await?.0 {
        tracing::debug!("Cron worktree maintenance skipped: another sweep is still running");
        return Ok(());
    }
    let done = async {
        let Items(found) = discover
            .call::<Option<Items<String>>>("", ())
            .await?
            .unwrap_or(Items(Vec::new()));
        let claim = near.other(&format!("{module}:claim_due_worktree_repos"));
        let due: Vec<String> = claim.call("", (found, interval)).await?;
        for repo in due {
            let pruned = ask::<Value>(
                near,
                "hermes_cli.worktree_ops:_prune_stale_worktrees",
                json!([repo]),
            );
            if except(pruned.await)?.is_err() {
                tracing::debug!("Cron worktree maintenance failed for {repo}");
            }
        }
        Ok(())
    };
    let done = done.await;
    let release = format!("{module}:release_sweep_slot");
    ask::<Value>(near, &release, json!([])).await?;
    if except(done)?.is_err() {
        tracing::debug!("Cron worktree maintenance skipped");
    }
    Ok(())
}

macro_rules! near {
    ($call:expr) => {
        Live::name($call, "cron.scheduler:logger")
    };
}

pub static RULES: &[Rule] = &[
    flow!("cron.scheduler:_worktree_maintenance_repos", |call| async {
        repos(&near!(call)).await
    }),
    flow!(
        "cron.scheduler:_maybe_run_worktree_maintenance",
        |call| async { start(&near!(call)).await }
    ),
    inner!(
        "cron.scheduler:_maybe_run_worktree_maintenance.<locals>._run",
        |call| async {
            let near = near!(call);
            let sweep = near.other("cron.scheduler_worktree_maintenance:run_sweep");
            let discover = near.other("cron.scheduler:_worktree_maintenance_repos");
            let how = json!({"interval_seconds": INTERVAL});
            sweep.call_named::<Value>("", [discover], how).await
        }
    ),
    flow!(
        "cron.scheduler_worktree_maintenance:claim_sweep_slot",
        |call, wait_seconds: Option<f64>| async {
            let near = near!(call);
            let wait = match wait_seconds {
                Some(wait) => wait,
                None => {
                    near.other("cron.scheduler_worktree_maintenance:SWEEP_WAIT_SECONDS")
                        .field("")
                        .await?
                }
            };
            let slot = near.other("cron.scheduler_worktree_maintenance:_sweep_slot");
            slot.call_named::<bool>("acquire", (), json!({"timeout": wait}))
                .await
        }
    ),
    flow!(
        "cron.scheduler_worktree_maintenance:release_sweep_slot",
        |call| async {
            let slot = Live::name(call, "cron.scheduler_worktree_maintenance:_sweep_slot");
            slot.call::<Value>("release", ()).await.map(drop)
        }
    ),
    flow!(
        "cron.scheduler_worktree_maintenance:claim_due_worktree_repos",
        |call, interval_s: f64| async {
            let near = near!(call);
            let repos = ask(
                &near,
                "builtins:list",
                json!([Live::argument(call, "repos")]),
            )
            .await?;
            claim(&near, repos, interval_s).await
        }
    ),
    flow!(
        "cron.scheduler_worktree_maintenance:run_sweep",
        |call, interval_seconds: f64, wait_seconds: Option<f64>| async {
            sweep(
                &near!(call),
                &Live::argument(call, "discover"),
                interval_seconds,
                wait_seconds,
            )
            .await
        }
    ),
];
