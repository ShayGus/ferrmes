//! The end of the gateway. It is `gateway/run_shutdown.py` of Hermes with its parts.
//!
//! The gateway says goodbye in the chats, waits for the open work, stops what does not end, saves the conversations,
//! disconnects the chat apps and closes the store. A watchdog of Python ends the program when one of these steps
//! hangs.

pub(super) mod agents;
pub(super) mod home_notices;
pub(super) mod notices;
pub(super) mod phases;
pub(super) mod platforms;
pub(super) mod processes;
pub(super) mod sessions;
pub(super) mod settings;
pub(super) mod verdict;
pub(super) mod work;

use serde_json::{Value, json};

use super::objects;
use crate::gateway::{
    commands::step::{Step, log_error},
    rules::{HermesError, live::Live},
};

const HELPERS: &str = "gateway.run_shutdown:_active_async_delegation_count";
const MANAGED: &str = "gateway.run_shutdown:managed_turn_count";
/// What stands in the place of an agent that starts at this moment.
const PENDING: &str = "gateway.run:_AGENT_PENDING_SENTINEL";
const TARGET: &str = "gateway.run_shutdown:_delivery_target_key";

/// Writes an error with its place in the code into the log.
async fn log(any: &Live<'_>, level: &str, text: &str, error: &HermesError) -> Step<()> {
    log_error(any, "gateway.run_shutdown", level, text, error).await
}

/// Asks an agent to stop at once, also in the middle of a tool.
async fn interrupt(runner: &Live<'_>, agent: &Live<'_>, reason: &Value) -> Step<()> {
    let why = runner.other("gateway.run:_INTERRUPT_TOOL_REASON_GATEWAY_SHUTDOWN");
    runner
        .other("gateway.run:request_hard_interrupt")
        .call_named::<Value>("", (agent, reason), json!({"tool_reason": why}))
        .await?;
    Ok(())
}
