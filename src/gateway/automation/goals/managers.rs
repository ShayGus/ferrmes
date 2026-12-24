//! The parts of Hermes that hold the goal, the heartbeat and the repeated prompt of a chat.

use serde_json::{Value, json};

use super::KEPT;
use crate::gateway::{
    access::{
        ask::{Done, except},
        dictionary::Dictionary,
    },
    busy::partial,
    python::whole_number,
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, Tuple, is_true},
    },
    turn::tools::{attributes, inside, is_dict, tell},
};

/// The most turns of a goal, when the settings have no number.
const MOST_TURNS: i64 = 250;
pub(super) const GOAL: &str = "hermes_cli.goals:GoalManager";
pub(super) const LOOP: &str = "hermes_cli.loops:LoopManager";
pub(super) const BEAT: &str = "hermes_cli.heartbeat:HeartbeatManager";
const FIND_GOAL: &str =
    "gateway.run_goals:GatewayGoalsMixin._get_goal_manager_for_event.<locals>._load";
const FIND_BEAT: &str =
    "gateway.run_goals:GatewayGoalsMixin._get_heartbeat_manager_for_event.<locals>._load";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._goal_max_turns_from_config",
        |call| async {
            let most = most_turns(&Live::argument(call, "self")).await;
            Ok(except(most)?.ok().flatten().unwrap_or(MOST_TURNS))
        }
    ),
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._warm_goals_session_db",
        |call, label: String| async {
            let open = Object::name("hermes_cli.goals.manager:_get_session_db");
            let run = Live::argument(call, "self");
            let done = run.make("_run_in_executor_with_context", [open]).await;
            if let Err(error) = except(done)? {
                tracing::warn!("{label}: session DB warm-up failed: {}", error.text());
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._session_entry_for_manager",
        |call, label: String| async {
            let run = Live::argument(call, "self");
            tell(&run, "_warm_goals_session_db", [&label]).await?;
            let event = Live::argument(call, "event");
            let find = async {
                let is_internal = event.is_on("internal").await?;
                let named = json!({"touch_activity": !is_internal});
                let find = "async_session_store.get_or_create_session";
                run.make_named(find, [inside(&event, "source")], named)
                    .await
            };
            let entry = match except(find.await)? {
                Ok(entry) => entry,
                Err(error) => {
                    tracing::debug!("{label}: session lookup failed: {}", error.text());
                    None
                }
            };
            match entry {
                Some(entry) if entry.is_on("session_id").await? => Ok(Some(entry)),
                _ => Ok(None),
            }
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._manager_for_event",
        |call, kind: String| async {
            let nothing = Tuple {
                items: (None, None),
            };
            let run = Live::argument(call, "self");
            let Some(new) = factory(&run, &format!("{kind} manager")).await? else {
                return Ok(nothing);
            };
            let args = (Object::argument("event"), format!("{kind} manager"));
            let Some(entry) = run.make("_session_entry_for_manager", args).await? else {
                return Ok(nothing);
            };
            let manager = new.make("", [inside(&entry, "session_id")]).await?;
            Ok(Tuple {
                items: (manager, Some(entry)),
            })
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._get_goal_manager_for_event",
        |call| async { for_event(&Live::argument(call, "self"), "goal", FIND_GOAL).await }
    )
    .keeps(KEPT),
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._get_heartbeat_manager_for_event",
        |call| async { for_event(&Live::argument(call, "self"), "heartbeat", FIND_BEAT).await }
    )
    .keeps(KEPT),
    inner!(FIND_GOAL, |call| async {
        goals_of(&Live::argument(call, "self")).await
    }),
    inner!(FIND_BEAT, |call| async {
        Live::argument(call, "self").other(BEAT).part("").await
    }),
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._post_turn_manager",
        |call, label: String, module: String| async {
            let run = Live::argument(call, "self");
            let Some(new) = factory(&run, &format!("{label}: {module} module")).await? else {
                return Ok(None);
            };
            let [chat] = attributes(&Live::argument(call, "session_entry"), ["session_id"]).await?;
            if !is_true(&chat) {
                return Ok(None);
            }
            tell(&run, "_warm_goals_session_db", [label]).await?;
            // The new object reads the database, so it is made in another thread.
            run.made_by("asyncio:to_thread", (new, chat)).await
        }
    )
    .keeps(KEPT),
];

async fn most_turns(run: &Live<'_>) -> Done<Option<i64>> {
    let mut goals = Value::Null;
    if let Some(config) = run.child("config").await? {
        goals = if is_dict(&config).await? {
            config.call("get", ["goals"]).await?
        } else {
            config.known_field("goals").await?.unwrap_or_default()
        };
    }
    if !is_true(&goals) {
        let all: Value = run.function("hermes_cli.config:load_config", ()).await?;
        goals = Dictionary::or_empty(Some(&all)).value("goals");
    }
    let goals = Dictionary::or_empty(Some(&goals));
    Ok(goals.some("max_turns").and_then(whole_number))
}

/// What `load()` gives: a function that makes the manager of a chat. The part of Hermes can be broken.
async fn factory<'a>(run: &Live<'a>, what: &str) -> Done<Option<Live<'a>>> {
    match except(run.given("load").part_of("", ()).await)? {
        Ok(new) => Ok(Some(new)),
        Err(error) => {
            tracing::debug!("{what} unavailable: {}", error.text());
            Ok(None)
        }
    }
}

async fn for_event<'a>(run: &Live<'a>, kind: &str, find: &str) -> Done<Option<Live<'a>>> {
    let find = run.callback(find, json!({"self": run}), &[]).await?;
    let args = (Object::argument("event"), kind, find);
    run.make("_manager_for_event", args).await
}

/// A function that makes the goal of a chat, with the most turns of the settings.
pub(super) async fn goals_of<'a>(run: &Live<'a>) -> Done<Live<'a>> {
    let new = run.other(GOAL).part("").await?;
    let most: Value = run.call("_goal_max_turns_from_config", ()).await?;
    partial(run, [new], json!({"default_max_turns": most})).await
}

/// The manager of a kind for a conversation.
pub(super) async fn manager<'a>(near: &Live<'a>, class: &str, chat: &Value) -> Done<Live<'a>> {
    let named = json!({"session_id": chat});
    near.other(class).part_of_named("", (), named).await
}
