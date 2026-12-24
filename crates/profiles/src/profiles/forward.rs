//! A request that another gateway of this computer must answer, because the profile belongs to it.

use serde_json::{Value, json};

use crate::{
    access::ask::{Done, must},
    busy::made,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::flow,
        values::Object,
    },
    turn::tools::{give_this, given, named_of, with_all},
};

macro_rules! forward {
    ($name:literal) => {
        concat!("tui_gateway.owner_forward:", $name)
    };
}

macro_rules! client {
    ($name:literal) => {
        concat!("hermes_cli.gateway_client:", $name)
    };
}

const ASK: &str = forward!("forward_rpc.<locals>.call");

pub(super) const RULES: &[Rule] = &[
    flow!(forward!("connect_owner"), |call| connect(call)).keeps(&["endpoint"]),
    flow!(forward!("forward_rpc"), |call| async {
        // The answer can have a whole file, as text. A file has a limit, and the rest is for the names around it.
        let near = Live::name(call, ASK);
        let most = "gateway.hosted_room_attachments:MAX_ATTACHMENT_BYTES";
        let most: u64 = near.other(most).field("").await?;
        let known = json!({
            "home": given("home"), "endpoint": given("endpoint"), "method": given("method"),
            "params": given("params"), "frame": most.div_ceil(3) * 4 + (1 << 20),
        });
        let work = must(near.callback(ASK, known, &[]).await?)?;
        let work = work.later("", ()).await?;
        near.made_by("asyncio:run", [work]).await
    })
    .keeps(&["endpoint", "params"]),
    flow!(ASK, |call| async {
        let connect = Live::name(call, forward!("connect_owner"));
        let named = json!({"scope": "host", "max_size": given("frame")});
        let scope = connect
            .open("", (given("home"), given("endpoint")), named)
            .await?;
        let client = scope.object()?;
        let named = named_of(&client.given("params")).await?.into();
        let done = client.make_named("rpc", [given("method")], named).await;
        scope.leave(done).await
    })
    .keeps(&["endpoint", "params"]),
];

/// The connection to the gateway that serves this home, with a ticket of this home.
async fn connect(call: &Call) -> Done<()> {
    let near = Live::name(call, client!("GatewayClient"));
    let most = match call.get::<Value>("max_size") {
        Some(most) if !most.is_null() => most,
        _ => json!(Object::name(client!("DEFAULT_MAX_FRAME_BYTES"))),
    };
    let ticket = near.other("asyncio:to_thread");
    let make = Object::name(client!("_session_ticket"));
    let args = (make, given("home"), given("endpoint"));
    let ticket = ticket.make_named("", args, json!({"scope": given("scope")}));
    let target = near.other(client!("gateway_ws_target"));
    let target = target
        .part_of("", (given("endpoint"), ticket.await?))
        .await?;
    let part = |place: usize| made("operator:getitem", &(&target, place));
    let alive = near.other(client!("gateway_owner_keepalive"));
    let alive = named_of(&alive.part_of("", [part(0)]).await?).await?;
    // The other gateway is on this computer, so the connection never goes through a proxy.
    let named = json!({
        "subprotocols": part(1), "open_timeout": 10, "proxy": null, "max_size": most,
    });
    let dial = near.other("websockets.asyncio.client:connect");
    let socket = dial
        .open("", [part(0)], with_all(named, alive.into()))
        .await?;
    let done = talk(call, &near, &socket.object()?).await;
    socket.leave(done).await
}

async fn talk(call: &Call, client: &Live<'_>, socket: &Live<'_>) -> Done<()> {
    let own: Value = socket.field("subprotocol").await?;
    let wanted: Value = client
        .other(client!("GATEWAY_WS_PROTOCOL"))
        .field("")
        .await?;
    if own != wanted {
        return Err(HermesError::new(
            forward!("OwnerUnavailable"),
            "the gateway answered with another protocol",
        ));
    }
    let scope = client.open("", [socket], json!({})).await?;
    let done = give_this(call, scope.object()?).await;
    scope.leave(done).await
}
