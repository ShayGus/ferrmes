//! Secret-protected Telegram push delivery. Validate the headers before
//! accepting a body into the same ordered queue used for long polling.

use std::sync::Arc;

use axum::{
    Router,
    body::to_bytes,
    extract::{Request, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::post,
};
use subtle::ConstantTimeEq as _;

use super::{Api, Duration, Error, Fetched, Form, Kind, Listener, drops_pending, mpsc, sleep};
use crate::{
    telegram::settings::{TelegramSettings, Webhook},
    web_client,
};

// Hermes Agent v1.0.8, copyright 2025 Nous Research, MIT (test-kit/HERMES-LICENSE).
macro_rules! no_secret {
    ($link:literal) => {
        concat!(
            "TELEGRAM_WEBHOOK_SECRET is required when TELEGRAM_WEBHOOK_URL is set. Without it, the webhook endpoint accepts forged updates from anyone who can reach it",
            $link,
            ".\n\nGenerate a secret and set it in your .env:\n  export TELEGRAM_WEBHOOK_SECRET=*** rand -hex 32)\"\n\nThen register it with Telegram when setting the webhook via setWebhook's secret_token parameter."
        )
    };
}

pub(super) const NO_SECRET: &str = no_secret!("");
/// The log keeps the words of Hermes, and people do not get this link.
pub(super) const NO_SECRET_IN_THE_LOG: &str = no_secret!(
    " — see https://github.com/NousResearch/hermes-agent/security/advisories/GHSA-3vpc-7q5r-276h"
);
const SECRET: &str = "x-telegram-bot-api-secret-token";
const MAX_BODY: usize = 100 * 1024 * 1024;

struct Endpoint {
    path: String,
    secret: String,
    queue: mpsc::UnboundedSender<Fetched>,
}

fn rejected(reason: &str) -> Response {
    let error = format!("403: {reason}");
    (
        StatusCode::FORBIDDEN,
        [(header::CONTENT_TYPE, "text/html; charset=UTF-8")],
        format!("<html><title>{error}</title><body>{error}</body></html>"),
    )
        .into_response()
}

async fn push(State(endpoint): State<Arc<Endpoint>>, request: Request) -> Response {
    let path = request.uri().path();
    if path != endpoint.path && path.strip_suffix('/') != Some(endpoint.path.as_str()) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let headers = request.headers();
    if headers
        .get(header::CONTENT_TYPE)
        .is_none_or(|value| value != "application/json")
    {
        return rejected("Forbidden");
    }
    let Some(token) = headers.get(SECRET).filter(|value| !value.is_empty()) else {
        return rejected("Request did not include the secret token");
    };
    if headers.get_all(SECRET).iter().count() != 1
        || !bool::from(token.as_bytes().ct_eq(endpoint.secret.as_bytes()))
    {
        return rejected("Request had the wrong secret token");
    }
    let Ok(bytes) = to_bytes(request.into_body(), MAX_BODY).await else {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    };
    let Ok(value) = std::str::from_utf8(&bytes)
        .map_err(|_| ())
        .and_then(|text| web_client::json::parse(text).map_err(|_| ()))
    else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if value["update_id"].is_i64() && endpoint.queue.send(Fetched::Update(value)).is_err() {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    (
        [(header::CONTENT_TYPE, "application/json; charset=\"utf-8\"")],
        "",
    )
        .into_response()
}

async fn register(api: &Api, method: &str, form: &Form) -> Result<(), Error> {
    match api.call(method, form).await {
        Err(err)
            if matches!(
                err.kind,
                Kind::Server | Kind::Uncertain | Kind::Unsent | Kind::BadRequest
            ) =>
        {
            sleep(Duration::from_secs(1)).await;
            api.call(method, form).await.map(|_| ())
        }
        other => other.map(|_| ()),
    }
}

pub(super) async fn listen(
    api: &Api,
    hook: &Webhook,
    settings: &TelegramSettings,
    reconnect: bool,
    queue: mpsc::UnboundedSender<Fetched>,
) -> Result<Listener, Error> {
    if hook.secret.is_empty() {
        return Err(Error::local(NO_SECRET));
    }
    let parsed = hook
        .url
        .parse::<reqwest::Url>()
        .map_err(|e| Error::local(e.to_string()))?;
    let path = if parsed.path() == "/"
        && !hook
            .url
            .split_once("://")
            .is_some_and(|(_, tail)| tail.contains('/'))
    {
        "/telegram"
    } else {
        parsed.path()
    };
    let state = Arc::new(Endpoint {
        path: path.to_owned(),
        secret: hook.secret.clone(),
        queue,
    });
    let router = Router::new()
        .route("/", post(push))
        .route("/{*path}", post(push))
        .with_state(state);
    let drop_pending = drops_pending(settings, reconnect);
    if drop_pending {
        let mut form = Form::new();
        form.set("drop_pending_updates", "true");
        register(api, "deleteWebhook", &form).await?;
    }
    let mut form = Form::new();
    form.set("url", &hook.url);
    form.set("max_connections", "40");
    form.allow_updates();
    form.set("drop_pending_updates", drop_pending.to_string());
    form.set("secret_token", &hook.secret);
    register(api, "setWebhook", &form).await?;
    let listener = Listener::open(router, &hook.host, &hook.port.to_string())
        .await
        .map_err(|err| Error::local(err.to_string()))?;
    tracing::info!(target:super::LOG,"[Telegram] Webhook server listening on {}:{}{}",if hook.host.is_empty(){"* (all interfaces, IPv4+IPv6)"}else{&hook.host},hook.port,path);
    Ok(listener)
}
