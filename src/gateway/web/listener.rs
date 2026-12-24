//! The start and the stop of the web address.

use serde_json::{Value, json};

use super::KEPT;
use crate::gateway::{
    access::ask::{Done, except, is_a, must, set_name},
    busy::{NONE, made},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, Tuple, is_true},
    },
    turn::tools::{inside, tell},
};

const SERVE: &str = "gateway.run_api:start_gateway_api.<locals>.serve";
const PRELOADED: &str = "gateway.run_api:preload_session_socket.<locals>.<lambda>";
const RUNNER: &str = "gateway.run_api:_ACTIVE_RUNNER";
const SOCKETS: &str = "gateway.run_api:_SESSION_SOCKET_MODULE";
const IMPORT: &str = "importlib:import_module";
const LOADED: &str = "sys:modules.get";
const IS_KNOWN: &str = "sys:modules.__contains__";
const DASHBOARD: &str = "hermes_cli.web_server";
const EACH_ADDRESS: &str = "::";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_api:_listener_socket",
        &[":_REUSE_FIXED_PORT", ":_EXCLUSIVE_FIXED_PORT"],
        |call, port: u16, dual_stack: bool| async {
            let kind = ["family", "kind", "proto"].map(Object::argument);
            let new = Live::name(call, "gateway.run_api:socket.socket");
            let listener = new.part_of("", kind).await?;
            let option = async |level: &str, name: &str, value: u8| {
                let [level, name] = [level, name].map(|name| new.other(&format!("socket:{name}")));
                tell(&listener, "setsockopt", (level, name, value)).await
            };
            if dual_stack {
                // On Windows an address of IPv6 is only for IPv6, so other clients would not find the web app.
                option("IPPROTO_IPV6", "IPV6_V6ONLY", 0).await?;
            }
            let is_set = |name| call.need::<bool>(name).unwrap_or_default();
            if port != 0 && is_set(":_REUSE_FIXED_PORT") {
                option("SOL_SOCKET", "SO_REUSEADDR", 1).await?;
            } else if port != 0 && is_set(":_EXCLUSIVE_FIXED_PORT") {
                option("SOL_SOCKET", "SO_EXCLUSIVEADDRUSE", 1).await?;
            }
            Ok(listener)
        }
    ),
    flow!(
        "gateway.run_api:_bind_primary",
        |call, address: Value, companion: Option<String>| async {
            let listener = Live::argument(call, "listener");
            if companion.is_some_and(|companion| !companion.is_empty()) {
                let mine = "hermes_platform.host.facts:has_interface_address";
                let host = host_of(&address);
                if !listener.function::<bool>(mine, [host]).await? {
                    let number = Object::name("errno:EADDRNOTAVAIL");
                    let text = "address not assigned to an interface";
                    let error = listener.other("builtins:OSError").part_of("", (number, text));
                    return Err(HermesError::made("builtins:OSError", &error.await?));
                }
            }
            tell(&listener, "bind", [address]).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.run_api:_companion_socket",
        |call, host: String, port: u16| async {
            let near = Live::argument(call, "host");
            let found = resolve(&near, &host, port).await?;
            let args = (&found.family, &found.kind, &found.protocol, port);
            let new = near.other("gateway.run_api:_listener_socket");
            let companion = new.part_of("", args).await?;
            let bound = async {
                tell(&companion, "bind", [&found.address]).await?;
                tell(&companion, "listen", [Object::argument("backlog")]).await?;
                tell(&companion, "setblocking", [false]).await
            };
            let Err(error) = bound.await else {
                return Ok(companion);
            };
            if !error.has("errno") {
                return Err(error);
            }
            tell(&companion, "close", ()).await?;
            let class = "gateway.run_api:ListenerAddressError";
            let named = near.other(class);
            let named = named.part_of("", (format!("{host}:{port}"), &error)).await?;
            Err(HermesError::made(class, &named).because(&error))
        }
    ),
    flow!("gateway.run_api:_listener_public_url", |call| async {
        match Live::optional(call, "webapp") {
            Some(webapp) => webapp.field::<Value>("public_url").await,
            None => Ok(Value::Null),
        }
    })
    .keeps(KEPT),
    flow!(
        "gateway.run_api:start_gateway_api",
        |call, host: String, port: u16| async {
            let run = Live::argument(call, "runner");
            Box::pin(start(&run, &host, port)).await
        }
    )
    .keeps(KEPT),
    flow!(SERVE, |call| async {
        let server = Live::argument(call, "server");
        let worked = tell(&server, "main_loop", ()).await;
        let named = json!({"sockets": Object::argument("sockets")});
        let shutdown = server.call_named::<()>("shutdown", (), named).await;
        for name in ["listener", "companion"] {
            if let Some(socket) = server.given_or_none(name) {
                tell(&socket, "close", ()).await?;
            }
        }
        let closed = tell(&server.given("mount"), "close", ()).await;
        set_name(&server, RUNNER, &Value::Null).await?;
        closed.and(shutdown).and(worked)
    })
    .keeps(&["server", "sockets", "listener", "companion", "mount"]),
    flow!("gateway.run_api:stop_gateway_api", |call| async {
        let handle = Live::argument(call, "handle");
        handle.set("server.should_exit", true).await?;
        // An error of the listener, or its cancel, must not stop the end of the other parts.
        let wait = handle.other("asyncio:gather");
        let named = json!({"return_exceptions": true});
        let wait = wait.later_named("", [inside(&handle, "task")], named).await?;
        handle.function::<Value>("asyncio:shield", [wait]).await?;
        Ok(())
    })
    .keeps(KEPT),
    flow!("gateway.run_api:preload_session_socket", |call| async {
        let near = Live::name(call, IMPORT);
        let module = Object::name(SOCKETS);
        if near.function(IS_KNOWN, [&module]).await? {
            return Ok(None);
        }
        // A client waits 10 seconds for its first connection, and on a busy computer the import takes longer.
        let import = made("asyncio:to_thread", &(&near, module));
        let named = json!({"name": "gateway-ws-preload"});
        let start = near.other("asyncio:create_task");
        let task = must(start.later_named("", [import], named).await?)?;
        let end = task.callback(PRELOADED, json!({}), &["done"]).await?;
        tell(&task, "add_done_callback", [end]).await?;
        Ok(Some(task))
    }),
    inner!(PRELOADED, |call| async {
        // Python writes a warning about an error that nobody looked at.
        let done = Live::argument(call, "done");
        if !done.says("cancelled", ()).await? {
            done.make("exception", ()).await?;
        }
        Ok(())
    })
    .keeps(&["done"]),
    flow!("gateway.run_api:session_socket_handler", |call| async {
        let import = Live::name(call, IMPORT);
        let load = import.other("asyncio:to_thread");
        let module = load.part_of("", (&import, Object::name(SOCKETS))).await?;
        module.made_by("builtins:getattr", (&module, "handle_ws")).await
    }),
    flow!(
        "gateway.run_api:await_session_socket_preload",
        |call, timeout: f64| async {
            let Some(task) = Live::optional(call, "task") else {
                return Ok(());
            };
            let kept = made("asyncio:shield", &[&task]);
            let waited = task.function::<Value>("asyncio:wait_for", (kept, timeout));
            match except(waited.await)? {
                Ok(_) => {}
                Err(error) if is_a(&task, &error, &["builtins:TimeoutError"]).await? => {
                    tracing::warn!(
                        "Session WebSocket handler preload still running after {timeout:.0}s; publishing READY"
                    );
                }
                Err(error) => tracing::warn!(
                    "Session WebSocket handler preload failed; it loads on first attach: {error}"
                ),
            }
            Ok(())
        }
    )
    .keeps(KEPT),
];

/// What `socket.getaddrinfo` knows about an address.
struct Found {
    family: Value,
    kind: Value,
    protocol: Value,
    address: Value,
}

async fn resolve(near: &Live<'_>, host: &str, port: u16) -> Done<Found> {
    let find = near.other("gateway.run_api:socket.getaddrinfo");
    let named = json!({"type": Object::name("socket:SOCK_STREAM")});
    let all = find.part_of_named("", (host, port), named).await?;
    let Tuple { items } = all.value(0).await?;
    let (family, kind, protocol, _, address): (Value, Value, Value, Value, Value) = items;
    Ok(Found {
        family,
        kind,
        protocol,
        address,
    })
}

/// The name of the host in an address.
fn host_of(address: &Value) -> Value {
    made("operator:getitem", &(address, 0))
}

fn failed(text: &str) -> HermesError {
    HermesError::new("builtins:RuntimeError", text)
}

/// Who may come in: the names of the web address, and whether each client must sign in.
async fn visitors(run: &Live<'_>, host: &str, public: Option<&str>) -> Done<(Value, Value)> {
    let boundary = |name: &str| run.other(&format!("hermes_cli.web_server_boundary:{name}"));
    let Some(public) = public else {
        let trusted: Value = boundary("_dashboard_public_hosts").call("", ()).await?;
        let gate = boundary("listener_auth_required");
        let gate = gate.call("", (host, &trusted)).await?;
        return Ok((trusted, gate));
    };
    let trusted: Value = boundary("public_url_hosts").call("", [public]).await?;
    let gate: Value = boundary("should_require_auth").call("", [host]).await?;
    if is_true(&gate) {
        return Ok((trusted, gate));
    }
    let gate = boundary("public_hosts_engage_gate");
    let gate = gate.call("", [&trusted]).await?;
    Ok((trusted, gate))
}

/// The listener with everything that belongs to it.
struct Listener<'a> {
    state: Live<'a>,
    mount: Live<'a>,
    config: Live<'a>,
    server: Live<'a>,
    socket: Live<'a>,
    has_dashboard: bool,
}

/// What the parts of the listener share, and the second address for the programs of this computer.
async fn state_of<'a>(
    run: &Live<'a>,
    webapp: Option<&Live<'a>>,
    host: &str,
) -> Done<(Live<'a>, Option<String>)> {
    let public = run.other("gateway.run_api:_listener_public_url");
    let public: Option<String> = public.call("", [webapp]).await?;
    let (trusted, must_sign_in) = visitors(run, host, public.as_deref()).await?;
    let companion: Option<String> = match webapp {
        Some(_) => {
            let find = "gateway.webapp_listener:loopback_companion";
            run.function(find, [host]).await?
        }
        None => None,
    };
    let owner = made("builtins:getattr", &(run, "session_authority", Value::Null));
    let state = json!({
        "bound_host": host,
        "bound_port": null,
        "auth_required": must_sign_in,
        "loopback_companion": companion,
        "trusted_public_hosts": trusted,
        "gateway_runner": run,
        "session_authority": owner,
        "webapp": webapp,
    });
    let state = run
        .other("types:SimpleNamespace")
        .part_of_named("", (), state)
        .await?;
    Ok((state, companion))
}

async fn start<'a>(run: &Live<'a>, host: &str, port: u16) -> Done<Live<'a>> {
    let own = |name: &str| run.other(&format!("gateway.run_api:{name}"));
    let webapp = run.given_or_none("webapp");
    // All ways in use one app of this program, so a second listener must not take it away.
    let loaded = run.made_by(LOADED, [DASHBOARD]).await?;
    let is_taken = match &loaded {
        Some(loaded) => loaded.child("app.state.gateway_runner").await?.is_some(),
        None => false,
    };
    if is_taken || run.other(RUNNER).child("").await?.is_some() {
        return Err(failed("gateway API already started"));
    }
    let (state, companion) = state_of(run, webapp.as_ref(), host).await?;
    let mount = own("GatewayDashboardMount")
        .part_of("", (run, &state))
        .await?;
    // The dashboard starts its own parts when it loads.
    let named = json!({
        "auth_required": inside(&state, "auth_required"),
        "timeout_graceful_shutdown": 5,
        "lifespan": "off",
    });
    let make = run.other("hermes_cli.web_server_lifecycle:build_listener_server");
    let built = make.part_of_named("", (&mount, host, port), named).await?;
    let (config, server) = (must(built.item(0).await?)?, must(built.item(1).await?)?);
    let found = resolve(run, host, port).await?;
    let six = Object::name("socket:AF_INET6");
    let is_for_each: bool = run.function("operator:eq", (&found.family, six)).await?;
    let is_for_each = is_for_each
        && run
            .function::<Value>("operator:getitem", (&found.address, 0))
            .await?
            == EACH_ADDRESS;
    let new = (&found.family, &found.kind, &found.protocol, port);
    let named = json!({"dual_stack": is_for_each});
    let socket = own("_listener_socket")
        .part_of_named("", new, named)
        .await?;
    set_name(run, RUNNER, &json!(run)).await?;
    let listener = Listener {
        state,
        mount,
        config,
        server,
        socket,
        has_dashboard: loaded.is_some(),
    };
    let mut second = None;
    let opened = open(run, &listener, &found.address, port, companion, &mut second);
    let sockets = match opened.await {
        Ok(sockets) => sockets,
        Err(error) => {
            tell(&listener.socket, "close", ()).await?;
            if let Some(second) = second {
                tell(&second, "close", ()).await?;
            }
            set_name(run, RUNNER, &Value::Null).await?;
            tell(&listener.mount, "close", ()).await?;
            return Err(error);
        }
    };
    let known = json!({
        "server": listener.server,
        "sockets": sockets,
        "listener": listener.socket,
        "companion": second,
        "mount": listener.mount,
    });
    let serve = run.callback(SERVE, known, &[]).await?;
    let serve = made("operator:call", &[serve]);
    let create = run.other("asyncio:create_task");
    let task = create.later_named("", [serve], json!({"name": "gateway-api"}));
    let task = must(task.await?)?;
    // The number of the address and not its name, because the clients of this computer take only a number.
    let bound = host_of(&made(
        "operator:call",
        &[inside(&listener.socket, "getsockname")],
    ));
    let origin = made(
        "gateway.webapp_listener:dial_origin",
        &(bound, inside(&listener.state, "bound_port")),
    );
    let handle = json!({
        "api_origin": origin,
        "server": listener.server,
        "task": task,
        "app": listener.mount,
        "socket": listener.socket,
        "companion": second,
    });
    own("GatewayAPIHandle").part_of_named("", (), handle).await
}

/// Opens the sockets and starts the server. `second` is the socket of the computer itself, beside the one of a network.
async fn open<'a>(
    run: &Live<'a>,
    listener: &Listener<'a>,
    address: &Value,
    port: u16,
    companion: Option<String>,
    second: &mut Option<Live<'a>>,
) -> Done<Vec<Live<'a>>> {
    let own = |name: &str| run.other(&format!("gateway.run_api:{name}"));
    let Listener {
        state,
        mount,
        config,
        server,
        socket,
        has_dashboard,
    } = listener;
    let bind = (socket, address, &companion);
    tell(&own("_bind_primary"), "", bind).await?;
    let backlog = inside(config, "backlog");
    if port != 0 {
        // Another program can have the same port, and the first one that listens gets it. So this comes before the
        // dashboard, which takes long.
        tell(socket, "listen", [&backlog]).await?;
    }
    tell(socket, "setblocking", [false]).await?;
    let name = socket.part_of("getsockname", ()).await?;
    let port: u16 = name.value(1).await?;
    state.set("bound_port", port).await?;
    if let Some(host) = companion.filter(|host| !host.is_empty()) {
        let open = own("_companion_socket");
        *second = Some(open.part_of("", (host, port, backlog)).await?);
    }
    if !config.is_on("loaded").await? {
        tell(config, "load", ()).await?;
    }
    let app = (inside(config, "loaded_app"), run, mount);
    let app = own("GatewayRuntimeAPI").part_of("", app).await?;
    config.set("loaded_app", app).await?;
    let is_first = *has_dashboard || run.given_or_none("webapp").is_some();
    if is_first || state.is_on("auth_required").await? {
        mount.make("ensure", ()).await?;
    }
    let lifespan = config.part_of("lifespan_class", [config]).await?;
    server.set("lifespan", lifespan).await?;
    let ready = own("install_proactor_accept_guard");
    let now = made("asyncio:get_running_loop", &NONE);
    tell(&ready, "", [now]).await?;
    let sockets: Vec<_> = [Some(socket.clone()), second.clone()]
        .into_iter()
        .flatten()
        .collect();
    server
        .call_named::<()>("startup", (), json!({"sockets": sockets}))
        .await?;
    if !server.is_on("started").await? || server.is_on("should_exit").await? {
        return Err(failed("gateway API lifespan startup failed"));
    }
    Ok(sockets)
}
