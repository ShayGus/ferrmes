//! What the chat shows while the agent uses its tools. It is all of `gateway/run_turn_progress.py` of Hermes.
//!
//! The agent works in a thread of its own and says what it does, for example "it starts to read a file". [`lines`]
//! makes a line from it and puts the line into a queue. [`bubble`] takes the lines from there and shows them in one
//! message that grows. Slack can show a card with all tools instead, see [`cards`]. [`events`] has the other things
//! that the agent says: tools for the viewers of the turn, warnings, and the title of the session.

mod bubble;
mod cards;
mod events;
mod lines;

use serde_json::Value;

use super::{
    Result, caught,
    live::text_of,
    objects,
    sent::Sent,
    values::{self, is_true},
};
use crate::gateway::rules::{Rule, live::Live};

pub(super) const RULES: &[&[Rule]] = &[bubble::RULES, cards::RULES, events::RULES, lines::RULES];

const CLOCK: &str = "gateway.run_turn_progress:time.monotonic";
const MODULE_BASE: &str = "gateway.run_turn_progress:BasePlatformAdapter";

/// Whether no newer turn took the place of this one.
async fn is_current(turn: &Live<'_>) -> Result<bool> {
    turn.says("_run_still_current", ()).await
}

/// Whether the person stopped the agent.
async fn is_interrupted(turn: &Live<'_>) -> Result<bool> {
    let work = async {
        let agents: Option<Vec<Value>> = turn.field("agent_holder").await?;
        let has_agent = |agents: Vec<Value>| agents.first().is_some_and(|agent| !agent.is_null());
        if !agents.is_some_and(has_agent) {
            return Ok(false);
        }
        let agent = turn.part("agent_holder").await?.item(0).await?;
        match agent {
            Some(agent) => agent.is_on("is_interrupted").await,
            None => Ok(false),
        }
    };
    Ok(caught(work.await)?.unwrap_or_default())
}

async fn sleep(any: &Live<'_>, seconds: f64) -> Result<()> {
    any.function("gateway.run_turn_progress:asyncio.sleep", [seconds])
        .await
}

/// Remembers a message that goes away at the end of the turn.
async fn track(turn: &Live<'_>, result: &Sent) -> Result<()> {
    let id = result.message_id();
    if !result.is_success() || !is_true(id) || !turn.is_on("_cleanup_progress").await? {
        return Ok(());
    }
    turn.call("_cleanup_msg_ids.append", [text_of(id)]).await
}

/// Whether the people who watch the turn on this computer see it, and no chat app.
async fn is_local(this: &Live<'_>) -> Result<bool> {
    this.function("gateway.run_turn_progress:local_viewer_turn", [this])
        .await
}
