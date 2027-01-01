//! Wire protocol of the health endpoints. A rejected profile takes precedence
//! over CORS. Errors raised by the router skip response middleware in aiohttp.

use std::{future::ready, io, net::SocketAddr, sync::Arc};

use axum::{
    Router,
    body::{Body, Bytes},
    extract::{ConnectInfo, Request, State as AxumState},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    response::{IntoResponse as _, Response},
};
use futures_util::stream;
use percent_encoding::percent_decode_str;
use serde_json::{Value, json};
use subtle::ConstantTimeEq as _;
use tracing::{error, warn};

use super::{
    ApiCall, ApiFront, ApiProfile, LOG, State, call, readiness,
    routes::{self, Entry},
    settings::usable,
};
use crate::{HERMES_VERSION, python, text::first_characters, wire_json};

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

/// An answer with this JSON, in the form of `json.dumps`.
#[must_use]
pub fn response(status: StatusCode, value: &Value) -> Response {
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
    match length.to_str().ok().and_then(|v| v.parse::<u64>().ok()) {
        Some(n) if n <= call::BODY_LIMIT as u64 => None,
        Some(_) => Some(call::too_large()),
        None => Some(response(
            StatusCode::BAD_REQUEST,
            &json!({"error":{"message":"Invalid Content-Length header.","type":"invalid_request_error",
                "param":null,"code":"invalid_content_length"}}),
        )),
    }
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
        Err(_) => broken(None),
    }
}

/// Marks the answer to a request whose handler broke, with the reason.
#[derive(Clone)]
struct Broken(Option<String>);

/// What aiohttp answers when a handler breaks. Nothing adds a head to it. The log gets the reason.
#[must_use]
pub fn broken(reason: Option<String>) -> Response {
    let mut answer = (
        StatusCode::INTERNAL_SERVER_ERROR,
        "500 Internal Server Error\n\nServer got itself in trouble",
    )
        .into_response();
    answer.extensions_mut().insert(Broken(reason));
    answer
}

/// Marks an answer that never goes out.
#[derive(Clone)]
struct CutOff;

/// What a program gets when a head of the answer has a control character, such as the line break of an error text.
/// aiohttp sees that only when it sends the answer, and then it closes the connection without a word.
#[must_use]
pub fn cut_off() -> Response {
    let end = stream::once(ready(Err::<Bytes, _>(io::Error::other("no answer"))));
    let mut answer = Response::new(Body::from_stream(end));
    answer.extensions_mut().insert(CutOff);
    answer
}

fn no_key() -> Response {
    response(
        StatusCode::UNAUTHORIZED,
        &json!({"error":{"message":"Invalid gateway API key (API_SERVER_KEY)",
        "type":"gateway_auth_error","code":"gateway_auth_failed"}}),
    )
}

fn shows_a_room_grant(request: &Request) -> bool {
    request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| str::from_utf8(value.as_bytes()).ok())
        .and_then(|value| value.split_once(' '))
        .is_some_and(|(scheme, token)| {
            scheme.eq_ignore_ascii_case("hermesroom") && !python::strip(token).is_empty()
        })
}

/// The routes of one path, by method.
fn methods_of(path: &str) -> Vec<(Method, Option<routes::ApiRoute>)> {
    if matches!(path, "/health" | "/v1/health" | "/health/detailed") {
        return vec![(Method::GET, None)];
    }
    let found = routes::find(path).into_iter();
    found.map(|(method, route)| (method, Some(route))).collect()
}

/// Whether the work of a route failed. The log gets what aiohttp writes then.
fn is_from_a_failure(answer: &Response, peer: SocketAddr) -> bool {
    if let Some(Broken(reason)) = answer.extensions().get() {
        error!(
            target: "aiohttp.server",
            { python.details = reason.as_deref().unwrap_or_default() },
            "Error handling request from {}", peer.ip()
        );
        return true;
    }
    let is_cut_off = answer.extensions().get::<CutOff>().is_some();
    if is_cut_off {
        error!(
            target: "aiohttp.server",
            { python.details = "ValueError: Forbidden control character detected in headers." },
            "Unhandled exception"
        );
    }
    is_cut_off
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
        let mut methods = methods_of(path);
        let Some(at) = methods.iter().position(|(m, _)| m == request.method()) else {
            // The prefixed wildcard route also accepts each other path and method.
            if prefix.is_some() {
                return (StatusCode::NOT_FOUND, "Unknown or unconfigured profile").into_response();
            }
            if methods.is_empty() {
                return (StatusCode::NOT_FOUND, "404: Not Found").into_response();
            }
            let methods: Vec<&str> = methods.iter().map(|(m, _)| m.as_str()).collect();
            return (
                StatusCode::METHOD_NOT_ALLOWED,
                [(header::ALLOW, methods.join(","))],
                "405: Method Not Allowed",
            )
                .into_response();
        };
        let mut answer = match methods.swap_remove(at).1 {
            None if path != "/health/detailed" => response(
                StatusCode::OK,
                &json!({"status":"ok","platform":"hermes-agent","version":HERMES_VERSION}),
            ),
            None if authorized(&state, name, &profile, peer, &request) => {
                details(&state, profile).await
            }
            None => no_key(),
            Some(route) => {
                let has_room_grant =
                    route.entry() == Entry::KeyOrGrant && shows_a_room_grant(&request);
                let may_enter = has_room_grant
                    || route.entry() == Entry::Own
                    || authorized(&state, name, &profile, peer, &request);
                if may_enter {
                    let runtime = Arc::clone(&state.runtime);
                    let caller = audit(peer, &request);
                    let (parts, body) = request.into_parts();
                    let call = ApiCall {
                        route,
                        prefix: prefix.clone(),
                        profile: name.to_owned(),
                        home: profile.home,
                        has_room_grant,
                        headers: parts.headers,
                        server: ApiFront(Arc::clone(&state)),
                        caller,
                        query: parts.uri.query().unwrap_or_default().to_owned(),
                        body,
                    };
                    // As in aiohttp, the work goes on when the caller ends the connection.
                    tokio::spawn(async move { runtime.answer(call).await })
                        .await
                        .unwrap_or_else(|_| broken(None))
                } else {
                    no_key()
                }
            }
        };
        if is_from_a_failure(&answer, peer) {
            return answer;
        }
        let is_stream = answer
            .headers()
            .get(header::CONTENT_TYPE)
            .is_some_and(|kind| kind == "text/event-stream");
        // aiohttp sends the head of a stream before these are added.
        let added = if is_stream { &[][..] } else { &HEADERS[..] };
        for &(key, value) in added {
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
