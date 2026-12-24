//! What a client says about itself, the group of questions that the simple client shows at one time, and the size of
//! the tool results that a client gets.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value, json};

use crate::gateway::{
    busy::Step,
    commands::step::{is_a, refusal},
    python::{first_letters, json_dumps},
    rules::{
        Call, Rule,
        live::Live,
        macros::{flow, inner, plain},
        values::{Dict, is_true},
    },
};

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    plain!(
        "gateway.session_client:client_problem",
        &[],
        |call, value: Value| problem(&value)
    ),
    plain!(
        "gateway.session_client:client_kind",
        &[],
        |call, value: Dict| value.0.get("kind").filter(|kind| is_known(kind)).cloned()
    ),
    plain!(
        "gateway.session_client:normalized_client",
        &[],
        |call, value: Dict| normal(value.0)
    ),
    plain!(
        "gateway.session_client:policy_client",
        &[".policy.request_json"],
        |call| {
            // A chat without its own settings, or with settings that are no JSON, names no client.
            let request: Option<Value> = call.need(".policy.request_json");
            let request = request.as_ref().and_then(Value::as_str);
            let request = request.and_then(|text| serde_json::from_str::<Value>(text).ok());
            let client = request.and_then(|request| request.get("client").cloned());
            let client = client.filter(|client| problem(client).is_none());
            match client {
                Some(Value::Object(client)) => Some(normal(client)),
                _ => None,
            }
        }
    ),
    flow!(
        "gateway.session_clarify_batch:ask_clarify_batch",
        |call, questions: Vec<Dict>| async { ask_group(call, &questions).await }
    ),
    inner!(IS_STOPPED, |call| async {
        match Live::optional(call, "agent") {
            Some(agent) => agent.is_on("_interrupt_requested").await,
            None => Ok(false),
        }
    }),
    flow!(
        "gateway.session_clarify_lock:clarify_lock",
        |call, params: Dict| async { lock(call, &params.0).await }
    ),
    plain!(
        "gateway.session_tool_events:bounded_args",
        &[":MAX_TOOL_EVENT_CHARS"],
        |call, args: Dict| short_args(args.0, call.need(":MAX_TOOL_EVENT_CHARS")?)?
    ),
    plain!(
        "gateway.session_tool_events:bounded_result",
        &[":MAX_TOOL_EVENT_CHARS"],
        |call, result: Value, is_error: Value| {
            let limit: usize = call.need(":MAX_TOOL_EVENT_CHARS")?;
            let text = match result {
                Value::String(text) => text,
                result => json_dumps(&result).ok()?,
            };
            if text.chars().count() <= limit {
                return crate::gateway::rules::Answer::of(&text);
            }
            // The rest is still JSON, because a client reads the error out of it.
            let name = if is_true(&is_error) {
                "error"
            } else {
                "output"
            };
            json_dumps(&json!({name: first_letters(&text, limit / 2), "truncated": true})).ok()?
        }
    ),
];

const IS_STOPPED: &str = "gateway.session_clarify_batch:ask_clarify_batch.<locals>.<lambda>";

static NAME: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\A[a-z0-9][a-z0-9._-]{0,63}\z").ok());
static VERSION: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\A[!-~]{1,64}\z").ok());

fn is_known(kind: &Value) -> bool {
    let known = ["desktop", "webapp", "tui", "mobile"];
    kind.as_str().is_some_and(|kind| known.contains(&kind))
}

/// Why this is not the name of a client.
fn problem(value: &Value) -> Option<&'static str> {
    let fits = |value: &Value, form: &Option<Regex>| {
        let text = value.as_str().zip(form.as_ref());
        text.is_some_and(|(text, form)| form.is_match(text))
    };
    let client = value.as_object().filter(|client| {
        let names = ["name", "version", "kind"];
        client.contains_key("name") && client.keys().all(|name| names.contains(&name.as_str()))
    });
    let Some(client) = client else {
        return Some("must be an object with a name and an optional version and kind");
    };
    if !client.get("name").is_some_and(|name| fits(name, &NAME)) {
        return Some(
            "name must be 1-64 characters of a-z, 0-9, \".\", \"_\" or \"-\", starting with a letter or digit",
        );
    }
    if !client
        .get("version")
        .is_none_or(|version| fits(version, &VERSION))
    {
        return Some("version must be 1-64 printable ASCII characters without spaces");
    }
    let is_text = |kind: &Value| {
        let length = kind.as_str().map(|kind| kind.chars().count());
        length.is_some_and(|length| (1..=32).contains(&length))
    };
    if !client.get("kind").is_none_or(is_text) {
        return Some("kind must be a string of 1-32 characters");
    }
    None
}

/// The name of the client without a kind that this gateway does not know.
fn normal(mut client: Map<String, Value>) -> Map<String, Value> {
    client.retain(|name, value| name != "kind" || is_known(value));
    client
}

/// Sends all questions of the agent in one request, and waits for the answers.
async fn ask_group(call: &Call, questions: &[Dict]) -> Step<Value> {
    let turn = Live::argument(call, "turn");
    let none = |outcome: &str| json!({"answers": {}, "outcome": outcome});
    let place = turn.part("_approval_owner").await?;
    let owner = place.part_of("__getitem__", [0]).await?;
    let session: Value = place.value(1).await?;
    let live = owner.make("sessions.get", [&session]).await?;
    let holder = turn.child("_ctx.agent_holder").await?;
    let mut agent = None;
    if let Some(holder) = holder
        && holder.is_true().await?
    {
        agent = holder.make("__getitem__", [0]).await?;
    }
    let Some(live) = live else {
        return Ok(none("cancelled"));
    };
    let sent = |entry: &Dict| {
        let names = ["qid", "question", "choices", "multi_select"].into_iter();
        let has = names.filter_map(|name| Some((name.to_owned(), entry.0.get(name)?.clone())));
        has.filter(|(_, value)| !value.is_null())
            .collect::<Map<_, _>>()
    };
    let wire: Vec<_> = questions.iter().map(sent).collect();
    let ids: Vec<_> = questions
        .iter()
        .filter_map(|entry| entry.0.get("qid"))
        .collect();
    let limit = "approval.clarify_gateway:get_clarify_timeout";
    let limit: f64 = turn.function(limit, ()).await?;
    let stopped = json!({"agent": agent});
    let stopped = turn.callback(IS_STOPPED, stopped, &[]).await?;
    let ask = turn.other("gateway.session_server_requests:ask_viewer_result");
    let known = (
        live.part("event_stream").await?,
        &session,
        "clarify",
        json!({"questions": wire}),
    );
    let named = json!({
        "cancelled": stopped, "timeout": (limit > 0.0).then_some(limit), "qids": ids,
    });
    let result: Option<Dict> = ask.call_named("", known, named).await?;
    let Some(result) = result else {
        let is_stopped = match &agent {
            Some(agent) => agent.is_on("_interrupt_requested").await?,
            None => false,
        };
        return Ok(none(if is_stopped { "cancelled" } else { "timed_out" }));
    };
    let Some(answers) = result.0.get("answers").and_then(Value::as_object) else {
        return Ok(none("cancelled"));
    };
    let is_known = |id: &&String| ids.iter().any(|known| known.as_str() == Some(id));
    let text = |value: &Value| {
        if value.is_string() {
            value.clone()
        } else {
            Value::Null
        }
    };
    let clean = answers.iter().filter(|(id, _)| is_known(id));
    let clean: Map<_, _> = clean.map(|(id, value)| (id.clone(), text(value))).collect();
    let outcome = result.0.get("outcome").and_then(Value::as_str);
    let outcome =
        outcome.filter(|outcome| ["submitted", "timed_out", "cancelled"].contains(outcome));
    Ok(json!({"answers": clean, "outcome": outcome.unwrap_or("cancelled")}))
}

/// The answer to one question of a group.
async fn lock(call: &Call, params: &Map<String, Value>) -> Step<Value> {
    let door = Live::argument(call, "connection");
    let id = |name| {
        let id = params.get(name).and_then(Value::as_str);
        id.filter(|id| !id.is_empty())
    };
    let (Some(request), Some(question)) = (id("request_id"), id("question_id")) else {
        return Err(refusal("invalid_params"));
    };
    let answer = match params.get("answer") {
        None => json!(""),
        Some(answer @ (Value::Null | Value::String(_))) => answer.clone(),
        Some(answer) => {
            let named = json!({"ensure_ascii": false});
            door.other("json:dumps")
                .call_named("", [answer], named)
                .await?
        }
    };
    let may = door.other("gateway.session_server_requests:may_settle");
    let known = (
        may,
        door.part("authority").await?,
        door.part("actor").await?,
    );
    let may = door.other("functools:partial").part_of("", known).await?;
    let lock = door.other("gateway.session_server_requests:lock_answer");
    let named = json!({"session_ok": may});
    let left: Step<Value> = lock
        .call_named("", (request, question, answer), named)
        .await;
    match left {
        // The wait ended while the client still showed the question.
        Ok(Value::Null) => Ok(json!({"status": "expired"})),
        Ok(left) => Ok(json!({"status": "ok", "remaining": left})),
        Err(error) if is_a(&door, &error, &["builtins:ValueError"]).await? => {
            Err(refusal("invalid_params"))
        }
        Err(error) => Err(error),
    }
}

/// The arguments of a tool for a client. When they are too long, each value is short, and paths and commands stay.
/// `None` is a value that JSON does not have.
fn short_args(args: Map<String, Value>, limit: usize) -> Option<Map<String, Value>> {
    if json_dumps(&args).ok()?.len() <= limit {
        return Some(args);
    }
    let mut short = Map::new();
    let mut left = limit / 2;
    for (key, value) in args {
        if left == 0 || short.len() >= 64 {
            break;
        }
        let text = match value {
            Value::String(text) => text,
            value => json_dumps(&value).ok()?,
        };
        let (name, text) = (
            first_letters(&key, 256),
            first_letters(&text, left.min(4096)),
        );
        left = left.saturating_sub(json_dumps(&[name, text]).ok()?.len());
        short.insert(name.to_owned(), text.into());
    }
    Some(short)
}
