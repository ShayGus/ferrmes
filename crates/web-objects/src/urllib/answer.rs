//! The answer of a server and the errors, as `http.client` and `urllib.error` have them.

use std::sync::Arc;

use ferrmes_net::{
    error::{ErrorKind, WebError},
    reply::Reply,
};
use ferrmes_objects::{Args, Error, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use hyper::body::Bytes;
use tokio::sync::Mutex as Turn;

use crate::{
    common::{itself, no_field, raise},
    headers::Headers,
    record::field,
};

/// `URLError(reason)`
pub(super) fn url_error(reason: Val) -> Error {
    let text = format!("<urlopen error {}>", reason.to_text());
    Error::with_args("urllib.error:URLError", vec![reason.clone()])
        .with_text(text)
        .with("reason", reason)
}

pub(super) fn http_error(answer: Answer, reason: String) -> Error {
    let (status, url) = (answer.status, answer.url.clone());
    let answer = Val::object(answer);
    let text = format!("HTTP Error {status}: {reason}");
    let args = vec![url.as_str().into(), status.into(), reason.as_str().into()];
    Error::with_args("urllib.error:HTTPError", args)
        .with_text(text)
        .with("code", status)
        .with("status", status)
        .with("reason", reason.as_str())
        .with("msg", reason)
        .with("url", url.as_str())
        .with("filename", url)
        .with("headers", field(&answer, "headers"))
        .with("hdrs", field(&answer, "headers"))
        .with("fp", answer)
}

/// A method of an `HTTPError` that reads its answer.
pub(super) async fn on_answer(name: &str, mut args: Args, world: &World) -> Result {
    let error = args.items.remove(0);
    world.call(&field(&error, "fp"), name, args).await
}

/// An error of the connection. Python puts it into `URLError` until the request went out, and gives it as it is later.
pub(super) fn raised(error: &WebError) -> Error {
    let late = || Error::new("builtins:TimeoutError", "timed out");
    let from_system = |fallback: &str| {
        let Some(number) = error.number() else {
            return raise("builtins:OSError", fallback);
        };
        let text = std::io::Error::from_raw_os_error(number).to_string();
        let text = text
            .split(" (os error")
            .next()
            .unwrap_or_default()
            .to_owned();
        let class = match number {
            104 => "builtins:ConnectionResetError",
            111 => "builtins:ConnectionRefusedError",
            110 => "builtins:TimeoutError",
            32 => "builtins:BrokenPipeError",
            _ => "builtins:OSError",
        };
        Error::with_args(class, vec![Val::Int(number.into()), text.as_str().into()])
            .with("errno", Val::Int(number.into()))
            .with("strerror", text)
    };
    let text = error.to_string();
    match error.kind() {
        ErrorKind::ReadTimeout | ErrorKind::TotalTimeout => late(),
        ErrorKind::ConnectTimeout | ErrorKind::WriteTimeout | ErrorKind::PoolTimeout => {
            url_error(late().into())
        }
        ErrorKind::Disconnected => raise(
            "http.client:RemoteDisconnected",
            "Remote end closed connection without response",
        ),
        ErrorKind::Protocol | ErrorKind::Decode => raise("http.client:BadStatusLine", &text),
        ErrorKind::Incomplete => raise("http.client:IncompleteRead", &text),
        ErrorKind::Address | ErrorKind::Scheme => raise("http.client:InvalidURL", &text),
        ErrorKind::Read => from_system(&text),
        ErrorKind::Proxy => {
            let status = error.status().map_or_default(|status| status.to_string());
            let text = format!("Tunnel connection failed: {status}");
            url_error(raise("builtins:OSError", &text).into())
        }
        ErrorKind::Connect | ErrorKind::ProxyConnect | ErrorKind::Write => {
            url_error(from_system(&text).into())
        }
        _ => url_error(raise(error.class(), &text).into()),
    }
}

/// `http.client.HTTPResponse`
pub(super) struct Answer {
    status: usize,
    pub(super) reason: String,
    pub(super) url: String,
    pub(super) headers: Arc<Headers>,
    rest: Turn<Rest>,
}

/// What nobody read yet.
#[derive(Default)]
struct Rest {
    kept: Bytes,
    /// It is gone at the end of the answer.
    reply: Option<Reply>,
    /// How many bytes the server still has to send, when it said that.
    due: Option<usize>,
}

impl Rest {
    /// The next bytes, at most so many. There are none at the end of the answer.
    async fn next(&mut self, most: usize) -> std::result::Result<Bytes, WebError> {
        while self.kept.is_empty()
            && let Some(reply) = &mut self.reply
        {
            let Some(piece) = reply.chunk().await? else {
                self.reply = None;
                break;
            };
            self.due = self.due.map(|due| due.saturating_sub(piece.len()));
            self.kept = piece;
        }
        Ok(self.kept.split_to(most.min(self.kept.len())))
    }
}

impl Answer {
    pub(super) fn new(reply: Reply, url: String) -> Self {
        let due = reply.header("content-length");
        Self {
            status: reply.status().into(),
            reason: reply.reason().to_owned(),
            url,
            headers: Arc::new(Headers::of("http.client:HTTPMessage", reply.headers())),
            rest: Turn::new(Rest {
                due: due.and_then(|due| due.parse().ok()),
                reply: Some(reply),
                ..Rest::default()
            }),
        }
    }

    /// The same answer, with a body that is there already.
    pub(super) fn copy_with(&self, body: Vec<u8>) -> Self {
        Self {
            status: self.status,
            reason: self.reason.clone(),
            url: self.url.clone(),
            headers: Arc::clone(&self.headers),
            rest: Turn::new(Rest {
                kept: body.into(),
                ..Rest::default()
            }),
        }
    }

    /// What came, at most so many bytes.
    pub(super) async fn read_some(&self, most: usize) -> Result<Bytes> {
        let mut rest = self.rest.lock().await;
        match rest.next(most).await {
            Err(error) if error.kind() == ErrorKind::Incomplete => {
                rest.reply = None;
                Ok(Bytes::new())
            }
            next => next.map_err(|error| raised(&error)),
        }
    }

    /// So many bytes, or all of them. A body that ends too early is an error only for the caller who wants all.
    async fn read(&self, most: Option<usize>) -> Result<Vec<u8>> {
        let mut rest = self.rest.lock().await;
        let mut all = Vec::new();
        loop {
            let left = most.map_or(usize::MAX, |most| most - all.len());
            match rest.next(left).await {
                Ok(piece) if piece.is_empty() => return Ok(all),
                Ok(piece) => all.extend_from_slice(&piece),
                Err(error) if error.kind() == ErrorKind::Incomplete => {
                    rest.reply = None;
                    if most.is_some() {
                        return Ok(all);
                    }
                    let due = rest.due.map(|due| format!(", {due} more expected"));
                    let due = due.unwrap_or_default();
                    let text = format!("IncompleteRead({} bytes read{due})", all.len());
                    let error = raise("http.client:IncompleteRead", &text);
                    return Err(error.with("partial", all));
                }
                Err(error) => return Err(raised(&error)),
            }
        }
    }
}

impl Object for Answer {
    fn class(&self) -> &'static str {
        "http.client:HTTPResponse"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "status" | "code" => self.status.into(),
            "reason" | "msg" => self.reason.as_str().into(),
            "url" => self.url.as_str().into(),
            "headers" => Val::Object(Arc::clone(&self.headers) as _),
            _ => return None,
        })
    }

    fn has(&self, name: &str) -> bool {
        [
            "read",
            "read1",
            "close",
            "getcode",
            "geturl",
            "info",
            "getheader",
            "__enter__",
            "__exit__",
        ]
        .contains(&name)
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            Ok(match name {
                "read" => {
                    let most = args.get(0, "amt").and_then(Val::int);
                    let most = most.and_then(|most| usize::try_from(most).ok());
                    self.read(most).await?.into()
                }
                "read1" => {
                    let most = args.get(0, "n").and_then(Val::int);
                    let most = most.and_then(|most| usize::try_from(most).ok());
                    self.read_some(most.unwrap_or(usize::MAX))
                        .await?
                        .to_vec()
                        .into()
                }
                "close" | "__exit__" => {
                    *self.rest.lock().await = Rest::default();
                    Val::None
                }
                "__enter__" => itself(&self),
                "getcode" => self.status.into(),
                "geturl" => self.url.as_str().into(),
                "info" => Val::Object(Arc::clone(&self.headers) as _),
                "getheader" => match self.headers.value(args.text(0, "name")?) {
                    Some(value) => value.into(),
                    None => args.get(1, "default").cloned().unwrap_or_default(),
                },
                _ => return Err(no_field(self.class(), name)),
            })
        })
    }
}
