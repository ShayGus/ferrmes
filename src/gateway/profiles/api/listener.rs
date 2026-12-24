//! The listener of the HTTP interface: when it may start, its address, and how it starts and stops.

use serde_json::{Map, Value, json};

use crate::gateway::{
    profiles::http::{Halt, Made, ask, finish, is_a, later, or_python, part_of},
    python::{integer, is_true, str_of},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth, Tuple},
    },
};

const HOST: &str = "$env:API_SERVER_HOST";
const PORT: &str = "$env:API_SERVER_PORT";
const USUAL_HOST: &str = ":DEFAULT_HOST";
const USUAL_PORT: &str = ":DEFAULT_PORT";
const HAS_LIBRARY: &str = ":AIOHTTP_AVAILABLE";
const LONGEST_START: &str = ":FIRE_STARTUP_WAIT_SECONDS";
const PAUSE: &str = ":_POLL_SECONDS";
/// The tries to get the port. The gateway before this one can hold it for a moment after a restart.
const TRIES: &str = ":_BIND_ATTEMPTS";
const MAC: &str = "sys:platform";
/// The number of the error for a port that another program has.
const IN_USE: &str = "errno:EADDRINUSE";
const SHORTEST_KEY: u32 = 16;

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.platforms.api_server:listen_address",
        &[HOST, PORT, USUAL_HOST, USUAL_PORT],
        |call| {
            let extra: Map<String, Value> = call.get("extra")?;
            let usual: i64 = call.need(USUAL_PORT)?;
            let host = match extra.get("host") {
                Some(host) => host.clone(),
                None => call.need(HOST).or_else(|| call.need(USUAL_HOST))?,
            };
            let port = extra.get("port").filter(|port| !port.is_null()).cloned();
            let port = port.or_else(|| call.need(PORT));
            // A wrong number is the usual port.
            let port = match port {
                None => usual,
                Some(Value::Number(port)) => port.as_i64()?,
                Some(Value::String(port)) => integer(&port).unwrap_or(usual),
                Some(_) => return None,
            };
            Answer::of(&Tuple {
                items: (host, port),
            })
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server:check_api_server_requirements",
        &[HAS_LIBRARY],
        |call| {
            let Truth(has_library) = call.need(HAS_LIBRARY)?;
            Some(has_library.into())
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._api_key_passes_startup_guard",
        &[],
        |call| Box::pin(async move { Some(Answer::result(has_strong_key(&call).await)) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._gateway_is_draining",
        &[],
        |call| {
            Box::pin(async move {
                let is_ending = async {
                    let runner = Live::name(&call, "gateway.run:_gateway_runner_ref");
                    let Some(runner) = runner.make("", ()).await? else {
                        return Ok(false);
                    };
                    let find = "gateway.platforms.api_server_fire_startup:runner_is_draining";
                    let Truth(is_ending) = runner.function(find, [&runner]).await?;
                    Ok::<_, HermesError>(is_ending)
                };
                Some(is_ending.await.unwrap_or_default().into())
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter.connect",
        &[HAS_LIBRARY, TRIES, IN_USE],
        |call| Box::pin(async move { finish(connect(&call).await) }),
    )
    .in_step(),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter.disconnect",
        &[],
        |call| Box::pin(async move { Some(Answer::result(disconnect(&call).await)) }),
    )
    .in_step(),
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter.send",
        &[],
        |_| {
            let why = "API server uses HTTP request/response, not send()";
            let result = json!({"success": false, "error": why});
            let result = Made::by("gateway.platforms.api_server:SendResult", json!([]), result);
            Some(json!(result).into())
        },
    ),
    // `gateway.platforms.api_server:APIServerAdapter.send_clarify` of Hermes is only a call of this one.
    Rule::flow(
        "gateway.platforms.api_server_authority_runs:send_clarify",
        &[],
        |call| Box::pin(async move { Some(Answer::result(send_question(&call).await)) }),
    ),
    Rule::plain(
        "gateway.platforms.api_server:APIServerAdapter.get_chat_info",
        &["_host", "_port"],
        |call| {
            let (host, port): (Value, Value) = (call.need("_host")?, call.need("_port")?);
            Some(json!({"name": "API Server", "type": "api", "host": host, "port": port}).into())
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._handle_profile_ingress",
        &[],
        |call| {
            Box::pin(async move {
                let request = Object::argument("request");
                let profile = "gateway.platforms.api_server:_api_request_profile";
                let profile = later(Object::name(profile), "get", json!([]), json!({}));
                let rest = later(&request, "match_info.get", json!(["tail", ""]), json!({}));
                let args = json!([
                    part_of(Object::argument("self"), "gateway_runner"),
                    profile,
                    rest,
                    request
                ]);
                let give = "gateway.platforms.shared_ingress:dispatch_profile_ingress";
                let give = Live::name(&call, give);
                let answer = give.make_named("", args, json!({"scoped": true}));
                Some(Answer::result(answer.await.map(|answer| json!(answer))))
            })
        },
    )
    .in_step(),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._profile_scope",
        &[],
        |call| Box::pin(async move { Some(Answer::result(scope(&call).await)) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server_config_guard:config_unavailable_middleware",
        &[],
        |call| {
            Box::pin(async move {
                let next = Live::argument(&call, "handler");
                let answer = next.make("", [Object::argument("request")]).await;
                let answer = match answer {
                    Err(error) if error.class_name() == "ConfigBackendUnavailable" => {
                        Ok(no_settings(&error))
                    }
                    answer => answer.map(|answer| json!(answer)),
                };
                Some(Answer::result(answer))
            })
        },
    )
    .in_step(),
    Rule::flow(
        "gateway.platforms.api_server_fire_startup:runner_is_draining",
        &[],
        |call| {
            Box::pin(async move {
                let runner = Live::argument(&call, "runner");
                Some(Answer::result(is_ending(&runner).await))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_fire_startup:startup_verdict",
        &[],
        |call| {
            Box::pin(async move {
                let runner = Live::argument(&call, "runner");
                Some(Answer::result(is_started(&runner).await))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_fire_startup:refuse_until_started",
        &[LONGEST_START, PAUSE],
        |call| Box::pin(async move { finish(wait_for_start(&call).await) }),
    )
    .in_step(),
    Rule::flow(
        "gateway.platforms.api_server_fire_startup:live_adapters_once_started",
        &[],
        |call| Box::pin(async move { Some(Answer::result(adapters(&call).await)) }),
    )
    .in_step(),
    Rule::flow(
        "gateway.platforms.tcp_site:start_tcp_site",
        &[MAC, IN_USE],
        |call| Box::pin(async move { finish(take_port(&call).await) }),
    )
    .in_step(),
];

/// Hermes cannot read its settings now, so nothing of the request may run.
fn no_settings(error: &HermesError) -> Value {
    let error = json!({"error": {
        "message": str_of(error.field("code")), "type": "server_error", "code": "config_backend_unavailable",
    }});
    json!(Made::by(
        "aiohttp.web:json_response",
        [error],
        json!({"status": 503})
    ))
}

async fn name_of(own: &Live<'_>) -> Result<String, HermesError> {
    Ok(str_of(&own.field("name").await?))
}

/// A person who guesses the key can run programs on this computer, so there is no listener without a strong key.
async fn has_strong_key(call: &Call) -> Result<bool, HermesError> {
    let own = Live::argument(call, "self");
    let name = name_of(&own).await?;
    let host = str_of(&own.field("_host").await?);
    let Truth(has_key) = own.field("_api_key").await?;
    if !has_key {
        tracing::error!(
            "[{name}] Refusing to start: API_SERVER_KEY is required for the API server, including loopback-only binds \
             on {host}."
        );
        return Ok(false);
    }
    let module = Made::by("builtins:__import__", ["hermes_cli.auth"], json!({}));
    let check = Live::name(call, "hermes_cli.auth:has_usable_secret");
    if let Err(error) = ask::<Value>(call, "builtins:id", json!([module])).await {
        if error.is_cancel() {
            return Err(error);
        }
        // Hermes does not know if the key is strong, and that is no yes.
        let kind = error.class_name();
        tracing::error!(
            "[{name}] Refusing to start: API_SERVER_KEY strength could not be verified ({kind}), and this endpoint \
             dispatches terminal-capable agent work. Repair the installation before starting the API server on {host}."
        );
        return Ok(false);
    }
    let how = json!({"min_length": SHORTEST_KEY});
    let key = [part_of(&own, "_api_key")];
    let Truth(is_strong) = check.call_named("", key, how).await?;
    if !is_strong {
        tracing::error!(
            "[{name}] Refusing to start: API_SERVER_KEY is a placeholder or too short (<{SHORTEST_KEY} chars). This \
             endpoint dispatches terminal-capable agent work — a guessable key is remote code execution. Generate a \
             strong secret (e.g. `openssl rand -hex 32`) and set API_SERVER_KEY before starting the API server on \
             {host}."
        );
    }
    Ok(is_strong)
}

/// Tells the gateway that the listener cannot start until a person changes the settings, so that it does not try again
/// and again.
async fn give_up(own: &Live<'_>, code: &str, text: String) -> Result<(), HermesError> {
    let named = json!({"retryable": false});
    own.call_named::<Value>("_set_fatal_error", json!([code, text]), named)
        .await?;
    Ok(())
}

async fn connect(call: &Call) -> Result<Value, Halt> {
    let own = Live::argument(call, "self");
    let Truth(has_library) = or_python(call.need(HAS_LIBRARY))?;
    let name = name_of(&own).await?;
    if !has_library {
        tracing::warn!("[{name}] aiohttp not installed");
        return Ok(false.into());
    }
    let open = own.set("_session_db_cache_closed", false);
    own.hold("_session_db_cache_lock", open).await?;
    let is_strong: bool = own.call("_api_key_passes_startup_guard", ()).await?;
    if !is_strong {
        let text = "API_SERVER_KEY was rejected by the startup guard (missing, placeholder/too short, or strength \
                    unverifiable — see the error logged above). Generate a strong secret (e.g. `openssl rand -hex 32`), \
                    set API_SERVER_KEY, then `/platforms resume api_server`.";
        give_up(&own, "api_server_key_invalid", text.to_owned()).await?;
        return Ok(false.into());
    }
    match start(call, &own, &name).await {
        Err(error) if !error.is_cancel() => {
            let kind = error.class_name();
            tracing::error!(
                "[{name}] Failed to start API server: {kind}: {}",
                error.text()
            );
            Ok(false.into())
        }
        is_started => Ok(is_started?.into()),
    }
}

async fn start(call: &Call, own: &Live<'_>, name: &str) -> Result<bool, HermesError> {
    let app = application(call, own).await?;
    let sweep = later(own, "_sweep_orphaned_runs", json!([]), json!({}));
    in_background(own, sweep).await?;
    warn_without_sandbox(call, own, name).await?;
    // The handlers of plugins come before the start, because nothing can be added after it.
    own.call::<Value>("_wire_plugin_handlers", [&app]).await?;
    renew(call, own, &app).await?;
    let (host, port): (Value, Value) = (own.field("_host").await?, own.field("_port").await?);
    let shown = str_of(&host);
    let is_open = open(call, own, &app, name).await;
    if let Err(error) = is_open {
        if !is_a(call, &error, Object::name("builtins:OSError")).await {
            return Err(error);
        }
        own.call::<Value>("_runner.cleanup", ()).await?;
        own.set("_runner", Value::Null).await?;
        own.set("_site", Value::Null).await?;
        if number(&error) == call.need(IN_USE) {
            // Another program keeps the port as long as it runs, for example the gateway of another profile.
            let text = format!(
                "Port {port} already in use. Set platforms.api_server.port in config.yaml to a different value, then \
                 `/platforms resume api_server`."
            );
            give_up(own, "api_server_port_in_use", text).await?;
        }
        tracing::error!(
            "[{name}] Could not bind {shown}:{port}: {}. Set a different port in config.yaml: platforms.api_server.port",
            error.text()
        );
        return Ok(false);
    }
    let address = "gateway.platforms.shared_ingress:listener_base_url";
    let address: Value = ask(call, address, json!([host, port])).await?;
    own.call_named::<Value>("_mark_connected", (), json!({"listener_base": address}))
        .await?;
    own.call::<Value>("_publish_runtime_status", ()).await?;
    let beat = later(own, "_heartbeat_loop", json!([]), json!({}));
    in_background(own, beat).await?;
    let model: Value = own.field("_model_name").await?;
    tracing::info!(
        "[{name}] API server listening on http://{shown}:{port} (model: {})",
        str_of(&model)
    );
    Ok(true)
}

async fn in_background(own: &Live<'_>, work: Value) -> Result<(), HermesError> {
    let task = Made::by("asyncio:create_task", [work], json!({}));
    own.call::<Value>("_track_background_task", [task]).await?;
    Ok(())
}

/// The addresses of the interface, each also for a named profile.
async fn application<'a>(call: &'a Call, own: &Live<'a>) -> Result<Live<'a>, HermesError> {
    let server = |name: &str| {
        json!(Object::name(&format!(
            "gateway.platforms.api_server:{name}"
        )))
    };
    // The check of the settings is the first one, because the next one reads them.
    let settings = "gateway.platforms.api_server_config_guard:config_unavailable_middleware";
    let steps = json!([
        Object::name(settings),
        later(own, "_make_profile_prefix_middleware", json!([]), json!({})),
        server("cors_middleware"),
        server("body_limit_middleware"),
        server("security_headers_middleware"),
    ]);
    let steps = Made::by("builtins:filter", json!([null, steps]), json!({}));
    let steps = Made::by("builtins:list", [steps], json!({}));
    let app = Live::name(call, "gateway.platforms.api_server:web.Application");
    let named = json!({"middlewares": steps, "client_max_size": server("MAX_REQUEST_BYTES")});
    let app = app.part_of_named("", (), named).await?;
    own.set("_app", &app).await?;
    let table = own.part_of("_http_route_table", ()).await?;
    for place in 0..table.length().await? {
        let missing = || HermesError::new("builtins:TypeError", "a route is nothing");
        let route = table.item(place).await?.ok_or_else(missing)?;
        let (method, path): (Value, String) = (route.value(0).await?, route.value(1).await?);
        let handler = route.item(2).await?;
        for path in [&path, &format!("/p/{{profile}}{path}")] {
            app.call::<Value>("router.add_route", json!([method, path, handler]))
                .await?;
        }
    }
    // It is the last one, so that each address above wins. The rest of a profile is for its other listeners.
    let handler = part_of(own, "_handle_profile_ingress");
    let rest = json!(["*", "/p/{profile}/{tail:.*}", handler]);
    app.call::<Value>("router.add_route", rest).await?;
    app.call::<Value>("__setitem__", json!(["api_server_adapter", own]))
        .await?;
    if let Some(runner) = own.child("gateway_runner").await? {
        app.call::<Value>("__setitem__", json!(["gateway_runner", runner]))
            .await?;
    }
    Ok(app)
}

/// Other computers can reach the listener, and the agent works without a sandbox: a warning, because the person can have
/// a firewall.
async fn warn_without_sandbox(call: &Call, own: &Live<'_>, name: &str) -> Result<(), HermesError> {
    let host: Value = own.field("_host").await?;
    let is_open = "gateway.platforms.api_server:is_network_accessible";
    let Truth(is_open) = ask(call, is_open, json!([host])).await?;
    if !is_open {
        return Ok(());
    }
    let settings = "hermes_cli.config:load_config";
    let place = match ask::<Value>(call, settings, json!([])).await {
        Err(error) if error.is_cancel() => return Err(error),
        Err(_) => None,
        Ok(settings) => {
            let place = settings
                .get("terminal")
                .and_then(|part| part.get("backend"));
            place.map(str_of)
        }
    };
    if place.is_none_or(|place| place.to_lowercase() == "local") {
        tracing::warn!(
            "[{name}] API server is network-accessible ({}) AND the terminal backend is 'local' (unsandboxed). Agent work \
             dispatched through this endpoint runs as the host user with full terminal/file access. Strongly consider a \
             sandboxed backend (terminal.backend: docker) and firewalling this port to trusted networks only.",
            str_of(&host)
        );
    }
    Ok(())
}

async fn renew(call: &Call, own: &Live<'_>, app: &Live<'_>) -> Result<(), HermesError> {
    let runner = Live::name(call, "gateway.platforms.api_server:web.AppRunner");
    let runner = runner.part_of("", [app]).await?;
    own.set("_runner", &runner).await?;
    runner.call::<Value>("setup", ()).await?;
    Ok(())
}

/// The number of an error of the system.
fn number(error: &HermesError) -> Option<i64> {
    let number = error.field("errno").as_i64();
    number.or_else(|| error.arg(0).and_then(Value::as_i64))
}

/// Takes the port.
async fn open(call: &Call, own: &Live<'_>, app: &Live<'_>, name: &str) -> Result<(), HermesError> {
    let tries: u32 = call.need(TRIES).unwrap_or(1);
    let take = Live::name(call, "gateway.platforms.api_server:start_tcp_site");
    let mut count = 0;
    loop {
        let args = ["_runner", "_host", "_port"].map(|name| part_of(own, name));
        count += 1;
        match take.make_named("", args, json!({"log_tag": name})).await {
            Err(error)
                if count < tries
                    && is_a(call, &error, Object::name("builtins:OSError")).await
                    && number(&error) == call.need(IN_USE) =>
            {
                // A failed start leaves something behind in the runner, so there is a new one for each try.
                own.call::<Value>("_runner.cleanup", ()).await?;
                renew(call, own, app).await?;
                let pause = 0.2 * f64::from(count);
                ask::<Value>(call, "asyncio:sleep", json!([pause])).await?;
            }
            site => return own.set("_site", site?).await,
        }
    }
}

async fn disconnect(call: &Call) -> Result<Value, HermesError> {
    let own = Live::argument(call, "self");
    let name = name_of(&own).await?;
    own.call::<Value>("_mark_disconnected", ()).await?;
    // First no new request can come, and then the storages close.
    let end = async {
        for (part, method) in [("_site", "stop"), ("_runner", "cleanup")] {
            if let Some(object) = own.child(part).await? {
                object.call::<Value>(method, ()).await?;
                own.set(part, Value::Null).await?;
            }
        }
        Ok(())
    };
    let done: Result<(), HermesError> = end.await;
    let retire = "gateway.platforms.api_server_runs:retire_api_turn_executor";
    ask::<Value>(call, retire, json!([])).await?;
    own.set("_app", Value::Null).await?;
    let close = "gateway.platforms.api_server_drain:close_stores_after_drain";
    ask::<Value>(call, close, json!([own])).await?;
    done?;
    tracing::info!("[{name}] API server stopped");
    Ok(Value::Null)
}

/// A question to the client of a run. The client sees it in the state of its chat.
async fn send_question(call: &Call) -> Result<Value, HermesError> {
    let own = Live::argument(call, "adapter");
    let answer = |named: Value| {
        json!(Made::by(
            "gateway.platforms.base:SendResult",
            json!([]),
            named
        ))
    };
    let refuse = |why: &str| Ok(answer(json!({"success": false, "error": why})));
    let find = "gateway.platforms.api_server_authority_runs:_authority";
    let chat = Object::argument("chat_id");
    let no_chat = "No canonical API session";
    let Some(owner) = own.made_by(find, [&own]).await? else {
        return refuse(no_chat);
    };
    if !owner.call("sessions.__contains__", [&chat]).await? {
        return refuse(no_chat);
    }
    let place = "gateway.platforms.api_server_authority_runs:SessionRef";
    let place = json!([Object::name(place), part_of(&owner, "profile_id"), chat]);
    let place = Made::by("operator:call", place, json!({}));
    let state: String = owner
        .part_of("_handle", [place])
        .await?
        .field("execution_state")
        .await?;
    if state != "running" {
        return refuse("No active API execution");
    }
    let id: Map<String, Value> = call.get("kwargs").unwrap_or_default();
    let id = id.get("clarify_id").cloned();
    let id = id.ok_or_else(|| HermesError::new("builtins:KeyError", "clarify_id"))?;
    Ok(answer(json!({"success": true, "message_id": id})))
}

/// The settings and the secrets of a profile, for as long as the work runs. A gateway with one profile needs no scope.
async fn scope(call: &Call) -> Result<Value, HermesError> {
    let profile: Value = call.get("profile").unwrap_or_default();
    let enter = "gateway.run:_profile_runtime_scope";
    if is_true(&profile) {
        let home = Made::by("hermes_cli.profiles:get_profile_dir", [profile], json!({}));
        let scope = Live::name(call, enter).make("", [home]).await?;
        return Ok(json!(scope));
    }
    let find = async {
        let Truth(has_more) =
            ask(call, "agent.secret_scope:is_multiplex_active", json!([])).await?;
        if !has_more {
            return Ok(None);
        }
        // Without a scope, the first secret that the work reads would be an error.
        let home = Made::by("hermes_constants:get_hermes_home", json!([]), json!({}));
        Live::name(call, enter).make("", [home]).await
    };
    match find.await {
        Err(error) if error.is_cancel() => Err(error),
        Ok(Some(scope)) => Ok(json!(scope)),
        _ => Ok(json!(Made::by(
            "contextlib:nullcontext",
            json!([]),
            json!({})
        ))),
    }
}

async fn is_ending(runner: &Live<'_>) -> Result<bool, HermesError> {
    for field in ["_draining", "_external_drain_active"] {
        let is: Option<Truth> = runner.known_field(field).await?;
        if is.is_some_and(|Truth(is)| is) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether the gateway finished its start. A gateway that ends says no, and nothing means that it still starts.
async fn is_started(runner: &Live<'_>) -> Result<Option<bool>, HermesError> {
    if is_ending(runner).await? {
        return Ok(Some(false));
    }
    let is_started: Option<Truth> = runner.known_field("_running").await?;
    Ok(is_started.is_none_or(|Truth(is)| is).then_some(true))
}

/// A timed job can come before all apps are connected. It waits for them, or the sender tries again later.
async fn wait_for_start(call: &Call) -> Result<Value, Halt> {
    let Some(runner) = Live::optional(call, "runner") else {
        return Ok(Value::Null);
    };
    let longest: f64 = or_python(call.need(LONGEST_START))?;
    let pause: Value = or_python(call.need(PAUSE))?;
    let received: f64 = or_python(call.get("received_at"))?;
    let event_loop = Live::name(call, "asyncio:get_running_loop");
    let event_loop = event_loop.part_of("", ()).await?;
    let state = "gateway.platforms.api_server_fire_startup:startup_verdict";
    loop {
        // The gateway can also begin to end while the job waits.
        let is_started: Option<bool> = runner.function(state, [&runner]).await?;
        if is_started == Some(true) {
            return Ok(Value::Null);
        }
        let is_late = event_loop.call::<f64>("time", ()).await? >= received + longest;
        if is_started.is_some() || is_late {
            let job = Object::argument("job_id");
            let body = json!({"error": "gateway unreachable; retry", "job_id": job});
            let named = json!({"status": 503, "headers": {"Retry-After": "60"}});
            return Ok(json!(Made::by("aiohttp.web:json_response", [body], named)));
        }
        ask::<Value>(call, "asyncio:sleep", json!([pause])).await?;
    }
}

async fn adapters(call: &Call) -> Result<Value, HermesError> {
    let own = Live::argument(call, "api_adapter");
    let mut runner = own.child("gateway_runner").await?;
    if runner.is_none() {
        let request = Live::argument(call, "request");
        runner = request.make("app.get", ["gateway_runner"]).await?;
    }
    if runner.is_none() {
        let find = Live::name(call, "gateway.run:_gateway_runner_ref");
        runner = match find.make("", ()).await {
            Err(error) if error.is_cancel() => return Err(error),
            runner => runner.unwrap_or_default(),
        };
    }
    let wait = "gateway.platforms.api_server_fire_startup:refuse_until_started";
    let named = json!({"received_at": Object::argument("received_at")});
    let refusal = Live::name(call, wait)
        .make_named("", json!([runner, Object::argument("job_id")]), named)
        .await?;
    let adapters = match &runner {
        Some(runner) => runner.child("adapters").await?,
        None => None,
    };
    let adapters = match adapters {
        Some(adapters) if adapters.is_true().await? => Some(adapters),
        _ => None,
    };
    Ok(json!(Tuple {
        items: (refusal, adapters)
    }))
}

/// Takes a port for a listener. On a Mac two programs can take the same port without an error, so there the port must be
/// free. It can look taken for some seconds after a restart, and then this looks if somebody really answers there.
async fn take_port(call: &Call) -> Result<Value, Halt> {
    let is_mac = or_python(call.need::<String>(MAC))? == "darwin";
    let [runner, host, port] = ["runner", "host", "port"].map(Object::argument);
    let site = async |reuse: Option<bool>| {
        let site = Live::name(call, "aiohttp.web:TCPSite");
        site.part_of_named(
            "",
            json!([runner, host, port]),
            json!({"reuse_address": reuse}),
        )
        .await
    };
    let first = site(is_mac.then_some(false)).await?;
    let Err(error) = first.call::<Value>("start", ()).await else {
        return Ok(json!(first));
    };
    if !is_mac
        || !is_a(call, &error, Object::name("builtins:OSError")).await
        || number(&error) != call.need(IN_USE)
    {
        return Err(error.into());
    }
    let is_any = "gateway.platforms.tcp_site:is_wildcard_host";
    let Truth(is_any) = ask(call, is_any, json!([host])).await?;
    let probe = Object::name("gateway.platforms.tcp_site:has_live_listener");
    if is_any || ask(call, "asyncio:to_thread", json!([probe, host, port])).await? {
        return Err(error.into());
    }
    first.call::<Value>("stop", ()).await?;
    let given = |name| str_of(&call.get::<Value>(name).unwrap_or_default());
    tracing::info!(
        "[{}] {}:{} busy without a live listener (TIME_WAIT from the previous gateway); rebinding with SO_REUSEADDR",
        given("log_tag"),
        given("host"),
        given("port"),
    );
    let second = site(Some(true)).await?;
    second.call::<Value>("start", ()).await?;
    Ok(json!(second))
}
