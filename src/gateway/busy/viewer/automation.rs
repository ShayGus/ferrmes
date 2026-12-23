//! `/goal`, `/loop` and `/heartbeat` of a terminal. The gateway runs each step, because only the gateway writes to the
//! database and only the gateway talks to a model.

use serde_json::{Map, Value, json};

use crate::gateway::{
    busy::Step,
    commands::step::{is_a, refusal},
    delivery::objects::shown,
    python::is_true,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{HermesPath, Plain, Tuple},
    },
};

const RUN: &str = "gateway.session_viewer_automation:automation.<locals>.run";

const GOAL: [&str; 21] = [
    "state",
    "set",
    "pause",
    "resume",
    "clear",
    "mark_done",
    "add_subgoal",
    "remove_subgoal",
    "clear_subgoals",
    "add_gate",
    "remove_gate",
    "clear_gates",
    "wait_on",
    "wait_on_session",
    "wait_for_seconds",
    "stop_waiting",
    "is_waiting",
    "evaluate_after_turn",
    "start_blocker_verify",
    "abandon_blocker_verify",
    "command",
];
const LOOP: [&str; 9] = [
    "state",
    "set",
    "pause",
    "resume",
    "clear",
    "fire_tick",
    "abandon_tick",
    "complete_tick",
    "goal_blocks_tick",
];
const HEARTBEAT: [&str; 7] = [
    "state",
    "set",
    "pause",
    "resume",
    "clear",
    "due_prompt",
    "abandon_fire",
];
/// Steps that only read. They can still end a wait, and then they write.
const READS: [&str; 3] = ["state", "is_waiting", "goal_blocks_tick"];
/// Steps after which the terminal itself watches the time of the heartbeat.
const WATCHED: [&str; 3] = ["set", "resume", "due_prompt"];
const FIELDS: [&str; 6] = ["session_id", "profile", "kind", "call", "args", "kwargs"];
const ERRORS: [&str; 3] = [
    "builtins:RuntimeError",
    "builtins:ValueError",
    "builtins:IndexError",
];

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_viewer_automation:viewer_driven",
        |call, session_id: Value, registry: String| async {
            let Some(owner) = Live::optional(call, "authority") else {
                return Ok(false);
            };
            let Some(table) = owner.child(&registry).await? else {
                return Ok(false);
            };
            match table.make("get", [&session_id]).await? {
                Some(connection) => connection.says("subscriptions.get", [session_id]).await,
                None => Ok(false),
            }
        }
    ),
    flow!(
        "gateway.session_viewer_automation:_max_turns",
        |call| async {
            let gateway = Live::argument(call, "runner");
            match gateway.child("_goal_max_turns_from_config").await? {
                Some(configured) => configured.call::<Value>("", ()).await,
                None => {
                    gateway
                        .other("hermes_cli.goals:DEFAULT_MAX_TURNS")
                        .field("")
                        .await
                }
            }
        }
    ),
    flow!(
        "gateway.session_viewer_automation:_manager",
        |call, kind: String| async {
            let gateway = Live::argument(call, "runner");
            let mut named = json!({"session_id": gateway.given("target")});
            let class = match kind.as_str() {
                "goal" => {
                    let most: Value = own(&gateway, "_max_turns").call("", [&gateway]).await?;
                    named["default_max_turns"] = most;
                    "hermes_cli.goals:GoalManager"
                }
                "loop" => "hermes_cli.loops:LoopManager",
                _ => "hermes_cli.heartbeat:HeartbeatManager",
            };
            gateway.other(class).part_of_named("", (), named).await
        }
    ),
    flow!("gateway.session_viewer_automation:_wire", |call| async {
        wire(Live::optional(call, "value")).await
    })
    .keeps(&["value"]),
    flow!("gateway.session_viewer_automation:_special", |call| async {
        special(call).await
    })
    .keeps(&["args", "kwargs"]),
    flow!("gateway.session_viewer_automation:invoke", |call| async {
        invoke(call).await
    })
    .keeps(&["args", "kwargs"]),
    flow!(
        "gateway.session_viewer_automation:_parse",
        |call, params: Plain| async {
            let Wanted {
                kind,
                step,
                args,
                named,
            } = wanted(&params.0)?;
            Ok(Tuple {
                items: (kind, step, Plain(args), Plain(named)),
            })
        }
    ),
    flow!(
        "gateway.session_viewer_automation:automation",
        |call, params: Plain| async { automation(call, &params.0).await }
    ),
    inner!(RUN, |call, home: HermesPath| async {
        let gateway = Live::argument(call, "runner");
        let given = |name: &str| gateway.given(name);
        let known = (
            &gateway,
            given("kind"),
            given("target"),
            given("call"),
            given("args"),
            given("kwargs"),
        );
        let run = own(&gateway, "invoke");
        let run = run.make("", known);
        let source = given("live").part("source").await?;
        let folder = gateway.other("gateway.session_commands:_session_workspace");
        let work = folder.within("", (&gateway, source), run);
        let scope = gateway.other("gateway.run:_profile_runtime_scope");
        scope.within("", [home], work).await
    })
    .keeps(&["args", "kwargs"]),
];

fn own<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("gateway.session_viewer_automation:{name}"))
}

/// A step that a terminal asks for.
struct Wanted {
    kind: String,
    step: String,
    args: Value,
    named: Value,
}

fn wanted(params: &Value) -> Step<Wanted> {
    let empty = Map::new();
    let params = params.as_object().unwrap_or(&empty);
    let refused = || refusal("invalid_params");
    let text = |name: &str| params.get(name).and_then(Value::as_str).unwrap_or_default();
    let value = |name: &str| params.get(name).filter(|value| is_true(value)).cloned();
    let (kind, step) = (text("kind"), text("call"));
    let steps: &[&str] = match kind {
        "goal" => &GOAL,
        "loop" => &LOOP,
        "heartbeat" => &HEARTBEAT,
        _ => &[],
    };
    let args = value("args").unwrap_or_else(|| json!([]));
    let named = value("kwargs").unwrap_or_else(|| json!({}));
    let is_open = |names: &Map<String, Value>| names.keys().all(|name| !name.starts_with('_'));
    if params.keys().all(|name| FIELDS.contains(&name.as_str()))
        && steps.contains(&step)
        && args.is_array()
        && named.as_object().is_some_and(is_open)
    {
        Ok(Wanted {
            kind: kind.to_owned(),
            step: step.to_owned(),
            args,
            named,
        })
    } else {
        Err(refused())
    }
}

/// The result of a step as JSON. A state and a check have their own form.
fn wire<'b>(
    value: Option<Live<'b>>,
) -> std::pin::Pin<Box<dyn Future<Output = Step<Value>> + Send + 'b>> {
    Box::pin(async move {
        let Some(value) = value else {
            return Ok(Value::Null);
        };
        let plain = ["str", "int", "float", "bool"].map(|name| format!("builtins:{name}"));
        if value
            .is_one_of(&plain.each_ref().map(String::as_str))
            .await?
        {
            return value.field("").await;
        }
        for (method, name) in [("to_json", "__state__"), ("to_dict", "__gate__")] {
            if value.child(method).await?.is_some() {
                return Ok(json!({name: value.call::<Value>(method, ()).await?}));
            }
        }
        let is_class = value.is_one_of(&["builtins:type"]).await?;
        if !is_class && value.function("dataclasses:is_dataclass", [&value]).await? {
            return value.function("dataclasses:asdict", [&value]).await;
        }
        if value.is_one_of(&["builtins:dict"]).await? {
            let mut fields = Map::new();
            for name in value
                .function::<Vec<Value>>("builtins:list", [&value])
                .await?
            {
                let part = value.make("__getitem__", [&name]).await?;
                fields.insert(shown(&name), wire(part).await?);
            }
            return Ok(Value::from(Plain(Value::Object(fields))));
        }
        if value
            .is_one_of(&["builtins:list", "builtins:tuple"])
            .await?
        {
            let mut items = Vec::new();
            for index in 0..value.length().await? {
                items.push(wire(value.item(index).await?).await?);
            }
            return Ok(Value::Array(items));
        }
        value.function("builtins:str", [&value]).await
    })
}

/// A step that needs more than one method of the manager.
async fn special(call: &Call) -> Step<Option<Live<'_>>> {
    let manager = Live::argument(call, "mgr");
    let text = |name: &str| call.get::<String>(name).unwrap_or_default();
    let (kind, step) = (text("kind"), text("call"));
    let (args, named) = (Live::argument(call, "args"), Live::argument(call, "kwargs"));
    match (kind.as_str(), step.as_str()) {
        ("goal", "command") => {
            let first = first_text(&args).await?;
            let last = args.item(1).await?;
            // `NoneType()` is a function that does nothing.
            let allow = manager.other("types:NoneType");
            let more = json!({"authorize_gate": allow, "last_user_message": last});
            let run = manager.other("hermes_cli.goal_command:dispatch_goal_command");
            run.make_named("", (&manager, first), more).await
        }
        ("goal", "evaluate_after_turn") => judge(&manager, &args, &named).await,
        ("goal", "set") => {
            let contract = named.make("get", ["contract"]).await?;
            let Some(contract) = contract else {
                return Ok(Some(own(&manager, "_NOT_SPECIAL")));
            };
            if !contract.is_one_of(&["builtins:dict"]).await? {
                return Ok(Some(own(&manager, "_NOT_SPECIAL")));
            }
            let class = manager.other("hermes_cli.goals:GoalContract.from_dict");
            let contract = class.part_of("", [contract]).await?;
            let named = manager.other("builtins:dict").part_of("", [&named]).await?;
            named.put("", "contract", contract).await?;
            applied(&manager, "set", &args, &named).await
        }
        ("loop", "goal_blocks_tick") => {
            let blocks = "hermes_cli.loops:goal_blocks_loop_tick";
            manager.made_by(blocks, [manager.given("target")]).await
        }
        (_, "state") => Ok(None),
        _ => Ok(Some(own(&manager, "_NOT_SPECIAL"))),
    }
}

/// `str((args or [""])[0] or "")`.
async fn first_text(args: &Live<'_>) -> Step<String> {
    match args.item(0).await? {
        Some(first) if first.is_true().await? => first.function("builtins:str", [&first]).await,
        _ => Ok(String::new()),
    }
}

/// `manager.step(*args, **named)`. The arguments stay in Python.
async fn applied<'a>(
    manager: &Live<'a>,
    step: &str,
    args: &Live<'a>,
    named: &Live<'a>,
) -> Step<Option<Live<'a>>> {
    let method = manager.part(step).await?;
    let partial = manager.other("functools:partial");
    let named: Map<String, Value> = items_of(named).await?;
    let mut all = vec![json!(method)];
    for index in 0..args.length().await? {
        all.push(json!(args.item(index).await?));
    }
    let work = partial.part_of_named("", all, Value::Object(named)).await?;
    work.later("", ()).await
}

/// The items of a dictionary. The values stay in Python.
async fn items_of(of: &Live<'_>) -> Step<Map<String, Value>> {
    let mut found = Map::new();
    for name in of.function::<Vec<String>>("builtins:list", [of]).await? {
        let value = of.make("__getitem__", [&name]).await?;
        found.insert(name, json!(value));
    }
    Ok(found)
}

/// Asks the model if the goal is reached.
async fn judge<'a>(
    manager: &Live<'a>,
    args: &Live<'a>,
    named: &Live<'a>,
) -> Step<Option<Live<'a>>> {
    let get = async |name: &str| named.make("get", [name]).await;
    let is_true = async |value: &Option<Live<'a>>| match value {
        Some(value) => value.is_true().await,
        None => Ok(false),
    };
    let mut reply = get("user_message").await?;
    if !is_true(&reply).await? {
        reply = None;
    }
    // The terminal can still show an older goal, so the time of the message counts here too.
    if manager.says("awaiting_user", ()).await?
        && !manager
            .says("state.accepts_reply_at", [get("submitted_at").await?])
            .await?
    {
        reply = None;
    }
    let reply = reply.map_or_else(|| json!(""), |reply| json!(reply));
    let by_person = match get("user_initiated").await? {
        Some(mark) => mark.field::<Value>("").await? == true,
        None => false,
    };
    let time = get("verify_at").await?;
    let time = if is_true(&time).await? {
        json!(time)
    } else {
        json!(0.0)
    };
    let counts: Value = named.call("get", ("count_reply_misses", true)).await?;
    let more = json!({
        "user_initiated": by_person, "user_message": reply, "verify_at": time,
        "count_reply_misses": self::is_true(&counts),
    });
    let text = first_text(args).await?;
    let work = async {
        let decision = manager
            .make_named("evaluate_after_turn", [text], more)
            .await?;
        if !manager.is_on("superseded").await? {
            return Ok(decision);
        }
        let next = manager.make("continue_after_edit", [&decision]).await?;
        Ok(if is_true(&next).await? {
            next
        } else {
            decision
        })
    };
    let decision = manager.within("unless_replaced", (), work).await?;
    if manager.is_on("superseded").await? {
        manager.call::<Value>("refresh", ()).await?;
        let old = json!({"should_continue": false, "message": "", "verdict": "superseded"});
        return manager.other("builtins:dict").make("", [old]).await;
    }
    Ok(decision)
}

/// Runs one step on the saved state of a chat.
async fn invoke(call: &Call) -> Step<Plain> {
    let gateway = Live::argument(call, "runner");
    let given = |name: &str| gateway.given(name);
    let known = (&gateway, given("kind"), given("target"));
    let manager = own(&gateway, "_manager").part_of("", known).await?;
    let (args, named) = (Live::argument(call, "args"), Live::argument(call, "kwargs"));
    let step: String = call.get("call").unwrap_or_default();
    let work = async {
        let known = (
            &manager,
            given("kind"),
            given("target"),
            &step,
            &args,
            &named,
        );
        let mut value = own(&gateway, "_special").make("", known).await?;
        if let Some(found) = &value
            && found.same(&own(&gateway, "_NOT_SPECIAL")).await?
        {
            value = applied(&manager, &step, &args, &named).await?;
        }
        wire(value).await
    };
    let mut out = Map::new();
    match work.await {
        Ok(value) => {
            out.insert("value".to_owned(), value);
        }
        Err(error) if is_a(&gateway, &error, &ERRORS).await? => {
            let name: Value = gateway
                .function("storage_user_copy:error_type_name", [&error])
                .await?;
            let text: String = gateway.function("builtins:str", [&error]).await?;
            out.insert("error".to_owned(), json!({"type": name, "message": text}));
        }
        Err(error) => return Err(error),
    }
    let state = match manager.child("state").await? {
        Some(state) => state.call::<Value>("to_json", ()).await?,
        None => Value::Null,
    };
    out.insert("state".to_owned(), state);
    Ok(Plain(Value::Object(out)))
}

async fn automation<'a>(call: &'a Call, params: &Value) -> Step<Option<Live<'a>>> {
    let connection = Live::argument(call, "connection");
    let near = Live::argument(call, "ref");
    let wanted = wanted(params)?;
    let chat: Value = near.field("session_id").await?;
    if chat.as_str().is_none_or(str::is_empty) {
        return Err(refusal("invalid_params"));
    }
    let allow = connection.other("gateway.session_busy_controls:authorize");
    let known = (
        &connection,
        &near,
        connection.given("params"),
        "session:control",
    );
    allow.call::<Value>("", known).await?;
    let owner = connection.part("authority").await?;
    let live = owner.part_of("sessions.__getitem__", [&chat]).await?;
    let target = owner.other("gateway.session_ancillary:physical_target");
    let target: Value = target.call("", (&owner, &near)).await?;
    mark(&owner, "viewer_automation", &chat, &connection).await?;
    let gateway = owner.part("runner").await?;
    let home: String = owner.field("profile_id").await?;
    let known = json!({
        "runner": gateway, "live": live, "home": HermesPath { path: home.into() }, "kind": wanted.kind,
        "target": target, "call": wanted.step, "args": Plain(wanted.args), "kwargs": Plain(wanted.named),
    });
    let run = owner.callback(RUN, known, &[]).await?;
    let store = owner.other("gateway.session_persistence:authority_persistence");
    let store = store
        .part_of("", [&owner])
        .await?
        .part("state_meta")
        .await?;
    let rows = async || {
        let mut rows = Vec::new();
        for kind in ["goal", "loop", "heartbeat"] {
            let row: Value = store
                .call("get", [format!("{kind}:{}", shown(&target))])
                .await?;
            rows.push(row);
        }
        Ok::<_, HermesError>(rows)
    };
    let step = wanted.step.as_str();
    let before = if READS.contains(&step) {
        Some(rows().await?)
    } else {
        None
    };
    let result = own(&owner, "asyncio.to_thread").part_of("", [run]).await?;
    if wanted.kind == "heartbeat"
        && WATCHED.contains(&step)
        && (step == "due_prompt" || result.make("get", ["value"]).await?.is_some())
    {
        mark(&owner, "viewer_heartbeat", &chat, &connection).await?;
    }
    let is_same = match before {
        Some(before) => rows().await? == before,
        None => false,
    };
    if !is_same {
        // The other clients of this chat show the new state.
        let tell = "gateway.session_control_actions:publish";
        owner.function::<Value>(tell, (&owner, chat)).await?;
    }
    Ok(Some(result))
}

/// Writes down which connection drives the automation of a chat.
async fn mark(owner: &Live<'_>, table: &str, chat: &Value, connection: &Live<'_>) -> Step<()> {
    if owner.child(table).await?.is_none() {
        owner.set(table, json!({})).await?;
    }
    owner.put(table, chat, connection).await
}
