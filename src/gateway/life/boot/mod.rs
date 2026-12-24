//! The program of the gateway around the gateway itself. It is `gateway/run_bootstrap.py` of Hermes.
//!
//! It looks for another gateway, takes its place or leaves, opens the control socket, starts the gateway and its timed
//! jobs, waits for the end, and cleans up.

pub(super) mod jobs;
pub(super) mod program;
pub(super) mod replace;
pub(super) mod signals;
pub(super) mod verbs;

use serde_json::{Value, json};

use super::{objects, stop::verdict::leaves};
use crate::gateway::{
    commands::step::{Step, except, log_error},
    rules::{HermesError, live::Live},
};

const TO_THREAD: &str = "gateway.run_bootstrap:asyncio.to_thread";
const WRITE_STATE: &str = "gateway.run:_write_runtime_status_quiet";
const FATAL_CODE: &str = "gateway.restart:GATEWAY_FATAL_CONFIG_EXIT_CODE";

/// Writes an error with its place in the code into the log.
async fn log(any: &Live<'_>, level: &str, text: &str, error: &HermesError) -> Step<()> {
    log_error(any, "gateway.run_bootstrap", level, text, error).await
}

/// Does a step that can fail. An error goes only into the log, with its place in the code.
async fn quiet<T>(
    any: &Live<'_>,
    level: &str,
    text: &str,
    work: impl Future<Output = Step<T>>,
) -> Step<Option<T>> {
    match except(work.await)? {
        Ok(done) => Ok(Some(done)),
        Err(error) => {
            log(any, level, text, &error).await?;
            Ok(None)
        }
    }
}

/// Does a step that can fail. The log gets the text and the words of the error.
async fn best<T>(text: &str, work: impl Future<Output = Step<T>>) -> Step<Option<T>> {
    match except(work.await)? {
        Ok(done) => Ok(Some(done)),
        Err(error) => {
            tracing::debug!("{text}: {}", error.text());
            Ok(None)
        }
    }
}

/// Writes a line for the person or the service that started the gateway.
async fn say(any: &Live<'_>, text: &str) -> Step<()> {
    any.function::<Value>("builtins:print", [text]).await?;
    Ok(())
}

/// Ends the gateway with the number for wrong settings. A service does not start it again then.
async fn give_up(any: &Live<'_>, reason: Option<&str>) -> Step<HermesError> {
    if let Some(reason) = reason {
        let state = json!({"gateway_state": "startup_failed", "exit_reason": reason});
        any.other(WRITE_STATE)
            .call_named::<Value>("", (), state)
            .await?;
    }
    let code: Value = any.other(FATAL_CODE).field("").await?;
    Ok(leaves(code))
}
