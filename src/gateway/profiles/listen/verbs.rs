//! What `hermes webapp` asks a running gateway: how the web app is, a link that opens it one time, and to sign out all
//! browsers. Only a program of the same user gets an answer.

use serde_json::{Value, json};

use super::webapp;
use crate::gateway::{
    profiles::{
        http::{ask, made, part_of},
        served::is_set,
    },
    python::{is_true, str_of},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth},
    },
};

const STATUS: &str = webapp!("register_control_verbs.<locals>.webapp_status");
const LAUNCH: &str = webapp!("register_control_verbs.<locals>.webapp_launch");
const SIGN_OUT: &str = webapp!("register_control_verbs.<locals>.webapp_sign_out");
const STATE: &str = "webapp_status";
const NOT_BUILT: &str = "The Webapp is not built";
const NOT_READY: &str = "The Webapp is still starting; try again in a moment.";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(webapp!("use_own_sign_in"), &[], |call| {
        Box::pin(async move { Some(Answer::result(own_sign_in(&call).await)) })
    }),
    Rule::flow(webapp!("_one_use_links_work"), &[], |call| {
        Box::pin(async move {
            let system: String = call.get("platform")?;
            // A browser of Windows reaches Linux in Windows through a program of root, so nobody can check who it is.
            let is_wsl = ask::<bool>(&call, "hermes_constants:is_wsl", json!([]));
            let works = match system.as_str() {
                "win32" => Ok(true),
                "linux" => is_wsl.await.map(|is_wsl| !is_wsl),
                _ => Ok(false),
            };
            Some(Answer::result(works.map(Value::from)))
        })
    }),
    Rule::flow(webapp!("bundle_stale_reason"), &[], |call| {
        Box::pin(async move { Some(Answer::result(old(&call).await)) })
    }),
    Rule::flow(webapp!("bundle_missing_reason"), &[], |call| {
        Box::pin(async move { Some(Answer::result(missing(&call).await)) })
    }),
    Rule::flow(webapp!("_bundle_missing"), &[], |call| {
        Box::pin(async move {
            let web = Live::optional(&call, "web");
            let reason = missing_of(&call, web.as_ref()).await;
            Some(Answer::result(reason.map(Value::from)))
        })
    }),
    Rule::flow(webapp!("register_control_verbs"), &[], |call| {
        Box::pin(async move { Some(Answer::result(register(&call).await)) })
    }),
    Rule::flow(STATUS, &[], |call| {
        Box::pin(async move { Some(Answer::result(status(&call).await)) })
    }),
    Rule::flow(LAUNCH, &[], |call| {
        Box::pin(async move { Some(Answer::result(launch(&call).await)) })
    }),
    Rule::flow(SIGN_OUT, &[], |call| {
        Box::pin(async move { Some(Answer::result(sign_out(&call).await)) })
    }),
];

/// Uses the login of the web app itself at Nous, if there is one, and not that of `hermes dashboard`.
async fn own_sign_in(call: &Call) -> Result<Value, HermesError> {
    let home = part_of(Object::argument("webapp"), "home");
    let client = Live::name(call, "hermes_cli.webapp_access:sign_in_client");
    let Some(client) = client.make("", [home]).await? else {
        return Ok(Value::Null);
    };
    let of = |index: usize| made("operator:getitem", json!([client, index]));
    let args: Vec<Value> = (0..client.length().await?).map(of).collect();
    let listener = Live::name(call, "hermes_cli.dashboard_auth.listener_client:use");
    Ok(json!(listener.make("", args).await?))
}

/// Why a web app that `hermes update` could not build again is not in use.
async fn old(call: &Call) -> Result<Value, HermesError> {
    let check = "hermes_cli.webapp:webapp_bundle_stale";
    let Truth(is_old) = ask(call, check, json!([Object::argument("dist")])).await?;
    Ok(json!(is_old.then(|| format!(
        "{NOT_BUILT} for this version of Hermes: hermes update could not rebuild it. Run hermes webapp to rebuild it."
    ))))
}

/// Why the web app cannot open: its files are not there, or they are old.
async fn missing(call: &Call) -> Result<Value, HermesError> {
    let dist = Object::argument("dist");
    let page = made("pathlib:Path", json!([dist, "index.html"]));
    if ask(call, "pathlib:Path.is_file", json!([page])).await? {
        return ask(call, webapp!("bundle_stale_reason"), json!([dist])).await;
    }
    let page: String = ask(call, "builtins:str", json!([page])).await?;
    Ok(format!("{NOT_BUILT} ({page} is missing). Run hermes webapp to build it.").into())
}

/// The same for the files that the running web app uses.
async fn missing_of(call: &Call, web: Option<&Live<'_>>) -> Result<Option<String>, HermesError> {
    let Some(web) = web else { return Ok(None) };
    match web.child("app.state.web_dist").await? {
        Some(dist) => ask(call, webapp!("bundle_missing_reason"), json!([dist])).await,
        None => Ok(None),
    }
}

/// Lets `hermes webapp` ask this gateway, from the first moment on.
async fn register(call: &Call) -> Result<Value, HermesError> {
    let runner = Live::argument(call, "runner");
    let server = match Live::optional(call, "server") {
        None => runner.child("session_control_server").await?,
        server => server,
    };
    let Some(server) = server else {
        return Ok(Value::Null);
    };
    if runner.child(STATE).await?.is_none() {
        runner.set(STATE, starting()).await?;
    }
    let known = json!({
        "runner": runner,
        "home": Object::argument("home"),
        "links_checked": Object::argument("links_checked"),
    });
    let names = &["params", "_peer"];
    let verb = async |name| runner.callback(name, known.clone(), names).await;
    let verbs = json!({
        "webapp-status": verb(STATUS).await?,
        "webapp-launch": verb(LAUNCH).await?,
        "webapp-sign-out": verb(SIGN_OUT).await?,
    });
    server
        .call::<Value>("private_handlers.update", [verbs])
        .await?;
    Ok(Value::Null)
}

pub(super) fn starting() -> Value {
    json!({"state": "starting", "url": null, "reason": null})
}

fn not_now(text: impl Into<Value>) -> HermesError {
    HermesError::new("builtins:RuntimeError", text)
}

/// The web app, once the gateway serves it.
async fn web<'a>(runner: &Live<'a>) -> Result<Option<Live<'a>>, HermesError> {
    runner.child("session_api.app.web").await
}

async fn serving<'a>(runner: &Live<'a>) -> Result<(Value, Live<'a>), HermesError> {
    let status: Value = runner.field(STATE).await?;
    match str_of(&status["state"]).as_str() {
        "off" => Err(not_now(
            "The Webapp is off. Set webapp.enabled: true in config.yaml and restart the gateway.",
        )),
        "starting" => Err(not_now(NOT_READY)),
        "serving" => match web(runner).await? {
            Some(web) => Ok((status, web)),
            None => Err(not_now(NOT_READY)),
        },
        _ => {
            let reason = str_of(&status["reason"]);
            Err(not_now(format!("The Webapp is unavailable: {reason}")))
        }
    }
}

/// `hermes webapp --status`.
async fn status(call: &Call) -> Result<Value, HermesError> {
    let runner = Live::argument(call, "runner");
    let mut status: Value = runner.field(STATE).await?;
    let web = web(&runner).await?;
    let missing = missing_of(call, web.as_ref()).await?;
    if status["state"] != "serving" {
        return Ok(status);
    }
    if let Some(missing) = missing.filter(|missing| !missing.is_empty()) {
        return Ok(json!({"state": "unavailable", "url": null, "reason": missing}));
    }
    let pool: Value = Live::argument(call, "params").call("get", ["pool"]).await?;
    if pool == json!(true) {
        let secret: Value = ask(
            call,
            "hermes_cli.pool_claim:available_claim_secret",
            json!([]),
        )
        .await?;
        let ready = "gateway.run_api:runtime_ready";
        if is_true(&secret) && ask::<Truth>(call, ready, json!([runner])).await?.0 {
            status["pool_claim"] = json!(true);
        }
    }
    let Some(web) = web else {
        return Ok(status);
    };
    if is_set(&web.part("app.state").await?, "auth_required").await? {
        // The person sees a warning when this sign-in can let in more than one account.
        let many = "hermes_cli.dashboard_auth.single_owner:multi_account_providers";
        let many: Value = ask(call, many, json!([])).await?;
        if is_true(&many) {
            status["multi_account_sign_in"] = many;
        }
    }
    let bound: Option<Value> = web.known_field("app.state.bound_host").await?;
    if let Some(Value::String(host)) = bound {
        status["bind_host"] = host.into();
    }
    Ok(status)
}

/// A link that opens the web app one time.
async fn launch(call: &Call) -> Result<Value, HermesError> {
    let runner = Live::argument(call, "runner");
    let params = Live::argument(call, "params");
    let query = match params.call("get", ["profile"]).await? {
        Value::Null => String::new(),
        Value::String(profile) if is_name(call, &profile).await? => format!("?profile={profile}"),
        _ => {
            let text = "profile must be a profile name";
            return Err(HermesError::new("builtins:ValueError", text));
        }
    };
    let (status, web) = serving(&runner).await?;
    if let Some(missing) = missing_of(call, Some(&web))
        .await?
        .filter(|text| !text.is_empty())
    {
        return Err(not_now(format!("The Webapp is unavailable: {missing}")));
    }
    let state = web.part("app.state").await?;
    let is_private = "hermes_cli.web_server_surface:private_launch";
    let Truth(is_private) = ask(call, is_private, json!([state])).await?;
    if !is_private {
        return sign_in_link(call, &state, &status, &query).await;
    }
    // Where nobody can check whose browser it is, the person opens the link by hand.
    let is_checked: Option<Value> = call
        .get("links_checked")
        .filter(|given: &Value| !given.is_null());
    let is_checked = match is_checked {
        Some(is_checked) => is_true(&is_checked),
        None => {
            ask::<Truth>(call, webapp!("_one_use_links_work"), json!([]))
                .await?
                .0
        }
    };
    let link = Live::name(call, "hermes_cli.web_routers.webapp:launch_url");
    let args = json!([state, status["url"], query]);
    let link: Value = link
        .call_named("", args, json!({"checked": is_checked}))
        .await?;
    let time = Object::name("hermes_cli.web_routers.webapp:LAUNCH_TICKET_TTL_SECONDS");
    Ok(json!({"url": link, "private": !is_checked, "expires_in_seconds": time}))
}

async fn is_name(call: &Call, profile: &str) -> Result<bool, HermesError> {
    let form = Live::name(call, "hermes_constants:PROFILE_ID_RE");
    Ok(form.make("match", [profile]).await?.is_some())
}

/// The address where a person signs in. The sign-in comes back to the same address, so the browser must start there.
async fn sign_in_link(
    call: &Call,
    state: &Live<'_>,
    status: &Value,
    query: &str,
) -> Result<Value, HermesError> {
    let bound = state.known_field::<Value>("bound_host").await?;
    let port = made("urllib.parse:urlsplit", json!([status["url"]]));
    let public = made(
        "hermes_cli.dashboard_auth.prefix:resolve_public_url",
        json!([state]),
    );
    let args = json!([
        Object::argument("home"),
        bound.unwrap_or_else(|| json!("")),
        part_of(port, "port"),
        public,
    ]);
    let find = Live::name(call, "hermes_cli.webapp_access:sign_in_address");
    let found = find.part_of("", args).await?;
    let (address, note): (Value, Value) = (found.value(0).await?, found.value(1).await?);
    let address = if is_true(&address) {
        &address
    } else {
        &status["url"]
    };
    let mut link = json!({
        "url": format!("{}/{query}", str_of(address)),
        "private": false,
        "expires_in_seconds": null,
        "sign_in": true,
    });
    if !note.is_null() {
        link["note"] = note;
    }
    Ok(link)
}

/// Signs out all browsers: each one loses its access at once. The programs of this computer stay connected.
async fn sign_out(call: &Call) -> Result<Value, HermesError> {
    let runner = Live::argument(call, "runner");
    let status: Value = runner.field(STATE).await?;
    if status["state"] == "starting" {
        // The secret can be in the memory of the starting web app already, and a new file does not change that.
        return Err(not_now(NOT_READY));
    }
    let make = Live::name(call, webapp!("browser_session_token"));
    let make = make.call_named::<Value>("", [Object::argument("home")], json!({"rotate": true}));
    if status["state"] != "serving" {
        make.await?;
        return Ok(json!({
            "signed_out": true, "serving": false, "sign_in_gate": false, "connections_closed": 0,
        }));
    }
    let (_, web) = serving(&runner).await?;
    let ended = "hermes_cli.browser_credential:rotate";
    let ended = Live::name(call, ended).part_of("", [make.await?]).await?;
    let closed: Value = ended.call("get", json!(["sockets", 0])).await?;
    let state = web.part("app.state").await?;
    Ok(json!({
        "signed_out": true,
        "serving": true,
        "sign_in_gate": is_set(&state, "auth_required").await?,
        "connections_closed": closed,
    }))
}
