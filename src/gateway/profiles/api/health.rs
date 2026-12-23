//! The long answer about the health of the gateway, for the dashboard.

use serde_json::{Map, Value, json};

use crate::gateway::{
    profiles::http::{Halt, Made, all_of, ask, finish, part_of},
    python::is_true,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        values::{Object, Tuple},
    },
};

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[Rule::flow(
    "gateway.platforms.api_server:APIServerAdapter._handle_health_detailed",
    &[],
    |call| Box::pin(async move { finish(show(&call).await) }),
)];

/// A function of `gateway.status` for a state that Python gets with this answer.
fn status(name: &'static str, args: Value) -> Value {
    json!(Made::by(name, args, json!({})))
}

async fn show(call: &Call) -> Result<Value, Halt> {
    let own = Live::argument(call, "self");
    let state: Value = ask(call, "gateway.status:read_runtime_status", json!([])).await?;
    let state = match state {
        Value::Object(state) => state,
        state if !is_true(&state) => Map::new(),
        _ => return Err(Halt::ForPython),
    };
    let get = |name: &str| state.get(name).cloned().unwrap_or_default();
    let working = state
        .get("active_agents")
        .cloned()
        .unwrap_or_else(|| 0.into());
    let working = status("gateway.status:parse_active_agents", json!([working]));
    // The file with the state can be old, so the numbers of this listener come from memory.
    let now = Made::by("time:time", json!([]), json!({}));
    let [working, numbers, is_open] = all_of(
        call,
        [
            working,
            json!(Made::by(
                "operator:call",
                [part_of(&own, "_api_server_status_payload")],
                json!({"heartbeat_at": now})
            )),
            part_of(&own, "is_connected"),
        ],
    )
    .await?;
    let mut apps = match get("platforms") {
        Value::Object(apps) => apps,
        _ => Map::new(),
    };
    let mut here = match apps.get("api_server") {
        Some(Value::Object(here)) => here.clone(),
        None => Map::new(),
        Some(_) => return Err(Halt::ForPython),
    };
    let word = if is_true(&is_open) {
        "connected"
    } else {
        "disconnected"
    };
    here.entry("state").or_insert_with(|| word.into());
    here.insert("metrics".to_owned(), numbers.clone());
    apps.insert("api_server".to_owned(), here.into());
    let ready = readiness(call, &own, &state).await?;
    let gateway = get("gateway_state");
    let flags = json!({"gateway_running": true, "gateway_state": gateway});
    let mut busy = flags.clone();
    busy["active_agents"] = working.clone();
    let part = |name: &str| numbers.get(name).cloned().unwrap_or_default();
    let version = "gateway.platforms.api_server:_hermes_version";
    let time = json!([get("updated_at")]);
    let body = json!({
        "status": ready.get("status"), "readiness": ready, "platform": "hermes-agent",
        "version": status(version, json!([])), "gateway_state": gateway, "platforms": apps, "api_server": numbers,
        "metrics_today": part("metrics_today"), "last_heartbeat": part("last_heartbeat"), "active_agents": working,
        "gateway_busy": Made::by("gateway.status:derive_gateway_busy", json!([]), busy),
        "gateway_drainable": Made::by("gateway.status:derive_gateway_drainable", json!([]), flags),
        "exit_reason": get("exit_reason"), "updated_at": status("gateway.status:normalize_updated_at", time),
        "pid": status("gateway.platforms.api_server:os.getpid", json!([])),
    });
    let answer = Made::by("aiohttp.web:json_response", [body], json!({}));
    Ok(json!(answer))
}

/// Whether the gateway can work. The check waits for the disk, so a thread does it.
async fn readiness(
    call: &Call,
    own: &Live<'_>,
    state: &Map<String, Value>,
) -> Result<Value, HermesError> {
    let work: Tuple<(Value, Value, Value)> = own.call("_readiness_work_counts", ()).await?;
    let (runs, programs, helpers) = work.items;
    let check = Object::name("gateway.platforms.api_server:collect_runtime_readiness");
    let named = json!({
        "configured_model": Made::by("gateway.run:_resolve_gateway_model", json!([]), json!({})),
        "runtime_status": state, "active_api_runs": runs, "process_completion_queue_depth": programs,
        "active_delegations": helpers,
    });
    Live::name(call, "asyncio:to_thread")
        .call_named("", [check], named)
        .await
}
