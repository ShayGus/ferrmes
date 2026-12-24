//! What the gateway does after each turn: it asks about the goal, and it ends the round of a repeated prompt.

use serde_json::{Value, json};

use super::{super::wakes::rows::active, KEPT};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    access::{
        ask::{Done, except},
        dictionary::Dictionary,
    },
    python::{str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, is_true},
    },
    turn::tools::{attributes, inside, is_dict, some},
};

/// The key of the round of a repeated prompt in the data of an event.
pub(super) const TICK: &str = "loop_tick_id";
const TICK_OF: &str = "gateway.run_goals:loop_tick_id";
const FLAG: &str = "gateway.run_goals:GatewayGoalsMixin._turn_result_flag";
const LOAD: &str = "gateway.run_goals:GatewayGoalsMixin._post_turn_loop_completion.<locals>._load";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._run_post_turn_hooks",
        |call, is_internal: Value, stop_epoch: Value| async {
            let run = Live::argument(call, "self");
            hooks(&run, is_true(&is_internal), stop_epoch).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._turn_failed",
        |call| async { Live::name(call, FLAG).call::<Value>("", ["failed"]).await }
    ),
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._turn_interrupted",
        |call| async {
            Live::name(call, FLAG)
                .call::<Value>("", ["interrupted"])
                .await
        }
    ),
    flow!(FLAG, |call, flag: String| async {
        let seen = Live::name(call, "gateway.session_results:execution_result");
        let Some(seen) = seen.make("get", ()).await? else {
            return Ok(false);
        };
        if !seen.is_true().await? {
            return Ok(false);
        }
        let has_end = seen.says("__contains__", ["terminal_result"]).await?;
        let key = if has_end { "terminal_result" } else { "result" };
        let Some(result) = seen.make("get", [key]).await? else {
            return Ok(false);
        };
        Ok(is_dict(&result).await? && result.says("get", [flag]).await?)
    }),
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._final_text_for_post_turn_hooks",
        |call| async {
            let result = Live::argument(call, "agent_result");
            let mut text = String::new();
            if is_dict(&result).await? {
                let said: Value = result.call("get", ["final_response"]).await?;
                text = some(&said).map_or_default(str_of);
            } else if let Value::String(said) = result.field("").await? {
                text = said;
            }
            if strip(&text).is_empty() {
                // The person saw this text while the model wrote it.
                let [seen] =
                    attributes(&Live::argument(call, "event"), ["_streamed_final_response"])
                        .await?;
                if let Some(seen) = seen.as_str().filter(|seen| !strip(seen).is_empty()) {
                    seen.clone_into(&mut text);
                }
            }
            Ok(text)
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._post_turn_loop_completion",
        |call, final_response: Value, run_generation: Value, turn_id: Value| async {
            let run = Live::argument(call, "self");
            end_round(&run, final_response, run_generation, &turn_id).await
        }
    )
    .keeps(KEPT),
    inner!(LOAD, |call| async {
        let new = Live::argument(call, "self").other(super::managers::LOOP);
        new.part("").await
    }),
];

async fn hooks(run: &Live<'_>, is_internal: bool, stops: Value) -> Done<()> {
    let (source, event) = (run.given("source"), run.given("event"));
    let [chat] = attributes(&source, ["chat_id"]).await?;
    let is_theirs = run.other("gateway.session_viewer_automation:viewer_driven");
    if is_theirs.says("", (active(run).await?, chat)).await? {
        // The terminal program does this work itself.
        return Ok(());
    }
    let args = (Object::argument("agent_result"), &event);
    let text: String = run.call("_final_text_for_post_turn_hooks", args).await?;
    let [setup, data, message, time] = attributes(
        &event,
        ["_setup_ended", "metadata", "message_id", "_received_at"],
    )
    .await?;
    let has_ended = setup == true;
    let entry = if has_ended {
        ended_entry(&event, is_internal).await?
    } else {
        let named = json!({"touch_activity": !is_internal});
        let find = "async_session_store.get_or_create_session";
        match except(run.make_named(find, [&source], named).await)? {
            Ok(entry) => Some(json!(entry)),
            Err(error) => {
                tracing::debug!("post-turn session resolution failed: {}", error.text());
                None
            }
        }
    };
    let Some(entry) = entry else {
        return Ok(());
    };
    // The text of a turn that failed, or that the person stopped, says nothing about the goal.
    let is_empty = has_ended
        || run.says("_turn_failed", ()).await?
        || run.says("_turn_interrupted", ()).await?;
    let is_unnamed = !is_true(&message) && !Dictionary::or_empty(Some(&data)).has(TICK);
    let tick: Value = run.function(TICK_OF, [&event]).await?;
    let tick = match some(&tick) {
        Some(tick) => tick.clone(),
        None if is_internal && is_unnamed => Value::Null,
        // An empty id ends no round while another turn has it.
        None => "".into(),
    };
    let mut hooks = Vec::new();
    if !strip(&text).is_empty() && !is_empty {
        let reply: Value = run
            .function("gateway.run_goals:_goal_reply", (&event, is_internal))
            .await?;
        let more = json!({
            "stop_epoch": stops,
            "user_message": reply,
            "turn_received_at": time,
        });
        hooks.push(("goal continuation", "_post_turn_goal_continuation", more));
    }
    let more = json!({"turn_id": tick});
    hooks.push(("loop completion", "_post_turn_loop_completion", more));
    let turn = run.other("gateway.platforms.base_post_delivery:turn_run_generation");
    for (label, hook, mut named) in hooks {
        let work = async {
            named["session_entry"] = entry.clone();
            named["source"] = json!(source);
            named["final_response"] = if is_empty { "" } else { text.as_str() }.into();
            named["run_generation"] = turn.call("", [&event]).await?;
            run.make_named(hook, (), named).await
        };
        if let Err(error) = except(work.await)? {
            tracing::debug!("{label} hook failed: {}", error.text());
        }
    }
    let named = json!({"only_if_present": true});
    let show = run.make_named("_publish_local_control", [source], named);
    show.await.map(drop)
}

/// The entry of a chat whose first steps ended without a turn.
async fn ended_entry(event: &Live<'_>, is_internal: bool) -> Done<Option<Value>> {
    if let Some(entry) = event.child("_ended_setup_entry").await? {
        return Ok(Some(json!(entry)));
    }
    let [chat] = attributes(event, ["_loop_session_id"]).await?;
    if !is_internal || !is_true(&chat) || !event.other(TICK_OF).says("", [event]).await? {
        return Ok(None);
    }
    // Nothing else would end the round of this repeated prompt.
    Ok(Some(json!({
        (NEW.as_str()): "types:SimpleNamespace", "args": [], "named": {"session_id": chat},
    })))
}

/// Ends the round of a repeated prompt after its own turn, and says when the next one comes.
async fn end_round(run: &Live<'_>, text: Value, turn: Value, id: &Value) -> Done<()> {
    let load = run.callback(LOAD, json!({"self": run}), &[]).await?;
    let entry = Object::argument("session_entry");
    let args = (entry, "loop completion", "loops", load);
    let Some(mgr) = run.make("_post_turn_manager", args).await? else {
        return Ok(());
    };
    let Some(state) = mgr.child("state").await? else {
        return Ok(());
    };
    let [is_on, claim] = attributes(&state, ["awaiting_response", "queued_turn"]).await?;
    if !is_true(&is_on) || (is_true(&claim) && !id.is_null() && *id != claim) {
        return Ok(());
    }
    let text = if is_true(&text) { text } else { "".into() };
    // A model can judge the text here, and this takes time.
    let args = (inside(&mgr, "complete_tick"), text);
    let said: Dictionary = run.call("_run_in_executor_with_context", args).await?;
    let Some(source) = run.given_or_none("source") else {
        return Ok(());
    };
    if let Some(note) = said.some("message") {
        let named = json!({"run_generation": turn});
        let show = "_defer_goal_status_notice_after_delivery";
        run.make_named(show, (source, note), named).await?;
    }
    Ok(())
}
