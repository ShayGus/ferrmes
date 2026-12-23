//! Events that a chat app sends over HTTP. The app checks who sent them, because its sender does not have the key of this
//! interface.

use serde_json::{Value, json};

use super::reply::refused;
use crate::gateway::{
    profiles::http::{Halt, Made, ask, finish, is_a, later, text_of},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth, Tuple},
    },
};

const NOT_NOW: &str = "gateway.platforms.api_server:ParkedRouteRefused";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._handle_platform_event_callback",
        &[],
        |call| Box::pin(async move { finish(take(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._get_platform_callback_adapter",
        &[],
        |call| {
            Box::pin(async move {
                let app = adapter(&call).await;
                Some(Answer::result(app.map(|app| json!(app))))
            })
        },
    ),
    Rule::flow("gateway.platforms.api_server:_call_verifier", &[], |call| {
        Box::pin(async move { Some(Answer::result(verify(&call).await)) })
    }),
];

async fn take(call: &Call) -> Result<Value, Halt> {
    let own = Live::argument(call, "self");
    let request = Live::argument(call, "request");
    let name = later(
        &request,
        "match_info.get",
        json!(["platform", ""]),
        json!({}),
    );
    let name: String = own.call("_normalize_callback_platform", [name]).await?;
    let refuse = |status, text: &str, code: &str| {
        let kind = json!({"code": code});
        Halt::from(refused(status, text, kind))
    };
    if name.is_empty() {
        let text = "Invalid platform name";
        return Err(refuse(400, text, "invalid_platform"));
    }
    let app = own
        .make("_get_platform_callback_adapter", json!([request, name]))
        .await?;
    let Some(app) = app else {
        let text = "Platform adapter is not connected";
        return Err(refuse(503, text, "platform_unavailable"));
    };
    let check = app.child("verify_http_event_request").await?;
    let give = app.child("dispatch_http_event").await?;
    let (Some(check), Some(give)) = (check, give) else {
        let text = "Platform adapter does not support HTTP events";
        return Err(refuse(503, text, "platform_http_events_unsupported"));
    };
    let login = later(
        &request,
        "headers.get",
        json!(["Authorization", ""]),
        json!({}),
    );
    let verify = "gateway.platforms.api_server:_call_verifier";
    let checked = ask::<Tuple<(Truth, Option<String>)>>(call, verify, json!([check, login]));
    let (Truth(is_right), code) = match checked.await {
        Ok(checked) => checked.items,
        Err(error) if error.is_cancel() => return Err(error.into()),
        Err(error) => {
            // A check that breaks is no yes.
            let kind = error.class_name();
            tracing::error!("Platform HTTP event verifier failed for {name}: {kind}");
            (
                Truth(false),
                Some("platform_event_verifier_error".to_owned()),
            )
        }
    };
    if !is_right {
        let code = code.filter(|code| !code.is_empty());
        let code = code.unwrap_or_else(|| "invalid_platform_event_authorization".to_owned());
        let text = "Invalid platform event authorization";
        return Err(refuse(401, text, &code));
    }
    let event = match request.part_of("json", ()).await {
        Err(error) if !error.is_cancel() => {
            let text = "Invalid JSON in platform event";
            return Err(refuse(400, text, "invalid_json"));
        }
        event => event?,
    };
    if !event.is_one_of(&["builtins:dict"]).await? {
        let text = "Platform event must be a JSON object";
        return Err(refuse(400, text, "invalid_request"));
    }
    let answer = match give.make("", [&event]).await {
        Err(error) if is_a(call, &error, Object::name(NOT_NOW)).await => {
            // Nothing took the event, so the app sends it again.
            let refusal = Live::name(call, NOT_NOW);
            let named = json!({
                "err_type": "server_error",
                "code": refusal.field::<Value>("code").await?,
                "headers": refusal.field::<Value>("headers").await?,
            });
            let status = refusal.field("status").await?;
            let text = text_of(call, &error).await;
            return Err(refused(status, &text, named).into());
        }
        Err(error) if !error.is_cancel() => {
            let kind = error.class_name();
            tracing::error!("Platform HTTP event dispatch failed for {name}: {kind}");
            let named =
                json!({"err_type": "server_error", "code": "platform_event_dispatch_failed"});
            return Err(refused(500, "Platform event dispatch failed", named).into());
        }
        answer => answer?,
    };
    let answer = match answer {
        Some(answer) if answer.is_one_of(&["builtins:dict"]).await? => json!(answer),
        _ => json!({}),
    };
    let answer = Made::by("aiohttp.web:json_response", [answer], json!({}));
    Ok(json!(answer))
}

/// The app of the profile that the address names. Without an app there, no app of another profile takes the event: its
/// login would check the event of a stranger.
async fn adapter(call: &Call) -> Result<Option<Live<'_>>, HermesError> {
    let request = Live::argument(call, "request");
    let name = Object::argument("platform_name");
    let apps = request.make("app.get", ["platform_event_adapters"]).await?;
    if let Some(apps) = apps
        && apps.is_one_of(&["builtins:dict"]).await?
        && let Some(app) = apps.make("get", [&name]).await?
    {
        return Ok(Some(app));
    }
    let own_name: String = call.get("platform_name").unwrap_or_default();
    let own_name = format!("{own_name}_adapter");
    if let Some(app) = request.make("app.get", [own_name]).await? {
        return Ok(Some(app));
    }
    let own = Live::argument(call, "self");
    let mut runner = own.child("gateway_runner").await?;
    let is_there = match &runner {
        Some(runner) => runner.is_true().await?,
        None => false,
    };
    if !is_there {
        runner = request.make("app.get", ["gateway_runner"]).await?;
    }
    let Some(runner) = runner else {
        return Ok(None);
    };
    let kind = Live::name(call, "gateway.platforms.api_server:Platform");
    let kind = match kind.make("", [name]).await {
        Err(error) if !error.is_cancel() => return Ok(None),
        kind => kind?,
    };
    let profile = Object::name("gateway.platforms.api_server:_api_request_profile");
    let profile = later(profile, "get", json!([]), json!({}));
    runner
        .make("_authorization_adapter", json!([kind, profile]))
        .await
}

/// A check that waits for the network without `async` would stop all other requests, so it gets a thread.
async fn verify(call: &Call) -> Result<Value, HermesError> {
    let check = Live::argument(call, "verifier");
    let Tuple { items: args }: Tuple<Vec<Value>> =
        call.get("args").unwrap_or(Tuple { items: Vec::new() });
    let named: Value = call.get("kwargs").unwrap_or_else(|| json!({}));
    let is_async: bool = ask(call, "asyncio:iscoroutinefunction", json!([check])).await?;
    let answer = if is_async {
        check.make_named("", args, named).await?
    } else {
        let mut all = vec![json!(check)];
        all.extend(args);
        Live::name(call, "asyncio:to_thread")
            .make_named("", all, named)
            .await?
    };
    Ok(json!(answer))
}
