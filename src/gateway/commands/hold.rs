//! A new question waits while the gateway makes the chat shorter. If it started at once, the agent would read the old
//! long messages.

use std::time::Instant;

use serde_json::Value;

use super::{
    loose::text,
    step::{Step, is_a},
};
use crate::gateway::rules::{Rule, live::Live, values::is_true};

pub(super) const RULES: &[Rule] = &[function!(
    "gateway.run_compression_hold:hold_for_inflight_compression",
    |call| {
        let hold = Hold {
            gateway: Live::argument(&call, "runner"),
            key: call.get("session_key")?,
            generation: call.get("run_generation")?,
            start: Instant::now(),
        };
        hold.wait().await
    }
)
.in_step()];

/// How long to sleep between two looks. A `/stop` waits at most this long.
const PAUSE: f64 = 0.25;

struct Hold<'a> {
    gateway: Live<'a>,
    key: Value,
    generation: Value,
    start: Instant,
}

impl<'a> Hold<'a> {
    /// `false` means that the person stopped the question while it waited.
    async fn wait(&self) -> Step<bool> {
        let id = text(&self.key);
        // The first look can wait for the database, so it starts before the settings are read.
        let task = self.gateway.other("asyncio:ensure_future");
        let task = task.later("", [self.look().await?]).await?;
        let budget = self.gateway.part("_hygiene_turn_hold_budget").await?;
        let budget: f64 = self.gateway.function("asyncio:to_thread", [budget]).await?;
        let left = || budget - self.start.elapsed().as_secs_f64();
        match self.in_time(task, left().max(0.0)).await? {
            Some(true) => {}
            Some(false) => return Ok(true),
            None => {
                tracing::info!(
                    "Compression check for session {id} outlasted the {budget:.1}s turn-hold budget; \
                     starting the turn"
                );
                return Ok(true);
            }
        }
        tracing::info!(
            "Holding new turn for session {id} up to {budget:.1}s: a context compression is still committing"
        );
        while left() > 0.0 {
            let pause = PAUSE.min(left().max(0.0));
            let sleep = self.gateway.other("asyncio:sleep");
            sleep.call::<Value>("", [pause]).await?;
            let args = (&self.key, &self.generation);
            let is_current: Value = self.gateway.call("_is_session_run_current", args).await?;
            if !is_true(&is_current) {
                tracing::info!(
                    "Held turn for session {id} was displaced (stop/new) during compression"
                );
                return Ok(false);
            }
            if left() <= 0.0 {
                break;
            }
            match self.in_time(self.look().await?, left()).await? {
                Some(true) => {}
                Some(false) => {
                    let seconds = self.start.elapsed().as_secs_f64();
                    tracing::info!(
                        "Compression for session {id} finished after {seconds:.1}s; starting the held turn"
                    );
                    return Ok(true);
                }
                None => break,
            }
        }
        tracing::info!(
            "Compression for session {id} still running after the {budget:.1}s turn-hold budget; \
             starting the turn uncompressed"
        );
        Ok(true)
    }

    /// Whether something makes the chat shorter now. This is work that has not started yet.
    async fn look(&self) -> Step<Option<Live<'a>>> {
        let look = "_session_has_compression_in_flight";
        self.gateway.later(look, [&self.key]).await
    }

    /// The answer of the work, or `None` when it needs more than these seconds.
    async fn in_time(&self, work: Option<Live<'a>>, seconds: f64) -> Step<Option<bool>> {
        let wait = self.gateway.other("asyncio:wait_for");
        let found: Step<Value> = wait.call("", (work, seconds)).await;
        match found {
            Err(error) if is_a(&self.gateway, &error, &["builtins:TimeoutError"]).await? => {
                Ok(None)
            }
            found => Ok(Some(is_true(&found?))),
        }
    }
}
