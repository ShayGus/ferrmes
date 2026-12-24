//! What the client of the HTTP interface sees while the agent works on its request: the text, the tools, the questions
//! and the state. The events go to the request, and only as long as its turn has the chat. It is a part of
//! `gateway/session_api_turn.py` of Hermes.

use serde_json::{Value, json};

use crate::{
    access::ask::{Done, except, is_a, must, things},
    busy::made,
    python::{is_true, str_of},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, Tuple},
    },
    turn::tools::{
        REFUSAL, all_of, each_of, give, given, inside, made_with, new, or_nothing, run_in, set_all,
        start_as, tell,
    },
};

macro_rules! turns {
    ($name:literal) => {
        concat!("gateway.session_api_turn:", $name)
    };
}

const QUESTION: &str = turns!("observe_api_controls.<locals>.observer");
const STATUS: &str = turns!("wire_api_observers.<locals>.status_callback");
const COMMENT: &str = turns!("wire_api_observers.<locals>.interim_assistant_callback");
const TOOL: &str = turns!("wire_api_observers.<locals>.tool_progress_callback");
const THOUGHT: &str = turns!("wire_api_observers.<locals>.reasoning_callback");
const NOTIFY: &str = turns!("_notify_observers");
const ITEM: &str = "operator:getitem";
/// Only the turn that has the chat now may give an event. A late one from an old turn does nothing.
const WHILE_RUNNING: &str = "with_running_generation";
const POLICY: &str = "gateway.hosted_room_execution_policy:";

pub(in crate::profiles) const RULES: &[Rule] = &[
    flow!(turns!("AdmissionQueued.__init__"), |call| async {
        let this = Live::argument(call, "self");
        start_as(&this, REFUSAL, vec!["admission_queued".into()]).await?;
        let args = Tuple {
            items: [inside(&this, "MESSAGE")],
        };
        this.set("args", args).await
    }),
    flow!(turns!("api_policy_scope"), |call| in_room(call)),
    flow!(turns!("observe_api_controls"), |call| questions(call)).keeps(&["admitted"]),
    inner!(QUESTION, |call| async {
        let params = Live::argument(call, "frame")
            .part_of("__getitem__", ["params"])
            .await?;
        let read = made(
            "builtins:map",
            &(inside(&params, "get"), ["admission_id", "type"]),
        );
        let [id, kind]: [Value; 2] = params.function("builtins:list", [read]).await?;
        let is_question = matches!(
            kind.as_str(),
            Some("approval.request" | "approval.settled" | "clarify.request" | "clarify.settled")
        );
        if !is_question || id != params.given("admission_id").field::<Value>("").await? {
            return Ok(());
        }
        let content = match params.make("get", ["payload"]).await? {
            Some(content) if content.is_true().await? => content,
            _ => new(&params, "builtins:dict").await?,
        };
        if str_of(&kind).ends_with(".request") {
            let id: Value = content.call("get", ["prompt_id"]).await?;
            if is_true(&id) {
                tell(&content.given("seen"), "add", [id]).await?;
            }
        }
        show(&content.given("sink"), &kind, &content).await
    })
    .keeps(&["frame", "seen", "sink", "admission_id"]),
    flow!(turns!("_api_observers"), |call| async {
        let owner = Live::argument(call, "authority");
        let chat = owner.part_of("sessions.__getitem__", [given("session_id")]);
        let mut id = Value::Null;
        if let Some(work) = chat.await?.child("event_stream.execution").await?
            && work.is_true().await?
        {
            id = work.call("get", ["admission_id"]).await?;
        }
        let nothing = json!(Tuple { items: [0; 0] });
        Ok::<_, HermesError>(match owner.child("api_observers").await? {
            Some(all) => made(
                "builtins:tuple",
                &[run_in(&all, "get", vec![id, nothing])],
            ),
            None => nothing,
        })
    }),
    flow!(NOTIFY, |call, key: String| notify(call, key)).keeps(&["authority", "args", "kwargs"]),
    flow!(
        turns!("wire_api_observers"),
        |call, want_interim: Value| wire(call, want_interim)
    )
    .keeps(&["agent"]),
    inner!(THOUGHT, |call| async {
        let near = Live::argument(call, "owner");
        publish(&near, "reasoning_callback", vec![given("text")], json!({})).await
    })
    .keeps(&["owner", "text"]),
    inner!(STATUS, |call| async {
        let near = Live::argument(call, "owner");
        let args = vec![given("kind"), json!(Live::optional(call, "message"))];
        publish(&near, "status_callback", args.clone(), json!({})).await?;
        match Live::optional(call, "next") {
            Some(next) => next.make("", args).await.map(drop),
            None => Ok(()),
        }
    })
    .keeps(&["owner", "next"]),
    inner!(COMMENT, |call| async {
        let near = Live::argument(call, "owner");
        let is_shown: Value = call.get("already_streamed").unwrap_or(false.into());
        let named = json!({"already_streamed": is_shown});
        let key = "interim_assistant_callback";
        publish(&near, key, vec![given("text")], named.clone()).await?;
        match Live::optional(call, "next") {
            Some(next) => next.make_named("", [given("text")], named).await.map(drop),
            None => Ok(()),
        }
    })
    .keeps(&["owner", "next"]),
    inner!(TOOL, |call| async {
        let near = Live::argument(call, "owner");
        let args = each_of(&near.given("args")).await?;
        let named: Value = all_of(call, "kwargs").await?.into();
        let kind: Value = near.function(ITEM, (given("args"), 0)).await?;
        if kind == "tool.started" || kind == "tool.completed" {
            let mut all = each_of(&near).await?;
            all.extend(args.clone());
            let tell = near.other(turns!("publish_api_tool_progress"));
            tell.make_named("", all, named.clone()).await?;
        }
        match Live::optional(call, "next") {
            Some(next) => next.make_named("", args, named).await,
            None => Ok(None),
        }
    })
    .keeps(&["owner", "next", "args", "kwargs"]),
    flow!(
        turns!("publish_api_event"),
        |call, event_type: Value| async {
            // An empty part, which ends a piece of the text, is only for the other viewers.
            let payload = Live::argument(call, "payload");
            if event_type != "message.delta" {
                return Ok(json!(false));
            }
            let Some(text) = payload.make("__getitem__", ["text"]).await? else {
                return Ok(json!(false));
            };
            let key = "stream_delta_callback".into();
            let args = [given("authority"), given("session_id"), key, json!(text)];
            payload.function(NOTIFY, args).await
        }
    )
    .keeps(&["authority", "payload"]),
    flow!(turns!("publish_api_tool_progress"), |call| async {
        let owner = Live::argument(call, "authority");
        let args = each_of(&owner.given("args")).await?;
        let named = all_of(call, "kwargs").await?.into();
        let owner = (owner, given("session_id"), given("generation"));
        while_running(owner, "tool_progress_callback", args, named)
            .await
            .map(drop)
    })
    .keeps(&["authority", "args", "kwargs"]),
    flow!(
        turns!("publish_api_tool_event"),
        |call, event_type: Value| async {
            let owner = Live::argument(call, "authority");
            let input = match Live::optional(call, "args") {
                Some(input) if input.is_true().await? => json!(input),
                _ => json!({}),
            };
            let mut args = vec![given("call_id"), given("tool_name"), input];
            let key = match event_type.as_str() {
                Some("tool.start") => "tool_start_callback",
                Some("tool.complete") => {
                    args.push(given("result"));
                    "tool_complete_callback"
                }
                _ => "",
            };
            let owner = (owner, given("session_id"), given("generation"));
            while_running(owner, key, args, json!({})).await.map(drop)
        }
    )
    .keeps(&["authority", "args", "result"]),
    flow!(turns!("prepare_api_runtime"), |call| model(call)).keeps(&["runtime_kwargs"]),
];

/// The request that the agent works on now.
async fn current(call: &Call) -> Done<Option<Live<'_>>> {
    let current = Live::name(call, turns!("api_execution"));
    current.make("get", ()).await
}

/// The rights of an agent in a room, for as long as the caller works.
async fn in_room(call: &Call) -> Done<()> {
    let policy = match current(call).await? {
        Some(current) => {
            let settings = current.part_of("__getitem__", ["settings"]).await?;
            settings.make("get", ["room_execution_policy"]).await?
        }
        None => None,
    };
    let Some(policy) = policy else {
        return give(call).await;
    };
    let function = |name: &str| policy.other(&format!("{POLICY}{name}"));
    let policy = function("RoomExecutionPolicy.from_mapping")
        .part_of("", [&policy])
        .await?;
    let token = function("bind_room_execution_policy")
        .part_of("", [policy])
        .await?;
    let done = give(call).await;
    tell(&function("reset_room_execution_policy"), "", [token]).await?;
    done
}

/// Gives the questions of the turn to the client, for as long as the caller works.
async fn questions(call: &Call) -> Done<()> {
    let admitted = Live::argument(call, "admitted");
    let owner = admitted.part_of("__getitem__", [0]).await?;
    let chat = admitted.part_of("__getitem__", [1]).await?;
    let row = admitted.part_of("__getitem__", [2]).await?;
    let id = inside(&chat, "session_id");
    // The chat can be closed between its bind and the commit of this request.
    let open = "gateway.session_retirement:restore_retired";
    owner.made_by(open, (&owner, &id)).await?;
    let Some(live) = owner.make("sessions.get", [&id]).await? else {
        // The chat is gone, so only a request that is finished can come here. It has no questions any more.
        return give(call).await;
    };
    let events = live.part("event_stream").await?;
    let seen = new(&owner, "builtins:set").await?;
    let request = made(ITEM, &(&row, "admission_id"));
    let known = json!({"sink": given("sink"), "seen": seen, "admission_id": request});
    let observer = must(owner.callback(QUESTION, known, &["frame"]).await?)?;
    observer.set("_api_admission_id", &request).await?;
    let forget = async || {
        events
            .hold("lock", tell(&events, "observers.discard", [&observer]))
            .await
    };
    // The questions that are open already come from the list. A new one can come at the same time, so the look at the
    // list and the first event have the same lock.
    events
        .hold("lock", tell(&events, "observers.add", [&observer]))
        .await?;
    let work = async {
        open_questions(&owner, &live, &row, &id, &seen).await?;
        give(call).await
    };
    let done = work.await;
    forget().await?;
    done
}

/// Shows the questions that wait already for an answer.
async fn open_questions(
    owner: &Live<'_>,
    live: &Live<'_>,
    row: &Live<'_>,
    id: &Value,
    seen: &Live<'_>,
) -> Done<()> {
    let store = owner
        .other(turns!("authority_persistence"))
        .part_of("", [owner])
        .await?;
    let named = json!({"admission_id": made(ITEM, &(row, "admission_id"))});
    let saved = store.make_named("admissions.get", (), named).await?;
    let read = owner.made_by(turns!("admission_row"), [saved]).await?;
    let now = match read {
        Some(now) if now.is_true().await? => now,
        _ => row.clone(),
    };
    if now.call::<Value>("__getitem__", ["status"]).await? != "started" {
        return Ok(());
    }
    let events = live.part("event_stream").await?;
    let show_all = async {
        let all = run_in(
            live,
            "controls.snapshot",
            vec![id.clone(), made(ITEM, &(now, "generation"))],
        );
        for question in things(live, all).await? {
            let id: Value = question.call("get", ["prompt_id"]).await?;
            if is_true(&id) {
                if seen.call("__contains__", [&id]).await? {
                    continue;
                }
                tell(seen, "add", [&id]).await?;
            }
            let kind: Value = question.call("__getitem__", ["kind"]).await?;
            let kind = format!("{}.request", str_of(&kind));
            show(&owner.given("sink"), &kind.into(), &question).await?;
        }
        Ok(())
    };
    events.hold("lock", show_all).await
}

async fn show(sink: &Live<'_>, kind: &Value, content: &Live<'_>) -> Done<()> {
    sink.make("", (kind, content)).await.map(drop)
}

/// Gives an event to each client that waits for this request. One that went away does not stop the turn, and the others
/// still get the event. The result says whether one of them took it.
async fn notify(call: &Call, key: String) -> Done<bool> {
    let owner = Live::argument(call, "authority");
    let all = made(turns!("_api_observers"), &(&owner, given("session_id")));
    let all = things(&owner, all).await?;
    if all.is_empty() {
        return Ok(false);
    }
    let args = each_of(&owner.given("args")).await?;
    let named: Value = all_of(call, "kwargs").await?.into();
    let mut is_taken = false;
    for observer in all {
        let Some(tell) = observer.make("get", [&key]).await? else {
            continue;
        };
        match except(tell.make_named("", &args, named.clone()).await)? {
            Ok(_) => is_taken = true,
            Err(error) => {
                let chat = or_nothing(&call.get("session_id").unwrap_or_default());
                tracing::warn!("API observer {key} failed for {chat}: {}", error.text());
            }
        }
    }
    Ok(is_taken)
}

/// Gives an event to the clients, if the turn still has the chat. `None` means that another turn has it.
async fn while_running(
    (owner, chat, generation): (Live<'_>, Value, Value),
    key: &str,
    args: Vec<Value>,
    named: Value,
) -> Done<Option<Value>> {
    let work = if key.is_empty() {
        made("functools:partial", &["builtins:bool"].map(Object::name))
    } else {
        let mut all = vec![
            json!(Object::name(NOTIFY)),
            json!(owner),
            chat.clone(),
            key.into(),
        ];
        all.extend(args);
        made_with("functools:partial", &all, named)
    };
    match owner.call(WHILE_RUNNING, (chat, generation, work)).await {
        Err(error) if is_a(&owner, &error, &[REFUSAL]).await? => Ok(None),
        done => done.map(Some),
    }
}

/// The same with the three values of `wire_api_observers` in one tuple.
async fn publish(owner: &Live<'_>, key: &str, args: Vec<Value>, named: Value) -> Done<Value> {
    let part = |place: usize| made(ITEM, &(owner, place));
    let running = (owner.part_of("__getitem__", [0]).await?, part(1), part(2));
    let done = while_running(running, key, args, named).await?;
    Ok(done.unwrap_or(false.into()))
}

/// Gives the clients what the agent tells about its work. The turn still gets the same after them.
async fn wire(call: &Call, want_interim: Value) -> Done<()> {
    let agent = Live::argument(call, "agent");
    let next = |name: &str| json!({"owner": given("owner"), "next": inside(&agent, name)});
    let status = agent.callback(STATUS, next("status_callback"), &["kind", "message"]);
    let (status, comment) = (status.await?, "interim_assistant_callback");
    let text = agent.callback(COMMENT, next(comment), &["text", "already_streamed"]);
    let text = text.await?;
    let tool = agent.callback(TOOL, next("tool_progress_callback"), &["*args", "**kwargs"]);
    let tool = tool.await?;
    let thought = json!({"owner": given("owner")});
    let thought = agent.callback(THOUGHT, thought, &["text"]).await?;
    let mut rows = vec![
        ("reasoning_callback", json!(thought)),
        ("status_callback", json!(status)),
        ("tool_progress_callback", json!(tool)),
    ];
    if is_true(&want_interim) {
        rows.push((comment, json!(text)));
    }
    set_all(&agent, &rows).await
}

/// The model for the turn of a request that names one. The keys of the runtime stay in Python.
async fn model(call: &Call) -> Done<Value> {
    let runtime = Live::argument(call, "runtime_kwargs");
    let pair = |model: Value| {
        json!(Tuple {
            items: (model, given("runtime_kwargs"))
        })
    };
    let Some(current) = current(call).await? else {
        return Ok(pair(given("model")));
    };
    let options = current.part_of("__getitem__", ["settings"]).await?;
    let adapter = current.part_of("__getitem__", ["adapter"]).await?;
    let option = |name: &str| run_in(&options, "get", vec![name.into()]);
    let mut route = option("route");
    let named = run_in(&adapter, "_model_routes.get", vec![option("requested_model")]);
    let configured = adapter.made_by("copy:copy", [named.clone()]).await?;
    if let Some(configured) = configured
        && configured.is_true().await?
    {
        // The saved route has no key. When the settings still have the same route, it comes with its key.
        configured
            .make("pop", ("api_key", Value::Null))
            .await
            .map(drop)?;
        if adapter
            .function("operator:eq", (&configured, &route))
            .await?
        {
            route = named;
        }
    }
    let is_fixed: bool = adapter
        .function("builtins:bool", [option("confirmed_runtime_lock")])
        .await?;
    let wanted = json!({
        "requested_model": option("requested_model"), "requested_provider": option("requested_provider"),
        "route": route, "session_model": option("session_model"), "confirmed_runtime_lock": is_fixed,
        "gateway_session_key": null, "session_id": null,
    });
    let args = (&runtime, given("model"));
    let chosen = adapter.part_of_named("_select_agent_runtime", args, wanted);
    let chosen = chosen.await?;
    if is_fixed {
        // Settings can have another name for the provider. The check after the turn needs the name that the runtime has.
        let provider: Value = runtime.call("get", ["provider"]).await?;
        let provider = json!({"provider": or_nothing(&provider)});
        current.put("", "resolved_runtime", provider).await?;
    }
    Ok(pair(made(ITEM, &(chosen, 0))))
}
