//! One turn of the agent for a request, in a thread of its own: who the turn is for, its result and what it cost.

use serde_json::{Map, Value, json};

use super::{results::fields, run_table::without_questions, run_work::unless_cancelled};
use crate::gateway::{
    profiles::http::{
        Halt, Made, all_of, ask, finish, is_a, later, or_python, part_of, tell, text_of,
    },
    python::{is_true, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Tuple},
    },
};

const RUN: &str = "gateway.platforms.api_server:APIServerAdapter._run_agent";
const WORK: &str = "gateway.platforms.api_server:APIServerAdapter._run_agent.<locals>._run";
const NO_LOGIN: &str = "gateway.platforms.api_server:_ProviderAuthResolutionError";
/// The end of a turn that the client must not see.
const MUTED: &str = "_notification_presentation_suppressed";
/// The names of the counters for a client, and the ones of the agent.
const TOKENS: [(&str, &str); 3] = [
    ("input_tokens", "session_prompt_tokens"),
    ("output_tokens", "session_completion_tokens"),
    ("total_tokens", "session_total_tokens"),
];
/// All arguments of a turn.
const GIVEN: [&str; 35] = [
    "user_message",
    "conversation_history",
    "ephemeral_system_prompt",
    "session_id",
    "stream_delta_callback",
    "tool_progress_callback",
    "tool_start_callback",
    "tool_complete_callback",
    "interim_assistant_callback",
    "reasoning_callback",
    "status_callback",
    "agent_ref",
    "active_run_id",
    "gateway_session_key",
    "requested_model",
    "requested_provider",
    "model_options",
    "route",
    "session_model",
    "requested_runtime",
    "route_source",
    "confirmed_runtime_lock",
    "bind_declared_conversation",
    "request_id",
    "history_from_session",
    "run_owner_scope",
    "session_history_delivery",
    "turn_author",
    "relay_metadata",
    "notification_category",
    "resume_unanswered_turn",
    "approval_notify_callback",
    "approval_session_key",
    "walked_from",
    "stop_on_cancel",
];
/// The ones that make the agent.
const OF_AGENT: [&str; 16] = [
    "ephemeral_system_prompt",
    "session_id",
    "stream_delta_callback",
    "tool_progress_callback",
    "tool_start_callback",
    "tool_complete_callback",
    "interim_assistant_callback",
    "reasoning_callback",
    "status_callback",
    "gateway_session_key",
    "requested_model",
    "requested_provider",
    "model_options",
    "route",
    "session_model",
    "confirmed_runtime_lock",
];

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(RUN, &[], |call| {
        Box::pin(async move { finish(run(&call).await) })
    })
    .in_step(),
    Rule::flow(WORK, &[], |call| {
        Box::pin(async move { finish(work(&call).await) })
    }),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._activate_admitted_request",
        &[],
        |call| Box::pin(async move { Some(Answer::result(activate(&call).await)) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:_release_pending_api_work",
        &[],
        |call| {
            Box::pin(async move {
                let place = Live::argument(&call, "reservation");
                let adapter = Live::argument(&call, "adapter");
                Some(Answer::result(release(&adapter, &place).await))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._bind_api_server_session",
        &[],
        |call| Box::pin(async move { Some(Answer::result(bind(&call).await)) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:_publish_turn_process_ownership",
        &[],
        |call| Box::pin(async move { Some(Answer::result(own_processes(&call).await)) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:_clear_turn_process_ownership",
        &[],
        |call| Box::pin(async move { Some(Answer::result(leave_processes(&call).await)) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._turn_runtime_metadata",
        &[],
        |call| Box::pin(async move { finish(runtime(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._finish_turn_result",
        &[],
        |call| Box::pin(async move { finish(result(&call).await) }),
    ),
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter._result_runtime",
        &[],
        |call| {
            let of = |name| {
                let runtime = call.get::<Value>(name)?.get("runtime").cloned();
                runtime.filter(is_true)
            };
            let runtime = of("result").or_else(|| of("usage"));
            Some(runtime.unwrap_or_else(|| json!({})).into())
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._declared_conversation_session",
        &[],
        |call| Box::pin(async move { finish(named_chat(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._bind_declared_conversation",
        &[],
        |call| Box::pin(async move { finish(name_chat(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._track_background_task",
        &[],
        |call| Box::pin(async move { Some(Answer::result(track(&call).await)) }),
    ),
];

/// The turn. With one owner for all chats, the owner does it.
async fn run(call: &Call) -> Result<Value, Halt> {
    let own = Live::argument(call, "self");
    let owner = own.child("gateway_runner.session_authority").await?;
    let given = GIVEN.iter();
    let mut given: Map<_, _> = given
        .map(|name| ((*name).to_owned(), json!(Object::argument(name))))
        .collect();
    if owner.is_some() {
        given.remove("notification_category");
        let turn = Live::name(call, "gateway.session_api_turn:run_api_turn");
        let end = turn.make_named("", [own], given.into()).await?;
        return Ok(json!(end));
    }
    // The thread does not see the variables of this request, so it gets the profile now.
    let profile = Live::name(call, "gateway.platforms.api_server:_api_request_profile");
    let profile: Value = profile.call("get", ()).await?;
    given.insert("request_profile".to_owned(), profile);
    given.insert("self".to_owned(), json!(own));
    let work = own.callback(WORK, given.into(), &[]).await?;
    own.call::<Value>("_activate_admitted_request", ()).await?;
    count(call, 1).await?;
    let started: f64 = ask(call, "time:perf_counter", json!([])).await?;
    let gate = "gateway.platforms.api_server_drain:drain_gate";
    let gate = json!({"drain_gate": Made::by(gate, json!([own]), json!({}))});
    let event_loop = Made::by("asyncio:get_running_loop", json!([]), json!({}));
    // The worker counts itself until its thread ends, also when this request is cancelled before.
    let submit = Live::name(call, "gateway.platforms.api_server_runs:_submit_api_worker");
    let end = submit
        .part_of_named("", json!([event_loop, work]), gate)
        .await;
    count(call, -1).await?;
    let end = end?;
    let usage: Value = end.value(1).await?;
    if !usage.is_null() {
        let now: f64 = ask(call, "time:perf_counter", json!([])).await?;
        own.call::<Value>("_record_api_metrics", json!([usage, now - started]))
            .await?;
    }
    Ok(json!(end))
}

/// Counts the turns that work now.
async fn count(call: &Call, more: i64) -> Result<(), HermesError> {
    let own = Object::argument("self");
    let now = part_of(&own, "_inflight_agent_runs");
    let now = Made::by("operator:add", json!([now, more]), json!({}));
    ask(
        call,
        "builtins:setattr",
        json!([own, "_inflight_agent_runs", now]),
    )
    .await
}

/// The work of the thread.
async fn work(call: &Call) -> Result<Value, Halt> {
    let own = Live::argument(call, "self");
    let given = |name| call.get::<Value>(name).unwrap_or_default();
    let or_empty = |value: Value| if is_true(&value) { value } else { "".into() };
    let work = async {
        let chat = or_empty(given("session_id"));
        let name = or_empty(given("gateway_session_key"));
        let named = json!({
            "chat_id": chat, "session_key": if is_true(&name) { &name } else { &chat }, "session_id": chat,
            "profile": or_empty(given("request_profile")),
            "session_history_delivery": given("session_history_delivery"),
        });
        let tokens = own
            .make_named("_bind_api_server_session", (), named)
            .await?;
        let kind = json!({"notification_category": given("notification_category")});
        let mute = "gateway.warning_notifications:diagnostic_turn_muted";
        let is_muted: Value = ask(call, mute, json!([kind, "api_server"])).await?;
        let turn = Turn {
            call,
            own: Live::argument(call, "self"),
            chat,
            is_muted: is_true(&is_muted),
        };
        let mut agent = None;
        let done = match turn.answer(&mut agent).await {
            Err(error) => turn.failed(error).await,
            end => end,
        };
        turn.end(agent.as_ref()).await?;
        let clear = "gateway.session_context:clear_session_vars";
        ask::<Value>(call, clear, json!([tokens])).await?;
        done
    };
    let end = own
        .within("_profile_scope", [given("request_profile")], work)
        .await?;
    Ok(end)
}

struct Turn<'a> {
    call: &'a Call,
    own: Live<'a>,
    /// The id of the chat, or an empty text.
    chat: Value,
    is_muted: bool,
}

impl<'a> Turn<'a> {
    fn given(&self, name: &str) -> Value {
        self.call.get(name).unwrap_or_default()
    }

    async fn answer(&self, kept: &mut Option<Live<'a>>) -> Result<Value, HermesError> {
        let Self { call, own, .. } = self;
        let of_agent = OF_AGENT.iter();
        let of_agent = of_agent.map(|name| ((*name).to_owned(), json!(Object::argument(name))));
        let of_agent = Value::Object(of_agent.collect());
        let agent = own.part_of_named("_create_agent", (), of_agent).await?;
        *kept = Some(agent.clone());
        if !self.given("agent_ref").is_null() {
            let place = Live::argument(call, "agent_ref");
            place
                .call::<Value>("__setitem__", json!([0, agent]))
                .await?;
        }
        if is_true(&self.given("resume_unanswered_turn")) {
            // The first try saved the message already, so this one goes on with it.
            let adopt = "agent.session_persistence:adopt_unanswered_turn";
            let args = ["conversation_history", "user_message"].map(Object::argument);
            let [history, message] = args;
            ask::<Value>(call, adopt, json!([history, message, agent])).await?;
        }
        let run = self.given("active_run_id");
        if is_true(&run) {
            own.call::<Value>("_active_run_agents.__setitem__", json!([run, agent]))
                .await?;
        }
        let work = if is_true(&self.chat) {
            self.chat.clone()
        } else {
            let id = Made::by("uuid:uuid4", json!([]), json!({}));
            ask(call, "builtins:str", json!([id])).await?
        };
        // A client that goes away ends only the processes that this turn started.
        let publish = "gateway.platforms.api_server:_publish_turn_process_ownership";
        ask::<Value>(call, publish, json!([agent, work])).await?;
        let id = Made::by("builtins:id", [&agent], json!({}));
        let keep = "_shutdown_interruptible_agents.__setitem__";
        own.call::<Value>(keep, json!([id, agent])).await?;
        let mut named = json!({
            "user_message": Object::argument("user_message"),
            "conversation_history": Object::argument("conversation_history"), "task_id": work,
        });
        let author = self.given("turn_author");
        if !author.is_null() {
            named["turn_author"] = author;
        }
        let more = self.given("relay_metadata");
        if is_true(&more) {
            named["relay_metadata"] = more;
        }
        let result = self.talk(&agent, named).await?;
        let parts = [
            "route",
            "requested_runtime",
            "route_source",
            "confirmed_runtime_lock",
        ];
        let named = parts.map(|name| (name.to_owned(), json!(Object::argument(name))));
        let args = json!([agent, result, Object::argument("session_id")]);
        let end = own
            .part_of_named(
                "_finish_turn_result",
                args,
                Value::Object(named.into_iter().collect()),
            )
            .await?;
        if self.is_muted
            && let Some(result) = end.item(0).await?
            && result.is_one_of(&["builtins:dict"]).await?
        {
            let result = Made::by("builtins:dict", [result], json!({MUTED: true}));
            let usage = end.item(1).await?;
            return Ok(json!(Tuple {
                items: (result, usage)
            }));
        }
        Ok(json!(end))
    }

    /// The agent works. A question of it goes to the client of this turn.
    async fn talk(&self, agent: &Live<'a>, named: Value) -> Result<Option<Live<'a>>, HermesError> {
        let Self { call, .. } = self;
        let key = self.given("approval_session_key");
        let mut token = None;
        if is_true(&key) && !self.given("approval_notify_callback").is_null() {
            let set = Live::name(call, "approval.context:set_current_session_key");
            token = Some(set.part_of("", [&key]).await?);
            let register = "approval.gate:register_gateway_notify";
            let callback = Object::argument("approval_notify_callback");
            ask::<Value>(call, register, json!([key, callback])).await?;
        }
        let show = Live::name(call, "agent.notification_presentation:notification_turn");
        let how = json!({"muted": self.is_muted, "session_id": self.chat});
        let work = agent.make_named("run_conversation", (), named);
        let result = show.within_named("", [agent], how, work).await;
        if let Some(token) = token {
            without_questions(call, &key).await?;
            let reset = "approval.context:reset_current_session_key";
            unless_cancelled(ask(call, reset, json!([token])).await)?;
        }
        result
    }

    async fn failed(&self, error: HermesError) -> Result<Value, HermesError> {
        let Self { call, chat, .. } = self;
        if is_a(call, &error, Object::name(NO_LOGIN)).await {
            let why = text_of(call, &error).await;
            tracing::warn!("Provider resolution failed for session={chat}: {why}");
            let text = later(&error, "user_text", json!([]), json!({}));
            let mut result =
                json!({"final_response": text, "messages": [], "api_calls": 0, "tools": []});
            if self.is_muted {
                result[MUTED] = true.into();
            }
            let usage = json!({"input_tokens": 0, "output_tokens": 0, "total_tokens": 0});
            return Ok(json!(Tuple {
                items: (result, usage)
            }));
        }
        if self.is_muted && !error.is_cancel() {
            return Err(error.with(MUTED, true));
        }
        Err(error)
    }

    /// The turn is over, so a client that goes away later cannot end the work that it left behind.
    async fn end(&self, agent: Option<&Live<'a>>) -> Result<(), HermesError> {
        let Self { call, own, .. } = self;
        let run = self.given("active_run_id");
        if is_true(&run) {
            own.call::<Value>("_active_run_agents.pop", json!([run, null]))
                .await?;
        }
        let Some(agent) = agent else {
            return Ok(());
        };
        let clear = "gateway.platforms.api_server:_clear_turn_process_ownership";
        ask::<Value>(call, clear, json!([agent])).await?;
        let id = Made::by("builtins:id", [agent], json!({}));
        own.call::<Value>("_shutdown_interruptible_agents.pop", json!([id, null]))
            .await?;
        own.call::<Value>("_memory_sessions.checkin", [agent])
            .await?;
        if is_true(&self.given("bind_declared_conversation")) {
            let now: Option<Value> = agent.known_field("session_id").await?;
            let chat = now
                .filter(is_true)
                .unwrap_or_else(|| self.given("session_id"));
            let args = json!([chat, Object::argument("gateway_session_key")]);
            own.call::<Value>("_bind_declared_conversation", args)
                .await?;
        }
        Ok(())
    }
}

/// The turn counts itself from now on, so the place that its request had is free.
async fn activate(call: &Call) -> Result<Value, HermesError> {
    let place = "gateway.platforms.api_server:_api_agent_request_reservation";
    let place = Live::name(call, place).make("get", ()).await?;
    let Some(place) = place else {
        return Ok(Value::Null);
    };
    let known: Value = place.field("").await?;
    if is_true(&known) {
        let release = "gateway.platforms.api_server:_release_pending_api_work";
        ask::<Value>(call, release, json!([Object::argument("self"), place])).await?;
    }
    Ok(Value::Null)
}

async fn release(adapter: &Live<'_>, place: &Live<'_>) -> Result<Value, HermesError> {
    let is_active: Value = place.call("__getitem__", ["active"]).await?;
    if is_true(&is_active) {
        place
            .call::<Value>("__setitem__", json!(["active", false]))
            .await?;
        let count: i64 = adapter.field("_pending_agent_requests").await?;
        adapter
            .set("_pending_agent_requests", (count - 1).max(0))
            .await?;
    }
    Ok(Value::Null)
}

/// Tells the tools of the thread which chat they work for. Nothing can be sent to the client later, and work in the
/// background can put its result into the chat only when the route says so.
async fn bind(call: &Call) -> Result<Value, HermesError> {
    let parts = [
        "chat_id",
        "session_key",
        "session_id",
        "profile",
        "session_history_delivery",
    ];
    let mut named =
        fields(json!({"platform": "api_server", "async_delivery": false, "cron_session": ""}));
    named.extend(parts.map(|name| (name.to_owned(), json!(Object::argument(name)))));
    let set = Live::name(call, "gateway.session_context:set_session_vars");
    let tokens = set.make_named("", (), named.into()).await?;
    Ok(json!(tokens))
}

const EPOCHS: &str = "gateway.platforms.api_server:_TURN_PROCESS_EPOCHS";
const LOCK: &str = "gateway.platforms.api_server:_TURN_PROCESS_EPOCH_LOCK";

/// Notes which processes run before the turn, and that the turn is the newest one of its chat.
async fn own_processes(call: &Call) -> Result<Value, HermesError> {
    let agent = Live::argument(call, "agent");
    let work = Object::argument("task_id");
    let next = async {
        let count = Object::name("gateway.platforms.api_server:_TURN_PROCESS_EPOCH_COUNTER");
        let epoch: i64 = ask(call, "builtins:next", json!([count])).await?;
        let keep = Live::name(call, EPOCHS);
        keep.call::<Value>("__setitem__", json!([work, epoch]))
            .await?;
        Ok(epoch)
    };
    let epoch = Live::name(call, LOCK).hold("", next).await?;
    agent.set("_gateway_turn_process_task_id", &work).await?;
    let processes = "terminal_backends.process_registry:process_registry";
    let processes = Live::name(call, processes)
        .make("snapshot_running_ids", [&work])
        .await?;
    agent
        .set("_gateway_turn_process_baseline", processes)
        .await?;
    agent.set("_gateway_turn_process_epoch", epoch).await?;
    Ok(Value::Null)
}

/// The turn is over. A process that it left behind may go on.
async fn leave_processes(call: &Call) -> Result<Value, HermesError> {
    let agent = Live::argument(call, "agent");
    let get = async |name: &str| {
        let value = agent.known_field::<Value>(name).await?;
        Ok::<_, HermesError>(value.unwrap_or_default())
    };
    let work = get("_gateway_turn_process_task_id").await?;
    let epoch = get("_gateway_turn_process_epoch").await?;
    if is_true(&work) && !epoch.is_null() {
        let forget = async {
            let epochs = Live::name(call, EPOCHS);
            let newest: Value = epochs.call("get", [&work]).await?;
            // A newer turn of the chat has the place otherwise.
            if newest == epoch {
                epochs.call::<Value>("pop", [&work]).await?;
            }
            Ok(())
        };
        Live::name(call, LOCK).hold("", forget).await?;
    }
    agent.set("_gateway_turn_process_task_id", "").await?;
    let nothing = Made::by("builtins:frozenset", json!([]), json!({}));
    agent.set("_gateway_turn_process_baseline", nothing).await?;
    agent
        .set("_gateway_turn_process_epoch", Value::Null)
        .await?;
    Ok(Value::Null)
}

/// The agent of a chat with a locked model used another one.
fn wrong_model(
    [provider, model]: [&Value; 2],
    [real_provider, real_model]: [&Value; 2],
) -> HermesError {
    let show = |value: &Value, or: &str| {
        let value = value.as_str().filter(|value| !value.is_empty());
        value.unwrap_or(or).to_owned()
    };
    let (any, nothing) = ("<unspecified>", "<unknown>");
    let text = format!(
        "confirmed model lock runtime mismatch: expected provider={} model={}; actual provider={} model={}",
        show(provider, any),
        show(model, any),
        show(real_provider, nothing),
        show(real_model, nothing),
    );
    HermesError::new("builtins:RuntimeError", text)
}

/// The model that really answered, next to the one that the client wanted. A chat with a locked model accepts no other
/// one.
async fn runtime(call: &Call) -> Result<Value, Halt> {
    let own = Live::argument(call, "self");
    let agent = Live::argument(call, "agent");
    let given = |name| call.get::<Value>(name).unwrap_or_default();
    let get = async |name: &str| {
        let value = agent.known_field::<Value>(name).await?;
        Ok::<_, HermesError>(value.unwrap_or_default())
    };
    let mut known = given("resolved_runtime");
    if !is_true(&known) {
        known = get("_hermes_api_runtime").await?;
    }
    let mut known = match known {
        Value::Object(known) => known,
        known if !is_true(&known) => Map::new(),
        _ => return Err(Halt::ForPython),
    };
    let clean = |value: &Value, most: Option<u32>| {
        let named = most.map_or_else(|| json!({}), |most| json!({"max_len": most}));
        later(&own, "_clean_runtime_id", json!([value]), named)
    };
    let of_agent = |value: Value| {
        if value.is_string() {
            value
        } else {
            Value::Null
        }
    };
    let (provider, model) = (
        of_agent(get("provider").await?),
        of_agent(get("model").await?),
    );
    let route = given("route");
    let wish = given("requested_runtime");
    let source = given("route_source");
    let asked = |name: &str| {
        let first = route.get(name).filter(|value| is_true(value));
        first
            .or_else(|| wish.get(name))
            .cloned()
            .unwrap_or_default()
    };
    let resolved = known.get("provider").cloned().unwrap_or_default();
    let (asked_provider, asked_model) = (asked("provider"), asked("model"));
    let calls = [
        clean(&provider, Some(80)),
        clean(&model, None),
        clean(&resolved, Some(80)),
        clean(&asked_provider, Some(80)),
        clean(&asked_model, None),
    ];
    let [provider, model, resolved, asked_provider, asked_model] = all_of(call, calls).await?;
    for (name, value) in [("provider", &provider), ("model", &model)] {
        if is_true(value) {
            known.insert(name.to_owned(), value.clone());
        } else {
            known.entry(name).or_insert_with(|| "".into());
        }
    }
    let is_locked = is_true(&given("confirmed_runtime_lock"));
    if is_locked {
        // The provider can have another name in the list of providers, and the agent has that one.
        let expected = if is_true(&resolved) {
            &resolved
        } else {
            &asked_provider
        };
        let is_other = |expected: &Value, real: &Value| is_true(expected) && expected != real;
        if is_other(expected, &provider) || is_other(&asked_model, &model) {
            let shown = if is_true(&asked_provider) {
                &asked_provider
            } else {
                expected
            };
            return Err(wrong_model([shown, &asked_model], [&provider, &model]).into());
        }
    }
    if is_true(&wish) {
        let ids: Tuple<(Value, Value)> = own.call("_requested_ids", [&wish]).await?;
        let (model, provider) = ids.items;
        let asked = json!({"provider": provider, "model": model});
        known.insert("requested".to_owned(), asked);
    }
    let global = || Value::from("global");
    let source = Some(source).filter(is_true);
    let old = known.get("route_source").filter(|source| is_true(source));
    let shown = source
        .clone()
        .or_else(|| old.cloned())
        .unwrap_or_else(global);
    known.insert("route_source".to_owned(), shown);
    let named = json!({
        "runtime": known, "requested_runtime": Some(wish).filter(is_true),
        "route_source": source.unwrap_or_else(global), "model_lock": if is_locked { "confirmed" } else { "" },
    });
    let clean = own.call_named::<Value>("_sanitize_runtime_metadata", (), named);
    Ok(clean.await?)
}

/// Adds the tokens and the newest id of the chat to the result of the agent.
async fn result(call: &Call) -> Result<Value, Halt> {
    let own = Live::argument(call, "self");
    let agent = Live::argument(call, "agent");
    let result = Live::argument(call, "result");
    let given = |name| call.get::<Value>(name).unwrap_or_default();
    let get = |name: &str, or: Value| {
        let args = json!([agent, name, or]);
        json!(Made::by("builtins:getattr", args, json!({})))
    };
    let old = given("session_id");
    let [input, output, all, new, is_shorter] = all_of(
        call,
        [
            get(TOKENS[0].1, 0.into()),
            get(TOKENS[1].1, 0.into()),
            get(TOKENS[2].1, 0.into()),
            get("session_id", old.clone()),
            get("_last_compaction_in_place", false.into()),
        ],
    )
    .await?;
    let count = |count: Value| if is_true(&count) { count } else { 0.into() };
    let mut usage = json!({
        TOKENS[0].0: count(input), TOKENS[1].0: count(output), TOKENS[2].0: count(all),
    });
    let mut more = Map::new();
    if new.as_str().is_some_and(|new| !new.is_empty()) {
        more.insert("session_id".to_owned(), new.clone());
    }
    // After Hermes made a chat shorter, the next request must not add the old messages again.
    let is_new = new.is_string() && old.is_string() && new != old;
    if is_true(&is_shorter) || is_new {
        more.insert("_compressed".to_owned(), true.into());
    }
    for (name, value) in more {
        result
            .call::<Value>("__setitem__", json!([name, value]))
            .await?;
    }
    let [route, wish, source] = ["route", "requested_runtime", "route_source"].map(given);
    let is_locked = is_true(&given("confirmed_runtime_lock"));
    let is_chosen = is_true(&source) && source != "global";
    if is_true(&wish) || is_true(&route) || is_locked || is_chosen {
        let named = json!({
            "route": route, "requested_runtime": wish, "route_source": source,
            "confirmed_runtime_lock": is_locked,
        });
        let runtime: Value = own
            .call_named("_turn_runtime_metadata", [&agent], named)
            .await?;
        if result.is_one_of(&["builtins:dict"]).await? {
            result
                .call::<Value>("__setitem__", json!(["runtime", runtime]))
                .await?;
        }
        usage["runtime"] = runtime;
    }
    Ok(json!(Tuple {
        items: (result, usage)
    }))
}

/// The newest part of the chat that the client gave this name.
async fn named_chat(call: &Call) -> Result<Value, Halt> {
    let key: Option<String> = or_python(call.get("gateway_session_key"))?;
    let key = key.as_deref().map_or("", strip);
    if key.is_empty() {
        return Ok(Value::Null);
    }
    let own = Live::argument(call, "self");
    let Some(base) = own.make("_ensure_store", ()).await? else {
        return Ok(Value::Null);
    };
    if own
        .child("gateway_runner.session_authority")
        .await?
        .is_some()
    {
        let find = Live::name(call, "gateway.session_api:declared_api_session");
        let store = own.make("_store_beside", [&base]).await?;
        let found = find.call_named("", json!([base, key]), json!({"persistence": store}));
        return Ok(found.await?);
    }
    let Some(store) = own.make("_store_beside", [&base]).await? else {
        return Ok(Value::Null);
    };
    let find = async {
        let named = json!({"source": part_of(&own, "_SESSION_SOURCE"), "session_key": key});
        let found = store
            .make_named("routing.latest_session_for_peer", (), named)
            .await?;
        match found {
            Some(found) => found.known_field::<Value>("session.session_id").await,
            None => Ok(None),
        }
    };
    let id = match find.await {
        Err(error) if !error.is_cancel() => {
            log_problem(&own, "declared-conversation lookup failed", &error).await?;
            None
        }
        id => id?,
    };
    let Some(id) = id.filter(is_true) else {
        return Ok(Value::Null);
    };
    Ok(ask(call, "builtins:str", json!([id])).await?)
}

async fn log_problem(own: &Live<'_>, what: &str, error: &HermesError) -> Result<(), HermesError> {
    let name: Value = own.field("name").await?;
    let kind = error.class_name();
    tracing::debug!("[{}] {what}: {kind}", name.as_str().unwrap_or_default());
    Ok(())
}

/// Saves the name that the client gave its chat, also at the older parts of the chat. A chat with another name keeps it.
async fn name_chat(call: &Call) -> Result<Value, Halt> {
    let own = Live::argument(call, "self");
    let key: Option<String> = or_python(call.get("gateway_session_key"))?;
    let key = key.as_deref().map_or("", strip);
    let id: Value = call.get("session_id").unwrap_or_default();
    let id = if is_true(&id) {
        ask::<String>(call, "builtins:str", json!([id])).await?
    } else {
        String::new()
    };
    let id = strip(&id);
    if key.is_empty() || id.is_empty() {
        return Ok(Value::Null);
    }
    let base = own.make("_ensure_store", ()).await?;
    let Some(store) = own.make("_store_beside", [base]).await? else {
        return Ok(Value::Null);
    };
    let save = async {
        let old = match store.make("sessions.get", [id]).await? {
            Some(old) => old.field::<Value>("session_key").await?,
            None => Value::Null,
        };
        if old
            .as_str()
            .is_some_and(|old| !strip(old).is_empty() && strip(old) != key)
        {
            let name: Value = own.field("name").await?;
            let name = name.as_str().unwrap_or_default();
            let why = "from a different declared conversation";
            tracing::debug!("[{name}] refusing to rebind session {id} {why}");
            return Ok::<_, HermesError>(());
        }
        let named = json!({
            "source": part_of(&own, "_SESSION_SOURCE"), "session_key": key, "include_compression_ancestors": true,
        });
        let save = "routing.record_session_peer";
        store.call_named::<Value>(save, [id], named).await?;
        Ok(())
    };
    match save.await {
        Err(error) if !error.is_cancel() => {
            log_problem(&own, "declared-conversation bind failed", &error).await?;
        }
        done => done?,
    }
    Ok(Value::Null)
}

/// Keeps a task until it ends. A test can give something else than a task.
async fn track(call: &Call) -> Result<Value, HermesError> {
    let task = Object::argument("task");
    let all = Live::argument(call, "self");
    let is_loose = is_true(&call.get("tolerate_missing").unwrap_or_default());
    let is_ignored = |error: &HermesError| {
        let kind = error.class_name();
        kind == "TypeError" || is_loose && kind == "AttributeError"
    };
    let end = json!([part_of(&all, "_background_tasks.discard")]);
    match all.call::<Value>("_background_tasks.add", [&task]).await {
        Err(error) if !is_ignored(&error) => return Err(error),
        Err(_) if is_loose => return Ok(Value::Null),
        _ => {}
    }
    match tell::<Value>(call, "task", "add_done_callback", end).await {
        Err(error) if is_loose && is_ignored(&error) => {}
        Err(error) if error.class_name() == "AttributeError" => {}
        done => drop(done?),
    }
    Ok(Value::Null)
}
