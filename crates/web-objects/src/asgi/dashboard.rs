//! The web app of Hermes (`hermes_cli.web_server.app`) is a part of the Python program. The listener here is the only
//! one that others reach, so each request and each web socket for the app goes on to it over a private Unix socket.

use std::{fs::Permissions, future::pending, io, os::unix::fs::PermissionsExt as _, path::PathBuf};

use ferrmes_net::{
    error::Library,
    server::axum::{
        body::{Body, Bytes},
        extract::Request,
        http::{HeaderMap, HeaderName, HeaderValue, StatusCode, Uri, header},
    },
    socket::{Frame, Socket, SocketOptions},
    unix,
};
use ferrmes_objects::{Args, Error, Result, Val, World};
use futures_util::stream;
use http_body_util::BodyExt as _;
use hyper::body::{Body as _, Incoming};
use serde_json::{Map, Value};
use tempfile::Builder;
use tokio::sync::{OnceCell, mpsc};

use super::{headers_of, kind_of, message, part, settings::MOST, socket::end_of, unexpected};
use crate::common::raise;

/// Tells the app who asks. A client must never be able to say that itself.
const ABOUT: HeaderName = HeaderName::from_static("x-ferrmes-scope");
const GONE: &str = "uvicorn.protocols.utils:ClientDisconnected";

/// The Unix socket of the app, from its first request on.
static PLACE: OnceCell<PathBuf> = OnceCell::const_new();

/// `await app(scope, receive, send)`
pub(super) async fn call(args: &Args, world: &World) -> Result {
    let [scope, receive, send] = ["scope", "receive", "send"];
    let visit = Visit {
        place: PLACE.get_or_try_init(|| open(world)).await?,
        scope: args.need(1, scope)?,
        receive: args.need(2, receive)?,
        send: args.need(3, send)?,
        world,
    };
    match kind_of(visit.scope).as_str() {
        "http" => visit.request().await?,
        "websocket" => visit.socket().await?,
        kind => return Err(unexpected(format!("no app for '{kind}'"))),
    }
    Ok(Val::None)
}

/// Starts the server of the app. Only this person can reach the folder of its socket.
async fn open(world: &World) -> Result<PathBuf> {
    let folder = Builder::new()
        .prefix("ferrmes-app-")
        .permissions(Permissions::from_mode(0o700))
        .tempdir()
        .map_err(|error| lost(&error))?;
    let path = folder.path().join("app.sock");
    let args = Args::new([path.to_string_lossy().as_ref().into()]);
    let serve = world.function("ferrmes_agent:serve_dashboard");
    world.run(&serve, args).await?;
    let register = world.function("atexit:register");
    let delete = world.function("shutil:rmtree");
    let folder = folder.keep().to_string_lossy().into_owned();
    let args = Args::new([delete, folder.into(), true.into()]);
    world.run(&register, args).await?;
    Ok(path)
}

/// The server of the app is gone, or it broke the connection after an error of the app. Its own log has the reason.
fn lost(error: &(impl std::error::Error + ?Sized)) -> Error {
    tracing::debug!("the web app gave no whole answer: {error}");
    raise(GONE, "")
}

/// One request or one web socket.
struct Visit<'a> {
    place: &'a PathBuf,
    scope: &'a Val,
    receive: &'a Val,
    send: &'a Val,
    world: &'a World,
}

impl Visit<'_> {
    async fn next(&self) -> Result {
        self.world.run(self.receive, Args::default()).await
    }

    async fn put(
        &self,
        kind: &str,
        fields: impl IntoIterator<Item = (&'static str, Val)>,
    ) -> Result<()> {
        let args = Args::new([message(kind, fields)]);
        self.world.run(self.send, args).await.map(drop)
    }

    /// The request as the client sent it, with what the listener knows about the client.
    fn asked(&self, body: Body) -> Result<Request<Body>> {
        let wrong = |error: &dyn std::fmt::Display| unexpected(error.to_string());
        let bytes =
            |name| part(self.scope, name).and_then(|value| value.bytes().map(<[u8]>::to_vec));
        let mut address = bytes("raw_path").unwrap_or_default();
        if let Some(query) = bytes("query_string").filter(|query| !query.is_empty()) {
            address.push(b'?');
            address.extend(query);
        }
        let mut request = Request::new(body);
        *request.uri_mut() = Uri::try_from(address).map_err(|error| wrong(&error))?;
        if let Some(method) = part(self.scope, "method") {
            let method = method.to_text();
            *request.method_mut() = method.parse().map_err(|error| wrong(&error))?;
        }
        let headers = request.headers_mut();
        for (name, value) in headers_of(part(self.scope, "headers").as_ref()) {
            let name = HeaderName::from_bytes(&name).map_err(|error| wrong(&error))?;
            // The connection to the app has its own form of the body.
            if ![ABOUT, header::TRANSFER_ENCODING].contains(&name) {
                let value = HeaderValue::from_bytes(&value).map_err(|error| wrong(&error))?;
                headers.append(name, value);
            }
        }
        let about = Value::Object(self.about()).to_string();
        let about = HeaderValue::try_from(about).map_err(|error| wrong(&error))?;
        headers.insert(ABOUT, about);
        Ok(request)
    }

    /// The parts of the scope that do not come from the request itself.
    fn about(&self) -> Map<String, Value> {
        let Val::Dict(scope) = self.scope else {
            return Map::new();
        };
        let fields = scope.items().clone();
        let fields = fields.iter().filter_map(|(name, value)| {
            let name = name.text()?;
            let is_known = ["client", "server", "scheme"].contains(&name);
            if !is_known && !name.starts_with("hermes.") {
                return None;
            }
            let value = match value {
                Val::Text(scheme) if name == "scheme" => scheme.replace("ws", "http").into(),
                value => value.to_json()?,
            };
            Some((name.to_owned(), value))
        });
        fields.collect()
    }

    async fn request(&self) -> Result<()> {
        let headers = headers_of(part(self.scope, "headers").as_ref());
        let has_body = headers.iter().any(|(name, _)| {
            [&b"content-length"[..], b"transfer-encoding"].contains(&name.as_slice())
        });
        let (way, coming) = mpsc::channel::<io::Result<Bytes>>(1);
        let body = if has_body {
            let next = async |mut coming: mpsc::Receiver<_>| Some((coming.recv().await?, coming));
            Body::from_stream(stream::unfold(coming, next))
        } else {
            Body::empty()
        };
        let request = self.asked(body)?;
        let client = async {
            let mut way = has_body.then_some(way);
            loop {
                let message = self.next().await?;
                if kind_of(&message) == "http.disconnect" {
                    return Ok(());
                }
                let bytes = part(&message, "body");
                let bytes = bytes.as_ref().and_then(Val::bytes).unwrap_or_default();
                if let Some(way) = way.as_ref().filter(|_| !bytes.is_empty()) {
                    // An app that has its answer does not read the rest.
                    way.send(Ok(Bytes::copy_from_slice(bytes))).await.ok();
                }
                if !part(&message, "more_body").is_some_and(|more| more.is_true()) {
                    way = None;
                }
            }
        };
        let app = async {
            let answer = unix::send(self.place, request).await;
            let answer = answer.map_err(|error| lost(&error))?;
            let status = answer.status();
            self.answer(
                "http.response",
                status,
                &headers_for(answer.headers(), &[]),
                answer.into_body(),
            )
            .await
        };
        // The end of the connection to the app tells it that the client is gone.
        tokio::select! {
            biased;
            done = app => done,
            gone = client => gone,
        }
    }

    /// Gives the client an answer of the app.
    async fn answer(
        &self,
        kind: &str,
        status: StatusCode,
        headers: &Val,
        mut body: Incoming,
    ) -> Result<()> {
        let fields = [
            ("status", status.as_u16().into()),
            ("headers", headers.clone()),
        ];
        self.put(&format!("{kind}.start"), fields).await?;
        let kind = format!("{kind}.body");
        while let Some(piece) = body.frame().await {
            if let Ok(bytes) = piece.map_err(|error| lost(&error))?.into_data() {
                let bytes = Val::Bytes(bytes.as_ref().into());
                self.put(&kind, [("body", bytes), ("more_body", true.into())])
                    .await?;
            }
        }
        self.put(&kind, []).await
    }

    async fn socket(&self) -> Result<()> {
        if kind_of(&self.next().await?) != "websocket.connect" {
            return Ok(());
        }
        let mut request = self.asked(Body::empty())?;
        request
            .headers_mut()
            .remove(header::SEC_WEBSOCKET_EXTENSIONS);
        // The listener itself does the pings.
        let options = SocketOptions {
            max_message: Some(MOST),
            ping_after: None,
            ..SocketOptions::new(Library::Websockets)
        };
        let opened = unix::open(self.place, request, options).await;
        let (answer, socket) = opened.map_err(|error| lost(&error))?;
        let Some(socket) = socket else {
            return self.refuse(answer).await;
        };
        let headers = answer.headers();
        let own = [
            header::CONNECTION,
            header::UPGRADE,
            header::SEC_WEBSOCKET_ACCEPT,
            header::SEC_WEBSOCKET_PROTOCOL,
        ];
        let protocol = headers.get(header::SEC_WEBSOCKET_PROTOCOL);
        let protocol = protocol.and_then(|name| name.to_str().ok());
        let fields = [
            ("subprotocol", protocol.into()),
            ("headers", headers_for(headers, &own)),
        ];
        self.put("websocket.accept", fields).await?;
        self.talk(socket).await
    }

    /// The app does not want this web socket.
    async fn refuse(&self, answer: hyper::Response<Incoming>) -> Result<()> {
        let status = answer.status();
        let headers = headers_for(answer.headers(), &[]);
        let body = answer.into_body();
        if status == StatusCode::FORBIDDEN && body.is_end_stream() {
            return self.put("websocket.close", []).await;
        }
        let kind = "websocket.http.response";
        self.answer(kind, status, &headers, body).await
    }

    async fn talk(&self, mut socket: Socket) -> Result<()> {
        let sender = socket.sender();
        let client = async {
            loop {
                let message = self.next().await?;
                if kind_of(&message) != "websocket.receive" {
                    match end_of(&message) {
                        // No side can send these codes. They mean that the client left without a word.
                        (1005 | 1006, _) => sender.abort(),
                        (code, reason) => drop(sender.close(code, &reason).await),
                    }
                    return Ok(());
                }
                let frame = match part(&message, "bytes") {
                    Some(Val::Bytes(bytes)) => Frame::Binary(Bytes::copy_from_slice(&bytes)),
                    _ => Frame::Text(part(&message, "text").unwrap_or_default().to_text()),
                };
                if sender.send(frame).await.is_err() {
                    // The other half knows how it ended.
                    return pending().await;
                }
            }
        };
        let app = async {
            while let Some(frame) = socket.next().await {
                let field = match frame {
                    Frame::Text(text) => ("text", text.into()),
                    Frame::Binary(bytes) => ("bytes", Val::Bytes(bytes.as_ref().into())),
                    Frame::Ping(_) | Frame::Pong(_) => continue,
                    Frame::Close(end) => {
                        let (code, reason) = end.unwrap_or((1000, String::new()));
                        let fields = [("code", code.into()), ("reason", reason.into())];
                        return self.put("websocket.close", fields).await;
                    }
                };
                match self.put("websocket.send", [field]).await {
                    // The other half hears how the client left, and tells the app.
                    Err(error) if error.class() == GONE => return pending().await,
                    done => done?,
                }
            }
            Err(raise(GONE, ""))
        };
        tokio::select! {
            done = client => done,
            done = app => done,
        }
    }
}

/// The headers of an answer of the app, without those that the listener adds itself.
fn headers_for(headers: &HeaderMap, own: &[HeaderName]) -> Val {
    let mut own = own.to_vec();
    own.push(header::TRANSFER_ENCODING);
    // The server of the app put its own ones first. More of them are of the app.
    let mut once = vec![header::SERVER, header::DATE];
    let bytes = |text: &[u8]| Val::Bytes(text.into());
    let mut result = Vec::new();
    for (name, value) in headers {
        if own.contains(name) {
            continue;
        }
        if let Some(place) = once.iter().position(|other| other == name) {
            once.remove(place);
            continue;
        }
        result.push(Val::tuple([
            bytes(name.as_str().as_bytes()),
            bytes(value.as_bytes()),
        ]));
    }
    result.into_iter().collect()
}
