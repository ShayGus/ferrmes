//! What the program of a client can do: whether it answers questions of the gateway, whether it is the Desktop app on this
//! computer, and whether the agent can use the computer of the person. The program says so at the start of its connection.

use serde::Serialize;
use serde_json::{Map, Value, json};

use super::has;
use crate::gateway::{
    busy::{NONE, made},
    commands::step::{Step, is_a},
    python::is_true,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::Tuple,
    },
};

const REFUSED: &str = "tui_gateway.connection_capabilities:ClientCapabilitiesRefused";
/// What a client can still change while the gateway ends.
const AT_THE_END: [&str; 3] = ["server_requests", "client", "device"];

pub(super) const RULES: &[Rule] = &[
    flow!(
        "tui_gateway.connection_capabilities:owner_draining",
        |call| async {
            let draining = Live::argument(call, "draining");
            let mark = "gateway.user_device_bridge:owner_draining";
            draining.made_by(mark, [&draining]).await
        }
    ),
    flow!(
        "tui_gateway.connection_capabilities:_owner_is_draining",
        |call| async { is_ending(&Live::name(call, "builtins:len")).await }
    ),
    plain!(
        "tui_gateway.connection_capabilities:_draining_declaration",
        &[],
        |call, params: Map<String, Value>| at_the_end(&params)
    ),
    flow!(
        "tui_gateway.connection_capabilities:ClientCapabilitiesRefused.__init__",
        |call, problem: Value| async {
            let refusal = Live::argument(call, "self");
            refusal.set("problem", &problem).await?;
            let text = format!("client {}", crate::gateway::python::str_of(&problem));
            refusal
                .function::<()>("builtins:ValueError.__init__", (&refusal, text))
                .await
        }
    ),
    flow!(
        "tui_gateway.connection_capabilities:_caps_order_map",
        |call| async { orders(&Live::argument(call, "transport")).await }
    ),
    flow!(
        "tui_gateway.connection_capabilities:_is_fresh_cap",
        |call, key: String, order: Option<Tuple<(f64, i64)>>| async {
            let orders = Live::optional(call, "orders");
            is_fresh(orders.as_ref(), order.as_ref(), &key).await
        }
    ),
    flow!(
        "tui_gateway.connection_capabilities:_device_descriptor",
        |call| async { device(&Live::argument(call, "raw")).await }
    ),
    flow!(
        "tui_gateway.connection_capabilities:apply_client_capabilities",
        |call, params: Map<String, Value>| async {
            let client = Live::argument(call, "transport");
            declare(&client, params).await
        }
    ),
];

async fn is_ending(any: &Live<'_>) -> Step<bool> {
    let ending = any.other("gateway.user_device_bridge:_owner_draining");
    ending.call("get", NONE).await
}

fn at_the_end(params: &Map<String, Value>) -> Map<String, Value> {
    let known = AT_THE_END.iter().filter_map(|name| {
        let value = params.get(*name)?;
        Some(((*name).to_owned(), value.clone()))
    });
    known.collect()
}

/// When the client said each of its values. Two messages of a client can overtake each other here.
async fn orders<'a>(client: &Live<'a>) -> Step<Option<Live<'a>>> {
    if let Some(orders) = client.child("_capabilities_order").await?
        && orders.is_one_of(&["builtins:dict"]).await?
    {
        return Ok(Some(orders));
    }
    let orders = client.other("builtins:dict").part_of("", NONE).await?;
    match client.set("_capabilities_order", &orders).await {
        Err(error) => {
            let classes = ["builtins:AttributeError", "builtins:TypeError"];
            if is_a(client, &error, &classes).await? {
                Ok(None)
            } else {
                Err(error)
            }
        }
        Ok(()) => Ok(Some(orders)),
    }
}

/// Whether the client did not say something newer for this value.
async fn is_fresh(
    orders: Option<&Live<'_>>,
    order: Option<&Tuple<(f64, i64)>>,
    key: &str,
) -> Step<bool> {
    let (Some(orders), Some(order)) = (orders, order) else {
        return Ok(true);
    };
    let last: Option<Tuple<(f64, i64)>> = orders.call("get", [key]).await?;
    if last.is_some_and(|last| order.items < last.items) {
        return Ok(false);
    }
    orders.put("", key, order).await?;
    Ok(true)
}

/// The computer of the person as the client describes it. `None` takes it away.
async fn device(raw: &Live<'_>) -> Step<Option<Value>> {
    if raw.field::<Value>("").await?.is_null() {
        return Ok(None);
    }
    let kinds = ["UserDeviceDescriptor", "UserDeviceOff"]
        .map(|kind| raw.other(&format!("tui_gateway.contracts.liveness:{kind}")));
    let kinds = made("operator:or_", &kinds);
    let check = raw
        .other("pydantic:TypeAdapter")
        .part_of("", [kinds])
        .await?;
    match check.part_of("validate_python", [raw]).await {
        Ok(device) => device.call("model_dump", NONE).await.map(Some),
        Err(error) if is_a(raw, &error, &["pydantic:ValidationError"]).await? => {
            let count = made("operator:methodcaller", &["error_count"]);
            let count: i64 = raw.function("operator:call", (count, &error)).await?;
            let problem = format!("device is malformed ({count} problem(s))");
            Err(refused(raw, problem).await?.because(&error))
        }
        Err(error) => Err(error),
    }
}

/// The error for a wrong value. Nothing of the message counts then.
async fn refused(any: &Live<'_>, problem: impl Serialize) -> Step<HermesError> {
    let error = any.other(REFUSED).part_of("", [problem]).await?;
    Ok(HermesError::made(REFUSED, &error))
}

/// Takes what a client says about itself. A client can say one value alone, and the others stay.
async fn declare(client: &Live<'_>, params: Map<String, Value>) -> Step<Value> {
    let mut device = None;
    if params.contains_key("device") {
        let all = client.given("params");
        let raw = all.make("__getitem__", ["device"]).await?;
        device = Some(match raw {
            Some(raw) => {
                let check = "tui_gateway.connection_capabilities:_device_descriptor";
                client.function::<Value>(check, [raw]).await?
            }
            None => Value::Null,
        });
    }
    let has_identity = has(client, "client_identity").await?;
    let mut identity = None;
    if let Some(said) = params.get("client").filter(|_| has_identity) {
        let check = "gateway.session_client:client_problem";
        let problem: Value = client.function(check, [said]).await?;
        if is_true(&problem) {
            return Err(refused(client, problem).await?);
        }
        let write = "gateway.session_client:normalized_client";
        identity = Some(client.function::<Value>(write, [said]).await?);
    }
    let params = if is_ending(client).await? {
        at_the_end(&params)
    } else {
        params
    };
    let now = "gateway.session_presence:current_receipt_order";
    let order: Option<Tuple<(f64, i64)>> = client.function(now, NONE).await?;
    let orders = match order {
        Some(_) => orders(client).await?,
        None => None,
    };
    let is_new = async |key: &str| {
        Ok::<_, HermesError>(
            params.contains_key(key) && is_fresh(orders.as_ref(), order.as_ref(), key).await?,
        )
    };
    if let Some(identity) = identity
        && is_fresh(orders.as_ref(), order.as_ref(), "client").await?
    {
        client.set("client_identity", identity).await?;
    }
    if is_new("server_requests").await? {
        let answers = params.get("server_requests").is_some_and(is_true);
        let note = "tui_gateway.server_requests:advertise";
        client.function::<()>(note, (client, answers)).await?;
    }
    // A connection without this field, such as the one of the terminal program itself, has no person and no computer.
    let has_person = has(client, "auth_identity").await?;
    if has_person && is_new("device").await? {
        let declare = "gateway.user_device_bridge:declare";
        client.function::<Value>(declare, (client, device)).await?;
    }
    if has_person && is_new("desktop_local").await? {
        let is_here = "hermes_cli.process_identity:local_desktop_client";
        let said = params.get("desktop_local");
        let person = client.child("auth_identity").await?;
        let is_here: Value = client.function(is_here, (person, said)).await?;
        client.set("desktop_local", &is_here).await?;
        if is_true(&is_here) {
            let begin = client
                .given_or_none("on_desktop_boot")
                .unwrap_or_else(|| client.other("tui_gateway.server:begin_local_desktop_boot"));
            begin.call::<Value>("", NONE).await?;
        }
    }
    of_gateway(client).await
}

/// What this gateway can do for the client.
async fn of_gateway(client: &Live<'_>) -> Step<Value> {
    let requests = client.other("tui_gateway.contracts.registry:SERVER_REQUESTS");
    let requests: Vec<String> = client.function("builtins:sorted", [requests]).await?;
    let presence = client.child("client_presence").await?;
    let reads_client = match &presence {
        Some(presence) => has(presence, "read_client").await?,
        None => false,
    };
    let has_authority: Option<Value> = client.known_field("has_session_authority").await?;
    let has_authority = has_authority.as_ref().is_some_and(is_true);
    Ok(json!({
        "server_requests": requests,
        "declines_not_shown": true,
        "canonical_clarify_batch": true,
        "client_activity": presence.is_some(),
        "client_activity_connection": reads_client,
        "project_sessions_paging": true,
        "device_bridge": true,
        // The older server does not know the profile of a request, so there the app uses its strictest setting.
        "device_bridge_profiles": has_authority,
        "device_bridge_connections": has_authority,
    }))
}
