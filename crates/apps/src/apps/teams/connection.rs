//! The connection to Teams. Microsoft sends each message to the web server of the bot, and signs it.

use serde_json::{Value, json};

use super::HERE;
use crate::{
    apps::kit::fill,
    commands::{
        function,
        step::{Step, except, is_a, log_error},
    },
    python::{is_true, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, for_python},
    },
};

/// The path for the messages of Teams.
const PLACE: &str = "/api/messages";

/// The functions that the bot gives to the web server and to the library of Microsoft.
const IS_WELL: &str = "plugins.platforms.teams.adapter:TeamsAdapter.connect.<locals>.<lambda>";
const ON_MESSAGE: &str =
    "plugins.platforms.teams.adapter:TeamsAdapter.connect.<locals>._handle_message";
const ON_CARD: &str =
    "plugins.platforms.teams.adapter:TeamsAdapter.connect.<locals>._handle_card_action";
const RESPOND: &str =
    "plugins.platforms.teams.adapter:_AiohttpBridgeAdapter.register_route.<locals>.respond";
const ADMITTED: &str =
    "plugins.platforms.teams.adapter:_AiohttpBridgeAdapter.register_route.<locals>.admitted";
const RELEASE: &str = "plugins.platforms.teams.adapter:_AiohttpBridgeAdapter.register_route.<locals>.admitted.<locals>.release";
/// What happens after the check of the sender. In Hermes this is a part of `precheck_and_validate`.
const CHECKED: &str =
    "plugins.platforms.teams.adapter:_offload_webhook_validation.<locals>.checked";
const REFUSED: &str =
    "plugins.platforms.teams.adapter:_offload_webhook_validation.<locals>.refused";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.teams.adapter:TeamsAdapter.connect",
        |call| async { connect(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.teams.adapter:TeamsAdapter.disconnect",
        |call| async {
            let me = Live::argument(call, "self");
            me.set("_running", false).await?;
            if let Some(server) = me.child("_runner").await?
                && server.is_true().await?
            {
                server.run("cleanup", ()).await?;
            }
            for part in ["_app", "_runner"] {
                me.set(part, Value::Null).await?;
            }
            me.run("_mark_disconnected", ()).await?;
            tracing::info!("[teams] Disconnected");
            Step::Ok(())
        }
    ),
    flow!(IS_WELL, |call| async {
        let answer = Live::name(call, "plugins.platforms.teams.adapter:web.Response");
        answer
            .part_of_named("", (), json!({"text": "ok"}))
            .await
            .map(|answer| json!(answer))
    }),
    flow!(ON_MESSAGE, |call| async {
        let me = Live::argument(call, "self");
        me.run("_on_message", [me.given("ctx")]).await
    }),
    flow!(ON_CARD, |call| async {
        let me = Live::argument(call, "self");
        let answer = me.make("_on_card_action", [me.given("ctx")]).await?;
        Step::Ok(json!(answer))
    }),
    function!(
        "plugins.platforms.teams.adapter:_AiohttpBridgeAdapter.__init__",
        |call| {
            let me = Live::argument(&call, "self");
            let app = me.given("aiohttp_app");
            fill(
                &me,
                json!({"_aiohttp_app": app, "_pending": 0, "_auth_precheck": null}),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.teams.adapter:_AiohttpBridgeAdapter.set_auth_precheck",
        |call| {
            let me = Live::argument(&call, "self");
            me.set("_auth_precheck", me.given("check")).await
        }
    ),
    function!(
        "plugins.platforms.teams.adapter:_AiohttpBridgeAdapter.register_route",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let is_ours = call.get::<Value>("path").is_some_and(|path| path == PLACE);
                let known = json!({"self": me, "handler": me.given("handler")});
                let work = if is_ours { ADMITTED } else { RESPOND };
                let work = me.callback(work, known, &["request"]).await?;
                let args = (me.given("method"), me.given("path"), work);
                me.run("_aiohttp_app.router.add_route", args).await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.teams.adapter:_AiohttpBridgeAdapter.serve_static",
        |_call| Step::Ok(())
    ),
    flow!(
        "plugins.platforms.teams.adapter:_AiohttpBridgeAdapter.start",
        |_call| async {
            let text = "aiohttp server is managed by the adapter";
            Step::<()>::Err(HermesError::new("builtins:NotImplementedError", text))
        }
    ),
    flow!(
        "plugins.platforms.teams.adapter:_AiohttpBridgeAdapter.stop",
        |_call| async { Step::Ok(()) }
    ),
    flow!(RESPOND, |call| async {
        let request = Live::argument(call, "request");
        let body = request.make("json", ()).await?;
        dispatch(
            &request.given("handler"),
            json!(body),
            &heads(&request).await?,
        )
        .await
    }),
    flow!(ADMITTED, |call| async {
        admit(&Live::argument(call, "self")).await
    }),
    function!(RELEASE, |call| {
        // More than one part of a request calls this, and only the first call counts.
        let me = Live::argument(&call, "self");
        async {
            let held = me.given("held");
            if held.is_true().await? {
                held.run("clear", ()).await?;
                let pending: i64 = me.field("_pending").await?;
                me.set("_pending", pending - 1).await?;
            }
            Step::Ok(())
        }
        .await
    }),
    function!(
        "plugins.platforms.teams.adapter:_offload_webhook_validation",
        |call| { offload(&Live::argument(&call, "app")).await }
    ),
    function!(CHECKED, |call| {
        let request = Live::name(&call, "plugins.platforms.teams.adapter:_webhook_admission");
        async {
            match request.make("get", ()).await? {
                Some(request) => request.run("release", ()).await,
                None => Step::Ok(()),
            }
        }
        .await
    }),
    function!(REFUSED, |call| {
        let seconds = Live::argument(&call, "seconds");
        async {
            let request = seconds.other(&format!("{HERE}_webhook_admission"));
            match request.make("get", ()).await? {
                Some(request) => request.set("retry_after", seconds).await,
                None => Step::Ok(()),
            }
        }
        .await
    }),
];

/// Tells the gateway why the bot cannot connect.
async fn fail(me: &Live<'_>, code: &str, why: &str, can_retry: bool) -> Step<bool> {
    let named = json!({"retryable": can_retry});
    me.call_named::<Value>("_set_fatal_error", (code, why), named)
        .await?;
    Ok(false)
}

async fn connect(me: &Live<'_>) -> Step<bool> {
    let own = |name: &str| me.other(&format!("{HERE}{name}"));
    // A bot that connects again did not load the library before.
    own("check_teams_requirements")
        .call::<Value>("", ())
        .await?;
    for (names, package, why) in [
        (
            ["App", "ClientOptions"].as_slice(),
            "microsoft-teams-apps",
            "could not be installed",
        ),
        (&["AIOHTTP_AVAILABLE"], "aiohttp", "not installed"),
    ] {
        for name in names {
            let part = own(name).child("").await?;
            let is_there = match part {
                Some(part) if *name == "AIOHTTP_AVAILABLE" => part.is_true().await?,
                part => part.is_some(),
            };
            if !is_there {
                let python: Value = me.other("sys:executable").field("").await?;
                let python = str_of(&python);
                let text = format!("{package} {why}. Run: {python} -m pip install {package}");
                return fail(me, "MISSING_SDK", &text, false).await;
            }
        }
    }
    for part in ["_client_id", "_client_secret", "_tenant_id"] {
        if !is_true(&me.field(part).await?) {
            let text = "TEAMS_CLIENT_ID, TEAMS_CLIENT_SECRET, and TEAMS_TENANT_ID are all required";
            return fail(me, "MISSING_CREDENTIALS", text, false).await;
        }
    }
    let Err(error) = except(start(me).await)? else {
        return Ok(true);
    };
    let text = format!("Teams connection failed: {}", error.text());
    fail(me, "CONNECT_FAILED", &text, true).await?;
    let text = format!("[teams] Failed to connect: {}", error.text());
    log_error(
        me,
        "plugins.platforms.teams.adapter",
        "error",
        &text,
        &error,
    )
    .await?;
    Ok(false)
}

async fn start(me: &Live<'_>) -> Step<()> {
    // A message of Teams is much smaller, and the server refuses a bigger one.
    const MOST: u32 = 1_048_576;
    let own = |name: &str| me.other(&format!("{HERE}{name}"));
    let web = own("web.Application");
    let web = web
        .part_of_named("", (), json!({"client_max_size": MOST}))
        .await?;
    let is_well = me.callback(IS_WELL, json!({}), &["_"]).await?;
    web.run("router.add_get", ("/health", is_well)).await?;
    let bridge = own("_AiohttpBridgeAdapter").part_of("", [&web]).await?;
    let agent = json!({"headers": {"User-Agent": "Hermes"}});
    let settings = json!({
        "client_id": me.field::<Value>("_client_id").await?,
        "client_secret": me.field::<Value>("_client_secret").await?,
        "tenant_id": me.field::<Value>("_tenant_id").await?,
        "http_server_adapter": bridge,
        "client": own("ClientOptions").part_of_named("", (), agent).await?,
    });
    let app = own("App").part_of_named("", (), settings).await?;
    me.set("_app", &app).await?;
    // `initialize` makes the route for the messages, so all functions must be there before it.
    for (event, work) in [("on_message", ON_MESSAGE), ("on_card_action", ON_CARD)] {
        let work = me.callback(work, json!({"self": me}), &["ctx"]).await?;
        app.run(event, [work]).await?;
    }
    me.run("_wire_plugin_handlers", [&app]).await?;
    app.run("initialize", ()).await?;
    own("_offload_webhook_validation")
        .run("", (&app, &bridge))
        .await?;
    // A profile without a port of its own is on the server of the default profile, and gets no server here.
    let host: Value = me.field("_host").await?;
    let port: Value = me.field("_port").await?;
    let listen = me.other("gateway.platforms.shared_ingress:bind_listener");
    let server = listen.make("", (me, &web, &host, &port, PLACE)).await?;
    me.set("_runner", &server).await?;
    me.set("_running", true).await?;
    me.run("_mark_connected", ()).await?;
    if server.is_some() {
        let host = if is_true(&host) {
            str_of(&host)
        } else {
            "* (all interfaces, IPv4+IPv6)".to_owned()
        };
        tracing::info!("[teams] Webhook server listening on {host}:{port}{PLACE}");
    }
    Ok(())
}

/// `dict(request.headers)`.
async fn heads<'a>(request: &Live<'a>) -> Step<Live<'a>> {
    let heads = request.part("headers").await?;
    request.other("builtins:dict").part_of("", [heads]).await
}

/// `Response(status=..., ...)`.
async fn answer(any: &Live<'_>, status: Value, mut named: Value) -> Step<Value> {
    named["status"] = status;
    let answer = any.other("aiohttp.web:Response");
    answer
        .part_of_named("", (), named)
        .await
        .map(|answer| json!(answer))
}

/// Gives a request to the library of Microsoft, and sends its answer back.
async fn dispatch(handler: &Live<'_>, body: Value, heads: &Live<'_>) -> Step<Value> {
    let request = handler.other(&format!("{HERE}HttpRequest"));
    let named = json!({"body": body, "headers": heads});
    let request = request.part_of_named("", (), named).await?;
    let result = handler.part_of("", [request]).await?;
    let status: Value = result.call("get", ("status", 200)).await?;
    let Some(body) = result.make("get", ["body"]).await? else {
        return answer(handler, status, json!({})).await;
    };
    let body: String = handler.function("json:dumps", [body]).await?;
    answer(
        handler,
        status,
        json!({"body": body, "content_type": "application/json"}),
    )
    .await
}

/// A request for the bot. Strangers can send some too, so the bot looks at the head first, reads the body only for a
/// short time, and checks only a few requests at a time.
async fn admit(me: &Live<'_>) -> Step<Value> {
    const MOST: i64 = 4;
    let own = |name: &str| me.other(&format!("{HERE}{name}"));
    let request = me.given("request");
    let later =
        |seconds: String| answer(me, 503.into(), json!({"headers": {"Retry-After": seconds}}));
    let heads = heads(&request).await?;
    let mut token = Value::Null;
    if let Some(look) = me.child("_auth_precheck").await? {
        token = look.call("", [&heads]).await?;
        if token.is_null() {
            let named =
                json!({"text": r#"{"error": "Unauthorized"}"#, "content_type": "application/json"});
            return answer(me, 401.into(), named).await;
        }
    }
    if me.field::<i64>("_pending").await? >= MOST {
        return later("1".to_owned()).await;
    }
    let seconds: Value = own("_WEBHOOK_BODY_TIMEOUT").field("").await?;
    let limit = me.other("asyncio:timeout");
    let body = match limit.within("", [seconds], request.make("json", ())).await {
        Err(error) if is_a(me, &error, &["builtins:TimeoutError"]).await? => {
            return answer(me, 408.into(), json!({})).await;
        }
        body => body?,
    };
    let pending: i64 = me.field("_pending").await?;
    if pending >= MOST {
        return later("1".to_owned()).await;
    }
    me.set("_pending", pending + 1).await?;
    // An empty list says that the place is free again.
    let held = me.other("builtins:list").part_of("", [[true]]).await?;
    let known = json!({"self": me, "held": held});
    let Some(release) = me.callback(RELEASE, known, &[]).await? else {
        return Err(HermesError::new(
            "builtins:TypeError",
            "there is no function for the end",
        ));
    };
    let state = own("_WebhookAdmission")
        .part_of("", (&release, token))
        .await?;
    let current = own("_webhook_admission");
    let before = current.part_of("set", [&state]).await?;
    let work = async {
        let done = dispatch(&me.given("handler"), json!(body), &heads).await?;
        let wait: Value = state.field("retry_after").await?;
        if is_true(&wait) {
            return later(str_of(&wait)).await;
        }
        Ok(done)
    };
    let done = work.await;
    current.run("reset", [before]).await?;
    release.run("", ()).await?;
    done
}

/// The library of Microsoft asks for public keys while it checks a request. The Python one stops the event loop for it,
/// so Hermes gives that work to a thread. The one in Rust does not, and it has the quick look at a token and the limit
/// for questions of Hermes.
async fn offload(app: &Live<'_>) -> Step<()> {
    let server = app.part("server").await?;
    if server.method("guard").await?.is_none() {
        return Err(for_python());
    }
    if server.is_on("is_open").await? {
        return Ok(());
    }
    let checked = app.callback(CHECKED, json!({}), &[]).await?;
    let refused = app.callback(REFUSED, json!({}), &["seconds"]).await?;
    server.run("guard", (checked, refused)).await?;
    app.given("bridge")
        .run("set_auth_precheck", [server.part("look").await?])
        .await
}
