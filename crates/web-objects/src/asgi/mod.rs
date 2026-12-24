//! The listener of the gateway: what `uvicorn` does for Hermes. The network is [`ferrmes_net::server`]. An application of
//! Python gets each request as a dictionary (`scope`) and two functions (`receive` and `send`). The crates with this side
//! of the agreement (ASGI) put Python into the same process, and here it is a program of its own.

mod dashboard;
mod http;
mod proxies;
mod server;
mod settings;
mod socket;
#[cfg(test)]
mod tests;

use std::sync::{Arc, LazyLock};

use ferrmes_net::server::{
    Ends,
    axum::{
        extract::Request,
        http::{HeaderMap, HeaderName, HeaderValue, StatusCode, Version, header},
        response::{IntoResponse, Response},
    },
};
use ferrmes_objects::{Args, Dict, Error, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use percent_encoding::percent_decode_str;

use crate::common::raise;

/// The logger of `uvicorn`.
const LOG: &str = "uvicorn.error";

pub(crate) const NAMES: Names = &[
    (
        "hermes_cli.web_server_lifecycle:build_listener_server",
        Native::Function(|args, world| Box::pin(settings::build(args, world))),
    ),
    (
        "fastapi.applications:FastAPI.__call__",
        Native::Function(|args, world| {
            Box::pin(async move {
                let own = world.clone();
                Ok(world.later(async move { dashboard::call(&args, &own).await }))
            })
        }),
    ),
    (
        "uvicorn.protocols.utils:ClientDisconnected",
        Native::Error(&["builtins:OSError"]),
    ),
];

/// One request or one web socket, as the application sees it.
pub(crate) trait Exchange: Send + Sync + 'static {
    /// The next message of the client.
    fn receive(&self) -> impl Future<Output = Result> + Send;

    /// A message of the application.
    fn send(&self, message: Val) -> impl Future<Output = Result<()>> + Send;
}

/// The two functions for the application.
pub(crate) fn functions(exchange: &Arc<impl Exchange>) -> [Val; 2] {
    [
        Val::object(Receive(Arc::clone(exchange))),
        Val::object(Answer(Arc::clone(exchange))),
    ]
}

struct Receive<T>(Arc<T>);

impl<T: Exchange> Object for Receive<T> {
    fn class(&self) -> &'static str {
        "builtins:method"
    }

    fn call<'a>(self: Arc<Self>, _: &'a str, _: Args, world: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move { Ok(world.later(async move { self.0.receive().await })) })
    }
}

struct Answer<T>(Arc<T>);

impl<T: Exchange> Object for Answer<T> {
    fn class(&self) -> &'static str {
        "builtins:method"
    }

    fn call<'a>(
        self: Arc<Self>,
        _: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let message = args.need(0, "message")?.clone();
            Ok(world.later(async move { self.0.send(message).await.map(|()| Val::None) }))
        })
    }
}

/// A message with these fields.
pub(crate) fn message(kind: &str, fields: impl IntoIterator<Item = (&'static str, Val)>) -> Val {
    let kind = [("type", kind.into())];
    kind.into_iter().chain(fields).collect()
}

/// A field of a message.
pub(crate) fn part(message: &Val, name: &str) -> Option<Val> {
    match message {
        Val::Dict(fields) => fields.get(name).filter(|value| !value.is_none()),
        _ => None,
    }
}

pub(crate) fn kind_of(message: &Val) -> String {
    part(message, "type").map_or_default(|kind| kind.to_text())
}

/// The names and the values of headers, as bytes.
pub(crate) fn headers_of(value: Option<&Val>) -> Vec<(Vec<u8>, Vec<u8>)> {
    let items = |value: &Val| match value {
        Val::List(list) => list.items().clone(),
        Val::Tuple(items) => items.to_vec(),
        _ => Vec::new(),
    };
    let bytes = |value: &Val| match value {
        Val::Bytes(bytes) => bytes.to_vec(),
        value => value.to_text().into_bytes(),
    };
    let pair = |pair: &Val| match items(pair).as_slice() {
        [name, value] => Some((bytes(name), bytes(value))),
        _ => None,
    };
    value.map_or_default(|value| items(value).iter().filter_map(pair).collect())
}

/// The name of the server in each answer.
fn own_headers() -> HeaderMap {
    [(header::SERVER, HeaderValue::from_static("uvicorn"))]
        .into_iter()
        .collect()
}

/// Adds the headers of a message to an answer.
fn add_headers(answer: &mut HeaderMap, message: &Val) {
    for (name, value) in headers_of(part(message, "headers").as_ref()) {
        if let (Ok(name), Ok(value)) = (
            HeaderName::from_bytes(&name),
            HeaderValue::from_bytes(&value),
        ) {
            answer.append(name, value);
        }
    }
}

/// The status and the headers of an answer. The server adds the date.
fn start_of(message: &Val, mut headers: HeaderMap) -> Result<(StatusCode, HeaderMap)> {
    let status = part(message, "status").and_then(|status| status.int());
    let status = status
        .and_then(|status| u16::try_from(status).ok())
        .and_then(|status| StatusCode::from_u16(status).ok())
        .ok_or_else(|| {
            let shown = part(message, "status").unwrap_or_default().repr();
            let text = format!("Invalid HTTP status code '{shown}' in response.");
            raise("builtins:RuntimeError", &text)
        })?;
    add_headers(&mut headers, message);
    Ok((status, headers))
}

/// The answer after an error of the application.
fn broken() -> Response {
    let headers = [
        (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
        (header::CONNECTION, "close"),
    ];
    let status = StatusCode::INTERNAL_SERVER_ERROR;
    (status, headers, "Internal Server Error").into_response()
}

fn gone(code: u16, reason: Option<&str>) -> Val {
    let reason = reason.map(|reason| ("reason", reason.into()));
    message(
        "websocket.disconnect",
        [("code", code.into())].into_iter().chain(reason),
    )
}

/// What the application learns about the request.
fn scope_of(request: &Request, ends: &Ends, is_socket: bool) -> Arc<Dict> {
    static ASGI: LazyLock<[Val; 2]> = LazyLock::new(|| {
        ["2.3", "2.4"].map(|spec| {
            [("version", "3.0"), ("spec_version", spec)]
                .into_iter()
                .collect()
        })
    });
    let address = |address: std::net::SocketAddr| {
        Val::tuple([address.ip().to_string().into(), address.port().into()])
    };
    let bytes = |text: &[u8]| Val::Bytes(text.into());
    let uri = request.uri();
    let headers = request.headers();
    let pairs = headers.iter().map(|(name, value)| {
        Val::tuple([bytes(name.as_str().as_bytes()), bytes(value.as_bytes())])
    });
    let version = if ends.is_old() || request.version() == Version::HTTP_10 {
        "1.0"
    } else {
        "1.1"
    };
    let path = percent_decode_str(uri.path()).decode_utf8_lossy();
    let query = uri.query().unwrap_or_default();
    let scope = Arc::<Dict>::default();
    let kind = if is_socket { "websocket" } else { "http" };
    scope.put("type", kind);
    let asgi = &ASGI[usize::from(is_socket)];
    scope.put("asgi", asgi.clone());
    scope.put("http_version", version);
    scope.put("server", ends.own.map_or(Val::None, address));
    scope.put("client", address(ends.client));
    scope.put("scheme", if is_socket { "ws" } else { "http" });
    scope.put("root_path", "");
    scope.put("headers", pairs.collect::<Val>());
    scope.put("state", Val::Dict(Arc::default()));
    if !is_socket {
        scope.put("method", request.method().as_str());
    }
    scope.put("path", path.as_ref());
    scope.put("raw_path", bytes(uri.path().as_bytes()));
    scope.put("query_string", bytes(query.as_bytes()));
    if is_socket {
        let protocols = headers.get_all(header::SEC_WEBSOCKET_PROTOCOL);
        let protocols = protocols
            .iter()
            .flat_map(|line| line.as_bytes().split(|letter| *letter == b','))
            .map(|name| Val::from(String::from_utf8_lossy(name.trim_ascii()).into_owned()));
        scope.put("subprotocols", protocols.collect::<Val>());
        let nothing = || Val::Dict(Arc::default());
        let extensions = [("websocket.http.response", nothing())];
        scope.put("extensions", extensions.into_iter().collect::<Val>());
    }
    scope
}

fn unexpected(text: String) -> Error {
    Error::new("builtins:RuntimeError", text)
}
