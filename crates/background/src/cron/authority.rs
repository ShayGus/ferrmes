//! The papers of the runs that the gateway admitted: `cron/scheduler_authority.py`.

use std::path::PathBuf;

use ferrmes_access::access::ask::{Done, ask};
use ferrmes_base::{
    python,
    rules::{live::Live, values::AnyPath},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// `journal_path(job_id, request_id)`.
pub async fn journal(near: &Live<'_>, job: &Value, request: &Value) -> Done<PathBuf> {
    let AnyPath(home) = ask(near, "hermes_constants:get_hermes_home", json!([])).await?;
    let key = python::json_dumps(&json!([job, request])).unwrap_or_default();
    let key: String = Sha256::digest(key.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Ok(home.join("cron/admissions").join(format!("{key}.json")))
}

/// `replayable_completions(job_id, completions)`: the runs that still have their paper.
pub async fn replayable(near: &Live<'_>, job: &str, completions: &[Value]) -> Done<Vec<Value>> {
    let mut live = Vec::new();
    for run in completions {
        if journal(near, &job.into(), run).await?.exists() {
            live.push(run.clone());
        }
    }
    Ok(live)
}
