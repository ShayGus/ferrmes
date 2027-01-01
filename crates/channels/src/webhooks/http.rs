//! The order of operations is observable. In particular an unknown
//! route has the same 404 as a bad signature, a bad signature cannot spend
//! quota, and filters run before either admission or a replay claim.

use async_compression::tokio::bufread::{BrotliDecoder, DeflateDecoder, GzipDecoder, ZlibDecoder};
use axum::{
    Router,
    body::Body,
    extract::{Request, State},
    http::{
        HeaderMap, Method, StatusCode,
        header::{ALLOW, CONNECTION, CONTENT_ENCODING, CONTENT_LENGTH, CONTENT_TYPE, RETRY_AFTER},
    },
    response::{IntoResponse as _, Response},
};
use futures_util::TryStreamExt as _;
use percent_encoding::percent_decode_str;
use serde_json::{Map, Value, json};
use std::{io, sync::Arc};
use tokio::io::{AsyncRead, AsyncReadExt as _};
use tokio_util::io::StreamReader;
use tracing::{debug, error, info, warn};

use super::{
    Adapter, Incoming, LOG, Route, WebhookProfile,
    filters::Filters,
    prompt::{Prompt, event_name},
    routes, script,
    settings::{check_pin, usable},
    signature::{Identity, Signature},
    value::{equal, text, truth},
};
use crate::{
    Admission,
    python::{strip, strip_bytes},
    web_client::json::parse,
    wire_json,
};

const BAD_PROFILE: &str = "Unknown or unconfigured profile";
const RETRY: &str = "Admission unavailable; retry this delivery";
const SIZE: &str = "Payload too large";

pub(super) fn reply(status: StatusCode, value: &Value) -> Response {
    (
        status,
        [(CONTENT_TYPE, "application/json; charset=utf-8")],
        wire_json::ascii(value),
    )
        .into_response()
}
pub(super) fn problem(status: StatusCode, reason: &str) -> Response {
    reply(status, &json!({"error":reason}))
}
pub(super) fn server_error() -> Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        [(CONNECTION, "close")],
        "500 Internal Server Error\n\nServer got itself in trouble",
    )
        .into_response()
}
fn duplicate(id: &str) -> Response {
    reply(
        StatusCode::OK,
        &json!({"status":"duplicate","delivery_id":id}),
    )
}
fn unknown(route: &str) -> Response {
    problem(StatusCode::NOT_FOUND, &format!("Unknown route: {route}"))
}
fn parked(reason: &str) -> Response {
    (
        [(RETRY_AFTER, "30")],
        problem(StatusCode::SERVICE_UNAVAILABLE, reason),
    )
        .into_response()
}

fn path(s: &str) -> String {
    percent_decode_str(s).decode_utf8_lossy().into_owned()
}

fn headers(values: &HeaderMap, names: Option<&crate::listener::HeaderNames>) -> Value {
    let mut result = serde_json::Map::new();
    let mut insert = |name: &str| {
        if let Some(value) = values.get(name) {
            result.insert(
                name.to_owned(),
                Value::String(String::from_utf8_lossy(value.as_bytes()).into_owned()),
            );
        }
    };
    if let Some(names) = names {
        for name in &names.0 {
            insert(name);
        }
    } else {
        for key in values.keys() {
            insert(key.as_str());
        }
    }
    Value::Object(result)
}

async fn read(headers: &HeaderMap, body: Body, limit: usize) -> Result<Vec<u8>, Response> {
    let limit = limit as u64;
    if headers
        .get(CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok()?.parse::<u64>().ok())
        .is_some_and(|len| len > limit)
    {
        return Err(problem(StatusCode::PAYLOAD_TOO_LARGE, SIZE));
    }
    let mut raw = StreamReader::new(body.into_data_stream().map_err(io::Error::other));
    let encoding = headers
        .get(CONTENT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let input: Box<dyn AsyncRead + Send + Unpin> = match encoding.as_str() {
        "gzip" => Box::new(GzipDecoder::new(raw)),
        "br" => Box::new(BrotliDecoder::new(raw)),
        "deflate" => {
            use tokio::io::AsyncBufReadExt as _;
            if raw
                .fill_buf()
                .await
                .is_ok_and(|bytes| bytes.first().is_some_and(|b| b & 15 == 8))
            {
                Box::new(ZlibDecoder::new(raw))
            } else {
                Box::new(DeflateDecoder::new(raw))
            }
        }
        _ => Box::new(raw),
    };
    let mut data = Vec::new();
    if let Err(error) = input
        .take(limit.saturating_add(1))
        .read_to_end(&mut data)
        .await
    {
        error!(target:LOG,"[webhook] Failed to read body: {error}");
        return Err(problem(StatusCode::BAD_REQUEST, "Bad request"));
    }
    if data.len() as u64 > limit {
        return Err(problem(StatusCode::PAYLOAD_TOO_LARGE, SIZE));
    }
    Ok(data)
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum BodyError {
    Decode,
    Unparseable,
}

pub(super) fn parse_body(bytes: &[u8]) -> Result<Value, BodyError> {
    let text = ferrmes_types::decode_json_text(bytes).ok_or(BodyError::Decode)?;
    if let Ok(value) = parse(&text.to_string_lossy()) {
        return Ok(value);
    }
    std::str::from_utf8(bytes).map_err(|_| BodyError::Unparseable)?;
    // urllib.parse.parse_qsl omits blank values. Repeated fields are
    // resolved by dict(), preserving first position and final value.
    let fields: Map<_, _> = form_urlencoded::parse(bytes)
        .filter(|(_, v)| !v.is_empty())
        .map(|(key, value)| (key.into_owned(), Value::String(value.into_owned())))
        .collect();
    Ok(Value::Object(fields))
}

// Python raises TypeError for an invalid container, a non-string
// substring or an unhashable key in a mapping.
fn event_member(allowed: &Value, event: &Value) -> Option<bool> {
    match allowed {
        Value::Array(items) => Some(items.iter().any(|item| equal(item, event))),
        Value::String(names) => event.as_str().map(|name| names.contains(name)),
        Value::Object(keys) => match event {
            Value::Array(_) | Value::Object(_) => None,
            Value::String(name) => Some(keys.contains_key(name)),
            _ => Some(false),
        },
        _ => None,
    }
}

impl Adapter {
    pub(super) fn router(self: &Arc<Self>) -> Router {
        Router::new().fallback(serve).with_state(Arc::clone(self))
    }

    async fn resolve(
        &self,
        name: String,
        prefix: Option<String>,
    ) -> Result<(Arc<Route>, bool), Response> {
        let route = self.route(&name).await;
        let profile = prefix.as_deref().map(strip).filter(|s| !s.is_empty());
        let (profile, home, parked) = match profile.map(|p| self.runtime.webhook_profile(p)) {
            Some(WebhookProfile::Unknown) => {
                return Err(problem(StatusCode::NOT_FOUND, BAD_PROFILE));
            }
            Some(WebhookProfile::Served(home)) => (profile.map(str::to_owned), home, false),
            Some(WebhookProfile::Parked) => {
                (profile.map(str::to_owned), self.settings.home.clone(), true)
            }
            _ => (None, self.settings.home.clone(), false),
        };
        let Some(config) = route.filter(truth) else {
            return Err(unknown(&name));
        };
        if !routes::allows(&config, profile.as_deref()) {
            warn!(target:LOG,"[webhook] Route {name} is not authorized for profile '{}'",profile.as_deref().unwrap_or("default"));
            return Err(unknown(&name));
        }
        if config["enabled"] == false {
            return Err(problem(
                StatusCode::FORBIDDEN,
                &format!("Route disabled: {name}"),
            ));
        }
        Ok((
            Arc::new(Route {
                name,
                config,
                profile,
                home,
            }),
            parked,
        ))
    }

    async fn authenticated(
        &self,
        route: &Route,
        headers: &HeaderMap,
        body: Body,
    ) -> Result<(Vec<u8>, Identity), Response> {
        let name = &route.name;
        let data = read(headers, body, self.settings.max_body_bytes).await?;
        let Some(secret) = usable(self.settings.effective_secret(&route.config)) else {
            error!(target:LOG,"[webhook] Route {name} HMAC secret is missing, blank, or not a string; refusing request");
            return Err(problem(
                StatusCode::FORBIDDEN,
                "Webhook route is missing an HMAC secret",
            ));
        };
        if let Err(message) = check_pin(name, &route.config) {
            error!(target:LOG,"{message} Refusing request.");
            return Err(problem(
                StatusCode::FORBIDDEN,
                "Webhook route has an invalid signature pin",
            ));
        }
        let request = Signature {
            name,
            headers,
            body: &data,
            secret,
            pin: route.config["signature"].as_str(),
            now: self.now(),
        };
        let Some(id) = request.verify(|| self.memory().warned.insert(name.clone())) else {
            warn!(target:LOG,"[webhook] Invalid signature for route {name}");
            return Err(unknown(name));
        };
        Ok((data, id))
    }

    fn control_batch(self: &Arc<Self>, route: &Route, body: &[u8]) -> Response {
        if !route.config["batch"].is_object() {
            return problem(
                StatusCode::NOT_FOUND,
                &format!("Route {} has no batch queue", route.name),
            );
        }
        let data = if strip_bytes(body).is_empty() {
            json!({})
        } else {
            match parse_body(body) {
                Ok(data) => data,
                Err(BodyError::Decode) => return server_error(),
                Err(BodyError::Unparseable) => Value::Null,
            }
        };
        let action = if data.is_object() && data.get("action").is_none() {
            Some("status")
        } else {
            data["action"].as_str()
        };
        match action {
            Some(action @ ("status" | "flush")) => {
                reply(StatusCode::OK, &self.batch_status(route, action == "flush"))
            }
            _ => problem(
                StatusCode::BAD_REQUEST,
                "action must be 'status' or 'flush'",
            ),
        }
    }

    async fn receive(
        self: &Arc<Self>,
        request: Request,
        name: String,
        prefix: Option<String>,
        batch: bool,
    ) -> Result<Response, Response> {
        let (route, unavailable) = self.resolve(name, prefix).await?;
        let (parts, body) = request.into_parts();
        let (data, id) = self.authenticated(&route, &parts.headers, body).await?;
        if batch {
            return Ok(self.control_batch(&route, &data));
        }
        if unavailable {
            return Err(parked(&format!(
                "Profile {} is not being served; retry this delivery",
                route.profile.as_deref().unwrap_or("default")
            )));
        }
        let config = &route.config;
        let name = &route.name;
        if route.profile.is_none() && config["coalesce"].is_object() {
            match self
                .runtime
                .coalesced_profile(&route.source(&id.id, &self.settings.bots))
            {
                WebhookProfile::Unknown => {
                    return Err(problem(StatusCode::SERVICE_UNAVAILABLE, RETRY));
                }
                WebhookProfile::Parked => {
                    return Err(parked(
                        "The routed profile is not being served right now; retry this delivery",
                    ));
                }
                _ => {}
            }
        }
        if !self.rate_allowed(name) {
            return Err(problem(
                StatusCode::TOO_MANY_REQUESTS,
                "Rate limit exceeded",
            ));
        }
        self.process(route, id, &parts.headers, parts.extensions.get(), &data)
            .await
    }

    async fn process(
        self: &Arc<Self>,
        route: Arc<Route>,
        mut id: Identity,
        fields: &HeaderMap,
        names: Option<&crate::listener::HeaderNames>,
        data: &[u8],
    ) -> Result<Response, Response> {
        let config = &route.config;
        let name = &route.name;
        let mut payload = parse_body(data).map_err(|error| match error {
            BodyError::Decode => server_error(),
            BodyError::Unparseable => problem(StatusCode::BAD_REQUEST, "Cannot parse body"),
        })?;
        if let Some(response) = self.control(&route, &payload).await {
            return Ok(response);
        }
        if config["mcp_event"].is_object()
            && let Some(value) = payload["eventId"].as_str().filter(|s| !s.is_empty())
        {
            id = Identity {
                id: format!("mcp-event:{value}"),
                previous: None,
            };
        }
        let Some(event) = event_name(&payload, fields) else {
            return Err(server_error());
        };
        let event_type = text(&event);
        let allowed = &config["events"];
        if truth(allowed) && !event_member(allowed, &event).ok_or_else(server_error)? {
            debug!(target:LOG,"[webhook] Ignoring event {event_type} for route {name} (allowed: {})",text(allowed));
            return Ok(reply(
                StatusCode::OK,
                &json!({"status":"ignored","event":event}),
            ));
        }
        let raw_headers = headers(fields, names);
        let filters = Filters {
            root: &self.settings.home,
            variables: &self.runtime.variables(),
            payload: &payload,
            event: &event,
            headers: &raw_headers,
        };
        if !filters
            .matches(&config["filters"])
            .await
            .map_err(|_| server_error())?
        {
            info!(target:LOG,"[webhook] filtered event={event_type} route={name}");
            return Ok(reply(
                StatusCode::OK,
                &json!({"status":"ignored","reason":"filter","route":name}),
            ));
        }
        if truth(&config["script"])
            && !script::run(
                self.runtime.as_ref(),
                &route.home,
                self.settings.script_timeout,
                &config["script"],
                &mut payload,
            )
            .await
        {
            info!(target:LOG,"[webhook] script ignored event={event_type} route={name}");
            return Ok(reply(
                StatusCode::OK,
                &json!({"status":"ignored","reason":"script","route":name}),
            ));
        }
        let rendered = Prompt {
            payload: &payload,
            event: &event,
            name,
        }
        .message(config)
        .map_err(|()| server_error())?;
        let prompt = self.skills(&route, rendered).await;
        Ok(self
            .dispatch(Incoming {
                route,
                id,
                event,
                payload,
                prompt,
            })
            .await)
    }

    async fn skills(&self, route: &Route, prompt: String) -> String {
        if !truth(&route.config["cron_job"])
            && let Some(skills) = route.config["skills"].as_array()
        {
            for skill in skills {
                let name = text(skill);
                match self
                    .runtime
                    .webhook_skill(route.profile.as_deref(), &name, &prompt)
                    .await
                {
                    Ok(Some(rendered)) if !rendered.is_empty() => return rendered,
                    Ok(Some(_)) => {}
                    Ok(None) => warn!(target:LOG,"[webhook] Skill '{name}' not found"),
                    Err(e) => {
                        warn!(target:LOG,"[webhook] Skill loading failed: {e}");
                        break;
                    }
                }
            }
        }
        prompt
    }

    pub(super) async fn direct(&self, incoming: &Incoming) -> Response {
        let delivery = incoming.destination();
        let target = text(&delivery["deliver"]);
        let name = &incoming.route.name;
        let id = &incoming.id.id;
        info!(target:LOG,"[webhook] direct-deliver event={} route={name} target={target} msg_len={} delivery={id}",text(&incoming.event),incoming.prompt.chars().count());
        match self.deliver(&incoming.prompt, &delivery, None).await {
            Ok(_) => reply(
                StatusCode::OK,
                &json!({"status":"delivered","route":name,"target":target,"delivery_id":id}),
            ),
            Err(e) => {
                warn!(target:LOG,"[webhook] direct-deliver target rejected route={name} target={target} error={e}");
                self.release(&incoming.route, std::slice::from_ref(id))
                    .await;
                reply(
                    StatusCode::BAD_GATEWAY,
                    &json!({"status":"error","error":"Delivery failed","delivery_id":id}),
                )
            }
        }
    }

    async fn dispatch(self: &Arc<Self>, incoming: Incoming) -> Response {
        let route = Arc::clone(&incoming.route);
        let config = &route.config;
        let name = &route.name;
        let id = incoming.id.id.clone();
        let event = text(&incoming.event);
        let early = truth(&config["deliver_only"])
            || truth(&config["cron_job"])
            || config["coalesce"].is_object();
        if early {
            match self
                .receipts
                .lock()
                .await
                .take(&route, &incoming.id, self.now(), self.settings.rate_limit)
                .await
            {
                Ok(false) => return duplicate(&id),
                Err(()) => {
                    return problem(
                        StatusCode::SERVICE_UNAVAILABLE,
                        "Replay receipt unavailable; retry this delivery",
                    );
                }
                Ok(true) => {}
            }
        }
        if truth(&config["cron_job"]) {
            if config["batch"].is_object() {
                let (body, full) = self.queue(incoming);
                if full {
                    self.release(&route, &[id]).await;
                    return reply(StatusCode::TOO_MANY_REQUESTS, &body);
                }
                return reply(StatusCode::ACCEPTED, &body);
            }
            return reply(StatusCode::ACCEPTED, &self.trigger(incoming));
        }
        if truth(&config["deliver_only"]) {
            return self.direct(&incoming).await;
        }
        let mut response =
            json!({"status":"accepted","route":name,"event":incoming.event,"delivery_id":id});
        if let Some(key) = config["coalesce"]["key"].as_str() {
            let render = Prompt {
                payload: &incoming.payload,
                event: &incoming.event,
                name,
            };
            let Ok(group) = render.group_key(key) else {
                return server_error();
            };
            if let Some(group) = group {
                if ["window_seconds", "max_wait_seconds"]
                    .iter()
                    .any(|key| config["coalesce"].get(*key) == Some(&Value::Null))
                {
                    return server_error();
                }
                self.coalesce(group, incoming);
                response["status"] = json!("coalesced");
                return reply(StatusCode::ACCEPTED, &response);
            }
            info!(target:"gateway.platforms.webhook_coalesce","[webhook] coalesce key {} unresolved for delivery {id} on route {name} — dispatching immediately",crate::python::str_repr(key));
        }
        info!(target:LOG,"[webhook] POST event={event} route={name} prompt_len={} delivery={id}",incoming.prompt.chars().count());
        match self.admit(incoming).await {
            Admission::Accepted => reply(StatusCode::ACCEPTED, &response),
            Admission::Duplicate => duplicate(&id),
            Admission::Retry => {
                if early {
                    self.release(&route, &[id]).await;
                }
                problem(StatusCode::SERVICE_UNAVAILABLE, RETRY)
            }
        }
    }
}

async fn serve(State(adapter): State<Arc<Adapter>>, request: Request) -> Response {
    let uri = request.uri().path();
    let method = request.method();
    let segments: Vec<_> = uri.split('/').skip(1).collect();
    let (prefix, parts) = match segments.as_slice() {
        ["p", profile, tail @ ..] if !profile.is_empty() && segments.len() > 2 => {
            (Some(path(profile)), tail)
        }
        other => (None, other),
    };
    if prefix.is_none() && parts == ["health"] {
        if matches!(method, &Method::GET | &Method::HEAD) {
            return reply(StatusCode::OK, &json!({"status":"ok","platform":"webhook"}));
        }
        return (
            StatusCode::METHOD_NOT_ALLOWED,
            [(ALLOW, "GET,HEAD")],
            "405: Method Not Allowed",
        )
            .into_response();
    }
    if let ["webhooks", name] | ["webhooks", name, "batch"] = parts
        && !name.is_empty()
    {
        let name = path(name);
        let batch = parts.len() == 3;
        if method == Method::POST {
            return adapter
                .receive(request, name, prefix, batch)
                .await
                .unwrap_or_else(|response| response);
        }
        if prefix.is_none() {
            return (
                StatusCode::METHOD_NOT_ALLOWED,
                [(ALLOW, "POST")],
                "405: Method Not Allowed",
            )
                .into_response();
        }
    }
    if let Some(profile) = prefix {
        let profile = strip(&profile);
        if profile.is_empty() {
            return problem(StatusCode::NOT_FOUND, BAD_PROFILE);
        }
        return match adapter.runtime.webhook_profile(profile) {
            WebhookProfile::Unknown | WebhookProfile::Launch => {
                problem(StatusCode::NOT_FOUND, BAD_PROFILE)
            }
            WebhookProfile::Parked => (
                StatusCode::SERVICE_UNAVAILABLE,
                [(RETRY_AFTER, "30")],
                "Profile temporarily unavailable; retry",
            )
                .into_response(),
            WebhookProfile::Served(_) => {
                let tail = path(&parts.join("/"));
                adapter
                    .runtime
                    .forward_ingress(profile, &tail, request)
                    .await
            }
        };
    }
    (StatusCode::NOT_FOUND, "404: Not Found").into_response()
}
