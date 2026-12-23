//! What belongs to one message of a client, and not to the chat: who wrote it, another model for one turn, a turn that
//! ends the program (`hermes -q`), and `/moa`. It is saved with the message, so a later start of the turn has it too.

use serde_json::{Map, Value, json};

use super::{NONE, Step, live_chat, made, values};
use crate::gateway::{
    commands::step::{is_a, refusal},
    delivery::{caught, objects::translated},
    python::{repr, str_of, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Dict, Tuple, is_true},
    },
};

const RUNNING: &str = ":_cli_turn.get()";

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.session_cli_turn:submit_cli_turn_fields",
        &[],
        |call, params: Dict| {
            let mut params = params.0;
            params.retain(|name, _| SENT.contains(&name.as_str()));
            let ordered = SENT
                .iter()
                .filter_map(|name| params.shift_remove_entry(*name));
            ordered.collect::<Map<_, _>>()
        }
    ),
    flow!(
        "gateway.session_cli_turn:admit_cli_turn",
        |call, params: Dict| async {
            let fields = checked(&Live::argument(call, "params"), &params.0).await?;
            Ok(if fields.is_empty() {
                json!({})
            } else {
                json!({"cli_turn_v1": fields})
            })
        }
    ),
    plain!(
        "gateway.session_cli_turn:_executing",
        &[RUNNING],
        |call, message_id: Value| own(call.need(RUNNING)?, &message_id)
            .map(|items| Tuple { items })
    ),
    plain!(
        "gateway.session_cli_turn:cli_turn",
        &[RUNNING],
        |call, message_id: Value| own(call.need(RUNNING)?, &message_id)
            .map_or_default(|(_, fields)| fields)
    ),
    flow!(
        "gateway.session_cli_turn:rebind_api_text",
        &[RUNNING],
        |call, message_id: Value, text: Value| async {
            change(call, &message_id, "api_text", text).await.map(drop)
        }
    ),
    flow!(
        "gateway.session_cli_turn:rebind_model_override",
        &[RUNNING],
        |call, message_id: Value, r#override: Value| async {
            change(call, &message_id, "model_override", r#override).await
        }
    ),
    flow!(
        "gateway.session_cli_turn:one_turn_runtime",
        |call, r#override: Dict, model: Value, runtime_kwargs: Dict, config: Value| async {
            let any = Live::name(call, "hermes_cli.model_switch:switch_model");
            let route = other_model(&any, &r#override.0, model, runtime_kwargs.0, config);
            route.await.map(|items| Tuple { items })
        }
    ),
    flow!("gateway.session_cli_turn:classic_cli_turn", |call| async {
        is_classic(&Live::argument(call, "turn")).await
    }),
    flow!(
        "gateway.session_cli_turn:clarify_batch_turn",
        |call| async {
            let turn = Live::argument(call, "turn");
            Ok(is_local(&turn).await?
                && fields_of(&turn)
                    .await?
                    .get("clarify_batch")
                    .is_some_and(is_true))
        }
    ),
    flow!(
        "gateway.session_cli_turn:take_cli_result_fields",
        |call| async { take_result(call).await }
    )
    .keeps(&["result", "aux_before"]),
    flow!(
        "gateway.session_cli_turn:one_turn_route",
        |call, model: Value| async {
            let turn = Live::argument(call, "turn");
            let runtime = Live::optional(call, "runtime_kwargs");
            let fields = fields_of(&turn).await?;
            let Some(other) = fields.get("model_override").filter(|other| is_true(other)) else {
                let items = (model, runtime);
                return Ok(json!(Tuple { items }));
            };
            let config = match Live::optional(call, "policy") {
                Some(policy) if policy.is_true().await? => {
                    let gateway = turn.part("_runner").await?;
                    let owner = "gateway.session_authorities:active_authority";
                    let owner = turn.made_by(owner, [gateway]).await?;
                    policy.make("config", [owner]).await?
                }
                _ => turn.child("_ctx.user_config").await?,
            };
            let route = "gateway.session_cli_turn:one_turn_runtime";
            turn.function(route, (other, model, runtime, config)).await
        }
    ),
    flow!(
        "gateway.session_cli_turn:turn_selects_route",
        |call| async {
            let turn = Live::argument(call, "turn");
            if fields_of(&turn)
                .await?
                .get("model_override")
                .is_some_and(is_true)
            {
                return Ok(true);
            }
            let run = turn.other("gateway.session_api_turn:api_execution");
            let run: Option<Dict> = run.call("get", ()).await?;
            let settings = run.and_then(|run| run.0.get("settings").cloned());
            let settings = settings.unwrap_or_default();
            let names = ["requested_model", "requested_provider", "route"];
            Ok(names
                .iter()
                .any(|name| settings.get(*name).is_some_and(is_true)))
        }
    ),
    flow!(
        "gateway.session_cli_turn:one_turn_reasoning",
        |call| async {
            let turn = Live::argument(call, "turn");
            let known = Live::argument(call, "reasoning_config");
            let fields = fields_of(&turn).await?;
            let level = fields
                .get("model_override")
                .and_then(|other| other.get("reasoning"));
            let Some(level) = level else {
                return Ok(known);
            };
            let level = turn.made_by(PARSE_REASONING, [level]).await?;
            match level {
                Some(level) if level.is_true().await? => Ok(level),
                _ => Ok(known),
            }
        }
    ),
    flow!(
        "gateway.session_cli_turn:run_classic_cli_turn",
        |call| async { run_classic(call).await }
    ),
    plain!(
        "gateway.session_finite:finite_turn_required",
        &[":_finite_turn.get()"],
        |call| call.need::<Value>(":_finite_turn.get()")?
    ),
    flow!(
        "gateway.session_finite:is_finite_turn",
        &[":_finite_turn.get()"],
        |call| async {
            let known: Option<Value> = call.need(":_finite_turn.get()");
            if let Some(known) = known.filter(|known| !known.is_null()) {
                return Ok(known == Value::Bool(true));
            }
            let read = Live::name(call, "gateway.session_context:get_session_env");
            let marker: Value = read.call("", ["HERMES_SINGLE_QUERY_SESSION"]).await?;
            Ok(marker == "1")
        }
    ),
    plain!(
        "gateway.session_finite:finite_clarify_reply",
        &[":FINITE_CLARIFY_NOTICE"],
        |call| {
            let notice: Value = call.need(":FINITE_CLARIFY_NOTICE")?;
            json!({"answers": {}, "outcome": "undelivered", "notice": notice})
        }
    ),
    plain!(
        "gateway.session_finite:unattended_turn",
        &[":_unattended_turn.get()"],
        |call| call.need::<Value>(":_unattended_turn.get()")?
    ),
    plain!(
        "gateway.session_finite:hermes_launched_turn",
        &[":_hermes_launched_turn.get()"],
        |call| call.need::<Value>(":_hermes_launched_turn.get()")?
    ),
    Rule::plain("gateway.session_finite:_FiniteHolds.__init__", &[], |_| {
        let answer = Answer::from(Value::Null).changes("self.ids", made("builtins:set", &NONE));
        Some(answer.changes("self.closed", false))
    }),
    flow!(
        "gateway.session_finite:hold_for_finite_turn",
        |call| async { hold_program(call).await }
    ),
    flow!(
        "gateway.session_finite:held_for_finite_turn",
        |call, session_id: Value| async {
            let held = Live::name(call, HELD);
            let count: i64 = held.call("get", (session_id, 0)).await?;
            Ok(count > 0)
        }
    ),
    flow!(
        "gateway.session_finite:admit_finite",
        |call, params: Dict| async { admit_finite(call, &params.0).await }
    ),
    flow!("gateway.session_finite:_may_run_unattended", |call| async {
        let door = Live::argument(call, "connection");
        may_run_alone(&door, &Live::argument(call, "ref")).await
    }),
    flow!(
        "gateway.session_finite:execute_finite_admission",
        |call| async { run(call).await }
    )
    .keeps(&["row"]),
    flow!("gateway.session_moa_turn:default_preset", |call| async {
        standard_preset(&Live::name(call, NORMAL_MOA)).await
    }),
    plain!(
        "gateway.session_moa_turn:moa_override",
        &[],
        |call, preset: Value| moa_model(&preset)
    ),
    flow!(
        "gateway.session_moa_turn:admit_moa_turn",
        |call, session_key: Value, preset: Value| async {
            let gateway = Live::argument(call, "runner");
            let event = Live::argument(call, "event");
            let source = Live::argument(call, "source");
            takes_moa(&gateway, &event, &source, &session_key, preset).await
        }
    ),
    flow!("gateway.session_moa_turn:stamp_moa_turn", |call| async {
        let preset: Option<Value> = Live::argument(call, "event")
            .known_field("_moa_preset")
            .await?;
        if let Some(preset) = preset.filter(is_true) {
            let note = json!({"preset": preset});
            Live::argument(call, "envelope")
                .put("", "moa_turn_v1", note)
                .await?;
        }
        Ok(())
    }),
    flow!(
        "gateway.session_moa_turn:restore_moa_turn",
        |call, envelope: Dict| async {
            if let Some(note) = envelope.0.get("moa_turn_v1") {
                let preset = note.get("preset");
                Live::argument(call, "event")
                    .set("_moa_preset", preset)
                    .await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_moa_turn:arm_admitted_moa",
        |call, session_key: Value| async {
            let event = Live::argument(call, "event");
            let preset: Option<Value> = event.known_field("_moa_preset").await?;
            let Some(preset) = preset.filter(is_true) else {
                return Ok(());
            };
            let gateway = Live::argument(call, "runner");
            let known = [&session_key];
            gateway
                .call::<Value>("_claim_one_turn_restore", known)
                .await?;
            let state = gateway.part_of("_session_state", known).await?;
            state
                .set("conversation.model_override", moa_model(&preset))
                .await?;
            gateway
                .call::<Value>("_evict_cached_agent", known)
                .await
                .map(drop)
        }
    ),
    flow!(
        "gateway.session_moa_turn:queue_busy_moa",
        |call, session_key: Value| async { queue_moa(call, session_key).await }
    ),
    flow!("gateway.session_retry_admission:bind", |call| async {
        let bound = Live::name(call, BOUND_RETRY);
        bound.make("set", [Live::argument(call, "rewrite")]).await
    }),
    flow!("gateway.session_retry_admission:unbind", |call| async {
        let bound = Live::name(call, BOUND_RETRY);
        bound
            .call::<()>("reset", [Live::argument(call, "token")])
            .await
    }),
    flow!("gateway.session_retry_admission:take", |call| async {
        let bound = Live::name(call, BOUND_RETRY);
        let Some(retry) = bound.make("get", ()).await? else {
            return Ok(None);
        };
        let source = Live::argument(call, "event").child("source").await?;
        let is_own = match (source, retry.child("source").await?) {
            (Some(source), Some(own)) => source.same(&own).await?,
            (None, None) => true,
            _ => false,
        };
        let store = retry.part("store").await?;
        if !is_own
            || retry.is_on("taken").await?
            || !store.same(&Live::argument(call, "store")).await?
        {
            return Ok(None);
        }
        retry.set("taken", true).await?;
        Ok(Some(retry))
    }),
];

const HELD: &str = "gateway.session_finite:_held_process_ids";
const BOUND_RETRY: &str = "gateway.session_retry_admission:_bound";
const NORMAL_MOA: &str = "hermes_cli.moa_config:normalize_moa_config";
const PARSE_REASONING: &str = "hermes_constants:parse_reasoning_effort";
const REFUSED: &[&str] = &["persistence.core.errors:AuthorityRefusal"];

/// The fields that a client can send with a message.
const SENT: [&str; 5] = [
    "turn_author",
    "api_text",
    "goal_resume",
    "model_override",
    "clarify_batch",
];

/// The fields of a message, checked.
async fn checked(any: &Live<'_>, params: &Map<String, Value>) -> Step<Map<String, Value>> {
    let given = |name| params.get(name).filter(|value| !value.is_null());
    let wrong = || refusal("invalid_params");
    let mut fields = Map::new();
    let mut add = |name: &str, value: Value| fields.insert(name.to_owned(), value);
    if let Some(author) = given("turn_author") {
        let parse = "agent.turn_author:parse_turn_author";
        let author: Value = any.function(parse, [author]).await?;
        if author.is_null() {
            return Err(wrong());
        }
        add("turn_author", author);
    }
    if let Some(goal) = given("goal_resume") {
        let length = goal.as_str().map(|goal| goal.chars().count());
        if !length.is_some_and(|length| (1..=128).contains(&length)) {
            return Err(wrong());
        }
        add("goal_resume", goal.clone());
    }
    if let Some(text) = given("api_text") {
        let length = text.as_str().map(|text| text.chars().count());
        match length {
            Some(0) => {}
            Some(..=1_000_000) => {
                add("api_text", text.clone());
            }
            _ => return Err(wrong()),
        }
    }
    if let Some(other) = given("model_override") {
        let mut route = Map::new();
        let other = other.as_object().ok_or_else(wrong)?;
        let text = |name| match other.get(name) {
            None => Ok(None),
            Some(Value::String(text)) => Ok(Some(text)),
            Some(_) => Err(wrong()),
        };
        let model = text("model")?.map(|model| strip(model));
        let model = model.filter(|model| !model.is_empty()).ok_or_else(wrong)?;
        let (provider, level) = (text("provider")?, text("reasoning")?);
        if other
            .keys()
            .any(|name| !["model", "provider", "reasoning"].contains(&name.as_str()))
        {
            return Err(wrong());
        }
        route.insert("model".to_owned(), model.into());
        if let Some(provider) = provider.filter(|provider| !provider.is_empty()) {
            route.insert("provider".to_owned(), provider.as_str().into());
        }
        if let Some(level) = level {
            if any
                .function::<Value>(PARSE_REASONING, [level])
                .await?
                .is_null()
            {
                return Err(wrong());
            }
            route.insert("reasoning".to_owned(), level.as_str().into());
        }
        add("model_override", route.into());
    }
    match given("clarify_batch") {
        None | Some(Value::Bool(false)) => {}
        Some(Value::Bool(true)) => {
            add("clarify_batch", true.into());
        }
        Some(_) => return Err(wrong()),
    }
    Ok(fields)
}

type Running = (Value, Map<String, Value>);

/// The message that runs in this task, when it has this id, with its fields.
fn own(running: Option<Tuple<(Value, Dict)>>, id: &Value) -> Option<Running> {
    let (own, fields) = running?.items;
    let is_own = !id.is_null() && own == str_of(id);
    is_own.then_some((own, fields.0))
}

/// Changes a field for the rest of this turn. The saved message keeps what the client sent.
async fn change(call: &Call, id: &Value, name: &str, value: Value) -> Step<bool> {
    let running = call.need(RUNNING).flatten();
    let Some((id, mut fields)) = own(running, id) else {
        return Ok(false);
    };
    fields.insert(name.to_owned(), value);
    let items = (id, fields);
    Live::name(call, "gateway.session_cli_turn:_cli_turn")
        .make("set", [Tuple { items }])
        .await?;
    Ok(true)
}

/// The fields of the message that this turn answers.
async fn fields_of(turn: &Live<'_>) -> Step<Map<String, Value>> {
    let id: Option<Value> = turn.known_field("_ctx.inbound_message_id").await?;
    let fields = "gateway.session_cli_turn:cli_turn";
    let fields: Dict = turn.function(fields, [id]).await?;
    Ok(fields.0)
}

/// Whether a client at this computer shows the turn.
async fn is_local(turn: &Live<'_>) -> Step<bool> {
    let is_local = "gateway.run_turn_progress:local_viewer_turn";
    let is_local: Value = turn.function(is_local, [turn]).await?;
    Ok(is_true(&is_local))
}

/// Whether the client is the simple one, `hermes` in a terminal. It reads the whole result of the agent.
async fn is_classic(turn: &Live<'_>) -> Step<bool> {
    if !is_local(turn).await? {
        return Ok(false);
    }
    let known = (
        turn.part("_runner").await?,
        turn.child("_ctx.source").await?,
    );
    let policy = "gateway.session_policy:policy_for_source";
    match turn.made_by(policy, known).await {
        Ok(Some(policy)) => Ok(policy.field::<Value>("platform").await? == "cli"),
        Ok(None) => Ok(false),
        Err(error) if is_a(turn, &error, REFUSED).await? => Ok(false),
        Err(error) => Err(error),
    }
}

/// Another model for one turn, as `/model` finds it. The chat keeps its own model.
async fn other_model(
    any: &Live<'_>,
    other: &Map<String, Value>,
    model: Value,
    known: Map<String, Value>,
    config: Value,
) -> Step<(Value, Map<String, Value>)> {
    let or_empty = |value: Option<&Value>| match value {
        Some(value) if is_true(value) => value.clone(),
        _ => "".into(),
    };
    let name = other.get("model").cloned().unwrap_or_default();
    let config = if is_true(&config) { config } else { json!({}) };
    let custom = "hermes_cli.config:get_compatible_custom_providers";
    let custom: Value = any.function(custom, [&config]).await?;
    let provider = or_empty(known.get("provider"));
    let named = json!({
        "raw_input": name,
        "current_provider": provider,
        "current_model": or_empty(Some(&model)),
        "current_base_url": or_empty(known.get("base_url")),
        "current_api_key": or_empty(known.get("api_key")),
        "is_global": false,
        "explicit_provider": other.get("provider").cloned().unwrap_or_else(|| "".into()),
        "user_providers": config.get("providers"),
        "custom_providers": custom,
    });
    let switch = any.other("hermes_cli.model_switch:switch_model");
    let result = switch.part_of_named("", (), named).await?;
    if !result.is_on("success").await? {
        let why: Value = result.field("error_message").await?;
        let why = if is_true(&why) {
            str_of(&why)
        } else {
            format!("model {} could not be resolved", repr(&name))
        };
        return Err(HermesError::new("builtins:RuntimeError", why));
    }
    let (target, new_model, mode): (Value, Value, Value) =
        super::fields(&result, &["target_provider", "new_model", "api_mode"]).await?;
    let mode = Some(mode).filter(is_true);
    let mut runtime = known;
    let mut set = |name: &str, value: Value| runtime.insert(name.to_owned(), value);
    let lower = |name: &Value| strip(name.as_str().unwrap_or_default()).to_lowercase();
    if lower(&target) == lower(&provider) && !result.is_on("alias_endpoint_applied").await? {
        // The same provider: the chat keeps its address and its key.
        let own_mode = "hermes_cli.model_switch:model_derived_api_mode";
        let own_mode: Value = any.function(own_mode, (&target, &new_model)).await?;
        if !own_mode.is_null()
            && let Some(mode) = mode
        {
            set("api_mode", mode);
        }
        let mode = runtime.get("api_mode").filter(|mode| is_true(mode));
        let mode = mode.cloned().unwrap_or_default();
        runtime.insert("api_mode".to_owned(), mode.clone());
        if let Some(address) = runtime.get("base_url").filter(|address| is_true(address)) {
            let family = "hermes_cli.models:opencode_provider_family";
            if is_true(&any.function(family, [&target]).await?) {
                let normal = "hermes_cli.models:normalize_opencode_base_url";
                let address: Value = any.function(normal, (&target, mode, address)).await?;
                runtime.insert("base_url".to_owned(), address);
            }
        }
    } else {
        let (key, address, options, skills): (Value, Value, Value, Value) = super::fields(
            &result,
            &[
                "api_key",
                "base_url",
                "request_overrides",
                "runtime_capabilities",
            ],
        )
        .await?;
        let or_empty = |value| if is_true(&value) { value } else { json!({}) };
        for (name, value) in [
            ("credential_pool", Value::Null),
            ("command", Value::Null),
            ("args", json!([])),
            ("api_key", key),
            ("base_url", address),
            ("api_mode", mode.unwrap_or_default()),
            ("request_overrides", or_empty(options)),
            ("capabilities", or_empty(skills)),
        ] {
            set(name, value);
        }
    }
    runtime.insert("provider".to_owned(), target.clone());
    runtime.insert("requested_provider".to_owned(), target);
    Ok((new_model, runtime))
}

/// The fields of the result that the simple client reads and that no other client gets.
const FOR_CLASSIC: [&str; 6] = [
    "pre_transform_response",
    "billing_block",
    "last_reasoning",
    "response_previewed",
    "response_transformed",
    "turn_exit_reason",
];

/// Takes the fields for the simple client out of the result. A correction that the agent did not read is the next
/// message of that client, so the gateway must not run it too.
async fn take_result(call: &Call) -> Step<Map<String, Value>> {
    let mut fields = Map::new();
    let Some(result) = Live::optional(call, "result") else {
        return Ok(fields);
    };
    if !result.is_one_of(&["builtins:dict"]).await? {
        return Ok(fields);
    }
    let has = result.part("__contains__").await?;
    let kept = made("builtins:filter", &(has, FOR_CLASSIC));
    let kept: Vec<String> = result.function("builtins:list", [kept]).await?;
    for name in kept {
        let value: Value = result.call("get", [&name]).await?;
        fields.insert(name, value);
    }
    let answer: Value = result.call("get", ["final_response"]).await?;
    let answer = Some(answer).filter(is_true).unwrap_or_else(|| "".into());
    fields.insert("final_response".to_owned(), answer);
    let text: Value = result.call("pop", ("pending_steer", Value::Null)).await?;
    let text = Some(text).filter(is_true).unwrap_or_default();
    fields.insert("pending_steer".to_owned(), text);
    if let Some(before) = Live::optional(call, "aux_before") {
        let session: Value = call.get("session_id").unwrap_or_default();
        let own: Value = result.call("get", ["session_id"]).await?;
        let own = Some(own).filter(is_true).unwrap_or_else(|| session.clone());
        let holder = result.other("builtins:dict");
        let holder = holder
            .part_of_named("", (), json!({"session_id": own}))
            .await?;
        let known = (&holder, Live::optional(call, "session_db"), before);
        let named = json!({
            "fallback_session_id": session, "persistence": Live::optional(call, "persistence"),
        });
        result
            .other("hermes_cli.oneshot:_attach_auxiliary_usage")
            .call_named::<Value>("", known, named)
            .await?;
        let usage: Value = holder.call("get", ["auxiliary_usage"]).await?;
        let usage = Some(usage).filter(is_true).unwrap_or_else(|| json!({}));
        fields.insert("auxiliary_usage".to_owned(), usage);
    }
    Ok(fields)
}

/// Runs the agent. For the simple client the turn keeps the fields of the result that only this client reads.
async fn run_classic(call: &Call) -> Step<Option<Live<'_>>> {
    let (turn, run) = (Live::argument(call, "turn"), Live::argument(call, "run"));
    let is_classic = "gateway.session_cli_turn:classic_cli_turn";
    if !turn.function::<bool>(is_classic, [&turn]).await? {
        return run.make("", ()).await;
    }
    let is_last = "gateway.session_finite:finite_turn_required";
    let is_last = turn.function::<Value>(is_last, ()).await? == Value::Bool(true);
    let session: Value = turn.field("_ctx.session_id").await?;
    let (mut before, mut store) = (None, None);
    if is_last {
        store = turn.child("_runner.persistence").await?;
        let usage = turn.other("hermes_cli.oneshot:_auxiliary_usage");
        let named = json!({"persistence": store});
        before = usage.make_named("", (&store, &session), named).await?;
    }
    let result = run.make("", ()).await?;
    let named = json!({"aux_before": before, "session_id": session, "persistence": store});
    let take = turn.other("gateway.session_cli_turn:take_cli_result_fields");
    let fields: Value = take.call_named("", [&result], named).await?;
    turn.set("_cli_result_fields", fields).await?;
    Ok(result)
}

/// The turn itself takes the end of a program that it started, so the gateway does not tell the chat about it.
async fn hold_program(call: &Call) -> Step<bool> {
    let session = Live::argument(call, "session");
    let holds = session.other("gateway.session_finite:_finite_holds");
    let Some(holds) = holds.make("get", ()).await? else {
        return Ok(false);
    };
    let lock = session.other("gateway.session_finite:_holds_lock");
    let work = async {
        let id: Value = session.field("id").await?;
        let is_held: bool = holds.call("ids.__contains__", [&id]).await?;
        if holds.is_on("closed").await? {
            return Ok(false);
        }
        if !is_held {
            holds.call::<()>("ids.add", [&id]).await?;
            let all = session.other(HELD);
            let count: i64 = all.call("get", (&id, 0)).await?;
            all.put("", id, count + 1).await?;
        }
        Ok(true)
    };
    lock.hold("", work).await
}

/// The fields of a turn that ends its program.
async fn admit_finite(call: &Call, params: &Map<String, Value>) -> Step<Value> {
    let wrong = || refusal("invalid_params");
    let is_finite = params.get("finite") == Some(&Value::Bool(true));
    let flag = |name| match params.get(name) {
        None | Some(Value::Bool(false)) => Ok(false),
        Some(Value::Bool(true)) if is_finite => Ok(true),
        Some(_) => Err(wrong()),
    };
    let is_alone = flag("unattended")?;
    if is_alone && let Some(sender) = Live::optional(call, "submitter") {
        let known = [
            sender.part_of("__getitem__", [0]).await?,
            sender.part_of("__getitem__", [1]).await?,
        ];
        let may = "gateway.session_finite:_may_run_unattended";
        if !sender.function::<bool>(may, known).await? {
            return Err(wrong());
        }
    }
    let is_of_hermes = flag("hermes_launched")?;
    let finite = match params.get("finite") {
        None => return Ok(json!({})),
        Some(finite @ Value::Bool(_)) => finite,
        Some(_) => return Err(wrong()),
    };
    let mut fields = json!({"finite": finite});
    if is_alone {
        fields["unattended"] = true.into();
    }
    if is_of_hermes {
        fields["hermes_launched"] = true.into();
    }
    Ok(fields)
}

/// Whether commands may run without a question in this turn. Only `hermes -z` of the owner of the chat can ask for it.
async fn may_run_alone(door: &Live<'_>, near: &Live<'_>) -> Step<bool> {
    let owner = door.part("authority").await?;
    let live = live_chat(&owner, near).await?;
    let live = live.ok_or_else(|| HermesError::new("builtins:KeyError", "session_id"))?;
    let Some(source) = live.child("source").await? else {
        return Ok(false);
    };
    let person: Value = source.field("user_id").await?;
    if !door.is_on("native_owner").await? || person != door.field::<Value>("actor.subject").await? {
        return Ok(false);
    }
    let policy = "gateway.session_policy:policy_for_source";
    let policy = owner
        .made_by(policy, (owner.part("runner").await?, source))
        .await?;
    match policy {
        Some(policy) => Ok(policy.field::<Value>("platform").await? == "cli"),
        None => Ok(false),
    }
}

/// Runs the turn of a message, with the fields of the message for the code that the turn calls.
async fn run(call: &Call) -> Step<Option<Live<'_>>> {
    let (owner, near) = (
        Live::argument(call, "authority"),
        Live::argument(call, "ref"),
    );
    let row = owner.other("gateway.session_surface:execution_surface_row");
    let row = row
        .part_of("", (&owner, &near, Live::argument(call, "row")))
        .await?;
    let (id, payload, request, sent): (Value, Dict, Value, Value) = values(
        &row,
        &["admission_id", "payload", "request_id", "submission_ids"],
    )
    .await?;
    let payload = payload.0;
    let note = |name| payload.get(name);
    let is_set = |name| note(name) == Some(&Value::Bool(true));
    let finite = note("finite").cloned().unwrap_or(Value::Bool(false));
    let run = owner.other("gateway.session_ingress:execute_admission");
    let scope = |name| owner.other(name);
    let work = async { run.make("", (&owner, &near, &row)).await };
    let cli = scope("gateway.session_cli_turn:cli_turn_scope");
    let work = cli.within("", (&id, note("cli_turn_v1")), work);
    let submission = scope("gateway.session_display:submission_turn_scope");
    let work = submission.within("", (&id, &request, &sent), work);
    let display = scope("gateway.session_display:display_turn_scope");
    let work = display.within("", (&id, note("display_v1")), work);
    let surface = scope("gateway.session_surface:surface_turn_scope");
    let work = surface.within("", [note("surface_v1")], work);
    let last = scope("gateway.session_finite:finite_turn_scope");
    let known = (finite, is_set("unattended"), is_set("hermes_launched"));
    Box::pin(last.within("", known, work)).await
}

/// The group of models that `/moa` uses when the person names none.
async fn standard_preset(any: &Live<'_>) -> Step<Value> {
    let read = async {
        let load = any.other("hermes_cli.config:load_config");
        let config = any.made_by("asyncio:to_thread", [load]).await?;
        let part: Value = match config {
            Some(config) if config.is_one_of(&["builtins:dict"]).await? => {
                config.call("get", ["moa"]).await?
            }
            _ => json!({}),
        };
        let normal: Dict = any.function(NORMAL_MOA, [part]).await?;
        Ok(normal.0)
    };
    let config = if let Ok(config) = caught(read.await)? {
        config
    } else {
        tracing::warn!("/moa: config unreadable, using the default MoA preset");
        any.function::<Dict>(NORMAL_MOA, [json!({})]).await?.0
    };
    let preset = config.get("default_preset").cloned();
    preset.ok_or_else(|| HermesError::new("builtins:KeyError", "default_preset"))
}

/// The group of models as one model. It has no address, because Hermes itself asks the models.
fn moa_model(preset: &Value) -> Value {
    json!({
        "provider": "moa", "model": preset, "base_url": "moa://local",
        "api_key": "moa-virtual-provider", "api_mode": "chat_completions",
    })
}

/// Puts the group of models on the message, when the queue of a chat app takes it.
async fn takes_moa(
    gateway: &Live<'_>,
    event: &Live<'_>,
    source: &Live<'_>,
    key: &Value,
    preset: Value,
) -> Step<bool> {
    let app: Value = source.field("platform").await?;
    let is_local = app.get("v").is_some_and(|app| app == "local");
    if is_local || !gateway.says("_command_turn_admitted", (event, key)).await? {
        return Ok(false);
    }
    event.set("_moa_preset", preset).await?;
    Ok(true)
}

/// `/moa` while a turn runs: it waits in the queue as its own message. The running turn keeps its model.
async fn queue_moa(call: &Call, key: Value) -> Step<Value> {
    let gateway = Live::argument(call, "runner");
    let event = Live::argument(call, "event");
    let source = Live::argument(call, "source");
    let text: String = event.call("get_command_args", ()).await?;
    let text = strip(&text);
    if text.is_empty() {
        return gateway
            .function("hermes_cli.moa_config:moa_usage", ())
            .await;
    }
    let adapter = gateway.make("_delivery_adapter_for", [&source]).await?;
    let known = (&event, text, false);
    let queued = gateway.part_of("_queued_turn_event", known).await?;
    // A Stop while the settings load also drops this message.
    let stop: Value = gateway.call("_route_stop_epoch", [&key]).await?;
    let none = json!({});
    if let Some(adapter) = adapter {
        let preset = "gateway.session_moa_turn:default_preset";
        let preset: Value = gateway.function(preset, ()).await?;
        let takes = "gateway.session_moa_turn:admit_moa_turn";
        let known = (&gateway, &queued, &source, &key, preset);
        if gateway.function(takes, known).await? {
            gateway
                .function::<Value>("gateway.run_busy:_busy_accepted", ())
                .await?;
            let answer = translated(&gateway, "gateway.queue.queued", none).await?;
            let known = (key, event, queued, adapter, answer);
            let named = json!({"stop_epoch": stop});
            gateway
                .call_named::<Value>("_queue_command_turn", known, named)
                .await?;
            return Ok(Value::Null);
        }
    }
    let answer = translated(&gateway, "gateway.busy.reject_moa", none).await?;
    Ok(answer.into())
}
