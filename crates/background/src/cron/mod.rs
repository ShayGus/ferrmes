//! Timed jobs: the `cron` package of Hermes.

use ferrmes_access::access::ask::{Done, except};
use ferrmes_base::rules::{HermesError, live::Live};
use serde_json::{Map, Value};

pub mod authority;
pub mod claims;
pub mod clock;
pub mod crontab;
pub mod dispatch_hold;
pub mod due;
pub mod errors;
pub mod executions;
pub mod extra;
pub mod files;
pub mod health;
pub mod hold;
pub mod occurrences;
pub mod output;
pub mod record;
pub mod store;
pub mod timing;
pub mod when;

/// A timed job, as it is in `jobs.json`. A person can edit the file, so each field can have each type.
pub type Job = Map<String, Value>;

/// `ValueError(text)`.
pub fn value_error(text: impl Into<Value>) -> HermesError {
    HermesError::new("builtins:ValueError", text)
}

/// Writes a line to the log of another module of Hermes.
pub async fn log_to(near: &Live<'_>, module: &str, level: &str, text: &str) -> Done<()> {
    near.other(&format!("{module}:logger"))
        .call::<Value>(level, [text])
        .await
        .map(drop)
}

/// `job.get(name)`.
pub fn get<'a>(job: &'a Job, name: &str) -> &'a Value {
    job.get(name).unwrap_or(&Value::Null)
}

/// Leaves out an error that must not stop the work. A cancel goes on.
pub fn quiet<T>(done: Done<T>) -> Done<()> {
    except(done).map(drop)
}
