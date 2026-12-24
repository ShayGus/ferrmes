//! Timed jobs: the `cron` package of Hermes.

use ferrmes_access::access::ask::{Done, except};
use ferrmes_base::rules::{HermesError, Rule, live::Live};
use serde_json::{Map, Value};

pub mod authority;
pub mod cancel;
pub mod claims;
pub mod clock;
pub mod closing;
pub mod crontab;
pub mod dispatch_hold;
pub mod due;
pub mod edit;
pub mod errors;
pub mod executions;
pub mod extra;
pub mod failure;
pub mod files;
pub mod fire;
pub mod health;
pub mod hold;
pub mod incidents;
pub mod markers;
pub mod monitor;
pub mod names;
pub mod occurrences;
pub mod outcome;
pub mod output;
pub mod ownership;
pub mod pending;
pub mod pregate;
pub mod provider;
pub mod queue;
pub mod record;
pub mod routes;
pub mod running;
pub mod script;
pub mod store;
pub mod thread;
pub mod tick;
pub mod timing;
pub mod when;
pub mod worker;
pub mod worktrees;

/// The functions of the timed jobs that Rust has.
pub static RULES: &[&[Rule]] = &[
    authority::RULES,
    cancel::RULES,
    closing::RULES,
    failure::RULES,
    fire::RULES,
    incidents::RULES,
    monitor::RULES,
    names::RULES,
    outcome::RULES,
    ownership::RULES,
    pending::RULES,
    pregate::RULES,
    provider::RULES,
    queue::RULES,
    routes::RULES,
    running::RULES,
    script::RULES,
    thread::RULES,
    tick::RULES,
    worker::RULES,
    worktrees::RULES,
];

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

/// Whether it is an `OSError` with a number.
pub fn is_os(error: &HermesError) -> bool {
    !error.field("errno").is_null()
}

/// Leaves out an error that must not stop the work. A cancel goes on.
pub fn quiet<T>(done: Done<T>) -> Done<()> {
    except(done).map(drop)
}
