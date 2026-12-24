//! The parts of `starlette` and `fastapi` that the listener of the gateway uses.

use std::sync::{Arc, Mutex};

use ferrmes_objects::{Args, Error, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use url::form_urlencoded;

use crate::{
    asgi::{headers_of, kind_of, message, part},
    common::{given, itself, lock, no_field, pairs},
    headers::{Headers, QUERY},
    record::Record,
};

const HEADERS: &str = "starlette.datastructures:Headers";
const GONE: &str = "starlette.websockets:WebSocketDisconnect";
const ENDED: &str = "starlette.websockets:WebSocketDisconnected";

macro_rules! class {
    ($name:expr, $bases:expr, $make:expr) => {
        (
            $name,
            Native::Class {
                bases: $bases,
                make: |args, _| Box::pin(async move { $make(&args) }),
            },
        )
    };
}

pub(crate) const NAMES: Names = &[
    class!(
        "starlette.websockets:WebSocket",
        &["starlette.requests:HTTPConnection"],
        socket
    ),
    class!(GONE, &["builtins:Exception"], |args: &Args| {
        let code = args.get(0, "code").cloned().unwrap_or(1000.into());
        Ok(Val::from(left(code, args.get(1, "reason").cloned())))
    }),
    (ENDED, Native::Error(&["builtins:RuntimeError"])),
    class!("starlette.responses:Response", &[], |args: &Args| page(
        args, false
    )),
    class!(
        "starlette.responses:JSONResponse",
        &["starlette.responses:Response"],
        |args: &Args| page(args, true)
    ),
    class!(HEADERS, &[], |args: &Args| {
        let raw = match args.named("scope") {
            Some(scope) => headers_of(part(scope, "headers").as_ref()),
            None => headers_of(args.named("raw").filter(|raw| !raw.is_none())),
        };
        let given = args.get(0, "headers").map_or_default(pairs);
        Ok(headers(&raw, given))
    }),
    class!(
        "starlette.exceptions:HTTPException",
        &["builtins:Exception"],
        |args: &Args| refused("starlette.exceptions:HTTPException", args)
    ),
    class!(
        "fastapi.exceptions:HTTPException",
        &["starlette.exceptions:HTTPException"],
        |args: &Args| refused("fastapi.exceptions:HTTPException", args)
    ),
    (
        "fastapi:HTTPException",
        Native::Same("fastapi.exceptions:HTTPException"),
    ),
    (
        "fastapi:WebSocket",
        Native::Same("starlette.websockets:WebSocket"),
    ),
    ("fastapi:WebSocketDisconnect", Native::Same(GONE)),
    (
        "fastapi.responses:JSONResponse",
        Native::Same("starlette.responses:JSONResponse"),
    ),
    (
        "fastapi.responses:Response",
        Native::Same("starlette.responses:Response"),
    ),
];

/// Each byte is one letter.
fn letters(bytes: &[u8]) -> String {
    bytes.iter().copied().map(char::from).collect()
}

fn headers(raw: &[(Vec<u8>, Vec<u8>)], given: Vec<(String, String)>) -> Val {
    let raw = raw
        .iter()
        .map(|(name, value)| (letters(name), letters(value)));
    let given = given
        .into_iter()
        .map(|(name, value)| (name.to_lowercase(), value));
    Val::object(Headers::new(HEADERS, raw.chain(given).collect()))
}

/// `WebSocketDisconnect(code, reason)`
fn left(code: Val, reason: Option<Val>) -> Error {
    let args = [Some(code.clone()), reason.clone()];
    let reason = reason.filter(Val::is_true).unwrap_or("".into());
    Error::with_args(GONE, args.into_iter().flatten().collect())
        .with("code", code)
        .with("reason", reason)
}

/// `HTTPException(status_code, detail, headers)`
fn refused(class: &str, args: &Args) -> Result {
    let status = args.need(0, "status_code")?.clone();
    let detail = args.get(1, "detail").filter(|detail| !detail.is_none());
    let detail = detail.cloned().unwrap_or_else(|| {
        let status = status.int().and_then(|status| u16::try_from(status).ok());
        ferrmes_net::server::reason(status.unwrap_or_default()).into()
    });
    let text = format!("{}: {}", status.to_text(), detail.to_text());
    Ok(
        Error::with_args(class, vec![status.clone(), detail.clone()])
            .with_text(text)
            .with("status_code", status)
            .with("detail", detail)
            .with(
                "headers",
                args.get(2, "headers").cloned().unwrap_or_default(),
            )
            .into(),
    )
}

/// `Response` and `JSONResponse`: an answer that is an application itself.
struct Page {
    class: &'static str,
    status: Val,
    body: Val,
    headers: Arc<Headers>,
}

fn page(args: &Args, is_json: bool) -> Result {
    let content = args.get(0, "content").cloned().unwrap_or_default();
    let body = if is_json {
        let text = content
            .to_json()
            .and_then(|content| serde_json::to_vec(&content).ok());
        text.ok_or_else(|| {
            let text = format!(
                "Object of type {} is not JSON serializable",
                content.class()
            );
            Error::new("builtins:TypeError", text)
        })?
    } else {
        match &content {
            Val::None => Vec::new(),
            Val::Bytes(bytes) => bytes.to_vec(),
            content => content.to_text().into_bytes(),
        }
    };
    let status = args.get(1, "status_code").cloned().unwrap_or(200.into());
    let headers = args.get(2, "headers").map_or_default(pairs);
    let headers = headers
        .into_iter()
        .map(|(name, value)| (name.to_lowercase(), value));
    let headers = Headers::new("starlette.datastructures:MutableHeaders", headers.collect());
    if !matches!(status.int(), Some(..200 | 204 | 304)) {
        headers.put_if_new("content-length", &body.len().to_string());
    }
    let kind = given(args, "media_type").and_then(Val::text);
    if let Some(kind) = kind.or(is_json.then_some("application/json")) {
        let needs_letters = kind.starts_with("text/") && !kind.to_lowercase().contains("charset=");
        let letters = if needs_letters { "; charset=utf-8" } else { "" };
        headers.put_if_new("content-type", &format!("{kind}{letters}"));
    }
    Ok(Val::object(Page {
        class: if is_json {
            "starlette.responses:JSONResponse"
        } else {
            "starlette.responses:Response"
        },
        status,
        body: body.into(),
        headers: Arc::new(headers),
    }))
}

impl Object for Page {
    fn class(&self) -> &'static str {
        self.class
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "status_code" => self.status.clone(),
            "body" => self.body.clone(),
            "headers" => itself(&self.headers),
            _ => return None,
        })
    }

    /// `await response(scope, receive, send)`
    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name != "__call__" {
                return Err(no_field(self.class(), name));
            }
            let own = world.clone();
            Ok(world.later(async move {
                let scope = args.need(0, "scope")?;
                let send = args.need(2, "send")?;
                // A web socket that does not open can get a page too.
                let of_socket = if kind_of(scope) == "websocket" {
                    "websocket."
                } else {
                    ""
                };
                let bytes = |text: &str| -> Val {
                    let bytes = text
                        .chars()
                        .map(|letter| u8::try_from(letter).unwrap_or(b'?'));
                    Val::Bytes(bytes.collect())
                };
                let headers = self.headers.pairs().into_iter();
                let headers =
                    headers.map(|(name, value)| Val::tuple([bytes(&name), bytes(&value)]));
                let start = [
                    ("status", self.status.clone()),
                    ("headers", headers.collect()),
                ];
                let start = message(&format!("{of_socket}http.response.start"), start);
                own.run(send, Args::new([start])).await?;
                let body = [("body", self.body.clone())];
                let body = message(&format!("{of_socket}http.response.body"), body);
                own.run(send, Args::new([body])).await
            }))
        })
    }
}

/// Where one side of a web socket is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    New,
    Open,
    Page,
    Ended,
}

/// `WebSocket(scope, receive, send)`
struct Socket {
    scope: Val,
    receive: Val,
    send: Val,
    client: Mutex<Step>,
    own: Mutex<Step>,
}

fn socket(args: &Args) -> Result {
    Ok(Val::object(Socket {
        scope: args.need(0, "scope")?.clone(),
        receive: args.need(1, "receive")?.clone(),
        send: args.need(2, "send")?.clone(),
        client: Mutex::new(Step::New),
        own: Mutex::new(Step::New),
    }))
}

fn wrong(text: String) -> Error {
    Error::new("builtins:RuntimeError", text)
}

impl Socket {
    async fn receive(&self, world: &World) -> Result {
        let step = *lock(&self.client);
        if step == Step::Ended {
            let text = "Cannot call \"receive\" once a disconnect message has been received.";
            return Err(Error::new(ENDED, text));
        }
        let message = world.run(&self.receive, Args::default()).await?;
        let kind = kind_of(&message);
        let next = match (step, kind.as_str()) {
            (Step::New, "websocket.connect") | (Step::Open, "websocket.receive") => Step::Open,
            (Step::Open, "websocket.disconnect") => Step::Ended,
            (Step::New, _) => {
                let text = "Expected ASGI message \"websocket.connect\"";
                return Err(wrong(format!("{text}, but got '{kind}'")));
            }
            _ => {
                let text =
                    "Expected ASGI message \"websocket.receive\" or \"websocket.disconnect\"";
                return Err(wrong(format!("{text}, but got '{kind}'")));
            }
        };
        *lock(&self.client) = next;
        Ok(message)
    }

    async fn send(&self, message: Val, world: &World) -> Result {
        let kind = kind_of(&message);
        let step = *lock(&self.own);
        let next = match (step, kind.as_str()) {
            (Step::New, "websocket.accept") | (Step::Open, "websocket.send") => Step::Open,
            (Step::New | Step::Open, "websocket.close") => Step::Ended,
            (Step::New, "websocket.http.response.start") => Step::Page,
            (Step::Page, "websocket.http.response.body") => {
                let has_more = part(&message, "more_body").is_some_and(|more| more.is_true());
                if has_more { Step::Page } else { Step::Ended }
            }
            (Step::New, _) => {
                let text = "Expected ASGI message \"websocket.accept\", \"websocket.close\" or \
                            \"websocket.http.response.start\"";
                return Err(wrong(format!("{text}, but got '{kind}'")));
            }
            (Step::Open, _) => {
                let text = "Expected ASGI message \"websocket.send\" or \"websocket.close\"";
                return Err(wrong(format!("{text}, but got '{kind}'")));
            }
            (Step::Page, _) => {
                let text = "Expected ASGI message \"websocket.http.response.body\"";
                return Err(wrong(format!("{text}, but got '{kind}'")));
            }
            (Step::Ended, _) => {
                let text = "Cannot call \"send\" once a close message has been sent.";
                return Err(Error::new(ENDED, text));
            }
        };
        *lock(&self.own) = next;
        match world.run(&self.send, Args::new([message])).await {
            Err(error)
                if step == Step::Open && world.comes_from(error.class(), "builtins:OSError") =>
            {
                *lock(&self.own) = Step::Ended;
                Err(left(1006.into(), None))
            }
            sent => sent,
        }
    }

    async fn next(&self, name: &str, world: &World) -> Result {
        if *lock(&self.own) != Step::Open {
            let text = "WebSocket is not connected. Need to call \"accept\" first.";
            return Err(Error::new(ENDED, text));
        }
        let message = self.receive(world).await?;
        if kind_of(&message) == "websocket.disconnect" {
            let code = part(&message, "code").unwrap_or_default();
            return Err(left(code, part(&message, "reason")));
        }
        part(&message, name).ok_or_else(|| Error::with_args("builtins:KeyError", vec![name.into()]))
    }

    async fn work(&self, name: &str, args: &Args, world: &World) -> Result {
        let sent = |kind: &'static str| {
            let value = args.need(0, "data")?.clone();
            Ok::<_, Error>(message("websocket.send", [(kind, value)]))
        };
        match name {
            "accept" => {
                if *lock(&self.client) == Step::New {
                    self.receive(world).await?;
                }
                let headers = args.get(1, "headers").filter(|headers| headers.is_true());
                let nothing = || Val::List(Arc::default());
                let fields = [
                    (
                        "subprotocol",
                        args.get(0, "subprotocol").cloned().unwrap_or_default(),
                    ),
                    ("headers", headers.cloned().unwrap_or_else(nothing)),
                ];
                self.send(message("websocket.accept", fields), world).await
            }
            "receive" => self.receive(world).await,
            "send" => self.send(args.need(0, "message")?.clone(), world).await,
            "receive_text" => self.next("text", world).await,
            "receive_bytes" => self.next("bytes", world).await,
            "send_text" => self.send(sent("text")?, world).await,
            "send_bytes" => self.send(sent("bytes")?, world).await,
            "close" => {
                let code = args.get(0, "code").cloned().unwrap_or(1000.into());
                let reason = args.get(1, "reason").filter(|reason| reason.is_true());
                let reason = reason.cloned().unwrap_or("".into());
                let fields = [("code", code), ("reason", reason)];
                self.send(message("websocket.close", fields), world).await
            }
            _ => Err(no_field(self.class(), name)),
        }
    }
}

impl Object for Socket {
    fn class(&self) -> &'static str {
        "starlette.websockets:WebSocket"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "scope" => self.scope.clone(),
            "app" => part(&self.scope, "app")?,
            "headers" => headers(
                &headers_of(part(&self.scope, "headers").as_ref()),
                Vec::new(),
            ),
            "query_params" => {
                let query = part(&self.scope, "query_string");
                let query = query.as_ref().and_then(Val::bytes).unwrap_or_default();
                let pairs = form_urlencoded::parse(query).into_owned().collect();
                Val::object(Headers::new(QUERY, pairs))
            }
            "client" => match part(&self.scope, "client") {
                Some(Val::Tuple(address)) => address_of(&address),
                Some(Val::List(address)) => address_of(&address.items()),
                _ => Val::None,
            },
            _ => return None,
        })
    }

    fn has(&self, name: &str) -> bool {
        [
            "accept",
            "receive",
            "send",
            "receive_text",
            "receive_bytes",
            "send_text",
            "send_bytes",
            "close",
        ]
        .contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if !self.has(name) {
                return Err(no_field(self.class(), name));
            }
            let (own, name) = (world.clone(), name.to_owned());
            Ok(world.later(async move { self.work(&name, &args, &own).await }))
        })
    }
}

fn address_of(address: &[Val]) -> Val {
    let part = |place: usize| address.get(place).cloned().unwrap_or_default();
    Record::of(
        "starlette.datastructures:Address",
        [("host", part(0)), ("port", part(1))],
    )
}
