//! The start of a turn, before its agent is there. It is `gateway/run_turn_setup_guard.py` of Hermes.
//!
//! `preagent_setup_guard` stays in Python, because it is a scope. It ends the task of a turn that starts too slowly, or
//! that the person stops.

use serde_json::{Value, json};

use super::tools::{attributes, or_nothing, some, tell};
use crate::gateway::{
    access::{
        ask::{Done, is_a, must, variable},
        dictionary::Dictionary,
        steps::member,
    },
    delivery::objects::translated,
    python::{first_letters, number, str_of, whole_number},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Object, Tuple, is_true},
    },
};

const STOPPED: &str = "gateway.run_turn_setup_guard:PreagentSetupStopped";
const TOO_SLOW: &str = "gateway.run_turn_setup_guard:PreagentSetupTimeout";
const CANCEL: &str = "gateway.run_turn_setup_guard:cancel_preagent_setup.<locals>._cancel";
const AUTHORITY: &str = "gateway.session_authorities:active_authority";
const MAY_NOTIFY: &str = "gateway.bot_peer_notices:automatic_notices_allowed";

pub(super) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_turn_setup_guard:_end_if_stopped",
        |call, quick_key: Value, run_generation: Value| async {
            let [run, event] = ["runner", "event"].map(|name| Live::argument(call, name));
            end_if_stopped(&run, &event, &quick_key, &run_generation).await
        }
    ),
    turn!(
        "gateway.run_turn_setup_guard:cancel_preagent_setup",
        |call, session_key: Value| async {
            let run = Live::argument(call, "runner");
            let Some(state) = run.make("_peek_session_state", [&session_key]).await? else {
                return Ok(false);
            };
            let Some(stop) = state.child("turn.setup_stop").await? else {
                return Ok(false);
            };
            let known = json!({"stop": stop, "session_key": session_key});
            let cancel = run.callback(CANCEL, known, &[]).await?;
            let events = must(run.made_by("asyncio:get_running_loop", ()).await?)?;
            let wait = Object::name("gateway.run_turn_setup_guard:STOP_GRACE_S");
            tell(&events, "call_later", (wait, cancel)).await?;
            Ok(true)
        }
    ),
    inner!(CANCEL, |call, session_key: Value| async {
        if Live::argument(call, "stop").says("", ()).await? {
            let key = str_of(&session_key);
            tracing::info!("Cancelled pre-agent setup for session {key}");
        }
        Ok(())
    }),
    turn!(
        "gateway.run_turn_setup_guard:run_preagent_setup",
        |call, quick_key: Value, run_generation: Value| async {
            let [run, event, source] =
                ["runner", "event", "source"].map(|name| Live::argument(call, name));
            let (setup, reply) = set_up(&run, &event, source, &quick_key, &run_generation).await?;
            let setup = setup.map(|setup| Tuple {
                items: (
                    setup.source,
                    setup.entry,
                    setup.key,
                    setup.prepared,
                    setup.tokens,
                    setup.hook,
                    setup.channel.map(|items| Tuple { items }),
                ),
            });
            Ok(Tuple {
                items: (setup, reply),
            })
        }
    ),
    turn!(
        "gateway.run_turn_setup_guard:pending_setup_busy_notice",
        |call, session_key: Value| async {
            let [run, source] = ["runner", "source"].map(|name| Live::argument(call, name));
            busy_notice(&run, &source, &session_key).await
        }
    ),
];

/// What a turn has when its agent can start.
pub(super) struct Setup<'a> {
    pub(super) source: Live<'a>,
    pub(super) entry: Live<'a>,
    pub(super) key: Value,
    pub(super) prepared: Live<'a>,
    pub(super) tokens: Option<Live<'a>>,
    /// What the hooks get. A regular message of Hermes itself has none when another chat has its job now, and then
    /// nothing runs.
    pub(super) hook: Option<Live<'a>>,
    /// The prompt of the channel, and the place of the answer.
    pub(super) channel: Option<(Option<Live<'a>>, Option<Live<'a>>)>,
}

/// The person can stop a turn before its agent is there. Then no agent starts.
async fn end_if_stopped(
    run: &Live<'_>,
    event: &Live<'_>,
    key: &Value,
    generation: &Value,
) -> Done<()> {
    let end = |notice: Value| {
        let error = HermesError::new(STOPPED, notice.clone());
        Err(error.with("notice", notice))
    };
    if is_true(key) {
        let now: Value = run.call("_current_session_run_generation", [key]).await?;
        if whole_number(&now) > whole_number(generation) {
            return end(Value::Null);
        }
    }
    let claim: Option<Tuple<(Value, Value)>> = event.known_field("_claimed_owner").await?.flatten();
    let Some(Tuple {
        items: (owner, generation),
    }) = claim
    else {
        return Ok(());
    };
    let Some(authority) = run.made_by(AUTHORITY, [run]).await? else {
        return Ok(());
    };
    if authority
        .call::<Value>("pending_stops.get", [owner])
        .await?
        == generation
    {
        let text = run.other("agent.turn_facade_lease:STOPPED_BEFORE_START");
        return end(text.field("").await?);
    }
    Ok(())
}

/// Finds the conversation, prepares the turn and tells the hooks. Without a [`Setup`] the turn ends here, and the value
/// is the answer for the person.
pub(super) async fn set_up<'a>(
    run: &Live<'a>,
    event: &Live<'a>,
    source: Live<'a>,
    quick_key: &Value,
    generation: &Value,
) -> Done<(Option<Setup<'a>>, Value)> {
    run.function::<()>("agent.stream_diag:turn_trace_begin", ["inbound"])
        .await?;
    event.set("_setup_ended", false).await?;
    let mut entry = None;
    let work = steps(
        run,
        event,
        source.clone(),
        quick_key,
        generation,
        &mut entry,
    );
    let guard = run.other("gateway.run_turn_setup_guard:preagent_setup_guard");
    let error = match guard.within("", (run, quick_key), work).await {
        Err(error) if is_a(run, &error, &[TOO_SLOW, STOPPED]).await? => error,
        done => return done,
    };
    event.set("_setup_ended", true).await?;
    event.set("_ended_setup_entry", entry).await?;
    tell(run, "_clear_session_env", (json!([]),)).await?;
    if is_a(run, &error, &[STOPPED]).await? {
        let result = run.other("gateway.session_results:execution_result");
        if let Some(result) = result.make("get", ()).await? {
            let end = json!({"final_response": "", "messages": [], "interrupted": true});
            tell(&result, "__setitem__", ("result", end)).await?;
        }
        let notice = run.function("builtins:getattr", (error, "notice")).await?;
        return Ok((None, notice));
    }
    // The agent never ran, so nobody may take this text for its answer.
    let text = translated(run, "gateway.busy.setup_timeout", json!({})).await?;
    let record = "gateway.session_results:record_unexecuted_failure";
    run.function::<()>(record, [&text]).await?;
    let may_tell = run.other(MAY_NOTIFY).says("", [&source]).await?;
    Ok((None, may_tell.then_some(text).into()))
}

async fn steps<'a>(
    run: &Live<'a>,
    event: &Live<'a>,
    source: Live<'a>,
    quick_key: &Value,
    generation: &Value,
    known_entry: &mut Option<Live<'a>>,
) -> Done<(Option<Setup<'a>>, Value)> {
    let mark = run.other("agent.stream_diag:turn_trace_mark");
    let found = run.make("_hmwa_resolve_session", (event, source)).await?;
    let Some(found) = found else {
        return Ok((None, Value::Null));
    };
    let source = must(found.item(0).await?)?;
    let entry = must(found.item(1).await?)?;
    *known_entry = Some(entry.clone());
    let key: Value = found.value(2).await?;
    tell(&mark, "", ["resolved"]).await?;

    let args = (event, &source, &entry, &key, quick_key, generation);
    let prepared = run.part_of("_hmwa_prepare_turn", args).await?;
    let tokens = prepared.item(1).await?;
    let prepared = prepared.item(0).await?;
    let class = run.part("_PreparedTurn").await?;
    let is_turn = "builtins:isinstance";
    let is_turn: bool = run.function(is_turn, (&prepared, class)).await?;
    let prepared = match prepared {
        Some(prepared) if is_turn => prepared,
        other => return Ok((None, json!(other))),
    };
    let fields = ["user_id", "chat_id", "thread_id", "chat_type"];
    let [person, chat, thread, kind] = attributes(&source, fields).await?;
    let id: Value = entry.field("session_id").await?;
    let text: Value = prepared.field("message_text").await?;
    let about = json!({
        "platform": member(&source, "platform").await?,
        "user_id": person,
        "chat_id": some(&chat).cloned().unwrap_or_else(|| "".into()),
        "thread_id": or_nothing(&thread),
        "chat_type": some(&kind).cloned().unwrap_or_else(|| "".into()),
        "session_id": id,
        "message": first_letters(text.as_str().unwrap_or_default(), 500),
    });
    let hook = run.made_by("builtins:dict", [about]).await?;
    tell(run, "hooks.emit", ("agent:start", &hook)).await?;
    let mut setup = Setup {
        source,
        entry,
        key,
        prepared,
        tokens,
        hook: None,
        channel: None,
    };
    let is_current = run.other("gateway.run_heartbeat_acceptance:heartbeat_owner_is_current");
    if !is_current.says("", (run, event, &setup.key)).await? {
        return Ok((Some(setup), Value::Null));
    }
    let is_current = run.other("gateway.run_loop_acceptance:loop_tick_is_current");
    let id: Value = setup.entry.field("session_id").await?;
    if !is_current.says("", (run, event, id)).await? {
        return Ok((Some(setup), Value::Null));
    }
    let fields = ["internal", "inherit_channel_pin", "channel_prompt"];
    let [is_internal, inherits, prompt] = attributes(event, fields).await?;
    let inherits = if inherits.is_null() {
        false.into()
    } else {
        inherits
    };
    let is_human = !is_true(&is_internal);
    let reuses = if is_human { inherits } else { is_internal };
    let args = (&setup.key, prompt, &setup.source);
    let channel = "_pinned_channel_inputs";
    let channel = run
        .part_of_named(channel, args, json!({"internal": reuses}))
        .await?;
    setup.channel = Some((channel.item(0).await?, channel.item(1).await?));
    if is_human {
        // After a crash, Hermes goes on with this turn, and then it needs the same prompt.
        let id: Value = setup.entry.field("session_id").await?;
        tell(run, "_persist_prompt_pins", (&setup.key, id)).await?;
    }
    end_if_stopped(run, event, quick_key, generation).await?;
    tell(&mark, "", ["prepared"]).await?;
    setup.hook = hook;
    Ok((Some(setup), Value::Null))
}

/// A note for a person who waits behind a turn that starts slowly. A new turn gets no note, and nobody gets more than
/// one in 30 seconds.
async fn busy_notice(run: &Live<'_>, source: &Live<'_>, key: &Value) -> Done<Option<String>> {
    let is_on = variable(run, "HERMES_GATEWAY_BUSY_ACK_ENABLED").await?;
    let is_on = is_on.is_none_or(|word| word.to_lowercase() == "true");
    if !is_on || !run.other(MAY_NOTIFY).says("", [source]).await? {
        return Ok(None);
    }
    let limit: f64 = run
        .function(
            "gateway.run:_float_env",
            ("HERMES_SESSION_STALL_TIMEOUT", 300),
        )
        .await?;
    let Some(state) = run.make("_peek_session_state", [key]).await? else {
        return Ok(None);
    };
    let turn = state.part("turn").await?;
    let [started, noted] = attributes(&turn, ["started_ts", "busy_ack_ts"]).await?;
    let [started, noted] = [started, noted].map(|time| number(&time).unwrap_or_default());
    if limit <= 0.0 || started == 0.0 {
        return Ok(None);
    }
    let pending = run.other("gateway.run:_AGENT_PENDING_SENTINEL");
    match turn.child("agent").await? {
        Some(agent) if agent.same(&pending).await? => {}
        _ => return Ok(None),
    }
    let now: f64 = run.function("time:time", ()).await?;
    let age = now - started;
    if age < limit || now - noted < 30.0 {
        return Ok(None);
    }
    turn.set("busy_ack_ts", now).await?;
    let minutes = whole_number(&(age / 60.0).floor().into());
    let named = Dictionary(vec![("minutes".into(), minutes.unwrap_or(1).max(1).into())]);
    let text = translated(run, "gateway.busy.setup_waiting", named.into()).await?;
    Ok(Some(text))
}
