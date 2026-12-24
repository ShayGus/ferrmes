//! One client from its first message to its last one: the greeting, each message that comes in, and the end.

use serde_json::{Value, json};

use super::{
    has,
    lanes::{SEND_FAILED, add_one, is_end},
    log, log_error, own,
};
use crate::gateway::{
    busy::{NONE, made},
    commands::step::{Step, except, is_a},
    python::{first_letters, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
    },
};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "tui_gateway.ws:_touch_dashboard_client_marker",
        |call| async {
            let path = Live::argument(call, "path");
            let forget = path.other("tui_gateway.ws:_dashboard_client_touch_pending.discard");
            own(&path, "_dashboard_client_touch_lock")
                .hold("", forget.call::<()>("", [&path]))
                .await?;
            path.function::<()>(
                "gateway.scale_to_zero:touch_dashboard_client_heartbeat",
                [&path],
            )
            .await
        }
    ),
    flow!(
        "tui_gateway.ws:_note_dashboard_client_activity",
        |call, force: bool| async {
            note(
                &Live::name(call, "tui_gateway.ws:_dashboard_client_touch_lock"),
                force,
            )
            .await
        }
    ),
    flow!("tui_gateway.ws:_ws_peer_label", |call| async {
        let Some(client) = Live::argument(call, "ws").child("client").await? else {
            return Ok("unknown".to_owned());
        };
        let host = client.child("host").await?;
        let host: Value = match host {
            Some(host) if host.is_true().await? => host.field("").await?,
            _ => "unknown".into(),
        };
        let port = client.known_field::<Value>("port").await?;
        Ok(match port.filter(|port| !port.is_null()) {
            Some(port) => format!("{}:{}", str_of(&host), str_of(&port)),
            None => str_of(&host),
        })
    }),
    plain!(
        "tui_gateway.ws:_is_unknown_method",
        &[],
        |call, resp: Value| is_unknown_method(&resp)
    ),
    flow!("tui_gateway.ws:_disable_nagle", |call| async {
        let socket = Live::argument(call, "ws");
        if let Err(error) = except(send_at_once(&socket).await)? {
            log(&socket, "debug", ("ws TCP_NODELAY skip: %s", error)).await?;
        }
        Ok(())
    }),
    flow!("tui_gateway.ws:_authority_connection", |call| async {
        let socket = Live::argument(call, "ws");
        let mut gateway = None;
        if let Some(scope) = socket.child("scope").await?
            && scope.is_true().await?
        {
            gateway = scope.make("get", ["hermes.session_authority"]).await?;
        }
        let gateway = match gateway {
            Some(gateway) if gateway.is_true().await? => gateway,
            _ => match socket.child("app.state.session_authority").await? {
                Some(gateway) => gateway,
                None => return Ok(None),
            },
        };
        let who = socket.given_or_none("auth_identity");
        let who = match who {
            Some(who) if who.is_true().await? => json!(who),
            _ => json!({}),
        };
        let named = json!({"operator": socket.given("operator")});
        socket
            .other("gateway.session_controls:AuthorityConnection")
            .make_named("", (gateway, socket.given("transport"), who), named)
            .await
    }),
    flow!("tui_gateway.ws:_dispatch_request", |call| async {
        dispatch(&Live::argument(call, "transport")).await
    })
    .keeps(&["req"]),
    flow!(
        "tui_gateway.ws:_dispatch_authority",
        |call, req_method: Value| async {
            let gateway = Live::argument(call, "authority_connection");
            dispatch_to_gateway(&gateway, &req_method).await
        }
    )
    .keeps(&["req"]),
    flow!("tui_gateway.ws:_start_backend_liveness", |call| async {
        let server = Live::name(call, "tui_gateway.ws:server");
        for (start, what) in [
            (
                "_start_backend_heartbeat_refresher",
                "backend heartbeat refresher start",
            ),
            (
                "_schedule_startup_orphan_sweep",
                "startup orphan sweep scheduling",
            ),
            (
                "_start_cache_expiry_compactor",
                "cache-expiry compactor start",
            ),
        ] {
            if let Err(error) = except(server.call::<Value>(start, NONE).await)? {
                log_error(&server, "warning", ("%s failed", what), &error).await?;
            }
        }
        Ok(())
    }),
    flow!("tui_gateway.ws:handle_ws", |call| async {
        serve(&Live::argument(call, "ws")).await
    }),
];

/// Tells a gateway that can sleep that somebody looks at it. The file is written by another thread, and not at each
/// message.
async fn note(lock: &Live<'_>, force: bool) -> Step<()> {
    const PENDING: &str = "_dashboard_client_touch_pending";
    let module = super::module(lock, "tui_gateway.ws").await?;
    let now: f64 = own(lock, "time.monotonic").call("", NONE).await?;
    let check = async {
        let before: f64 = module.field("_dashboard_client_touched_at").await?;
        let pause: f64 = module
            .field("_DASHBOARD_CLIENT_TOUCH_MIN_INTERVAL_S")
            .await?;
        if !force && now - before < pause {
            return Ok(false);
        }
        module.set("_dashboard_client_touched_at", now).await?;
        Ok(true)
    };
    if !lock.hold("", check).await? {
        return Ok(());
    }
    let pending = own(lock, PENDING);
    let mut path = None;
    let work = async {
        // The home of the process, and not the one of the profile: the watcher reads it there.
        let home = "gateway.scale_to_zero:dashboard_client_heartbeat_path";
        let file = lock.other(home).make("", NONE).await?;
        path.clone_from(&file);
        let first = async {
            if pending.call("__contains__", [&file]).await? {
                return Ok(false);
            }
            pending.call::<()>("add", [&file]).await?;
            Ok(true)
        };
        if lock.hold("", first).await? {
            let write = own(lock, "_touch_dashboard_client_marker");
            own(lock, "_dashboard_client_touch_pool")
                .later("submit", (write, &file))
                .await?;
        }
        Ok(())
    }
    .await;
    if let Err(error) = except(work)? {
        // The gateway stops and takes no work. The next one must not wait for this one.
        pending.call::<()>("discard", [path]).await?;
        let line = ["dashboard client heartbeat touch failed"];
        log_error(lock, "debug", line, &error).await?;
    }
    Ok(())
}

fn is_unknown_method(response: &Value) -> bool {
    response["error"]["code"].as_f64() == Some(-32601.0)
}

/// Small messages go out at once, and the computer finds out when the client is gone without a word.
async fn send_at_once(socket: &Live<'_>) -> Step<()> {
    let mut transport = None;
    if let Some(scope) = socket.child("scope").await?
        && scope.is_true().await?
        && let Some(more) = scope.make("get", ["extensions"]).await?
        && more.is_true().await?
    {
        transport = more.make("get", ["transport"]).await?;
    }
    let transport = match transport {
        Some(transport) if transport.is_true().await? => Some(transport),
        _ => socket.child("transport").await?,
    };
    let Some(transport) = transport else {
        return Ok(());
    };
    let Some(raw) = transport.make("get_extra_info", ["socket"]).await? else {
        return Ok(());
    };
    let names = own(socket, "socket");
    let mut options = vec![
        ("IPPROTO_TCP", "TCP_NODELAY", 1),
        ("SOL_SOCKET", "SO_KEEPALIVE", 1),
    ];
    if has(&names, "TCP_KEEPIDLE").await? {
        options.push(("IPPROTO_TCP", "TCP_KEEPIDLE", 30));
        options.push(("IPPROTO_TCP", "TCP_KEEPINTVL", 10));
        options.push(("IPPROTO_TCP", "TCP_KEEPCNT", 3));
    } else if has(&names, "TCP_KEEPALIVE").await? {
        options.push(("IPPROTO_TCP", "TCP_KEEPALIVE", 30));
    }
    for (level, name, value) in options {
        let number = |name: &str| own(socket, &format!("socket.{name}"));
        let args = (number(level), number(name), value);
        raw.call::<Value>("setsockopt", args).await?;
    }
    Ok(())
}

/// Gives a request to the gateway, or to the older server if there is no gateway here.
async fn dispatch<'a>(client: &Live<'a>) -> Step<Option<Live<'a>>> {
    let request = client.given("req");
    let gateway = client.given_or_none("authority_connection");
    if gateway.is_some() {
        let answer = client.other("tui_gateway.server_requests:resolve_pinned_response");
        if answer
            .part_of("", (&request, client))
            .await?
            .is_true()
            .await?
        {
            return Ok(None);
        }
    }
    let is_desktop: Option<Value> = client.known_field("desktop_local").await?;
    let desktop = client.other("hermes_cli.process_identity:serving_local_desktop");
    let work = async {
        let Some(gateway) = gateway else {
            let work = own(client, "server.dispatch");
            let run = own(client, "asyncio.to_thread");
            return run.make("", (work, &request, client)).await;
        };
        let runner = gateway.child("authority.runner").await?;
        let is_ending = match runner {
            Some(runner) => match runner.child("_draining").await? {
                Some(ending) => ending.is_true().await?,
                None => false,
            },
            None => false,
        };
        let method = client.given("req_method");
        let answer = async {
            own(client, "_dispatch_authority")
                .make("", (&gateway, &request, method, client))
                .await
        };
        client
            .other("tui_gateway.connection_capabilities:owner_draining")
            .within("", [is_ending], answer)
            .await
    };
    desktop
        .within("", [is_desktop.unwrap_or(false.into())], work)
        .await
}

/// The answer of the gateway. A method that only the older server has goes there, if this client may use it.
async fn dispatch_to_gateway<'a>(gateway: &Live<'a>, method: &Value) -> Step<Option<Live<'a>>> {
    let request = gateway.given("req");
    let response = gateway.make("dispatch", [&request]).await?;
    let actor = gateway.part("actor").await?;
    let is_unknown = own(gateway, "_is_unknown_method");
    if !is_unknown.call("", [&response]).await? {
        return Ok(response);
    }
    let server = own(gateway, "server");
    let is_there: bool = server.call("_methods.__contains__", [method]).await?;
    let may = own(gateway, "legacy_fallback_allowed");
    if !is_there || !may.call("", (&actor, method)).await? {
        return Ok(response);
    }
    let work = own(gateway, "dispatch_legacy");
    let args = (work, server, request, gateway.given("transport"), actor);
    own(gateway, "asyncio.to_thread").make("", args).await
}

/// The numbers of a connection for the last line in its log.
#[derive(Default)]
struct Count {
    messages: usize,
    parse_errors: usize,
}

async fn serve(socket: &Live<'_>) -> Step<()> {
    let label = own(socket, "_ws_peer_label");
    let peer: Value = label.call("", [socket]).await?;
    let lanes = own(socket, "_WSDispatchLanes").part_of("", [&peer]).await?;
    let mut count = Count::default();
    let result = connection(socket, &lanes, &peer, &mut count).await;
    // This comes also after a cancel.
    end(socket, &lanes, &peer, &count).await?;
    match result {
        Err(error) if is_end(&error) => Ok(()),
        result => result,
    }
}

async fn connection(
    socket: &Live<'_>,
    lanes: &Live<'_>,
    peer: &Value,
    count: &mut Count,
) -> Step<()> {
    let protocol = socket.given_or_none("subprotocol");
    let protocol = match protocol {
        Some(protocol) if protocol.is_true().await? => json!({"subprotocol": protocol}),
        _ => json!({}),
    };
    socket.call_named::<Value>("accept", NONE, protocol).await?;
    lanes.set("disconnect_reason", "connected").await?;
    own(socket, "_note_dashboard_client_activity")
        .call_named::<()>("", NONE, json!({"force": true}))
        .await?;
    own(socket, "_disable_nagle")
        .call::<()>("", [socket])
        .await?;
    log(socket, "info", ("ws accepted peer=%s", peer)).await?;
    let client = open(socket, lanes, peer).await?;
    let is_greeted = greet(socket, lanes, &client).await?;
    own(socket, "_start_backend_liveness")
        .call::<()>("", NONE)
        .await?;
    if !is_greeted {
        lanes.set("disconnect_reason", "ready_send_failed").await?;
        add_one(lanes, "send_failures").await?;
        let line = ("ws ready frame send failed peer=%s", peer);
        return log(socket, "error", line).await;
    }
    lanes.call::<()>("start", NONE).await?;
    while let Some((line, at)) = next_line(socket, lanes, peer).await? {
        if line.is_true().await? {
            count.messages += 1;
            take(lanes, &line, at, peer, count).await?;
        }
    }
    Ok(())
}

/// Makes the connection of this client.
async fn open<'a>(socket: &Live<'a>, lanes: &Live<'a>, peer: &Value) -> Step<Live<'a>> {
    let main = own(socket, "asyncio.get_running_loop")
        .part_of("", NONE)
        .await?;
    let who = socket.given("auth_identity");
    let named = json!({"peer": peer, "auth_identity": who});
    let client = own(socket, "WSTransport")
        .part_of_named("", (socket, main), named)
        .await?;
    let args = (socket, &client, who, socket.given("operator"));
    let gateway = own(socket, "_authority_connection").make("", args).await?;
    lanes.set("transport", &client).await?;
    lanes.set("authority_connection", &gateway).await?;
    client
        .set("has_session_authority", gateway.is_some())
        .await?;
    let is_host = match gateway {
        Some(gateway) => match gateway.child("host_scoped").await? {
            Some(is_host) => is_host.is_true().await?,
            None => false,
        },
        None => false,
    };
    client.set("host_scoped", is_host).await?;
    Ok(client)
}

/// Runs a function of the older server in another thread.
async fn in_thread<'a>(
    socket: &Live<'a>,
    function: &str,
    args: &[Value],
) -> Step<Option<Live<'a>>> {
    let work = own(socket, &format!("server.{function}"));
    let mut all = vec![json!(work)];
    all.extend_from_slice(args);
    own(socket, "asyncio.to_thread").make("", all).await
}

/// The first message to the client: the colors, and what this gateway can do.
async fn greet(socket: &Live<'_>, lanes: &Live<'_>, client: &Live<'_>) -> Step<bool> {
    let server = own(socket, "server");
    let skin = in_thread(socket, "resolve_skin_snapshot", &[]).await?;
    let Some(skin) = skin else {
        return Err(HermesError::new(
            "builtins:TypeError",
            "cannot unpack non-iterable NoneType object",
        ));
    };
    let gateway = lanes.child("authority_connection").await?;
    client.set("skin_etag", skin.item(1).await?).await?;
    let epoch: Value = own(socket, "replay_epoch").call("", NONE).await?;
    let mut payload = json!({
        "skin": skin.item(0).await?, "skin_etag": skin.item(1).await?, "change_events": true, "heartbeat": true,
        "replay_epoch": epoch, "resumed_handshake": gateway.is_some(),
    });
    if gateway.is_some() {
        payload["session_authority"] = true.into();
        payload["reply_surface"] = true.into();
    }
    if client.field("host_scoped").await? {
        let homes = (
            made("tui_gateway.ws:server._watcher_home", &NONE),
            made("tui_gateway.ws:server._launch_home", &NONE),
        );
        let name = server.make("_profile_name_for_watched_home", homes).await?;
        payload["skin_profile"] = json!(name);
        // This is always there, also when it is empty. So a client forgets the colors of a profile that has its own
        // ones no more.
        let sign = json!(skin.item(2).await?);
        let all = in_thread(socket, "resolve_served_profile_skins", &[sign]).await?;
        payload["profile_skins"] = json!(all);
    }
    let frame = json!({
        "jsonrpc": "2.0", "method": "event",
        "params": {"type": "gateway.ready", "payload": payload},
    });
    if !client.call("write_async", [frame]).await? {
        return Ok(false);
    }
    server.call::<Value>("_ensure_skin_watcher", NONE).await?;
    server.call::<Value>("_ensure_lease_watcher", NONE).await?;
    if let Some(gateway) = gateway {
        let profile = gateway.child("actor.profile_id").await?;
        let home = server.make("_skin_home_for", [profile]).await?;
        client.set("skin_home", home).await?;
    }
    server
        .call::<Value>("register_live_transport", [client])
        .await?;
    Ok(true)
}

/// The next message of the client without the spaces around it, and when it came. `None` is the end.
async fn next_line<'a>(
    socket: &Live<'a>,
    lanes: &Live<'a>,
    peer: &Value,
) -> Step<Option<(Live<'a>, f64)>> {
    let read = async {
        let text = socket.later("receive_text", NONE).await?;
        let text = lanes.part_of("unless_failed", [text]).await?;
        let at: f64 = own(socket, "time.monotonic").call("", NONE).await?;
        own(socket, "_note_dashboard_client_activity")
            .call::<()>("", NONE)
            .await?;
        Ok((text, at))
    };
    let error = match except(read.await)? {
        Ok((text, at)) => return Ok(Some((text.part_of("strip", NONE).await?, at))),
        Err(error) if error.is(SEND_FAILED) => return Err(error),
        Err(error) => error,
    };
    if is_a(socket, &error, &["tui_gateway.ws:_WebSocketDisconnect"]).await? {
        let reason = format!(
            "client_disconnect(code={},reason={})",
            str_of(error.field("code")),
            str_of(error.field("reason"))
        );
        lanes.set("disconnect_reason", reason).await?;
    } else {
        lanes.set("disconnect_reason", "receive_failed").await?;
        let line = ("ws receive failed peer=%s", peer);
        log_error(socket, "error", line, &error).await?;
    }
    Ok(None)
}

/// Reads a message and gives the request to its lane.
async fn take(
    lanes: &Live<'_>,
    line: &Live<'_>,
    at: f64,
    peer: &Value,
    count: &mut Count,
) -> Step<()> {
    let request = match own(lanes, "json.loads").make("", [line]).await {
        Err(error) if is_a(lanes, &error, &["json:JSONDecodeError"]).await? => {
            count.parse_errors += 1;
            let most: usize = own(lanes, "_WS_LOG_PAYLOAD_PREVIEW").field("").await?;
            let start = match line.field::<Value>("").await? {
                Value::String(line) => json!(first_letters(&line, most)),
                line => line,
            };
            let form = "ws parse error peer=%s index=%d error=%s payload=%r";
            let known = (form, peer, count.messages, &error, start);
            log(lanes, "warning", known).await?;
            let frame: Value = lanes
                .call("error", (-32700, "parse error", Value::Null))
                .await?;
            let form = "ws parse-error reply send failed peer=%s";
            let args = (frame, "send_failed_after_parse_error", form, peer);
            return lanes.call("reply", args).await;
        }
        request => request?,
    };
    if let Some(request) = &request
        && request.is_one_of(&["builtins:dict"]).await?
        && request.call::<Value>("get", ["method"]).await? == "gateway.ping"
    {
        let id: Value = request.call("get", ["id"]).await?;
        let frame = json!({"jsonrpc": "2.0", "result": {"ok": true}, "id": id});
        let form = "ws heartbeat reply send failed peer=%s id=%s";
        let args = (frame, "send_failed_after_heartbeat", form, peer, id);
        return lanes.call("reply", args).await;
    }
    lanes
        .call_named("queue_request", [request], json!({"received_at": at}))
        .await
}

/// Ends the lanes, and gives the chats of this client free.
async fn end(socket: &Live<'_>, lanes: &Live<'_>, peer: &Value, count: &Count) -> Step<()> {
    lanes.call::<()>("shutdown", NONE).await?;
    if let Some(gateway) = lanes.child("authority_connection").await? {
        // The lanes are empty now. A request that still ran must not find a closed connection.
        gateway.call::<Value>("close", NONE).await?;
    }
    let mut chats = [Value::from(0), Value::from(0)];
    let client = lanes.child("transport").await?;
    if let Some(client) = &client {
        let server = own(socket, "server");
        server
            .call::<Value>("unregister_live_transport", [client])
            .await?;
        client.call::<()>("close", NONE).await?;
        let args = [json!(client)];
        let wake = in_thread(socket, "_release_wake_for_transport", &args).await;
        if let Err(error) = except(wake)? {
            let line = ("ws wake-word teardown failed peer=%s", peer);
            log_error(socket, "error", line, &error).await?;
        }
        match except(leave_chats(socket, client).await)? {
            Ok(found) => chats = found,
            Err(error) => {
                let line = ("ws transport teardown failed peer=%s", peer);
                log_error(socket, "error", line, &error).await?;
            }
        }
    }
    let is_closing = match &client {
        Some(client) => client.field("_close_scheduled").await?,
        None => false,
    };
    if !is_closing && let Err(error) = except(socket.call::<Value>("close", NONE).await)? {
        let line = ("ws close failed peer=%s error=%s", peer, &error);
        log(socket, "debug", line).await?;
    }
    let [reaped, detached] = chats;
    let form = "ws closed peer=%s reason=%s messages=%d parse_errors=%d dispatch_crashes=%d send_failures=%d \
                reaped_sessions=%d detached_sessions=%d";
    let known = json!([
        form,
        peer,
        lanes.child("disconnect_reason").await?,
        count.messages,
        count.parse_errors,
        lanes.field::<Value>("dispatch_crashes").await?,
        lanes.field::<Value>("send_failures").await?,
        reaped,
        detached,
    ]);
    log(socket, "info", known).await
}

/// The chats that this client alone had end. The others go on without it.
async fn leave_chats(socket: &Live<'_>, client: &Live<'_>) -> Step<[Value; 2]> {
    let work = own(socket, "server._close_sessions_for_transport");
    let named = json!({"end_reason": "ws_disconnect"});
    let result = own(socket, "asyncio.to_thread")
        .part_of_named("", (work, client), named)
        .await?;
    Ok([result.value(0).await?, result.value(1).await?])
}
