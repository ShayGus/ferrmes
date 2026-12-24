//! A goal of a chat: after each turn a model says whether the goal is reached. If it is not, the gateway writes the
//! next prompt.

use serde_json::{Value, json};

use super::{
    super::wakes::{
        identity::goal_round,
        rows::{active, entry_of, route_owner, rows_off_loop},
    },
    KEPT,
    managers::{GOAL, goals_of, manager},
};
use crate::gateway::{
    access::{
        ask::{Done, except},
        dictionary::Dictionary,
    },
    python::str_of,
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, is_true, is_word, members},
    },
    turn::tools::{attributes, inside, or_nothing, tell},
};

const LOAD: &str =
    "gateway.run_goals:GatewayGoalsMixin._post_turn_goal_continuation.<locals>._load";
const JUDGE: &str =
    "gateway.run_goals:GatewayGoalsMixin._post_turn_goal_continuation.<locals>.judge";
const WAITING: &str =
    "gateway.run_goals:GatewayGoalsMixin._queue_goal_continuation.<locals>.waiting";
const CURRENT: &str =
    "gateway.run_goals:GatewayGoalsMixin._goal_continuation_is_current.<locals>.current";
const ROUND: &str = "gateway.run_goals:goal_round_key";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_goals:_goal_reply",
        |call, is_internal: Value| async {
            let Some(event) = Live::optional(call, "event").filter(|_| !is_true(&is_internal))
            else {
                return Ok(json!(""));
            };
            reply_of(&event).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._post_turn_goal_continuation",
        |call,
         final_response: Value,
         run_generation: Value,
         turn_received_at: Value,
         stop_epoch: Value,
         user_message: Value| async {
            let end = End {
                text: final_response,
                turn: run_generation,
                time: turn_received_at,
                stops: stop_epoch,
                reply: user_message,
            };
            end.go_on(&Live::argument(call, "self")).await
        }
    )
    .keeps(KEPT),
    inner!(LOAD, |call| async {
        goals_of(&Live::argument(call, "self")).await
    }),
    inner!(JUDGE, |call, text: Value, reply: Value| async {
        let mgr = Live::argument(call, "mgr");
        let judge = async {
            let text = if is_true(&text) { text } else { "".into() };
            let named = json!({"user_initiated": is_true(&reply), "user_message": reply});
            let result = mgr.make_named("evaluate_after_turn", [text], named).await?;
            if mgr.is_on("superseded").await?
                && let Some(next) = mgr.make("continue_after_edit", [&result]).await?
                && next.is_true().await?
            {
                return Ok(Some(next));
            }
            Ok(result)
        };
        // The person can give the chat another goal in this time. Then nothing of the old one is saved.
        mgr.within("unless_replaced", (), judge).await
    })
    .keeps(KEPT),
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._queue_goal_continuation",
        |call, prompt: Value, stop_epoch: Value| async {
            queue(&Live::argument(call, "self"), &prompt, &stop_epoch).await
        }
    )
    .keeps(KEPT),
    inner!(WAITING, |call,
                     quick_key: String,
                     round_key: String,
                     prompt: Value| async {
        // It runs in the write that puts the next prompt into the queue.
        let row = Live::argument(call, "row");
        let [request, who, payload] =
            attributes(&row, ["request_id", "principal_id", "payload"]).await?;
        let (is_goal, round) = goal_round(&request);
        let is_same = match round {
            Some(round) => round == round_key,
            // A row of an old version has no round.
            None => Dictionary::or_empty(Some(&payload)).value("text") == prompt,
        };
        Ok(is_goal && who == format!("automation:{quick_key}") && is_same)
    })
    .keeps(KEPT),
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._goal_continuation_is_current",
        |call| async { is_current(&Live::argument(call, "self")).await }
    )
    .keeps(KEPT),
    inner!(CURRENT, |call, sid: Value, row_round: Value| async {
        let event = Live::argument(call, "event");
        why_not(&event, &sid, &row_round).await
    })
    .keeps(KEPT),
    flow!(
        "gateway.run_goals:GatewayGoalsMixin._cancel_waiting_goal_wakes",
        |call, session_key: String| async {
            let run = Live::argument(call, "self");
            let Some(owner) = active(&run).await? else {
                return Ok(());
            };
            let Some(entry) = entry_of(&owner, &session_key).await? else {
                return Ok(());
            };
            let find = "gateway.session_persistence:authority_persistence";
            if owner.made_by(find, [&owner]).await?.is_none() {
                return Ok(());
            }
            let chat = route_owner(&owner, &entry).await?;
            let rows = rows_off_loop(&owner, &chat).await?;
            let find = "gateway.session_automation:queued_goal_wakes";
            let rows = owner.other(find).part_of("", (rows, session_key)).await?;
            let withdraw = owner.other("gateway.session_automation:withdraw_queued");
            for row in rows.items().await? {
                withdraw.make("", (&owner, row)).await?;
            }
            Ok(())
        }
    )
    .keeps(KEPT),
];

/// What a person wrote for this turn. A text of the gateway or of a plugin is not of a person.
async fn reply_of(event: &Live<'_>) -> Done<Value> {
    let names = ["inherit_channel_pin", "metadata", "_goal_reply", "text"];
    let [is_pinned, data, reply, text] = attributes(event, names).await?;
    let kind = "gateway.response_filters:display_kind_for_event";
    if is_true(&is_pinned)
        || event.other(kind).says("", [event]).await?
        || Dictionary::or_empty(Some(&data))
            .some("turn_author")
            .is_some()
    {
        return Ok("".into());
    }
    if !reply.is_null() {
        return Ok(reply);
    }
    Ok(if text.is_string() { text } else { "".into() })
}

/// The end of a turn.
struct End {
    text: Value,
    turn: Value,
    time: Value,
    stops: Value,
    reply: Value,
}

impl End {
    /// Asks the judge about the goal, and writes the next prompt.
    async fn go_on(mut self, run: &Live<'_>) -> Done<()> {
        let load = run.callback(LOAD, json!({"self": run}), &[]).await?;
        let args = (
            Object::argument("session_entry"),
            "goal continuation",
            "goals",
            load,
        );
        let Some(mgr) = run.make("_post_turn_manager", args).await? else {
            return Ok(());
        };
        // A goal that waits for the person is judged too, because this reply can be the answer.
        if !mgr.says("judges_after_turn", ()).await? {
            return Ok(());
        }
        if let Some(time) = self.time.as_f64()
            && time < mgr.field::<f64>("state.created_at").await?
        {
            return Ok(());
        }
        self.reply = self.answer(&mgr).await?;
        let known = json!({"mgr": mgr, "text": self.text, "reply": self.reply});
        let judge = run.callback(JUDGE, known, &[]).await?;
        // The judge is a call of a model and can take 40 seconds.
        let said: Dictionary = run.call("_run_in_executor_with_context", [judge]).await?;
        if mgr.is_on("superseded").await? {
            return Ok(());
        }
        let Some(source) = run.given_or_none("source") else {
            return Ok(());
        };
        if let Some(note) = said.some("message") {
            let named = json!({"run_generation": self.turn});
            let tell = "_defer_goal_status_notice_after_delivery";
            run.make_named(tell, (&source, note), named).await?;
        }
        let Some(prompt) = said.some("continuation_prompt") else {
            return Ok(());
        };
        if said.some("should_continue").is_none() {
            return Ok(());
        }
        let args = (source, prompt, inside(&mgr, "state"), &self.stops);
        tell(run, "_queue_goal_continuation", args).await
    }

    /// The part of the reply that the person sent after the question of the goal.
    async fn answer(&self, mgr: &Live<'_>) -> Done<Value> {
        let waits = mgr.says("awaiting_user", ()).await?;
        if !self.reply.is_string()
            && let Some(parts) = members(&self.reply)
        {
            let mark = if waits {
                mgr.field::<Value>("state.blocker_seq").await?
            } else {
                0.into()
            };
            let Some(mark) = mark.as_i64() else {
                return Ok("".into());
            };
            let parts = parts
                .iter()
                .filter_map(|part| match members(part)?.as_slice() {
                    [number, Value::String(text)] if number.as_i64()? > mark => Some(text.clone()),
                    _ => None,
                });
            return Ok(parts.collect::<Vec<_>>().join("\n\n").into());
        }
        if waits && !mgr.says("state.accepts_reply_at", [&self.time]).await? {
            return Ok("".into());
        }
        Ok(self.reply.clone())
    }
}

/// Leaves one prompt for the next turn, and not a second one.
async fn queue(run: &Live<'_>, prompt: &Value, stops: &Value) -> Done<()> {
    let (source, state) = (run.given("source"), run.given("state"));
    let round: String = run.function(ROUND, [state]).await?;
    let key: Value = run.call("_session_key_for_source", [&source]).await?;
    if !stops.is_null() && run.call::<Value>("_route_stop_epoch", [&key]).await? != *stops {
        return Ok(());
    }
    let app: Value = source.field("platform").await?;
    let is_local = is_word(&app, "local");
    let row = "gateway.session_ingress:executing_admission.get";
    if is_local || (run.other(row).says("", ()).await? && !is_word(&app, "api_server")) {
        // This turn came from the queue of the database, so the next prompt goes there too.
        match except(admit(run, &source, prompt, (&round, &key), stops).await)? {
            Ok(true) => return Ok(()),
            Ok(false) => {}
            Err(error) => {
                tracing::warn!("goal continuation: admission failed: {}", error.text());
                return Ok(());
            }
        }
        if is_local || !run.says("_adapter_drains_after_turn", [&key]).await? {
            return Ok(());
        }
    }
    if let Err(error) = except(enqueue(run, &source, prompt, (&round, &key)).await)? {
        tracing::debug!("goal continuation: enqueue failed: {}", error.text());
    }
    Ok(())
}

async fn admit(
    run: &Live<'_>,
    source: &Live<'_>,
    prompt: &Value,
    (round, key): (&str, &Value),
    stops: &Value,
) -> Done<bool> {
    let known = json!({"quick_key": key, "round_key": round, "prompt": prompt});
    let waiting = run.callback(WAITING, known, &["row"]).await?;
    let app = run.make("_delivery_adapter_for", [source]).await?;
    let fresh: String = run
        .other("uuid:uuid4")
        .part_of("", ())
        .await?
        .field("hex")
        .await?;
    let named = json!({
        "request_id": format!("{round}:{fresh}"),
        "coalesce": waiting,
        "stop_epoch": stops,
    });
    let admit = run.other("gateway.session_automation:admit_route_wake");
    let args = (run, app, source, prompt, "goal-continuation");
    Ok(is_true(&admit.call_named("", args, named).await?))
}

/// The same with the list of the app in memory. A message of a person in this list comes first.
async fn enqueue(
    run: &Live<'_>,
    source: &Live<'_>,
    prompt: &Value,
    (round, key): (&str, &Value),
) -> Done<()> {
    let app = run.make("_delivery_adapter_for", [source]).await?;
    let Some(app) = app.filter(|_| is_true(key)) else {
        return Ok(());
    };
    let mut waiting = Vec::new();
    if let Some(list) = app.child("_pending_messages").await? {
        waiting.extend(list.make("get", [key]).await?);
    }
    if let Some(list) = run.make("_overflow_queue", [key]).await? {
        waiting.extend(list.items().await?);
    }
    for event in waiting {
        if run.says("_is_goal_continuation_event", [&event]).await? {
            let [known] = attributes(&event, ["_goal_round"]).await?;
            if known.is_null() || known == round {
                return Ok(());
            }
        }
    }
    let event = run
        .part_of("_synthetic_prompt_event", (source, prompt))
        .await?;
    event.set("_goal_round", round).await?;
    run.make("_enqueue_fifo", (key, event, app)).await.map(drop)
}

/// Whether a prompt that waited still belongs to the goal of now.
async fn is_current(run: &Live<'_>) -> Done<bool> {
    let (event, entry) = (run.given("event"), run.given("session_entry"));
    let [mut round, is_internal, message] =
        attributes(&event, ["_goal_round", "internal", "message_id"]).await?;
    if !is_true(&round) {
        if !is_true(&is_internal) {
            return Ok(true);
        }
        let (is_goal, known) = goal_round(&message);
        if !is_goal {
            return Ok(true);
        }
        round = json!(known);
    }
    if round.is_null() {
        // Only an old version could put more than one prompt into the queue.
        let key = inside(&entry, "session_key");
        tell(run, "_cancel_waiting_goal_wakes", [key]).await?;
    }
    let chat: Value = entry.field("session_id").await?;
    let known = json!({"event": event, "sid": chat, "row_round": round});
    let check = run.callback(CURRENT, known, &[]).await?;
    let check = run.call::<Value>("_run_in_executor_with_context", [check]);
    let reason = match except(check.await)? {
        Ok(reason) => or_nothing(&reason),
        Err(error) => {
            tracing::debug!(
                "goal continuation: execution recheck failed: {}",
                error.text()
            );
            "goal state unreadable".to_owned()
        }
    };
    if !reason.is_empty() {
        tracing::info!(
            "Dropping a queued goal continuation for session {}: {reason}",
            str_of(&chat)
        );
    }
    Ok(reason.is_empty())
}

/// Why the prompt must not run. An empty text means that it can.
async fn why_not(event: &Live<'_>, chat: &Value, round: &Value) -> Done<&'static str> {
    let mgr = manager(event, GOAL, chat).await?;
    let Some(state) = mgr.child("state").await? else {
        return Ok("goal no longer active");
    };
    if !mgr.says("is_active", ()).await? {
        return Ok("goal no longer active");
    }
    if round.is_null() {
        let (text, goal): (String, Value) =
            (event.field("text").await?, state.field("goal").await?);
        let rest = text.split_once('\n').map_or("", |(_, rest)| rest);
        if !rest.starts_with(&format!("Goal: {}\n\n", str_of(&goal))) {
            return Ok("legacy reminder for a replaced goal");
        }
    } else if event.function::<Value>(ROUND, [&state]).await? != *round {
        return Ok("goal replaced or a new round began");
    }
    let waits = mgr.says("is_waiting", ());
    if mgr.within("unless_replaced", (), waits).await? {
        return Ok("goal parked on a wait barrier");
    }
    let count = event.other("hermes_cli.goals:count_active_delegations");
    if count.says("", [chat]).await? {
        return Ok("a delegation of this session is still running");
    }
    if is_true(round) && state.is_on("edited_round_key").await? {
        // The person changed the text of the goal after the prompt came into the queue.
        let named = json!({"queued": inside(event, "text")});
        let text: Value = mgr
            .call_named("next_continuation_prompt", (), named)
            .await?;
        event.set("text", text).await?;
    }
    Ok("")
}
