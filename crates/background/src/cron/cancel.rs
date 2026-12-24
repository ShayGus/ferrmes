//! A person stops a run: `cron/cancellation.py`. The wish is a file, because the run can be in another program.

use std::{
    fs,
    io::{self, Write as _},
    path::{Path, PathBuf},
    time::Duration,
};

use ferrmes_access::access::ask::{Done, ask, except};
use ferrmes_base::{
    files, python,
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{AnyPath, HermesPath, Plain},
    },
};
use serde_json::{Value, json};

use super::{
    Job,
    files::{os_at, read_text},
    get, value_error,
};

const MAX_AGE: Duration = Duration::from_hours(24);
const NO_REASON: &str = "cancelled on request (hermes cron cancel)";

/// `_marker_path(execution_id)`.
async fn marker(near: &Live<'_>, id: &Value) -> Done<PathBuf> {
    let id = if python::is_true(id) {
        python::str_of(id)
    } else {
        String::new()
    };
    let id = python::strip(&id);
    if matches!(id, "" | "." | "..") || id.contains(['/', '\\']) {
        return Err(value_error(format!(
            "Not a usable execution id: {}",
            python::quoted(id)
        )));
    }
    let AnyPath(home) = ask(near, "cron.cancellation:get_hermes_home", json!([])).await?;
    Ok(files::resolve(&home)
        .join("cron/cancels")
        .join(format!("{id}.cancel")))
}

/// Files of runs that ended long ago go away.
fn prune(folder: &Path) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let age = entry
            .metadata()
            .and_then(|file| file.modified())
            .ok()
            .and_then(|time| time.elapsed().ok());
        if age.is_some_and(|age| age > MAX_AGE) {
            // The next wish tries it again.
            fs::remove_file(entry.path()).ok();
        }
    }
}

/// Writes the file whole and only when there is none: the first reason stays.
fn publish(path: &Path, text: &str) -> io::Result<()> {
    let folder = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(folder)?;
    let mut file = tempfile::Builder::new()
        .prefix(".cancel_")
        .tempfile_in(folder)?;
    file.write_all(text.as_bytes())?;
    match file.persist_noclobber(path) {
        Err(error) if error.error.kind() != io::ErrorKind::AlreadyExists => Err(error.error),
        _ => Ok(()),
    }
}

/// `request_cancel(execution_id, reason=reason)`.
pub async fn request(near: &Live<'_>, id: &Value, reason: Option<&str>) -> Done<PathBuf> {
    let path = marker(near, id).await?;
    let reason = reason
        .filter(|reason| !reason.is_empty())
        .unwrap_or(NO_REASON);
    os_at(publish(&path, python::strip(reason)), &path)?;
    if let Some(folder) = path.parent() {
        prune(folder);
    }
    Ok(path)
}

/// `cancel_requested(execution_id)`.
pub async fn is_requested(near: &Live<'_>, id: &Value) -> Done<bool> {
    match marker(near, id).await {
        Err(error) if error.is("builtins:ValueError") => Ok(false),
        path => Ok(path?.exists()),
    }
}

/// `CancelRequest(execution_id).reason`.
pub async fn reason(near: &Live<'_>, id: &Value) -> Done<String> {
    let text = match marker(near, id).await {
        Err(error) if error.is("builtins:ValueError") => String::new(),
        path => read_text(&path?).unwrap_or_default(),
    };
    let text = python::strip(&text);
    Ok(if text.is_empty() { NO_REASON } else { text }.to_owned())
}

/// `finish_cancelled_run(job, execution_id, fire_owner)`.
pub async fn finish_cancelled(
    near: &Live<'_>,
    job: &Job,
    id: &str,
    owner: Option<&str>,
) -> Done<()> {
    let reason = reason(near, &id.into()).await?;
    let job_id = get(job, "id");
    let is_removed = "cron.scheduler:self_removal_delivery_allowed";
    if !ask::<bool>(near, is_removed, json!([job_id])).await? {
        let mut named = json!({"status": "cancelled"});
        if let Some(owner) = owner {
            named["expected_fire_owner"] = owner.into();
        }
        if super::hold::is_retry_run(job) {
            named["ladder_rung"] = true.into();
        }
        let args = json!([job_id, false, format!("Cancelled: {reason}")]);
        near.other("cron.scheduler:mark_job_run")
            .call_named::<Value>("", args, named)
            .await?;
    }
    finish(near, id, &reason, true).await.map(drop)
}

async fn finish(near: &Live<'_>, id: &str, error: &str, is_cancelled: bool) -> Done<Option<Plain>> {
    let mut named = json!({"success": false, "error": error});
    if is_cancelled {
        named["cancelled"] = true.into();
    }
    near.other("cron.scheduler:finish_execution")
        .call_named("", [id], named)
        .await
}

/// `finish_lost_execution(execution_id, error)`.
pub async fn finish_lost(near: &Live<'_>, id: &str, error: &str) -> Done<Option<Plain>> {
    if is_requested(near, &id.into()).await? {
        return finish(near, id, &reason(near, &id.into()).await?, true).await;
    }
    finish(near, id, error, false).await
}

/// `cancel_run(job_id, reason=reason)`.
async fn cancel_job(near: &Live<'_>, job: &str, reason: Option<&str>) -> Done<Value> {
    let run: Option<Plain> = ask(
        near,
        "cron.cancellation:cancellable_execution",
        json!([job]),
    )
    .await?;
    let Some(Plain(run)) = run else {
        return Ok(json!({
            "success": true, "cancelled": false, "execution_id": null,
            "detail": "No run of this job is in flight — nothing to cancel.",
        }));
    };
    request(near, &run["id"], reason).await?;
    Ok(json!({
        "success": true, "cancelled": true, "execution_id": run["id"], "status": run["status"], "pid": run["pid"],
        "detail": "Cancel requested; the run stops at its next cancel check.",
    }))
}

macro_rules! near {
    ($call:expr) => {
        Live::name($call, "cron.cancellation:get_hermes_home")
    };
}

pub static RULES: &[Rule] = &[
    flow!("cron.cancellation:request_cancel", |call,
                                               execution_id: Value,
                                               reason: Option<
        String,
    >| async {
        let path = request(&near!(call), &execution_id, reason.as_deref()).await?;
        Ok(HermesPath { path })
    }),
    flow!(
        "cron.cancellation:cancel_requested",
        |call, execution_id: Value| async { is_requested(&near!(call), &execution_id).await }
    ),
    flow!(
        "cron.cancellation:clear_cancel",
        |call, execution_id: Value| async {
            match marker(&near!(call), &execution_id).await {
                Err(error) if error.is("builtins:ValueError") => {}
                // No file is no error.
                path => drop(fs::remove_file(path?).ok()),
            }
            Ok(())
        }
    ),
    flow!(
        "cron.cancellation:CancelRequest.__init__",
        |call, execution_id: Value| async {
            let this = Live::argument(call, "self");
            let id = if python::is_true(&execution_id) {
                python::str_of(&execution_id)
            } else {
                String::new()
            };
            this.set("execution_id", id).await?;
            this.set("_reason", Value::Null).await
        }
    ),
    flow!("cron.cancellation:CancelRequest.is_set", |call| async {
        let id: Value = Live::argument(call, "self").field("execution_id").await?;
        is_requested(&near!(call), &id).await
    }),
    flow!("cron.cancellation:CancelRequest.reason", |call| async {
        let this = Live::argument(call, "self");
        if let Some(known) = this.field::<Option<String>>("_reason").await? {
            return Ok(known);
        }
        let id: Value = this.field("execution_id").await?;
        let reason = reason(&near!(call), &id).await?;
        this.set("_reason", &reason).await?;
        Ok(reason)
    }),
    flow!(
        "cron.cancellation:_CombinedCancelEvent.__init__",
        |call| async {
            let this = Live::argument(call, "self");
            let mut events = Vec::new();
            for event in
                ferrmes_access::access::ask::things(&this, json!(Live::argument(call, "events")))
                    .await?
            {
                if !event.same(&event.other("builtins:None")).await? {
                    events.push(event);
                }
            }
            this.set("_events", json!(events)).await
        }
    ),
    flow!(
        "cron.cancellation:_CombinedCancelEvent.is_set",
        |call| async { Ok(first_set(&Live::argument(call, "self")).await?.is_some()) }
    ),
    flow!("cron.cancellation:_CombinedCancelEvent.set", |call| async {
        let this = Live::argument(call, "self");
        for event in
            ferrmes_access::access::ask::things(&this, json!(this.child("_events").await?)).await?
        {
            event.call::<Value>("set", ()).await?;
        }
        Ok(())
    }),
    flow!(
        "cron.cancellation:_CombinedCancelEvent.reason",
        |call| async {
            match first_set(&Live::argument(call, "self")).await? {
                Some(event) => {
                    Ok(except(event.field::<Value>("reason").await)?.unwrap_or_default())
                }
                None => Ok(Value::Null),
            }
        }
    ),
    flow!("cron.cancellation:cancel_reason", |call| async {
        let event = Live::optional(call, "cancel_event");
        let reason = match event {
            Some(event) => except(event.field::<Value>("reason").await)?.unwrap_or_default(),
            None => Value::Null,
        };
        Ok(if python::is_true(&reason) {
            reason
        } else {
            "cron fire ownership was lost".into()
        })
    }),
    flow!(
        "cron.cancellation:finish_cancelled_run",
        |call, job: Plain, execution_id: String, fire_owner: Option<String>| async {
            let job = job.0.as_object().cloned().unwrap_or_default();
            finish_cancelled(&near!(call), &job, &execution_id, fire_owner.as_deref()).await
        }
    ),
    flow!(
        "cron.cancellation:finish_lost_execution",
        |call, execution_id: String, error: String| async {
            finish_lost(&near!(call), &execution_id, &error).await
        }
    ),
    flow!(
        "cron.cancellation:cancel_run",
        |call, job_id: String, reason: Option<String>| async {
            cancel_job(&near!(call), &job_id, reason.as_deref())
                .await
                .map(Plain)
        }
    ),
];

/// The first of the events that is set.
async fn first_set<'a>(this: &Live<'a>) -> Done<Option<Live<'a>>> {
    let events = this.child("_events").await?;
    for event in ferrmes_access::access::ask::things(this, json!(events)).await? {
        if event.call::<bool>("is_set", ()).await? {
            return Ok(Some(event));
        }
    }
    Ok(None)
}
