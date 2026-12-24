//! What the listener says about itself: its health, its models, what it can do, and the numbers of the day.

use std::{collections::BTreeSet, time::Duration};

use chrono::DateTime;
use serde_json::{Map, Value, json};

use super::{options::as_bool, reply::refused};
use crate::gateway::{
    profiles::http::{Halt, Made, Reply, ask, finish, or_python, tell},
    python::{integer, is_true},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Plain, Truth, Tuple, members},
    },
};

const NOW: &str = "time:time()";
const RUNS: &str = "_run_statuses";
const IN_WORK: &str = "_inflight_agent_runs";
const DAY: &str = "_metrics_day";
const REQUESTS: &str = "_metrics_requests_today";
const MESSAGES: &str = "_metrics_messages_today";
const TOKENS: &str = "_metrics_tokens_today";
const TIMES: &str = "_metrics_latency_ms";
const LAST: &str = "_metrics_last_request_at";
const SEEN: &str = "_metrics_last_heartbeat_at";
const MOST_TIMES: &str = ":API_SERVER_LATENCY_SAMPLE_LIMIT";
const PROFILE: &str = ":_api_request_profile.get()";
const MODEL: &str = "_model_name";
const HOST: &str = "_host";
const PORT: &str = "_port";
const KEY: &str = "_api_key";
const PAGES: &str = "_cors_origins";
const ROUTES: &str = "_model_routes";
const FEATURES: &str = ":_STATIC_FEATURE_FLAGS";
const ENDPOINTS: &str = ":_CAPABILITY_ENDPOINTS";
const MOST_RUNS: &str = "_max_concurrent_runs";
const PLACE: &str = ":_api_agent_request_reservation.get()";
const PAUSE: &str = ":API_SERVER_HEARTBEAT_SECONDS";
const QUERY: &str = ".request.query";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter._metrics_day_key",
        &[NOW],
        |call| {
            let time: Option<f64> = call.get("timestamp")?;
            let time = time.filter(|time| *time != 0.0).or_else(|| call.need(NOW));
            Some(day(time?)?.into())
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter._iso_timestamp",
        &[],
        |call| match call.get::<Option<f64>>("timestamp")? {
            Some(time) => Some(iso(time)?.into()),
            None => Some(Value::Null.into()),
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter._total_tokens_from_usage",
        &[],
        |call| Some(all_tokens(&call.get::<Plain>("usage")?.0).into()),
    ),
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter._latency_p95_ms",
        &[],
        |call| Some(slowest(call.get("samples")?).into()),
    ),
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter._active_structured_run_count",
        &[RUNS],
        |call| Some(running(&call.need(RUNS)?).into()),
    ),
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter._api_server_status_payload",
        &[
            HOST, PORT, LAST, SEEN, IN_WORK, RUNS, NOW, DAY, REQUESTS, MESSAGES, TOKENS, TIMES,
        ],
        numbers,
    ),
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter._reset_metrics_if_needed",
        &[NOW, DAY, REQUESTS, MESSAGES, TOKENS, TIMES],
        |call| Some(Today::read(call)?.save(Value::Null.into())),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._record_api_metrics",
        &[NOW, DAY, REQUESTS, MESSAGES, TOKENS, TIMES, MOST_TIMES],
        |call| Box::pin(async move { finish(record(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._publish_runtime_status",
        &[NOW],
        |call| Box::pin(async move { Some(Answer::result(publish(&call).await)) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._heartbeat_loop",
        &[PAUSE],
        |call| Box::pin(async move { finish(beat(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._resolve_api_server_int",
        &[],
        |call| {
            Box::pin(async move {
                let (key, default): (String, i64) = (call.get("key")?, call.get("default")?);
                let value = setting(&call, &key, default).await;
                match value.as_ref().map(whole) {
                    Ok(Some(number)) => Some(number.max(0).into()),
                    Ok(None) | Err(_) => Some(default.into()),
                }
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._resolve_max_concurrent_runs",
        &[],
        |call| {
            Box::pin(async move {
                let read = Object::name(
                    "gateway.platforms.api_server:APIServerAdapter._resolve_api_server_int",
                );
                let default = json!({"default": 10});
                let args = json!(["max_concurrent_runs"]);
                Some(Answer::result(
                    call.python::<i64>(&read, "", args, default).await,
                ))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._resolve_model_name",
        &[],
        |call| {
            Box::pin(async move {
                let wish: Value = call.get("explicit")?;
                let read = "hermes_cli.profiles:get_active_profile_name";
                let profile: Option<String> = ask(&call, read, json!([])).await.unwrap_or_default();
                let profile = profile.filter(|name| name != "default" && name != "custom");
                let args = json!([wish, profile.unwrap_or_default(), "hermes-agent"]);
                let choose = "hermes_cli.model_switch:resolve_effective_model";
                Some(Answer::result(ask::<Value>(&call, choose, args).await))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._draining_response",
        &[],
        |call| {
            Box::pin(async move {
                match tell(&call, "self", "_gateway_is_draining", json!([])).await {
                    Ok(Truth(false)) => Some(Value::Null.into()),
                    Ok(Truth(true)) => {
                        let message = "Gateway is draining existing work; retry shortly.";
                        let named =
                            json!({"code": "gateway_draining", "headers": {"Retry-After": "1"}});
                        Some(refused(503, message, named).into())
                    }
                    Err(error) => Some(Answer::raises(error)),
                }
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._concurrency_limited_response",
        &[MOST_RUNS, PLACE],
        |call| Box::pin(async move { finish(too_many(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._readiness_work_counts",
        &[],
        |call| {
            Box::pin(async move {
                let runs = tell(&call, "self", "_active_structured_run_count", json!([])).await;
                let runs: i64 = match runs {
                    Ok(runs) => runs,
                    Err(error) => return Some(Answer::raises(error)),
                };
                let queue =
                    "terminal_backends.process_registry:process_registry.completion_queue.qsize";
                let [programs, helpers] = [queue, "agent.subagents.background:active_count"];
                let programs: i64 = ask(&call, programs, json!([])).await.unwrap_or_default();
                let helpers: i64 = ask(&call, helpers, json!([])).await.unwrap_or_default();
                Answer::of(&Tuple {
                    items: (runs, programs, helpers),
                })
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:_hermes_version",
        &[],
        |call| {
            Box::pin(async move {
                let version = Live::name(&call, "hermes_cli.version_info:get_version_info");
                let version = async { version.part_of("", ()).await?.field("base_version").await };
                let version: Result<Value, _> = version.await;
                Some(Answer::result(version))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._handle_health",
        &[],
        |call| {
            Box::pin(async move {
                let version = "gateway.platforms.api_server:_hermes_version";
                let version: Result<Value, _> = ask(&call, version, json!([])).await;
                finish(version.map_err(Halt::from).map(|version| {
                    let body =
                        json!({"status": "ok", "platform": "hermes-agent", "version": version});
                    Reply::new(200, body)
                }))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._handle_models",
        &[NOW, PROFILE, MODEL, ROUTES],
        |call| Box::pin(async move { finish(models(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._handle_capabilities",
        &[MODEL, PAGES, KEY, FEATURES, ENDPOINTS],
        |call| Box::pin(async move { finish(abilities(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._handle_skills",
        &[],
        |call| {
            Box::pin(async move {
                let result = skills(&call).await;
                Some(result.unwrap_or_else(|error| {
                    failed("GET /v1/skills", &error, "Failed to enumerate skills")
                }))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._handle_toolsets",
        &[],
        |call| {
            Box::pin(async move {
                let result = toolsets(&call).await;
                Some(result.unwrap_or_else(|error| {
                    failed("GET /v1/toolsets", &error, "Failed to enumerate toolsets")
                }))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._handle_model_options",
        &[QUERY],
        |call| {
            Box::pin(async move {
                Some(match offers(&call).await {
                    Ok(answer) => answer,
                    Err(error) => {
                        let error = error.class_name();
                        tracing::error!("[Api_Server] GET /api/model/options failed: {error}");
                        let code = json!({"code": "model_options_failed"});
                        refused(500, "Failed to list model options.", code).into()
                    }
                })
            })
        },
    ),
];

/// A day in the time zone UTC.
fn day(time: f64) -> Option<String> {
    #[expect(clippy::cast_possible_truncation, reason = "only the second counts")]
    let time = DateTime::from_timestamp(time.floor() as i64, 0)?;
    Some(time.format("%Y-%m-%d").to_string())
}

/// `datetime.fromtimestamp(time, UTC).isoformat()`.
fn iso(time: f64) -> Option<String> {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "Python has no smaller part than a millionth of a second"
    )]
    let micros = (time.fract() * 1e6).round_ties_even() as i64 + time.trunc() as i64 * 1_000_000;
    let time = DateTime::from_timestamp_micros(micros)?;
    let has_part = time.timestamp_subsec_micros() > 0;
    let format = if has_part {
        "%Y-%m-%dT%H:%M:%S%.6f+00:00"
    } else {
        "%Y-%m-%dT%H:%M:%S+00:00"
    };
    Some(time.format(format).to_string())
}

/// `int(value)`. `None` is an error.
fn whole(value: &Value) -> Option<i64> {
    match value {
        Value::Bool(value) => Some((*value).into()),
        Value::String(text) => integer(text),
        #[expect(
            clippy::cast_possible_truncation,
            reason = "Python cuts the part off too"
        )]
        Value::Number(number) => number.as_i64().or_else(|| Some(number.as_f64()? as i64)),
        _ => None,
    }
}

fn all_tokens(usage: &Value) -> i64 {
    let tokens = usage.get("total_tokens").filter(|tokens| is_true(tokens));
    tokens.and_then(whole).unwrap_or_default().max(0)
}

/// 95 of 100 requests were not slower.
fn slowest(mut times: Vec<f64>) -> Option<f64> {
    times.sort_by(f64::total_cmp);
    let place = (times.len() * 95).div_ceil(100).saturating_sub(1);
    let time = times.get(place)?;
    format!("{time:.2}").parse().ok()
}

/// The runs that still work. A run that stops still works until the agent hears of it.
fn running(runs: &Map<String, Value>) -> usize {
    let work = ["queued", "running", "waiting_for_approval", "stopping"];
    let state = |run: &Value| {
        run.get("status")?
            .as_str()
            .map(|state| work.contains(&state))
    };
    runs.values().filter(|run| state(run) == Some(true)).count()
}

/// The numbers of the day.
struct Today {
    day: String,
    requests: i64,
    messages: i64,
    tokens: i64,
    /// How long each request took, in milliseconds.
    times: Vec<f64>,
}

impl Today {
    /// The saved numbers. They are zero if a new day began.
    fn read(call: &Call) -> Option<Self> {
        let day = day(call.need(NOW)?)?;
        let is_same = call.need::<String>(DAY)? == day;
        let number = |name| if is_same { call.need(name) } else { Some(0) };
        Some(Self {
            requests: number(REQUESTS)?,
            messages: number(MESSAGES)?,
            tokens: number(TOKENS)?,
            times: if is_same {
                call.need(TIMES)?
            } else {
                Vec::new()
            },
            day,
        })
    }

    /// The new values for the fields of the listener.
    fn fields(&self) -> Map<String, Value> {
        let fields = [
            (DAY, json!(self.day)),
            (REQUESTS, json!(self.requests)),
            (MESSAGES, json!(self.messages)),
            (TOKENS, json!(self.tokens)),
            (TIMES, json!(self.times)),
        ];
        let fields = fields.into_iter();
        let fields = fields.map(|(name, value)| (format!("self.{name}"), value));
        fields.collect()
    }

    fn save(&self, answer: Answer) -> Answer {
        let fields = self.fields().into_iter();
        fields.fold(answer, |answer, (name, value)| answer.changes(&name, value))
    }
}

/// The numbers of the listener, for the page of the settings and for the health of the gateway.
fn numbers(call: &Call) -> Option<Answer> {
    let today = Today::read(call)?;
    let time = |time: Option<f64>| match time {
        Some(time) => iso(time).map(Value::from),
        None => Some(Value::Null),
    };
    let runs: Map<String, Value> = call.need(RUNS)?;
    let turns: usize = call.need(IN_WORK)?;
    let given: Option<f64> = call.get("heartbeat_at")?;
    let seen = match given {
        Some(time) => Some(time),
        None => call.need(SEEN)?,
    };
    let numbers = json!({
        "host": call.need::<Value>(HOST)?,
        "port": call.need::<Value>(PORT)?,
        "active_runs": running(&runs) + turns,
        "stored_runs": runs.len(),
        "last_request_at": time(call.need(LAST)?)?,
        "last_heartbeat": time(seen)?,
        "metrics_today": {
            "day": today.day,
            "requests": today.requests,
            "messages": today.messages,
            "tokens": today.tokens,
            "latency_p95_ms": slowest(today.times.clone()),
        },
    });
    Some(today.save(numbers.into()))
}

/// Counts a finished request.
async fn record(call: &Call) -> Result<Value, Halt> {
    let mut today = or_python(Today::read(call))?;
    let seconds: f64 = or_python(call.get("latency_seconds"))?;
    let most: usize = or_python(call.need(MOST_TIMES))?;
    let now: f64 = or_python(call.need(NOW))?;
    let Plain(usage) = or_python(call.get("usage"))?;
    today.requests += 1;
    today.messages += 1;
    today.tokens += all_tokens(&usage);
    today.times.push((seconds * 1000.0).max(0.0));
    let old = today.times.len().saturating_sub(most);
    today.times.drain(..old);
    let mut fields = today.fields();
    fields.insert(format!("self.{LAST}"), now.into());
    let own = Object::argument("self");
    let publish = "_publish_runtime_status";
    let (published, _) = call
        .python_with::<Value>(fields, &own, publish, json!([]), json!({}))
        .await;
    published?;
    Ok(Value::Null)
}

/// Saves the numbers in the file of the gateway state. Other programs read them there.
async fn publish(call: &Call) -> Result<Value, HermesError> {
    let own = Object::argument("self");
    let now: f64 = call.need(NOW).unwrap_or_default();
    let mut seen = Map::new();
    seen.insert(format!("self.{SEEN}"), now.into());
    let (numbers, _) = call
        .python_with::<Value>(
            seen,
            &own,
            "_api_server_status_payload",
            json!([]),
            json!({}),
        )
        .await;
    let is_connected: bool = Live::argument(call, "self").field("is_connected").await?;
    let state = if is_connected {
        "connected"
    } else {
        "disconnected"
    };
    let named = json!({"platform_state": state, "platform_metrics": numbers?});
    let write = "_write_runtime_status_safe";
    call.python(&own, write, json!(["api_server_heartbeat"]), named)
        .await
}

/// Saves the numbers again and again, so that others see that the listener is alive.
async fn beat(call: &Call) -> Result<Value, Halt> {
    let own = Live::argument(call, "self");
    let pause: f64 = or_python(call.need(PAUSE))?;
    while own.field("is_connected").await? {
        own.call::<Value>("_publish_runtime_status", json!([]))
            .await?;
        if !own.field::<bool>("is_connected").await? {
            break;
        }
        tokio::time::sleep(Duration::from_secs_f64(pause)).await;
    }
    Ok(Value::Null)
}

/// A setting of the listener in `config.yaml`.
async fn setting(call: &Call, key: &str, default: i64) -> Result<Value, HermesError> {
    let config = Live::name(call, "hermes_cli.config:load_config");
    let config = config.make("", json!([])).await?;
    let args = json!([config, "gateway", "api_server", key]);
    let get = Object::name("hermes_cli.config:cfg_get");
    call.python(&get, "", args, json!({"default": default}))
        .await
}

/// The refusal of a request when too many run already.
async fn too_many(call: &Call) -> Result<Value, Halt> {
    let most: i64 = or_python(call.need(MOST_RUNS))?;
    if most <= 0 {
        return Ok(Value::Null);
    }
    let work: i64 = tell(call, "self", "active_agent_work_count", json!([])).await?;
    // The place of this request does not count.
    let own: Value = call.need(PLACE).unwrap_or_default();
    let own = own.get("active").is_some_and(is_true);
    if work - i64::from(own) < most {
        return Ok(Value::Null);
    }
    let named = json!({
        "err_type": "rate_limit_error", "code": "rate_limit_exceeded", "headers": {"Retry-After": "1"},
    });
    let message = format!("Too many concurrent runs (max {most})");
    Ok(refused(429, &message, named))
}

/// The models of the listener: its own name, and the names from the settings.
async fn models(call: &Call) -> Result<Reply, Halt> {
    let profile: Option<String> = or_python(call.need(PROFILE))?;
    let own: Value = if profile.is_some_and(|profile| !profile.is_empty()) {
        tell(call, "self", "_resolve_model_name", json!([""])).await?
    } else {
        or_python(call.need(MODEL))?
    };
    #[expect(
        clippy::cast_possible_truncation,
        reason = "`OpenAI` sends whole seconds"
    )]
    let now = or_python(call.need::<f64>(NOW))? as i64;
    let model = |id: &Value, root: &Value, parent: &Value| {
        json!({
            "id": id, "object": "model", "created": now, "owned_by": "hermes", "permission": [], "root": root,
            "parent": parent,
        })
    };
    let mut models = vec![model(&own, &own, &Value::Null)];
    let Plain(routes) = or_python(call.need(ROUTES))?;
    for (alias, route) in or_python(routes.as_object())? {
        let alias = Value::from(alias.as_str());
        if alias != own {
            models.push(model(&alias, route.get("model").unwrap_or(&alias), &own));
        }
    }
    Ok(Reply::new(200, json!({"object": "list", "data": models})))
}

/// What the listener can do, for programs that adapt to it.
async fn abilities(call: &Call) -> Result<Reply, Halt> {
    let own = Object::argument("self");
    let keys = Object::name("gateway.platforms.api_server_runs:_idempotency_capabilities");
    let store = Object::name("gateway.platforms.api_server:RunIdempotencyStore");
    let named = json!({"store_type": store});
    let keys: Value = call.python(&keys, "", json!([own]), named).await?;
    let queue = Live::argument(call, "self");
    let queue = queue.child("gateway_runner.session_authority").await?;
    let mut features = json!({
        "chat_completions": true, "chat_completions_streaming": true, "responses_api": true,
        "responses_streaming": true, "run_submission": true, "runs_idempotency": keys,
    });
    let features = or_python(features.as_object_mut())?;
    features.extend(or_python(call.need::<Map<_, _>>(FEATURES))?);
    let mut add = |name: &str, value: bool| features.insert(name.to_owned(), value.into());
    add("run_unknown_resolution", queue.is_some());
    add("cors", is_true_need(call, PAGES)?);
    let mut endpoints = Map::new();
    let table: Value = or_python(call.need(ENDPOINTS))?;
    for row in or_python(members(&table))? {
        let Some([Value::String(name), address]) = members(row).map(Vec::as_slice) else {
            return Err(Halt::ForPython);
        };
        let (method, path) = match or_python(members(address))?.as_slice() {
            [method, path] => (method, path),
            [method, path, Value::String(feature)] => {
                if !features.get(feature).is_some_and(is_true) {
                    continue;
                }
                (method, path)
            }
            _ => return Err(Halt::ForPython),
        };
        endpoints.insert(name.clone(), json!({"method": method, "path": path}));
    }
    let description = "The API server creates a server-side Hermes AIAgent; tools execute on the API-server host \
                       unless a future explicit split-runtime mode is enabled.";
    let body = json!({
        "object": "hermes.api_server.capabilities",
        "platform": "hermes-agent",
        "model": or_python(call.need::<Value>(MODEL))?,
        "auth": {"type": "bearer", "required": is_true_need(call, KEY)?},
        "runtime": {
            "mode": "server_agent", "tool_execution": "server", "split_runtime": false,
            "description": description,
        },
        "features": features,
        "endpoints": endpoints,
    });
    Ok(Reply::new(200, body))
}

fn is_true_need(call: &Call, name: &str) -> Result<bool, Halt> {
    let Truth(value) = or_python(call.need(name))?;
    Ok(value)
}

/// The answer with a value that can be an object of Python.
fn list(body: &Value) -> Answer {
    json!(Made::by("aiohttp.web:json_response", [body], json!({}))).into()
}

/// The answer after a problem that the client cannot solve.
fn failed(address: &str, error: &HermesError, message: &str) -> Answer {
    tracing::error!("{address} failed: {}", error.class_name());
    refused(500, message, json!({"err_type": "server_error"})).into()
}

/// All skills, also the ones that are switched off.
async fn skills(call: &Call) -> Result<Answer, HermesError> {
    let find = Live::name(call, "tools.skills_tool:find_all_skills");
    let found = find
        .make_named("", json!([]), json!({"skip_disabled": false}))
        .await?;
    let sort = find.other("tools.skills_tool:sort_skills");
    let skills = sort.make("", json!([found])).await?;
    Ok(list(&json!({"object": "list", "data": skills})))
}

/// The groups of tools, with the names of their tools.
async fn toolsets(call: &Call) -> Result<Answer, HermesError> {
    let config = Live::name(call, "hermes_cli.config:load_config");
    let config = config.make("", json!([])).await?;
    let config = json!(config);
    let enabled = Object::name("tools.toolsets:_get_platform_tools");
    let named = json!({"include_default_mcp_servers": false});
    let enabled: Value = call
        .python(&enabled, "", json!([config, "api_server"]), named)
        .await?;
    let account = Live::name(
        call,
        "hermes_cli.tools_config:get_nous_subscription_features",
    );
    let account = account.make("", json!([config])).await?;
    let sets = "hermes_cli.tools_config:_get_effective_configurable_toolsets";
    let sets: Vec<Tuple<(String, Value, Value)>> = ask(call, sets, json!([])).await?;
    let has_keys = Object::name("hermes_cli.tools_config:_toolset_has_keys");
    let mut result = Vec::new();
    for Tuple {
        items: (name, label, description),
    } in sets
    {
        let tools: Value = ask(call, "tools.toolsets:resolve_toolset", json!([name]))
            .await
            .unwrap_or_default();
        let tools = members(&tools).into_iter().flatten();
        let tools: BTreeSet<_> = tools.filter_map(Value::as_str).collect();
        let is_enabled = members(&enabled).is_some_and(|sets| sets.iter().any(|set| *set == name));
        let is_ready: Value = call
            .python(
                &has_keys,
                "",
                json!([name, config]),
                json!({"features": account}),
            )
            .await?;
        result.push(json!({
            "name": name, "label": label, "description": description, "enabled": is_enabled,
            "configured": is_ready, "tools": tools,
        }));
    }
    let body = json!({"object": "list", "platform": "api_server", "data": result});
    Ok(list(&body))
}

/// The models of each provider, as the page of the settings shows them.
async fn offers(call: &Call) -> Result<Answer, HermesError> {
    let query: Map<String, Value> = call.need(QUERY).unwrap_or_default();
    let get = |name, default| {
        query
            .get(name)
            .map_or(default, |value| as_bool(value, default))
    };
    let named = json!({
        "include_unconfigured": get("include_unconfigured", true), "refresh": get("refresh", false),
    });
    // It can ask the providers for their prices, so it does not run on the event loop.
    let thread = Live::name(call, "asyncio:to_thread");
    let context = Object::name("hermes_cli.inventory:load_picker_context");
    let context = thread.make("", json!([context])).await?;
    let build = Object::name("hermes_cli.inventory:build_model_options_payload");
    let offers = thread
        .make_named("", json!([build, context]), named)
        .await?;
    Ok(list(&json!(offers)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_written_as_in_python() {
        assert_eq!(iso(0.0).as_deref(), Some("1970-01-01T00:00:00+00:00"));
        let time = iso(1_700_000_000.123_456_7);
        assert_eq!(time.as_deref(), Some("2023-11-14T22:13:20.123457+00:00"));
        assert_eq!(day(1_700_000_000.9).as_deref(), Some("2023-11-14"));
    }

    #[test]
    fn a_few_slow_requests_do_not_count() {
        let mut times = vec![1.0; 19];
        times.push(500.0);
        assert_eq!(slowest(times), Some(1.0));
        assert_eq!(slowest(vec![1.005, 2.675]), Some(2.67));
        assert_eq!(slowest(Vec::new()), None);
    }
}
