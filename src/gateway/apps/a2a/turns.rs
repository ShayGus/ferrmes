//! A message of another agent, from its arrival to the answer.

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::{
    agents::{agent_or_first, reply_timeout, scope_of},
    app, audit, count,
    logs::is_safe,
    messages::{
        COMPLETED, FAILED, INPUT_REQUIRED, REJECTED, WORKING, context_id, context_of_message,
        error_of, message_id, new_context, new_task, response_with, result_of, task, text_in,
    },
    protocol, security,
    security::Context,
};
use crate::gateway::{
    apps::kit::text_of,
    commands::step::{Step, except, is_a, log_error},
    python::{is_space, quoted, strip, whole_number},
    rules::{
        Rule,
        live::Live,
        macros::{flow, for_python},
        values::{Plain, Tuple, is_true},
    },
};

const MODULE: &str = "plugins.platforms.a2a.adapter";

/// An answer of the agent that begins with this is a question.
const QUESTION: &str = "[INPUT_REQUIRED]";

/// While the bot waits, it writes to the other agent every 5 seconds.
const KEEP_ALIVE: f64 = 5.0;

pub(in crate::gateway) const RULES: &[Rule] = &[
    app!("_end_task", |bot,
                       rec: Map<String, Value>,
                       state: String,
                       text: String,
                       stored_reply: String| async {
        let task = refuse(bot, &rec, &state, &text, &stored_reply).await?;
        Ok(Tuple {
            items: (task, Value::Null),
        })
    }),
    app!(
        "_prepare_task",
        |bot, params: Plain, peer: String, agent: Option<Value>| async {
            let agent = agent_or_first(bot, agent).await?;
            let items = match prepare(bot, &params.0, &peer, &agent).await? {
                Prepared::Over(task) => (task, Value::Null),
                Prepared::Waits(pending) => (Value::Null, pending),
            };
            Ok(Tuple { items })
        }
    ),
    app!(
        "_forward_to_profile",
        |bot,
         agent: Map<String, Value>,
         peer: String,
         context_id: String,
         framed_text: String,
         input_id: Option<String>| async {
            let input = input_id
                .filter(|input| !input.is_empty())
                .unwrap_or_else(new_task);
            let message = Forwarded {
                peer: &peer,
                context: &context_id,
                text: &framed_text,
                input: &input,
            };
            let (reply, state) = forward(bot, &agent, &message).await?;
            Ok(Tuple {
                items: (reply, state),
            })
        }
    ),
    app!(
        "_record_outcome",
        |bot,
         task_id: String,
         context_id: String,
         peer: String,
         state: String,
         reply: String,
         started: Option<f64>| async {
            let end = End {
                task: &task_id,
                context: &context_id,
                peer: &peer,
                state: &state,
                reply: &reply,
            };
            record(bot, &end, started).await
        }
    ),
    app!(
        "_finalize_task",
        |bot, pending: Map<String, Value>, state: String, reply: Option<String>| async {
            let task = text_of(pending.get("task_id"));
            let end = finish(bot, &pending, &state, &reply.unwrap_or_default()).await;
            bot.call::<()>("_pop_pending", [task]).await?;
            let (state, reply) = end?;
            Ok(Tuple {
                items: (state, reply),
            })
        }
    ),
    flow!(
        "plugins.platforms.a2a.adapter:A2AAdapter._await_future",
        |call, deadline: f64, on_timeout: Value| async {
            let future = Live::argument(call, "fut");
            wait(
                &future,
                deadline,
                Live::optional(call, "keepalive"),
                on_timeout,
            )
            .await
        }
    ),
    app!("_await_reply", |bot| async {
        let pending = bot.given("pending");
        let start: f64 = pending.call("__getitem__", ["started"]).await?;
        let future = pending
            .later("__getitem__", ["future"])
            .await?
            .ok_or_else(for_python)?;
        let late = Tuple {
            items: (FAILED, "[agent did not reply in time]"),
        };
        let args = (
            future,
            start + reply_timeout(bot).await?,
            bot.given("keepalive"),
            late,
        );
        bot.call::<Value>("_await_future", args).await
    }),
    app!(
        "_rpc_message_send",
        |bot, req_id: Plain, v1_response: Value| async {
            let named = json!({"agent": bot.given("agent")});
            let args = (bot.given("params"), bot.given("peer"));
            let prepared: Tuple<(Value, Option<Map<String, Value>>)> =
                bot.call_named("_prepare_task", args, named).await?;
            let done = match prepared.items {
                (Value::Null, None) => {
                    return Ok(Plain(error_of(&req_id.0, -32603, "failed to prepare task")));
                }
                (Value::Null, Some(pending)) => {
                    let (state, reply) = answer(bot, &pending, None).await?;
                    let field = |name: &str| text_of(pending.get(name));
                    task(&field("task_id"), &field("context_id"), &state, &reply)
                }
                (done, _) => done,
            };
            let done = if is_true(&v1_response) {
                response_with(&done)
            } else {
                done
            };
            Ok(Plain(result_of(&req_id.0, &done)))
        }
    ),
];

/// Waits for the answer to a task and saves it. It gives the state and the text for the other agent.
pub(super) async fn answer(
    bot: &Live<'_>,
    pending: &Map<String, Value>,
    keep: Option<Live<'_>>,
) -> Step<(String, String)> {
    let named = json!({"keepalive": keep});
    let args = json!([pending]);
    let reply: Tuple<(String, String)> = bot.call_named("_await_reply", args, named).await?;
    let (state, reply) = reply.items;
    finalize(bot, pending, &state, &reply).await
}

pub(super) async fn finalize(
    bot: &Live<'_>,
    pending: &Map<String, Value>,
    state: &str,
    reply: &str,
) -> Step<(String, String)> {
    let end: Tuple<(String, String)> = bot.call("_finalize_task", (pending, state, reply)).await?;
    Ok(end.items)
}

/// Ends a task that the agent never sees, and gives its form for the other agent.
async fn refuse(
    bot: &Live<'_>,
    saved: &Map<String, Value>,
    state: &str,
    text: &str,
    reply: &str,
) -> Step<Value> {
    let word = |name: &str| text_of(saved.get(name));
    bot.call::<Value>("tasks.complete", (word("task_id"), state, reply))
        .await?;
    if state == FAILED {
        count(bot, "tasks_failed", 1).await?;
    }
    Ok(task(&word("task_id"), &word("context_id"), state, text))
}

/// What happened to a new message.
enum Prepared {
    /// The task has ended already.
    Over(Value),
    /// The agent works on the task.
    Waits(Value),
}

/// Checks a message and gives it to the agent, or to the profile that it is for.
async fn prepare(bot: &Live<'_>, params: &Value, peer: &str, agent: &Value) -> Step<Prepared> {
    let text = text_in(params).ok_or_else(for_python)?;
    let is_forwarded = !agent.get("local").is_none_or(is_true);
    let message = if is_forwarded {
        message_id(params).ok_or_else(for_python)?
    } else {
        String::new()
    };
    let rules = Context::of_bot(bot).await?;
    let (slug, tenant) = scope_of(agent);
    let mut context = context_id(params).ok_or_else(for_python)?;
    if context.is_empty() {
        // The other agent never got the name of the conversation, so a second try of its message has none too.
        context = if message.is_empty() {
            new_context()
        } else {
            context_of_message(&[&slug, &tenant, peer].join("\0"), &message)
        };
    }
    let owner = rules.owner(peer);
    let create = async |id: &str, input: &str| {
        let args = (id, &context, peer, &slug, &tenant);
        let named = json!({"input_id": input, "owner": owner});
        bot.call_named::<Map<String, Value>>("tasks.create", args, named)
            .await
    };
    // These checks change nothing, so they come first.
    if let Some(refusal) = refusal_of(bot, &rules, &text, &context, &owner).await? {
        let saved = create(&new_task(), "").await?;
        return refuse(bot, &saved, REJECTED, &refusal, "")
            .await
            .map(Prepared::Over);
    }
    // The other agent sends a message again when no answer came in time. The profile must not work on it twice.
    let input = (!message.is_empty()).then(|| {
        let sum = Sha256::digest(format!("{context}\0{message}"));
        format!("a2a-msg:{}", base16ct::lower::encode_string(&sum))
    });
    let is_retry = match &input {
        Some(input) => {
            bot.call("_note_forwarded_input", [input]).await?
                || protocol(bot, "logged_input")
                    .call("", (&context, input))
                    .await?
        }
        None => false,
    };
    let id = new_task();
    let turn: i64 = if is_retry {
        0
    } else {
        bot.call("_turns.track", [&context]).await?
    };
    let most: i64 = protocol(bot, "max_pingpong_turns").call("", ()).await?;
    let known = input.as_deref().unwrap_or(&id);
    let saved = create(&id, if is_forwarded { known } else { "" }).await?;
    if turn > most {
        if !is_retry {
            bot.call::<Value>("_forget_forwarded_input", [&input])
                .await?;
        }
        count(bot, "anti_loop_triggers", 1).await?;
        tracing::warn!("A2A: anti-loop triggered for context {context} (turn {turn} > {most})");
        let why = format!(
            "Anti-loop protection: context {context} exceeded {most} turns. Start a new context or increase \
             A2A_MAX_PINGPONG_TURNS."
        );
        return refuse(bot, &saved, REJECTED, &why, "")
            .await
            .map(Prepared::Over);
    }
    let framed: String = security(bot, "wrap_inbound")
        .call("", (peer, &text))
        .await?;
    audit(bot, "inbound", peer, &id, &text).await?;
    if !is_retry {
        let named = json!({"input_id": input.as_deref().unwrap_or_default()});
        let args = (&context, "user", &text, &id);
        protocol(bot, "persist_message")
            .call_named::<Value>("", args, named)
            .await?;
        count(bot, "inbound_total", 1).await?;
    }
    let named = json!({"agent": agent, "peer": peer});
    bot.call_named::<Value>("_register_inline_push", (&id, Plain(params.clone())), named)
        .await?;
    if is_forwarded {
        let message = Forwarded {
            peer,
            context: &context,
            text: &framed,
            input: known,
        };
        return hand_on(bot, agent, &id, &message).await;
    }
    start(bot, &saved, peer, &framed).await
}

/// Why the agent does not take a message, or `None`.
async fn refusal_of(
    bot: &Live<'_>,
    rules: &Context,
    text: &str,
    context: &str,
    owner: &str,
) -> Step<Option<String>> {
    if text.is_empty() {
        return Ok(Some("Empty task — nothing to do.".to_owned()));
    }
    if !is_safe(context) {
        let why = "contextId may only contain ASCII letters, digits, '-' and '_'. Omit contextId to start a new \
                   conversation.";
        return Ok(Some(why.to_owned()));
    }
    let named = json!({"record": rules.has_tokens_with_names()});
    bot.call_named("_claim_context", (context, owner), named)
        .await
}

/// Gives the message to the profile that it is for, and waits for the end.
async fn hand_on(
    bot: &Live<'_>,
    agent: &Value,
    id: &str,
    message: &Forwarded<'_>,
) -> Step<Prepared> {
    let (peer, context) = (message.peer, message.context);
    bot.call::<Value>("_activate_task", [id]).await?;
    let work = async {
        let named = json!({"input_id": message.input});
        let args = (agent, peer, context, message.text);
        let end: Tuple<(String, String)> =
            bot.call_named("_forward_to_profile", args, named).await?;
        let (reply, state) = end.items;
        bot.call::<Value>("_record_outcome", (id, context, peer, &state, &reply))
            .await?;
        Ok(Prepared::Over(task(id, context, &state, &reply)))
    };
    let done = work.await;
    bot.call::<Value>("_pop_pending", [id]).await?;
    done
}

/// Gives the message to the agent of this gateway.
async fn start(
    bot: &Live<'_>,
    saved: &Map<String, Value>,
    peer: &str,
    text: &str,
) -> Step<Prepared> {
    let field = |name: &str| text_of(saved.get(name));
    let (id, context) = (field("task_id"), field("context_id"));
    let event_loop = bot.child("_loop").await?;
    let (Some(event_loop), Some(_)) = (event_loop, bot.child("_message_handler").await?) else {
        let why = "Agent gateway not ready to accept A2A tasks.";
        return refuse(bot, saved, FAILED, why, "")
            .await
            .map(Prepared::Over);
    };
    let future = bot.part_of("_add_pending", (&id, &context)).await?;
    let source = json!({
        "chat_id": context,
        "chat_name": format!("a2a:{peer}"),
        "chat_type": "dm",
        "user_id": peer,
        "user_name": peer,
    });
    let event = json!({
        "text": text,
        "message_type": {"$enum": "gateway.platforms.event:MessageType", "v": "text"},
        "message_id": id,
        "source": bot.part_of_named("build_source", (), source).await?,
    });
    let event = bot
        .other("plugins.platforms.a2a.adapter:MessageEvent")
        .part_of_named("", (), event)
        .await?;
    let send = async {
        let work = bot.later("handle_message", [event]).await?;
        bot.other("asyncio:run_coroutine_threadsafe")
            .later("", (work, event_loop))
            .await
    };
    if let Err(error) = except(send.await)? {
        let error: String = bot.function("builtins:str", [error]).await?;
        let safe = security(bot, "redact_outbound");
        let why: String = safe.call("", [format!("Dispatch failed: {error}")]).await?;
        let done = refuse(bot, saved, FAILED, &why, &why).await;
        bot.call::<Value>("_pop_pending", [&id]).await?;
        return done.map(Prepared::Over);
    }
    bot.call::<Value>("tasks.set_state", (&id, WORKING)).await?;
    Ok(Prepared::Waits(json!({
        "task_id": id,
        "context_id": context,
        "peer": peer,
        "future": future,
        "created_iso": saved.get("created_iso"),
        "started": bot.function::<f64>("time:time", ()).await?,
    })))
}

/// A message for the agent of another profile.
struct Forwarded<'a> {
    peer: &'a str,
    context: &'a str,
    text: &'a str,
    /// With the same number, the other profile knows the message already.
    input: &'a str,
}

/// Lets the gateway of the other profile do the work. It gives the answer and the state.
async fn forward(
    bot: &Live<'_>,
    agent: &Map<String, Value>,
    message: &Forwarded<'_>,
) -> Step<(String, &'static str)> {
    let field = |name: &str| Some(text_of(agent.get(name))).filter(|text| !text.is_empty());
    let profile = field("profile")
        .or_else(|| field("slug"))
        .unwrap_or_default();
    let profile = strip(&profile);
    let home: Option<String> = bot
        .function("plugins.platforms.a2a.adapter:_profile_home", [profile])
        .await?;
    let Some(home) = home.filter(|home| !home.is_empty()) else {
        return Ok(("[profile unavailable]".to_owned(), FAILED));
    };
    let work = async {
        let timeout = match agent.get("timeout").filter(|timeout| is_true(timeout)) {
            Some(timeout) => timeout.clone(),
            None => reply_timeout(bot).await?.into(),
        };
        let profile = Some(profile)
            .filter(|profile| !profile.is_empty())
            .unwrap_or("agent");
        let named = json!({
            "agent": field("slug").unwrap_or_else(|| profile.to_owned()),
            "tenant": field("tenant").unwrap_or_default(),
            "peer": message.peer,
            "context_id": message.context,
            "input_id": message.input,
            "text": message.text,
            "timeout": whole_number(&timeout),
        });
        let work = bot
            .other("gateway.session_a2a:forward_to_owner")
            .later_named("", [home], named)
            .await?;
        bot.function::<Map<String, Value>>("asyncio:run", [work])
            .await
    };
    let safe = async |text: String| {
        security(bot, "redact_outbound")
            .call::<String>("", [text])
            .await
    };
    let receipt = match except(work.await)? {
        Ok(receipt) => receipt,
        Err(error) if is_a(bot, &error, &["builtins:TimeoutError"]).await? => {
            let text = "[profile reply unverified; accepted work was not cancelled]";
            return Ok((text.to_owned(), FAILED));
        }
        Err(error) => {
            // The other agent gets no secret of the error. The log has all of it.
            let name = quoted(profile);
            let text = format!("A2A: dispatch to profile {name} unverified");
            log_error(bot, MODULE, "warning", &text, &error).await?;
            let error: String = bot.function("builtins:str", [error]).await?;
            return Ok((
                safe(format!("Profile dispatch unverified: {error}")).await?,
                FAILED,
            ));
        }
    };
    let result = receipt.get("result").and_then(Value::as_object);
    let field = |name: &str| result.and_then(|result| result.get(name));
    let is_done = receipt
        .get("outcome")
        .is_some_and(|outcome| outcome == "completed")
        && !field("failed").is_some_and(is_true);
    let reply = safe(text_of(field("final_response"))).await?;
    Ok((reply, if is_done { COMPLETED } else { FAILED }))
}

/// The end of a task.
struct End<'a> {
    task: &'a str,
    context: &'a str,
    peer: &'a str,
    state: &'a str,
    reply: &'a str,
}

/// Saves and counts the end of a task, and calls the callback address of the other agent.
async fn record(bot: &Live<'_>, end: &End<'_>, start: Option<f64>) -> Step<()> {
    let End {
        task,
        context,
        peer,
        state,
        reply,
    } = *end;
    protocol(bot, "persist_message")
        .call::<Value>("", (context, "agent", reply, task))
        .await?;
    audit(bot, "outbound", peer, task, reply).await?;
    if [COMPLETED, INPUT_REQUIRED].contains(&state) {
        count(bot, "outbound_total", 1).await?;
        count(bot, "tasks_completed", 1).await?;
        if let Some(start) = start {
            let now: f64 = bot.function("time:time", ()).await?;
            protocol(bot, "metrics")
                .call::<Value>("record_latency", [now - start])
                .await?;
        }
    } else {
        count(bot, "tasks_failed", 1).await?;
    }
    bot.call::<Value>("tasks.complete", (task, state, reply))
        .await?;
    bot.call("_send_push_notification", (task, context, reply, state))
        .await
}

/// Takes the secrets out of an answer, finds out whether it is a question, and saves it.
async fn finish(
    bot: &Live<'_>,
    pending: &Map<String, Value>,
    state: &str,
    reply: &str,
) -> Step<(String, String)> {
    let mut reply: String = security(bot, "redact_outbound").call("", [reply]).await?;
    let mut state = state;
    let start = reply.trim_start_matches(is_space);
    if state == COMPLETED && start.to_uppercase().starts_with(QUESTION) {
        let question = start.chars().skip(QUESTION.len()).collect::<String>();
        (state, reply) = (INPUT_REQUIRED, strip(&question).to_owned());
    }
    let field = |name: &str| text_of(pending.get(name));
    let args = (
        field("task_id"),
        field("context_id"),
        field("peer"),
        state,
        &reply,
    );
    let named = json!({"started": pending.get("started")});
    bot.call_named::<Value>("_record_outcome", args, named)
        .await?;
    Ok((state.to_owned(), reply))
}

/// Waits for the end of a task. `keep` writes to the other agent while it waits. When that fails, it is gone.
async fn wait(
    future: &Live<'_>,
    deadline: f64,
    keep: Option<Live<'_>>,
    late: Value,
) -> Step<Value> {
    let now = async || future.function::<f64>("time:time", ()).await;
    loop {
        let timeout = if keep.is_some() {
            KEEP_ALIVE
        } else {
            (deadline - now().await?).max(0.0)
        };
        let end = future
            .call_named("result", (), json!({"timeout": timeout}))
            .await;
        let error = match except(end)? {
            Ok(end) => return Ok(end),
            Err(error) => error,
        };
        if !is_a(future, &error, &["concurrent.futures:TimeoutError"]).await?
            || now().await? >= deadline
        {
            return Ok(late);
        }
        if let Some(keep) = &keep
            && except(keep.call::<Value>("", ()).await)?.is_err()
        {
            return Ok(json!(Tuple {
                items: (FAILED, "[client disconnected]")
            }));
        }
    }
}
