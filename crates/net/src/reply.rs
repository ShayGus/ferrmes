//! The answer of a server.

use std::{fmt, io};

use http_body_util::BodyExt;
use hyper::{
    HeaderMap, Method, StatusCode,
    body::{Body as _, Bytes, Incoming},
    header,
};
use serde::de::DeserializeOwned;
use tokio::time::{Instant, sleep_until};
use url::Url;

use super::{
    activity::of_io,
    client::{Last, Timeouts, reason},
    connect::late,
    decode::Decoder,
    error::{ErrorKind, Library, WebError},
    pool::Lease,
};

/// A redirect with a longer body than this closes its connection.
const MOST_TO_SKIP: usize = 64 * 1024;

/// The answer. Its head is there, and its body comes when the caller reads it.
pub struct Reply {
    library: Library,
    status: StatusCode,
    reason: String,
    headers: HeaderMap,
    url: Url,
    method: Method,
    history: Vec<(StatusCode, Url)>,
    body: Incoming,
    decoder: Decoder,
    /// `None` when the body is at its end.
    lease: Option<Lease>,
    timeouts: Timeouts,
    deadline: Option<Instant>,
    /// The bytes on the wire until now.
    received: u64,
    length: Option<u64>,
}

impl fmt::Debug for Reply {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        // A token can be in the address and in the headers.
        to.debug_struct("Reply")
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

impl Reply {
    pub(super) fn new(
        library: Library,
        last: Last,
        timeouts: &Timeouts,
        deadline: Option<Instant>,
    ) -> Self {
        let Last {
            url,
            method,
            answer,
            lease,
            history,
        } = last;
        let reason = reason(&answer);
        let (head, body) = answer.into_parts();
        let encodings = head.headers.get_all(header::CONTENT_ENCODING).iter();
        let encodings: Vec<_> = encodings.filter_map(|value| value.to_str().ok()).collect();
        Self {
            library,
            status: head.status,
            reason,
            url,
            method,
            history,
            length: body.size_hint().exact(),
            body,
            decoder: Decoder::new(&encodings.join(",")).unwrap_or(Decoder::Plain),
            headers: head.headers,
            lease: Some(lease),
            timeouts: *timeouts,
            deadline,
            received: 0,
        }
    }

    pub fn status(&self) -> u16 {
        self.status.as_u16()
    }

    /// 200 to 299 for `httpx`, and everything below 400 for `aiohttp`.
    pub fn is_ok(&self) -> bool {
        match self.library {
            Library::Httpx => self.status.is_success(),
            Library::Aiohttp | Library::Websockets => self.status() < 400,
        }
    }

    /// The words behind the status, such as `Not Found`.
    pub fn reason(&self) -> &str {
        &self.reason
    }

    pub fn headers(&self) -> &HeaderMap {
        &self.headers
    }

    /// The first header with this name.
    pub fn header(&self, name: &str) -> Option<String> {
        let value = self.headers.get(name)?;
        Some(String::from_utf8_lossy(value.as_bytes()).into_owned())
    }

    /// The address after all redirects. A token can be in it.
    pub fn url(&self) -> &Url {
        &self.url
    }

    /// From now on the body comes as the server sent it, for example still packed with `gzip`.
    pub fn leave_packed(&mut self) {
        self.decoder = Decoder::Plain;
    }

    /// The redirects before this answer.
    pub fn history(&self) -> &[(StatusCode, Url)] {
        &self.history
    }

    fn error(&self, kind: ErrorKind, text: impl Into<String>) -> WebError {
        WebError::new(self.library, kind, text)
    }

    /// The next piece of the body, or `None` at its end.
    pub async fn chunk(&mut self) -> Result<Option<Bytes>, WebError> {
        loop {
            if self.lease.is_none() {
                return Ok(None);
            }
            let now = Instant::now();
            let read = self
                .timeouts
                .read
                .map(|limit| (now + limit, ErrorKind::ReadTimeout));
            let total = self.deadline.map(|at| (at, ErrorKind::TotalTimeout));
            let limit = read.into_iter().chain(total).min_by_key(|(at, _)| *at);
            let frame = match limit {
                None => self.body.frame().await,
                Some((at, kind)) => tokio::select! {
                    frame = self.body.frame() => frame,
                    () = sleep_until(at) => {
                        self.lease = None;
                        return Err(self.error(kind, late(self.library, kind, "")));
                    }
                },
            };
            let Some(frame) = frame else {
                if let Some(lease) = self.lease.take() {
                    lease.give_back().await;
                }
                return Ok(None);
            };
            let bytes = match frame {
                Ok(frame) => frame.into_data().unwrap_or_default(),
                Err(error) => {
                    self.lease = None;
                    return Err(self.broken(error));
                }
            };
            self.received += bytes.len() as u64;
            let decoded = self.decoder.decode(bytes).map_err(|error| {
                self.lease = None;
                self.undecodable(error)
            })?;
            if !decoded.is_empty() {
                return Ok(Some(decoded));
            }
        }
    }

    fn undecodable(&self, error: io::Error) -> WebError {
        let encoding = self.header("content-encoding").unwrap_or_default();
        let text = match self.library {
            Library::Httpx if encoding.contains("gzip") || encoding.contains("deflate") => {
                "Error -3 while decompressing data: incorrect header check".to_owned()
            }
            Library::Httpx => error.to_string(),
            _ => format!("400, message:\n  Can not decode content-encoding: {encoding}"),
        };
        self.error(ErrorKind::Decode, text).because(error)
    }

    fn broken(&self, error: hyper::Error) -> WebError {
        let io =
            std::error::Error::source(&error).and_then(|cause| cause.downcast_ref::<io::Error>());
        let is_reset = io.is_some_and(|cause| cause.raw_os_error().is_some());
        if let (Library::Httpx, Some(cause), true) = (self.library, io, is_reset) {
            return of_io(self.library, cause).because(error);
        }
        let text = match (self.library, self.length) {
            (Library::Httpx, Some(length)) => format!(
                "peer closed connection without sending complete message body (received {} bytes, expected {length})",
                self.received
            ),
            (Library::Httpx, None) => {
                "peer closed connection without sending complete message body (incomplete chunked read)".to_owned()
            }
            (_, Some(length)) => format!(
                "Response payload is not completed: <ContentLengthError: 400, message='Not enough data to satisfy content \
                 length header (received {} of {length} bytes).'>",
                self.received
            ),
            (_, None) => "Response payload is not completed: <TransferEncodingError: 400, message='Not enough data to \
                          satisfy transfer length header.'>"
                .to_owned(),
        };
        self.error(ErrorKind::Incomplete, text).because(error)
    }

    /// All of the body.
    pub async fn bytes(&mut self) -> Result<Bytes, WebError> {
        self.bytes_up_to(usize::MAX).await
    }

    /// All of the body, if it is not larger than `most`. Otherwise the error is [`ErrorKind::TooLarge`].
    pub async fn bytes_up_to(&mut self, most: usize) -> Result<Bytes, WebError> {
        let Some(first) = self.chunk().await? else {
            return Ok(Bytes::new());
        };
        let mut all = Vec::from(first);
        loop {
            if all.len() > most {
                self.lease = None;
                return Err(self.error(
                    ErrorKind::TooLarge,
                    format!("The answer is larger than {most} bytes"),
                ));
            }
            match self.chunk().await? {
                Some(more) => all.extend_from_slice(&more),
                None => return Ok(all.into()),
            }
        }
    }

    /// The body as UTF-8. Python puts U+FFFD for each wrong byte too.
    pub async fn text(&mut self) -> Result<String, WebError> {
        Ok(String::from_utf8_lossy(&self.bytes().await?).into_owned())
    }

    /// The body as JSON. The outer error is one of the connection, and the inner one says that it is no JSON.
    pub async fn json<T: DeserializeOwned>(&mut self) -> Result<serde_json::Result<T>, WebError> {
        Ok(serde_json::from_slice(&self.bytes().await?))
    }

    /// Reads a short rest, so that the connection can take the next request.
    pub(super) async fn skip(mut self) {
        let is_short = self.method == Method::HEAD
            || self
                .length
                .is_some_and(|length| length <= MOST_TO_SKIP as u64);
        if is_short && let Err(error) = self.bytes_up_to(MOST_TO_SKIP).await {
            tracing::trace!("The body of a redirect stopped: {error}");
        }
    }
}
