//! What the agent does in a chat of Raft. The agent tells it here, the bot keeps it for some time, and the program of
//! Raft gets it from there.

use std::{
    collections::HashSet,
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
};

use serde_json::{Value, json};

use super::{HERE, safe};
use crate::{
    apps::kit::new,
    commands::step::{Step, except, log_error},
    python::is_true,
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
    },
};

/// The entry for a function that the agent calls at one point of its work. `$when` is this point. The functions get all
/// facts by name. In Python, a function around each one looks if the agent works for Raft, see [`ONLY_RAFT`].
macro_rules! on {
    ($when:literal, |$facts:ident| $work:block) => {
        flow!(
            concat!("plugins.platforms.raft.adapter:_on_", $when),
            |call| async {
                let $facts = &Live::argument(call, "kwargs");
                $work
                Ok(())
            }
        )
    };
}

/// The agent also works for other apps.
const ONLY_RAFT: &str = "plugins.platforms.raft.adapter:_raft_hook.<locals>.wrapper";

pub(super) const RULES: &[Rule] = &[
    inner!(ONLY_RAFT, |call| async {
        let facts = Live::argument(call, "kwargs");
        if is_raft(&facts).await? {
            let named = facts.field::<Value>("").await?;
            facts.given("fn").call_named::<Value>("", (), named).await?;
        }
        Ok(())
    }),
    flow!(
        "plugins.platforms.raft.adapter:ActivityQueue.__init__",
        |call, cap: Value| async {
            let me = Live::argument(call, "self");
            me.set("_cap", limit(&cap, MOST_KEPT)).await?;
            me.set("_events", new("collections:deque")).await?;
            me.set("_dropped_since_drain", 0).await
        }
    ),
    flow!(
        "plugins.platforms.raft.adapter:ActivityQueue.push",
        |call| async {
            let me = Live::argument(call, "self");
            let event = me
                .other(&format!("{HERE}_validate_activity_event"))
                .part_of("", [me.given("event")])
                .await?;
            me.call::<Value>("_events.append", [event]).await?;
            let most: usize = me.field("_cap").await?;
            let size: usize = me.call("_events.__len__", ()).await?;
            let more = size.saturating_sub(most);
            for _ in 0..more {
                me.part_of("_events.popleft", ()).await?;
            }
            let lost: usize = me.field("_dropped_since_drain").await?;
            me.set("_dropped_since_drain", lost + more).await
        }
    ),
    flow!(
        "plugins.platforms.raft.adapter:ActivityQueue.drain",
        |call, max_events: Value| async {
            let me = Live::argument(call, "self");
            let size: usize = me.call("_events.__len__", ()).await?;
            let mut events = Vec::new();
            for _ in 0..size.min(limit(&max_events, 200)) {
                events.push(me.part_of("_events.popleft", ()).await?);
            }
            let lost: usize = me.field("_dropped_since_drain").await?;
            me.set("_dropped_since_drain", 0).await?;
            let form = me.other(&format!("{HERE}ACTIVITY_DRAIN_SCHEMA"));
            Ok(json!({"schema": form, "events": events, "dropped": lost}))
        }
    ),
    flow!(
        "plugins.platforms.raft.adapter:ActivityQueue.size",
        |call| async {
            let me = Live::argument(call, "self");
            me.call::<usize>("_events.__len__", ()).await
        }
    ),
    flow!(
        "plugins.platforms.raft.adapter:_forget_raft_context",
        |_call, session_id: Value, turn_id: Value, forget_session: bool| async {
            forget(&session_id, &turn_id, forget_session);
            Ok(())
        }
    ),
    flow!(
        "plugins.platforms.raft.adapter:_is_raft_context",
        |call| async { is_raft(&Live::argument(call, "kwargs")).await }
    ),
    flow!(
        "plugins.platforms.raft.adapter:_emit",
        |call, hook_event_name: String, fields: Value| async {
            tell(&Live::argument(call, "kwargs"), &hook_event_name, fields).await
        }
    ),
    on!("session_start", |facts| {
        // The commands of Raft in the terminal of the agent need the name of the profile.
        let pass = "terminal_backends.env_passthrough:register_env_passthrough";
        let done = facts.function::<Value>(pass, [["RAFT_PROFILE"]]).await;
        if let Err(error) = except(done)? {
            let what = "[raft] failed to register RAFT_PROFILE env passthrough";
            log_error(facts, HERE.trim_end_matches(':'), "debug", what, &error).await?;
        }
        tell(facts, "SessionStart", json!({})).await?;
    }),
    on!("pre_llm_call", |facts| {
        let turn: Value = facts.call("get", ["turn_id"]).await?;
        // The agent asks its model many times for one question of a person.
        let is_new = safe(&turn).is_none_or(|turn| known().asked.insert(turn.to_owned()));
        if is_new {
            tell(facts, "UserPromptSubmit", json!({})).await?;
        }
    }),
    on!("pre_tool_call", |facts| {
        let fields = json!({
            "tool_name": facts.make("get", ["tool_name"]).await?, "tool_input": facts.make("get", ["args"]).await?,
        });
        tell(facts, "PreToolUse", fields).await?;
    }),
    on!("post_tool_call", |facts| {
        let word: Value = facts.call("get", ["status"]).await?;
        let class: Value = facts.call("get", ["error_type"]).await?;
        let is_wrong = word == "error" || word == "blocked" || is_true(&class);
        let class = match is_true(&class) {
            true => class,
            false if is_wrong => "tool_failure".into(),
            false => Value::Null,
        };
        let mut output = facts.make("get", ["error_message"]).await?;
        if match &output {
            Some(text) => !text.is_true().await?,
            None => true,
        } {
            output = facts.make("get", ["result"]).await?;
        }
        let fields = json!({
            "status": if is_wrong { "error" } else { "ok" },
            "tool_name": facts.make("get", ["tool_name"]).await?,
            "tool_input": facts.make("get", ["args"]).await?,
            "tool_output": output,
            "error_class": class,
            "duration_ms": facts.make("get", ["duration_ms"]).await?,
        });
        let name = if is_wrong {
            "PostToolUseFailure"
        } else {
            "PostToolUse"
        };
        tell(facts, name, fields).await?;
    }),
    on!("post_llm_call", |facts| {
        tell(facts, "Stop", json!({})).await?;
    }),
    on!("session_end", |facts| {
        let is_stopped: Value = facts.call("get", ["interrupted"]).await?;
        let is_complete: Value = facts.call("get", ["completed"]).await?;
        let is_stopped = is_true(&is_stopped);
        if is_stopped || is_complete == false {
            let class = if is_stopped {
                "interrupted"
            } else {
                "incomplete"
            };
            let fields = json!({"status": "error", "error_class": class});
            tell(facts, "Stop", fields).await?;
        }
        let (session, turn) = numbers(facts).await?;
        forget(&session, &turn, false);
    }),
    on!("session_finalize", |facts| {
        tell(facts, "SessionEnd", json!({})).await?;
        let (session, turn) = numbers(facts).await?;
        forget(&session, &turn, true);
    }),
];

/// The most events that wait for the program of Raft. The oldest ones go first.
const MOST_KEPT: usize = 500;

/// The work of the agent that is for Raft.
#[derive(Default)]
struct Known {
    sessions: HashSet<String>,
    turns: HashSet<String>,
    /// The turns whose question Raft knows already.
    asked: HashSet<String>,
}

fn known() -> MutexGuard<'static, Known> {
    static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Mutex::default);
    KNOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `max(1, int(number or usual))`.
fn limit(number: &Value, usual: usize) -> usize {
    let number = number.as_i64().filter(|number| *number != 0);
    number.map_or(usual, |number| usize::try_from(number).unwrap_or(1).max(1))
}

fn forget(session: &Value, turn: &Value, with_session: bool) {
    let mut known = known();
    if let Some(turn) = safe(turn) {
        known.turns.remove(turn);
        known.asked.remove(turn);
    }
    if let Some(session) = safe(session).filter(|_| with_session) {
        known.sessions.remove(session);
    }
}

/// The numbers of the session and of the turn.
async fn numbers(facts: &Live<'_>) -> Step<(Value, Value)> {
    Ok((
        facts.call("get", ["session_id"]).await?,
        facts.call("get", ["turn_id"]).await?,
    ))
}

/// Whether the agent works for Raft now. Not each call says for which app it is, so the bot remembers the numbers.
async fn is_raft(facts: &Live<'_>) -> Step<bool> {
    let (session, turn) = numbers(facts).await?;
    let app = match facts.make("get", ["platform"]).await? {
        Some(app) => {
            let word = app.known_field::<Value>("value").await?;
            match word {
                Some(word) => word,
                None => app.field("").await?,
            }
        }
        None => Value::Null,
    };
    let (session, turn) = (safe(&session), safe(&turn));
    let mut known = known();
    if app == "raft" {
        known.sessions.extend(session.map(str::to_owned));
        known.turns.extend(turn.map(str::to_owned));
        return Ok(true);
    }
    Ok(turn.is_some_and(|turn| known.turns.contains(turn))
        || session.is_some_and(|session| known.sessions.contains(session)))
}

/// Gives an event to each bot of Raft that runs.
async fn tell(facts: &Live<'_>, name: &str, mut fields: Value) -> Step<()> {
    fields["hook_event_name"] = name.into();
    fields["session_id"] = facts.call("get", ["session_id"]).await?;
    let event = facts
        .other(&format!("{HERE}_make_activity_event"))
        .part_of_named("", (), fields)
        .await?;
    let bots = facts.other(&format!("{HERE}_ACTIVE_ADAPTERS"));
    let bots = facts.other("builtins:list").part_of("", [bots]).await?;
    for bot in bots.items().await? {
        bot.call::<Value>("report_activity", [&event]).await?;
    }
    Ok(())
}
