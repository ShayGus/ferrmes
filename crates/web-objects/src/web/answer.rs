//! The answers: a whole one, a file, and one that goes out piece by piece.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use ferrmes_base::python::json_dumps;
use ferrmes_net::server::{
    self, Writer,
    axum::{
        body::Body,
        http::{HeaderValue, StatusCode, header},
        response::Response,
    },
};
use ferrmes_objects::{Args, Error, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use hyper::{body::Bytes, ext::ReasonPhrase};

use super::request::Request;
use crate::{
    common::{content_type, decoded, given, lock, no_field, pairs, raise, text_of, to_json},
    headers::Headers,
};

/// An answer. It goes out when a handler gives it back, or before that with `prepare`.
pub(super) struct Answer {
    class: &'static str,
    headers: Arc<Headers>,
    state: Mutex<State>,
}

struct State {
    status: u16,
    reason: Option<String>,
    body: Content,
    /// The client must not use the connection again.
    closes: bool,
    sent: Sent,
    /// The size of the body so far.
    size: u64,
}

#[derive(Clone)]
enum Content {
    /// Hermes writes the pieces.
    Stream,
    Whole(Option<Bytes>),
    File(PathBuf),
}

enum Sent {
    No,
    Open(Writer),
    Done,
}

pub(super) fn stream(args: &Args) -> Result {
    Answer::make("aiohttp.web_response:StreamResponse", args, Content::Stream)
}

pub(super) fn file(args: &Args) -> Result {
    let path = PathBuf::from(text_of(args.need(0, "path")?));
    Answer::make(
        "aiohttp.web_fileresponse:FileResponse",
        args,
        Content::File(path),
    )
}

pub(super) fn whole(args: &Args) -> Result {
    let argument = |name| given(args, name).filter(|value| !value.is_none());
    let (body, text) = (argument("body"), argument("text"));
    let (kind, charset) = (argument("content_type"), argument("charset"));
    let wrong = |text: &str| Err(raise("builtins:ValueError", text));
    if body.is_some() && text.is_some() {
        return wrong("body and text are not allowed together");
    }
    let mut kind = kind.map(text_of);
    if kind.as_ref().is_some_and(|kind| kind.contains("charset")) {
        return wrong("charset must not be in content_type argument");
    }
    let headers = argument("headers").map_or_default(pairs);
    let has_kind = headers
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("content-type"));
    if has_kind && (kind.is_some() || charset.is_some()) {
        return wrong(
            "passing both Content-Type header and content_type or charset params is forbidden",
        );
    }
    let mut charset = charset.map(text_of);
    let bytes = match (text, body) {
        (Some(Val::Text(text)), _) => {
            kind = kind.or_else(|| Some("text/plain".to_owned()));
            charset = charset.or_else(|| Some("utf-8".to_owned()));
            Some(text.as_bytes().to_vec())
        }
        (None, Some(Val::Bytes(bytes))) => Some(bytes.to_vec()),
        (None, Some(Val::Text(text))) => {
            kind = kind.or_else(|| Some("text/plain; charset=utf-8".to_owned()));
            Some(text.as_bytes().to_vec())
        }
        (None, None) => None,
        (Some(other), _) => {
            let text = format!("text argument must be str ({})", other.repr());
            return Err(raise("builtins:TypeError", &text));
        }
        (None, Some(other)) => return wrong(&format!("Unsupported body type {}", other.repr())),
    };
    let answer = Answer::new(
        "aiohttp.web_response:Response",
        args,
        Content::Whole(bytes.map(Bytes::from)),
    )?;
    if let (false, Some(kind)) = (has_kind, kind) {
        let charset = charset.map_or_default(|charset| format!("; charset={charset}"));
        answer.headers.put("Content-Type", kind + &charset);
    }
    Ok(Val::object(answer))
}

/// `json_response(data, status=200, headers=None, content_type="application/json", dumps=json.dumps)`
pub(super) async fn json(mut args: Args, world: &World) -> Result {
    let data = args.get(0, "data").cloned().unwrap_or_default();
    let text = if let Some(dumps) = args.named("dumps") {
        world.run(dumps, Args::new([data])).await?
    } else {
        let text = json_dumps(&to_json(&data)?);
        let text = text.map_err(|error| raise("builtins:ValueError", &error.to_string()));
        text?.into()
    };
    args.named
        .retain(|(name, _)| !matches!(name.as_str(), "data" | "dumps"));
    args = args.with("text", text);
    if given(&args, "content_type").is_none() {
        args = args.with("content_type", "application/json");
    }
    whole(&args)
}

impl Answer {
    fn make(class: &'static str, args: &Args, body: Content) -> Result {
        Ok(Val::object(Self::new(class, args, body)?))
    }

    fn new(class: &'static str, args: &Args, body: Content) -> Result<Self> {
        let status = args.named("status").map_or(Some(200), Val::int);
        let status = status.and_then(|status| u16::try_from(status).ok());
        let status = status.ok_or_else(|| raise("builtins:ValueError", "a wrong status"))?;
        let reason = args.named("reason").map(text_of);
        if reason
            .as_ref()
            .is_some_and(|text| text.contains(['\r', '\n']))
        {
            let text = "Reason cannot contain \\r or \\n";
            return Err(raise("builtins:ValueError", text));
        }
        let headers = args.named("headers").map_or_default(pairs);
        let size = match &body {
            Content::Whole(Some(bytes)) => bytes.len() as u64,
            _ => 0,
        };
        Ok(Self {
            class,
            headers: Arc::new(Headers::new("multidict:CIMultiDict", headers)),
            state: Mutex::new(State {
                status,
                reason,
                body,
                closes: false,
                sent: Sent::No,
                size,
            }),
        })
    }

    /// The answer in an error such as `HTTPNotFound`.
    pub(super) fn of_error(error: &Error) -> Option<Arc<Self>> {
        let error = Val::from(error.clone());
        let field = |name| crate::record::field(&error, name);
        let headers = field("headers").as_object::<Headers>()?;
        let args = Args::default()
            .with("status", field("status"))
            .with("reason", field("reason"));
        let body = match field("body") {
            Val::Bytes(bytes) => Some(Bytes::from(bytes.to_vec())),
            _ => None,
        };
        let mut answer =
            Self::new("aiohttp.web_response:Response", &args, Content::Whole(body)).ok()?;
        answer.headers = headers;
        Some(Arc::new(answer))
    }

    pub(super) fn status(&self) -> u16 {
        lock(&self.state).status
    }

    pub(super) fn size(&self) -> u64 {
        lock(&self.state).size
    }

    /// Sends the status and the headers. A body that is here already goes with them.
    pub(super) async fn prepare(self: &Arc<Self>, request: &Request) {
        let (body, status, reason, closes) = {
            let state = lock(&self.state);
            if !matches!(state.sent, Sent::No) {
                return;
            }
            let reason = state.reason.clone();
            (state.body.clone(), state.status, reason, state.closes)
        };
        let mut answer = match &body {
            Content::File(path) => server::file(path, &request.wire_headers).await,
            _ => Response::new(Body::empty()),
        };
        let mut sent = Sent::Done;
        match body {
            Content::Stream => {
                let (writer, written) = Writer::new();
                *answer.body_mut() = written;
                sent = Sent::Open(writer);
                *lock(&request.door.open) = Some(Arc::clone(self));
                self.headers
                    .put_if_new("Content-Type", "application/octet-stream");
            }
            Content::Whole(Some(bytes)) => {
                if !bytes.is_empty() {
                    self.headers
                        .put_if_new("Content-Type", "application/octet-stream");
                }
                *answer.body_mut() = bytes.into();
            }
            Content::Whole(None) | Content::File(_) => {}
        }
        // A part of a file has its own status, and a file that is gone too.
        if answer.status() == StatusCode::OK {
            *answer.status_mut() = StatusCode::from_u16(status).unwrap_or(StatusCode::OK);
        }
        if let Some(reason) = reason.and_then(|reason| ReasonPhrase::try_from(reason).ok()) {
            answer.extensions_mut().insert(reason);
        }
        self.headers.write_to(answer.headers_mut());
        if closes {
            let close = HeaderValue::from_static("close");
            answer.headers_mut().insert(header::CONNECTION, close);
        }
        {
            let mut state = lock(&self.state);
            state.status = answer.status().as_u16();
            state.sent = sent;
        }
        request.door.send(answer);
    }

    async fn write(&self, bytes: Bytes) -> Result<()> {
        let writer = match &lock(&self.state).sent {
            Sent::Open(writer) => writer.clone(),
            Sent::No => {
                let text = "Cannot call write() before prepare()";
                return Err(raise("builtins:RuntimeError", text));
            }
            Sent::Done => {
                let text = "Cannot call write() after write_eof()";
                return Err(raise("builtins:RuntimeError", text));
            }
        };
        if bytes.is_empty() {
            return Ok(());
        }
        let size = bytes.len() as u64;
        writer.write(bytes).await.map_err(|_| {
            let text = "Cannot write to closing transport";
            raise("aiohttp.client_exceptions:ClientConnectionResetError", text)
        })?;
        lock(&self.state).size += size;
        Ok(())
    }

    /// The end of the body. Nobody can write after it.
    pub(super) async fn finish(self: &Arc<Self>, request: &Request) {
        self.prepare(request).await;
        lock(&self.state).sent = Sent::Done;
    }

    /// The handler failed in the middle of the body.
    pub(super) async fn fail(&self) {
        let sent = std::mem::replace(&mut lock(&self.state).sent, Sent::Done);
        if let Sent::Open(writer) = sent {
            writer.fail().await;
        }
    }

    fn kind(&self) -> (String, Option<String>) {
        let header = self.headers.value("Content-Type");
        let header = header.as_deref().unwrap_or("application/octet-stream");
        content_type(Some(header))
    }
}

fn bytes_of(value: Option<&Val>) -> Result<Bytes> {
    match value {
        None => Ok(Bytes::new()),
        Some(Val::Bytes(bytes)) => Ok(Bytes::copy_from_slice(bytes)),
        Some(other) => {
            let text = format!("data argument must be byte-ish ({})", other.repr());
            Err(raise("builtins:AssertionError", &text))
        }
    }
}

impl Object for Answer {
    fn class(&self) -> &'static str {
        self.class
    }

    fn get(&self, name: &str) -> Option<Val> {
        if name == "headers" {
            return Some(Val::Object(Arc::clone(&self.headers) as _));
        }
        let state = lock(&self.state);
        Some(match name {
            "status" => usize::from(state.status).into(),
            "reason" => match &state.reason {
                Some(reason) => reason.as_str().into(),
                None => server::reason(state.status).into(),
            },
            "prepared" => (!matches!(state.sent, Sent::No)).into(),
            "content_type" => self.kind().0.into(),
            "charset" => self.kind().1.into(),
            "body" | "text" => match &state.body {
                Content::Whole(Some(bytes)) if name == "text" => {
                    let charset = self.kind().1;
                    let text = decoded(bytes, charset.as_deref().unwrap_or("utf-8"), true);
                    text.ok()?.into()
                }
                Content::Whole(Some(bytes)) => bytes.to_vec().into(),
                Content::Whole(None) => Val::None,
                Content::Stream | Content::File(_) => return None,
            },
            _ => return None,
        })
    }

    fn set(&self, name: &str, value: Val) -> bool {
        let bytes = match (name, value) {
            ("body", Val::Bytes(bytes)) => Bytes::copy_from_slice(&bytes),
            ("text", Val::Text(text)) => {
                self.headers
                    .put_if_new("Content-Type", "text/plain; charset=utf-8");
                Bytes::copy_from_slice(text.as_bytes())
            }
            _ => return false,
        };
        let mut state = lock(&self.state);
        state.size = bytes.len() as u64;
        state.body = Content::Whole(Some(bytes));
        true
    }

    fn has(&self, name: &str) -> bool {
        ["prepare", "write", "write_eof", "force_close", "set_status"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            Ok(match name {
                "prepare" => {
                    let request = args.need(0, "request")?.as_object::<Request>();
                    let request =
                        request.ok_or_else(|| raise("builtins:TypeError", "no Request"))?;
                    world.later(async move {
                        self.prepare(&request).await;
                        Ok(Val::None)
                    })
                }
                "write" => {
                    let bytes = bytes_of(Some(args.need(0, "data")?))?;
                    world.later(async move { Ok(self.write(bytes).await?.into()) })
                }
                "write_eof" => {
                    let bytes = bytes_of(args.get(0, "data"))?;
                    world.later(async move {
                        if !matches!(lock(&self.state).sent, Sent::Done) {
                            self.write(bytes).await?;
                            lock(&self.state).sent = Sent::Done;
                        }
                        Ok(Val::None)
                    })
                }
                "force_close" => {
                    lock(&self.state).closes = true;
                    Val::None
                }
                "set_status" => {
                    let status = args.need(0, "status")?.int();
                    let status = status.and_then(|status| u16::try_from(status).ok());
                    let mut state = lock(&self.state);
                    state.status = status.unwrap_or(state.status);
                    state.reason = args.get(1, "reason").map(text_of);
                    Val::None
                }
                _ => return Err(no_field(self.class, name)),
            })
        })
    }

    fn repr(&self) -> Option<String> {
        let state = lock(&self.state);
        let name = self.class.rsplit(':').next().unwrap_or_default();
        let info = match state.sent {
            Sent::No => "not prepared",
            Sent::Open(_) => "prepared",
            Sent::Done => "eof",
        };
        let reason = state.reason.as_deref();
        let reason = reason.unwrap_or_else(|| server::reason(state.status));
        Some(format!("<{name} {reason} {info}>"))
    }
}
