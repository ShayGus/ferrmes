//! The start of the gateway. It is `gateway/run_startup.py` of Hermes.
//!
//! The gateway loads its plugins, looks at what the last program left, connects the chat apps, sends the answers that
//! somebody still waits for, goes on with the turns that a crash cut, and starts its watchers. New messages wait until
//! the old turns are done.

pub(super) mod connect;
pub(super) mod crash;
pub(super) mod floods;
pub(super) mod handoff;
pub(super) mod owed;
pub(super) mod plugins;
pub(super) mod report;
pub(super) mod restore;
pub(super) mod resume;
pub(super) mod run;
pub(super) mod services;
pub(super) mod watchers;

use serde_json::Value;

use super::objects;
use crate::gateway::{
    commands::step::{Step, except, log_error},
    python::str_of,
    rules::{HermesError, live::Live, values::to_text},
};

const TO_THREAD: &str = "gateway.run_startup:asyncio.to_thread";
const CREATE_TASK: &str = "gateway.run_startup:asyncio.create_task";
const ENSURE_FUTURE: &str = "gateway.run_startup:asyncio.ensure_future";
const SLEEP: &str = "gateway.run_startup:asyncio.sleep";
const NOW: &str = "gateway.run_startup:time.time";
const PLATFORM: &str = "gateway.run_startup:Platform";
/// What stands in the place of an agent that starts at this moment.
const PENDING: &str = "gateway.run:_AGENT_PENDING_SENTINEL";
const WRITE_STATE: &str = "gateway.run:_write_runtime_status_quiet";
/// The level `DEBUG` of the log of Python.
const DEBUG: u8 = 10;

/// A method of the gateway. The work gets the gateway itself.
macro_rules! method {
    ($name:literal, |$runner:ident $(, $param:ident: $type:ty)*| $work:expr) => {
        $crate::gateway::rules::macros::flow!(
            $name,
            |call $(, $param: $type)*| async {
                let $runner = &$crate::gateway::rules::live::Live::argument(call, "self");
                $work.await
            }
        )
    };
}

use method;

/// Writes an error with its place in the code into the log.
async fn log(any: &Live<'_>, level: &str, text: &str, error: &HermesError) -> Step<()> {
    log_error(any, "gateway.run_startup", level, text, error).await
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

/// The word of a chat app, such as `slack`.
async fn word_of(any: &Live<'_>, app: &Value) -> Step<String> {
    if let Some(word) = app.get("v").filter(|_| app.get("$enum").is_some()) {
        return Ok(str_of(word));
    }
    if let Some(word) = to_text(app) {
        return Ok(word);
    }
    let word: Value = any.function("builtins:getattr", (app, "value")).await?;
    Ok(str_of(&word))
}
