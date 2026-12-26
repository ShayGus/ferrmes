//! Wire protocol of the health endpoints. A rejected profile takes precedence
//! over CORS. Errors raised by the router skip response middleware in aiohttp.

use std::{net::SocketAddr, sync::Arc};

use axum::{
    Router,
    extract::{ConnectInfo, Request, State as AxumState},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    response::{IntoResponse as _, Response},
};
use percent_encoding::percent_decode_str;
use serde_json::{Value, json};
use subtle::ConstantTimeEq as _;
use tracing::warn;

use super::{ApiProfile, LOG, State, readiness, settings::usable};
use crate::{HERMES_VERSION, python, text::first_characters, wire_json};

const BODY_LIMIT: u64 = 10_000_000;
const HEADERS: [(&str, &str); 7] = [
    (
        "content-security-policy",
        "default-src 'none'; frame-ancestors 'none'",
    ),
    (
        "permissions-policy",
        "camera=(), microphone=(), geolocation=()",
    ),
    (
        "strict-transport-security",
        "max-age=31536000; includeSubDomains",
    ),
    ("x-content-type-options", "nosniff"),
    ("x-frame-options", "DENY"),
    ("x-xss-protection", "0"),
    ("referrer-policy", "no-referrer"),
];

pub(super) fn router(state: Arc<State>) -> Router {
    Router::new().fallback(handle).with_state(state)
}

fn response(status: StatusCode, value: &Value) -> Response {
    (
        status,
        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
        wire_json::ascii(value),
    )
        .into_response()
}

pub(super) fn limit_exceeded(cap: usize) -> Response {
    let mut reply = response(
        StatusCode::TOO_MANY_REQUESTS,
        &json!({"error": {
            "message": format!("Too many concurrent runs (max {cap})"),
            "type": "rate_limit_error", "param": null, "code": "rate_limit_exceeded",
        }}),
    );
    reply
        .headers_mut()
        .insert(header::RETRY_AFTER, HeaderValue::from_static("1"));
    reply
}

fn prefix(path: &str) -> (Option<String>, &str) {
    if let Some(rest) = path.strip_prefix("/p/")
        && let Some((name, _)) = rest.split_once('/')
        && !name.is_empty()
    {
        let tail = &rest[name.len()..];
        let name = percent_decode_str(name).decode_utf8_lossy();
        let name = python::strip(&name).to_lowercase();
        return ((!name.is_empty()).then_some(name), tail);
    }
    (None, path)
}

enum ScopeError {
    Unserved,
    Occupied,
    Unavailable(String),
}

impl ScopeError {
    fn response(&self) -> Response {
        match self {
            Self::Unserved => response(
                StatusCode::NOT_FOUND,
                &json!({"error":"Unknown or unconfigured profile","code":"profile_unknown"}),
            ),
            Self::Occupied => response(
                StatusCode::NOT_FOUND,
                &json!({"error":{"message":"Profile 'hermes' exists on this host but this gateway does not serve it","code":"profile_not_served"}}),
            ),
            Self::Unavailable(reason) => response(
                StatusCode::SERVICE_UNAVAILABLE,
                &json!({"error":{"message":reason,"type":"server_error","code":"config_backend_unavailable"}}),
            ),
        }
    }
}

fn resolve<'a>(
    state: &'a State,
    name: Option<&'a str>,
) -> Result<(&'a str, ApiProfile), ScopeError> {
    let runtime = &state.runtime;
    let mut name = name.unwrap_or(&state.settings.profile);
    let mut profile = runtime
        .served_profile(name)
        .map_err(ScopeError::Unavailable)?;
    if name == "hermes" && profile.is_none() {
        if runtime.hermes_profile_exists() {
            return Err(ScopeError::Occupied);
        }
        name = "default";
        profile = runtime
            .served_profile(name)
            .map_err(ScopeError::Unavailable)?;
    }
    Ok((name, profile.ok_or(ScopeError::Unserved)?))
}

fn cors(settings: &[String], request: &Request) -> Result<Option<HeaderMap>, ()> {
    let Some(origin) = request
        .headers()
        .get(header::ORIGIN)
        .filter(|v| !v.is_empty())
    else {
        return Ok(None);
    };
    let mut headers = HeaderMap::new();
    let value = if settings.iter().any(|s| s == "*") {
        HeaderValue::from_static("*")
    } else if settings.iter().any(|s| s.as_bytes() == origin.as_bytes()) {
        headers.insert(header::VARY, HeaderValue::from_static("Origin"));
        origin.clone()
    } else {
        return Err(());
    };
    headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, value);
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, DELETE, OPTIONS"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static(
            "Authorization, Content-Type, Idempotency-Key, X-Hermes-Session-Id",
        ),
    );
    headers.insert(
        header::ACCESS_CONTROL_MAX_AGE,
        HeaderValue::from_static("600"),
    );
    Ok(Some(headers))
}

fn rejection(request: &Request) -> Option<Response> {
    if !matches!(
        *request.method(),
        Method::POST | Method::PUT | Method::PATCH
    ) {
        return None;
    }
    let length = request.headers().get(header::CONTENT_LENGTH)?;
    let (status, message, code) = match length.to_str().ok().and_then(|v| v.parse::<u64>().ok()) {
        Some(n) if n <= BODY_LIMIT => return None,
        Some(_) => (
            StatusCode::PAYLOAD_TOO_LARGE,
            "Request body too large.",
            "body_too_large",
        ),
        None => (
            StatusCode::BAD_REQUEST,
            "Invalid Content-Length header.",
            "invalid_content_length",
        ),
    };
    Some(response(
        status,
        &json!({"error":{"message":message,"type":"invalid_request_error","param":null,"code":code}}),
    ))
}

fn audit(peer: SocketAddr, request: &Request) -> String {
    let address = peer.ip().to_string();
    let path = request.uri().path_and_query().map_or("/", |v| v.as_str());
    let mut fields = Vec::new();
    let mut field = |name: &str, value: &str, max: usize| {
        let value = value.replace(['\r', '\n'], " ");
        let value = first_characters(python::strip(&value), max);
        if !value.is_empty() {
            fields.push(format!("{name}={}", python::str_repr(value)));
        }
    };
    let header = |name: &str| {
        request
            .headers()
            .get(name)
            .map_or_else(Default::default, |v| String::from_utf8_lossy(v.as_bytes()))
    };
    field("remote", &address, 200);
    field("peer_ip", &address, 200);
    field("forwarded_for", &header("x-forwarded-for"), 200);
    field("real_ip", &header("x-real-ip"), 200);
    field("method", request.method().as_str(), 16);
    field("path", path, 500);
    field("user_agent", &header("user-agent"), 300);
    field("peer_principal", &header("x-hermes-peer-principal"), 128);
    fields.join(" ")
}

fn authorized(
    state: &State,
    name: &str,
    profile: &ApiProfile,
    peer: SocketAddr,
    request: &Request,
) -> bool {
    let expected = if name == state.settings.profile {
        &state.settings.key
    } else if let Some(key) = profile.key.as_ref().filter(|s| usable(s)) {
        key
    } else {
        warn!(target:LOG, "API server rejected request for profile {}: no profile-scoped API_SERVER_KEY is configured; {}",
              python::str_repr(name),audit(peer,request));
        return false;
    };
    let token = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| str::from_utf8(v.as_bytes()).ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .map_or("", python::strip);
    if !expected.is_empty() && bool::from(token.as_bytes().ct_eq(expected.as_bytes())) {
        return true;
    }
    warn!(target:LOG, "API server rejected invalid API key: {}",audit(peer,request));
    false
}

async fn details(state: &State, profile: ApiProfile) -> Response {
    let now = (state.now)();
    let work = state.runtime.work();
    let metrics = state.metrics(work, now);
    let path = state.runtime.gateway_state_file();
    let (pid, disk) = (state.pid, state.disk);
    match tokio::task::spawn_blocking(move || {
        let body = readiness::detailed(&profile, &path, work, &metrics, now, pid, disk);
        response(StatusCode::OK, &body)
    })
    .await
    {
        Ok(response) => response,
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "500 Internal Server Error\n\nServer got itself in trouble",
        )
            .into_response(),
    }
}

async fn handle(
    AxumState(state): AxumState<Arc<State>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    request: Request,
) -> Response {
    let (prefix, path) = prefix(request.uri().path());
    let (name, profile) = match resolve(&state, prefix.as_deref()) {
        Ok(scope) => scope,
        Err(error) => return error.response(),
    };
    let Ok(cors) = cors(&state.settings.origins, &request) else {
        return StatusCode::FORBIDDEN.into_response();
    };
    let mut answer = if request.method() == Method::OPTIONS {
        if cors.is_none() {
            return StatusCode::FORBIDDEN.into_response();
        }
        StatusCode::OK.into_response()
    } else if let Some(rejected) = rejection(&request) {
        rejected
    } else {
        let health = matches!(path, "/health" | "/v1/health" | "/health/detailed");
        if !health || request.method() != Method::GET {
            // The prefixed wildcard route also accepts non-GET requests.
            if prefix.is_some() {
                return (StatusCode::NOT_FOUND, "Unknown or unconfigured profile").into_response();
            }
            return if health {
                (
                    StatusCode::METHOD_NOT_ALLOWED,
                    [(header::ALLOW, "GET")],
                    "405: Method Not Allowed",
                )
                    .into_response()
            } else {
                (StatusCode::NOT_FOUND, "404: Not Found").into_response()
            };
        }
        let mut answer = if path != "/health/detailed" {
            response(
                StatusCode::OK,
                &json!({"status":"ok","platform":"hermes-agent","version":HERMES_VERSION}),
            )
        } else if authorized(&state, name, &profile, peer, &request) {
            details(&state, profile).await
        } else {
            response(
                StatusCode::UNAUTHORIZED,
                &json!({"error":{"message":"Invalid gateway API key (API_SERVER_KEY)",
                "type":"gateway_auth_error","code":"gateway_auth_failed"}}),
            )
        };
        for (key, value) in HEADERS {
            answer
                .headers_mut()
                .insert(key, HeaderValue::from_static(value));
        }
        answer
    };
    if let Some(headers) = cors {
        answer.headers_mut().extend(headers);
    }
    answer
}
