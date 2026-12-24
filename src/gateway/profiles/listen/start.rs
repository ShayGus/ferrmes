//! The start of the listener of the gateway. An address of a private network can come some seconds after the start of the
//! computer, so the gateway waits for it. When the web app cannot start, the gateway still listens for its own programs.

use serde_json::{Value, json};

use super::{address::port_of, webapp};
use crate::gateway::{
    profiles::{
        http::{ask, is_a, later, made, part_of, text_of},
        served::says,
    },
    python::{is_true, str_of, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth, Tuple},
    },
};

macro_rules! listener {
    ($name:literal) => {
        concat!("gateway.run_runtime_listener:", $name)
    };
}

const PORT: &str = listener!("private_listener_port");
const PRIVATE: &str = listener!("_start_private_listener");
const CLOSE: &str = listener!("_close_listener_if_stopping");
const WAIT: &str = listener!("_wait_for_address_retry");
const CLOCK: &str = listener!("time.monotonic");
const IS_ENDING: &str = "gateway.run_common:startup_should_abort";
const NO_ADDRESS: &str = "errno:EADDRNOTAVAIL";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(WAIT, &[], |call| {
        Box::pin(async move { Some(Answer::result(wait(&call).await)) })
    })
    .in_step(),
    Rule::flow(CLOSE, &[], |call| {
        Box::pin(async move { Some(Answer::result(close(&call).await.map(Value::from))) })
    })
    .in_step(),
    Rule::flow(PORT, &[], |call| {
        Box::pin(async move { Some(Answer::result(port(&call).await)) })
    }),
    Rule::flow(PRIVATE, &[], |call| {
        Box::pin(async move { Some(Answer::result(private(&call).await)) })
    }),
    Rule::flow(listener!("exit_on_invalid_api_port"), &[], |call| {
        Box::pin(async move { Some(Answer::result(check_port(&call).await)) })
    }),
    Rule::flow(
        listener!("_start_gateway_api_waiting_for_address"),
        &[],
        |call| Box::pin(async move { Some(Answer::result(start(&call).await)) }),
    )
    .in_step(),
    Rule::flow(listener!("_webapp_unavailable_reason"), &[], |call| {
        Box::pin(async move { Some(Answer::result(reason(&call).await)) })
    }),
    Rule::flow(listener!("start_gateway_runtime_api"), &[], |call| {
        Box::pin(async move { Some(Answer::result(begin(&call).await)) })
    })
    .in_step(),
];

/// Waits for the next try. The end of the gateway ends the wait.
async fn wait(call: &Call) -> Result<Value, HermesError> {
    let runner = Live::argument(call, "runner");
    let delay = Object::argument("delay");
    let end = runner.child("_shutdown_event").await?;
    if let Some(end) = end
        && end.is_one_of(&["asyncio:Event"]).await?
    {
        if says(&end, "is_set").await? {
            return Ok(Value::Null);
        }
        let wait = Live::name(call, "asyncio:wait_for");
        let end = later(&end, "wait", json!([]), json!({}));
        let wait = wait.call_named::<Value>("", [end], json!({"timeout": delay}));
        return match wait.await {
            Err(error) if !error.is("builtins:TimeoutError") => Err(error),
            _ => Ok(Value::Null),
        };
    }
    ask(call, "asyncio:sleep", json!([delay])).await
}

async fn is_ending(call: &Call) -> Result<bool, HermesError> {
    let Truth(is_ending) = ask(call, IS_ENDING, json!([Object::argument("runner")])).await?;
    Ok(is_ending)
}

/// Closes a new listener if the gateway ends already.
async fn close(call: &Call) -> Result<bool, HermesError> {
    if !is_ending(call).await? {
        return Ok(false);
    }
    let api = Live::argument(call, "run_api");
    if let Some(stop) = api.child("stop_gateway_api").await?
        && ask::<bool>(call, "builtins:callable", json!([stop])).await?
    {
        stop.call::<Value>("", [Object::argument("handle")]).await?;
    }
    Ok(true)
}

/// `gateway.api_port`: a fixed port for the programs of this computer, or 0 for any one. A wrong value is an error,
/// because a rule of the person can allow only that port.
async fn port(call: &Call) -> Result<Value, HermesError> {
    let settings = Live::name(call, "hermes_cli.config:load_config_readonly");
    let settings = settings.part_of("", ()).await?;
    let value: Value = match settings.make("get", ["gateway"]).await? {
        Some(part) if part.is_one_of(&["builtins:dict"]).await? => {
            part.call("get", ["api_port"]).await?
        }
        _ => Value::Null,
    };
    let is_any = match &value {
        Value::Null => true,
        Value::String(text) => matches!(text.as_str(), "" | "0"),
        value => value.as_i64() == Some(0),
    };
    if is_any {
        return Ok(json!(0));
    }
    // The value can be a secret of a variable, so it is not in the text.
    let text = "gateway.api_port must be 0 or a port number (1-65535)";
    port_of(&value).ok_or_else(|| HermesError::new(listener!("ApiPortError"), text))
}

/// Starts the listener for the programs of this computer only.
async fn private(call: &Call) -> Result<Value, HermesError> {
    let port: Value = ask(call, PORT, json!([])).await?;
    let named = if is_true(&port) {
        json!({"port": port})
    } else {
        json!({})
    };
    let api = Live::argument(call, "run_api");
    let runner = json!([Object::argument("runner")]);
    // The caller waits for it.
    Ok(later(&api, "start_gateway_api", runner, named))
}

/// Ends the program for a wrong port, before it stops a gateway that runs.
async fn check_port(call: &Call) -> Result<Value, HermesError> {
    let error = match ask::<Value>(call, PORT, json!([])).await {
        Err(error) if error.is(listener!("ApiPortError")) => error,
        done => return done.map(|_| Value::Null),
    };
    let code = "gateway.restart:GATEWAY_FATAL_CONFIG_EXIT_CODE";
    let code: i64 = Live::name(call, code).field("").await?;
    let text = text_of(call, &error).await;
    tracing::error!("Gateway exiting {code}: {text}");
    let print = Live::name(call, "builtins:print");
    let named = json!({"file": Object::name("sys:stderr"), "flush": true});
    print.call_named::<Value>("", [text], named).await?;
    Err(HermesError::new("builtins:SystemExit", code).with("code", code))
}

/// Starts the listener. It waits for an address that no network card has yet, and for nothing else. `None` means that
/// the gateway ends.
async fn start(call: &Call) -> Result<Value, HermesError> {
    let given = Object::argument;
    let clock = async || ask::<f64>(call, CLOCK, json!([])).await;
    let limit: f64 = call.get("wait_seconds").unwrap_or_default();
    let api = Live::argument(call, "run_api");
    let has_web = Live::optional(call, "webapp").is_some();
    let companion = webapp!("loopback_companion");
    let may_wait = limit > 0.0
        && has_web
        && ask::<Truth>(call, companion, json!([given("host")]))
            .await?
            .0;
    let end = clock().await? + limit;
    let mut is_told = false;
    loop {
        if is_ending(call).await? {
            return Ok(Value::Null);
        }
        let start = if has_web {
            let named = json!({
                "host": given("host"), "port": given("port"), "webapp": given("webapp"),
            });
            api.make_named("start_gateway_api", [given("runner")], named)
                .await
        } else {
            let start = Live::name(call, PRIVATE);
            start.make("", [given("run_api"), given("runner")]).await
        };
        let error = match start {
            Ok(handle) => {
                let is_closed = json!([given("run_api"), given("runner"), handle]);
                let Truth(is_closed) = ask(call, CLOSE, is_closed).await?;
                return Ok(if is_closed {
                    Value::Null
                } else {
                    json!(handle)
                });
            }
            // The address of the second listener is always there, so waiting does not help.
            Err(error) if is_a(call, &error, part_of(&api, "ListenerAddressError")).await => {
                return Err(error);
            }
            Err(error) if is_a(call, &error, Object::name("builtins:OSError")).await => error,
            Err(error) => return Err(error),
        };
        if is_ending(call).await? {
            return Ok(Value::Null);
        }
        let rest = end - clock().await?;
        if !may_wait || rest <= 0.0 || !is_missing(call, &error).await? {
            return Err(error);
        }
        if !is_told {
            let host = str_of(&call.get("host").unwrap_or_default());
            tracing::warn!(
                "Webapp: {host} is not assigned to any interface yet; retrying for up to {rest:.0}s"
            );
            is_told = true;
        }
        let pause = Object::name(listener!("_WEBAPP_ADDRESS_POLL_SECONDS"));
        let pause = made("builtins:min", json!([pause, rest]));
        ask::<Value>(call, WAIT, json!([given("runner"), pause])).await?;
    }
}

/// Whether no network card has the address.
async fn is_missing(call: &Call, error: &HermesError) -> Result<bool, HermesError> {
    let args = json!([part_of(error, "errno"), Object::name(NO_ADDRESS)]);
    ask(call, "operator:eq", args).await
}

/// Why the web app is off, for the person.
async fn reason(call: &Call) -> Result<Value, HermesError> {
    let error = Live::argument(call, "exc");
    let text = async |object: Value| ask::<String>(call, "builtins:str", json!([object])).await;
    let is_one = async |class: &str| error.is_one_of(&[class]).await;
    if is_one("builtins:SystemExit").await? {
        // The text of the check says what to do.
        let text = text(part_of(&error, "code")).await?;
        return Ok(strip(&text).into());
    }
    if is_one(webapp!("BrowserCredentialError")).await? {
        return Ok(text(json!(error)).await?.into());
    }
    let is_os = is_one("builtins:OSError").await?;
    let own_text = if is_os {
        error.field("strerror").await?
    } else {
        Value::Null
    };
    let mut cause = if is_true(&own_text) {
        str_of(&own_text)
    } else {
        text(json!(error)).await?
    };
    let host: String = call.get("host").unwrap_or_default();
    if is_os {
        let file: Value = error.field("filename").await?;
        if is_true(&file) {
            return Ok(format!("could not use {} ({cause})", str_of(&file)).into());
        }
        let is_missing: bool = ask(
            call,
            "operator:eq",
            json!([part_of(&error, "errno"), Object::name(NO_ADDRESS)]),
        )
        .await?;
        let companion: Value = ask(call, webapp!("loopback_companion"), json!([host])).await?;
        let second = part_of(Object::argument("run_api"), "ListenerAddressError");
        let is_second =
            async || ask::<bool>(call, "builtins:isinstance", json!([error, second])).await;
        if is_missing && is_true(&companion) && !is_second().await? {
            cause = "the address is not assigned to any network interface on this machine".into();
        }
    }
    // The second listener names its own address.
    let address: Option<Value> = error.known_field("address").await?;
    let address = match address.filter(is_true) {
        Some(address) => str_of(&address),
        None => format!("{host}:{}", call.get::<Value>("port").unwrap_or_default()),
    };
    Ok(format!("could not listen on {address} ({cause})").into())
}

/// Starts the listener with the web app, or without it when the web app cannot start.
async fn begin(call: &Call) -> Result<Value, HermesError> {
    let runner = Live::argument(call, "runner");
    let home: Value = ask(call, "hermes_constants:get_hermes_home", json!([])).await?;
    let register = webapp!("register_control_verbs");
    ask::<Value>(call, register, json!([runner, home])).await?;
    let plan = Live::name(call, webapp!("listener_plan"));
    let plan = plan.part_of("", [&home]).await?;
    let (host, port): (String, Value) = (plan.value(0).await?, plan.value(1).await?);
    let (web, wrong) = (plan.item(2).await?, plan.value::<Value>(3).await?);
    let status = if is_true(&wrong) {
        json!({"state": "unavailable", "url": null, "reason": wrong})
    } else if web.is_none() {
        json!({"state": "off", "url": null, "reason": null})
    } else {
        super::verbs::starting()
    };
    runner.set("webapp_status", status).await?;
    // The module itself, because a test can put another function into it.
    let api = Live::name(call, "importlib:import_module");
    let api = api.part_of("", ["gateway.run_api"]).await?;
    let start = Live::name(call, listener!("_start_gateway_api_waiting_for_address"));
    let named = json!({
        "host": host, "port": port, "webapp": web, "wait_seconds": Object::argument("address_wait"),
    });
    let started = start.make_named("", json!([api, runner]), named).await;
    let forget = async || runner.set("session_api", Value::Null).await;
    match started {
        Ok(None) => {
            forget().await?;
            return Ok(Value::Null);
        }
        Ok(Some(handle)) => {
            runner.set("session_api", handle).await?;
            if web.is_some() {
                serve(call, &runner, &host, &port).await?;
            }
        }
        Err(error) if !is_a(call, &error, usual()).await => return Err(error),
        Err(error) => {
            if is_ending(call).await? {
                forget().await?;
                return Ok(Value::Null);
            }
            if web.is_none() {
                return Err(error);
            }
            let named = json!({"host": host, "port": port, "run_api": api});
            let reason = Live::name(call, listener!("_webapp_unavailable_reason"));
            let reason: String = reason.call_named("", json!([error]), named).await?;
            tracing::error!("Webapp unavailable: {reason}");
            let status = json!({"state": "unavailable", "url": null, "reason": reason});
            runner.set("webapp_status", status).await?;
            if !fall_back(call, &runner, &api, &home).await? {
                return Ok(Value::Null);
            }
        }
    }
    let origin = json!(["api_origin", part_of(&runner, "session_api.api_origin")]);
    runner
        .call::<Value>("session_runtime_descriptor.__setitem__", origin)
        .await?;
    let all = made("gateway.run_runtime:_authorities", json!([runner]));
    let all = runner.other("builtins:list").part_of("", [all]).await?;
    for place in 0..all.length().await? {
        let recover = "gateway.run_runtime:_recover_profile_bot_mailbox";
        let owner = all.item(place).await?;
        ask::<Value>(call, recover, json!([runner, owner])).await?;
    }
    Ok(Value::Null)
}

/// `Exception` and `SystemExit`. The check of the sign-in ends with the second one.
fn usual() -> Tuple<[Object; 2]> {
    let items = ["builtins:Exception", "builtins:SystemExit"].map(Object::name);
    Tuple { items }
}

async fn serve(
    call: &Call,
    runner: &Live<'_>,
    host: &str,
    port: &Value,
) -> Result<(), HermesError> {
    let args = json!([host, port]);
    let url: Value = ask(call, webapp!("dial_origin"), args.clone()).await?;
    let mut status = json!({"state": "serving", "url": url, "reason": null});
    let own: Value = ask(call, webapp!("bind_origin"), args).await?;
    if is_true(&own) {
        // The address that a browser opens.
        status["address"] = own;
    }
    runner.set("webapp_status", status).await
}

/// Listens only for the programs of this computer. Returns whether the gateway goes on.
async fn fall_back(
    call: &Call,
    runner: &Live<'_>,
    api: &Live<'_>,
    home: &Value,
) -> Result<bool, HermesError> {
    // Another program can have the port of the web app now, and an open browser sends its secret there. So the secret
    // changes. It works for no gateway after that.
    let change = Live::name(call, webapp!("browser_session_token"));
    let change = change.call_named::<Value>("", [home], json!({"rotate": true}));
    match change.await {
        Err(error) if super::token::is_os_error(call, &error).await => {
            let why = text_of(call, &error).await;
            tracing::warn!("Could not replace the Webapp's browser credential: {why}");
        }
        done => drop(done?),
    }
    let start = Live::name(call, PRIVATE);
    let handle = start.make("", json!([api, runner])).await?;
    let args = json!([api, runner, handle]);
    let Truth(is_closed) = ask(call, CLOSE, args).await?;
    let handle = if is_closed { None } else { handle };
    runner.set("session_api", &handle).await?;
    Ok(!is_closed)
}
