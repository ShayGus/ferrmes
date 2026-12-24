//! What the gateway does when the files of Hermes change while it runs. It is `gateway/code_skew.py` and
//! `gateway/runtime_downgrade_exit.py` of Hermes.
//!
//! Python loads a file only when it needs it. After an update such a file can be newer than the ones in memory. So
//! some functions refuse their work then. If the files went back to a version that has no such gateway, this one ends,
//! and the service manager starts the gateway of that version.

use std::{fs, io, path::Path};

use serde_json::{Value, json};

use super::objects::{is_on, module};
use crate::gateway::{
    commands::step::{Step, except, log_error},
    python::{first_letters, is_true, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner, plain},
        values::{HermesPath, Items, Tuple},
    },
};

const SKEW: &str = "gateway.code_skew";
const FINGERPRINT: &str = "gateway.code_skew:_fingerprint";
const AT_START: &str = ":_boot_fingerprint";
const DOWNGRADE: &str = "gateway.runtime_downgrade_exit";
const READ: &str = "gateway.runtime_downgrade_exit:runtime_downgrade_watcher.<locals>._read";
const STOP: &str = "gateway.runtime_downgrade_exit:_stop_or_exit";
/// The next gateway starts only after this code, see `gateway/restart.py`.
const START_AGAIN: &str = "gateway.restart:GATEWAY_SERVICE_RESTART_EXIT_CODE";
/// So many looks must see the same, because an update changes the files one after the other.
pub(super) const LOOKS: u32 = 2;

pub(super) const RULES: &[Rule] = &[
    flow!(FINGERPRINT, |call| async {
        let root = Live::name(call, "gateway.code_skew:_PROJECT_ROOT");
        let read = "hermes_cli.main:_read_git_revision_fingerprint";
        let read = root.function::<Value>(read, [&root]);
        Ok::<_, HermesError>(except(read.await)?.unwrap_or_default())
    }),
    flow!("gateway.code_skew:record_boot_fingerprint", |call| async {
        let near = Live::name(call, FINGERPRINT);
        let module = module(&near, SKEW).await?;
        let known: Value = module.field("_boot_fingerprint").await?;
        if known.is_null() {
            let now: Value = near.call("", ()).await?;
            module.set("_boot_fingerprint", now).await?;
        }
        Ok::<_, HermesError>(())
    }),
    plain!(
        "gateway.code_skew:_short",
        &[],
        |call, fingerprint: String| short(&fingerprint)
    ),
    flow!("gateway.code_skew:current_code_sha", |call| async {
        let now: Option<String> = Live::name(call, FINGERPRINT).call("", ()).await?;
        let commit = now.as_deref().map(commit);
        let commit = commit.filter(|commit| !["", "unresolved"].contains(commit));
        Ok::<_, HermesError>(commit.map(ToOwned::to_owned))
    }),
    flow!(
        "gateway.code_skew:detect_code_skew",
        &[AT_START],
        |call| async {
            let Some(old) = call.need::<Option<String>>(AT_START).flatten() else {
                return Ok(None);
            };
            let now: Option<String> = Live::name(call, FINGERPRINT).call("", ()).await?;
            let now = now.filter(|now| *now != old);
            Ok::<_, HermesError>(now.map(|now| Tuple {
                items: vec![short(&old).to_owned(), short(&now).to_owned()],
            }))
        }
    ),
    flow!(
        "gateway.runtime_downgrade_exit:tree_predates_runtime",
        |call, root: HermesPath| async {
            let near = Live::name(call, "hermes_cli.update_downgrade_guard:SCHEMA_SOURCES");
            let marker = near.other("hermes_cli.update_downgrade_guard:_RUNTIME_SCHEMA_MARKER");
            let marker: String = marker.field("").await?;
            let patterns: Items<String> = near.field("").await?;
            // A file that goes away in the middle of an update says nothing.
            let sources: Result<Vec<_>, _> = patterns
                .0
                .iter()
                .map(|pattern| texts(&root.path, pattern))
                .collect();
            let sources = sources.unwrap_or_default().concat();
            let has_ledger = sources.iter().any(|source| source.contains(&marker));
            Ok::<_, HermesError>(!sources.is_empty() && !has_ledger)
        }
    ),
    flow!(
        "gateway.runtime_downgrade_exit:downgrade_reason",
        |call, skew: Value, update_in_progress: Value| async {
            if !is_true(&skew) || is_true(&update_in_progress) {
                return Ok(None);
            }
            let predates: Value = Live::argument(call, "predates").call("", ()).await?;
            if !is_true(&predates) {
                return Ok(None);
            }
            let skew: Result<Items<Value>, _> = serde_json::from_value(skew);
            let Ok([old, now]) =
                skew.map(|skew| <[Value; 2]>::try_from(skew.0).unwrap_or_default())
            else {
                return Ok(None);
            };
            let (old, now) = (str_of(&old), str_of(&now));
            Ok::<_, HermesError>(Some(format!(
                "This gateway loaded {old}, but its checkout is now at {now}, a release that predates the gateway \
                 runtime. Downgrading is unsupported; stopping so the service manager starts the older release's own \
                 gateway."
            )))
        }
    ),
    flow!(STOP, |call| async {
        let runner = Live::argument(call, "runner");
        if let Err(error) = except(runner.call::<Value>("stop", ()).await)? {
            // The stop loads files that the other version does not have. Without an end here, the process stays.
            let text = "Gateway stop failed on the downgraded checkout; exiting now";
            log_error(&runner, DOWNGRADE, "error", text, &error).await?;
            runner.given("hard_exit").call::<Value>("", [1]).await?;
        }
        Ok::<_, HermesError>(())
    }),
    flow!(
        "gateway.runtime_downgrade_exit:runtime_downgrade_watcher",
        |call, poll_s: Value, max_polls: Option<u32>| async {
            let runner = Live::argument(call, "runner");
            // Python loads these now. Later, their files can be of the other version.
            let skew = match Live::optional(call, "skew_fn") {
                Some(skew) => skew,
                None => {
                    runner
                        .other("gateway.code_skew:detect_code_skew")
                        .part("")
                        .await?
                }
            };
            let update = match Live::optional(call, "update_probe") {
                Some(update) => update,
                None => {
                    runner
                        .other("hermes_cli.update_lock:update_in_progress")
                        .part("")
                        .await?
                }
            };
            let known =
                json!({"skew": skew, "update": update, "predates": runner.given("predates")});
            let read = runner.callback(READ, known, &[]).await?;
            let (mut looks, mut seen) = (0, 0);
            while is_on(&runner, "_running").await? && max_polls.is_none_or(|most| looks < most) {
                looks += 1;
                let aside = "gateway.runtime_downgrade_exit:asyncio.to_thread";
                let reason: Value = runner.function(aside, [&read]).await?;
                seen = if is_true(&reason) { seen + 1 } else { 0 };
                if seen >= LOOKS {
                    tracing::error!("{}", str_of(&reason));
                    runner.set("_exit_reason", reason).await?;
                    return stop_aside(&runner, "_runtime_downgrade_stop").await;
                }
                let sleep = "gateway.runtime_downgrade_exit:asyncio.sleep";
                runner.function::<Value>(sleep, [&poll_s]).await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    inner!(READ, |call| async {
        let skew = Live::argument(call, "skew");
        // A lock that nobody can read does not say that the update is over.
        let update = skew.given("update").call::<Value>("", ()).await;
        let is_busy = except(update)?.map_or(true, |busy| is_true(&busy));
        let found: Value = skew.call("", ()).await?;
        let about = json!({"update_in_progress": is_busy, "predates": skew.given("predates")});
        skew.other("gateway.runtime_downgrade_exit:downgrade_reason")
            .call_named::<Value>("", [found], about)
            .await
    }),
];

/// Ends the gateway in a task of its own, with the code that starts it again. A stop ends all tasks of the gateway, so
/// the watch cannot wait for it. The gateway keeps the task in this field.
pub(super) async fn stop_aside(runner: &Live<'_>, field: &str) -> Step<()> {
    let code: Value = runner.other(START_AGAIN).field("").await?;
    runner.set("_exit_code", code).await?;
    let work = runner.other(STOP).later("", [runner]).await?;
    let task = runner
        .other("asyncio:get_running_loop")
        .part_of("", ())
        .await?
        .later("create_task", [work])
        .await?;
    runner.set(field, task).await
}

/// The texts of the files for a pattern such as `folder/start*.py`. Only the name of the file has a star.
fn texts(root: &Path, pattern: &str) -> io::Result<Vec<String>> {
    let (folder, name) = pattern.rsplit_once('/').unwrap_or(("", pattern));
    let folder = root.join(folder);
    let files = match name.split_once('*') {
        _ if !folder.is_dir() => Vec::new(),
        None => Vec::from([folder.join(name)]),
        Some((start, end)) => fs::read_dir(folder)?
            .filter_map(Result::ok)
            .filter(|file| {
                let name = file.file_name();
                let name = name.to_string_lossy();
                let rest = name.strip_prefix(start);
                rest.is_some_and(|rest| rest.ends_with(end))
            })
            .map(|file| file.path())
            .collect(),
    };
    files
        .iter()
        .filter(|file| file.exists())
        .map(|file| Ok(String::from_utf8_lossy(&fs::read(file)?).into_owned()))
        .collect()
}

/// The commit in `git:refs/heads/main:abc123`.
fn commit(fingerprint: &str) -> &str {
    fingerprint.rsplit(':').next().unwrap_or(fingerprint)
}

fn short(fingerprint: &str) -> &str {
    match commit(fingerprint) {
        "" => fingerprint,
        "unresolved" => "unresolved",
        commit => first_letters(commit, 10),
    }
}
