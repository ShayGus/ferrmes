//! The answer of a server.

use std::{
    error::Error,
    fmt, io, mem,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use async_compression::tokio::bufread::{
    BrotliDecoder, DeflateDecoder, GzipDecoder, ZlibDecoder, ZstdDecoder,
};
use futures_util::{Stream, StreamExt, TryStreamExt, stream};
use hyper::{HeaderMap, Method, StatusCode, body::Bytes, header};
use serde::de::DeserializeOwned;
use tokio::{
    io::{AsyncBufRead, AsyncBufReadExt, BufReader},
    sync::OwnedSemaphorePermit,
    time::{Instant, sleep_until},
};
use tokio_util::io::{ReaderStream, StreamReader};
use url::Url;

use super::{
    client::{Answer, Last, Timeouts, reason},
    connect::late,
    error::{ErrorKind, Library, WebError, causes},
};

type Pieces = Pin<Box<dyn Stream<Item = io::Result<Bytes>> + Send + Sync>>;
type Packed = Pin<Box<dyn AsyncBufRead + Send + Sync>>;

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
    body: Content,
    /// `Content-Encoding`. It is empty for a body that comes as it is.
    encoding: String,
    timeouts: Timeouts,
    deadline: Option<Instant>,
    /// The bytes on the wire until now.
    received: Arc<AtomicU64>,
    length: Option<u64>,
}

enum Content {
    New(Answer),
    Runs {
        pieces: Pieces,
        _place: Option<OwnedSemaphorePermit>,
    },
    /// The connection is free, or it is closed.
    End,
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
            history,
        } = last;
        let head = &answer.answer;
        let encodings = head.headers().get_all(header::CONTENT_ENCODING).iter();
        let encodings: Vec<_> = encodings.filter_map(|value| value.to_str().ok()).collect();
        Self {
            library,
            status: head.status(),
            reason: reason(head),
            url,
            method,
            history,
            length: head.content_length(),
            encoding: encodings.join(",").to_ascii_lowercase(),
            headers: head.headers().clone(),
            body: Content::New(answer),
            timeouts: *timeouts,
            deadline,
            received: Arc::default(),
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
        self.encoding.clear();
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
        self.body = match mem::replace(&mut self.body, Content::End) {
            Content::New(Answer { answer, place }) => {
                let pieces = unpacked(answer, &self.encoding, &self.received);
                Content::Runs {
                    pieces,
                    _place: place,
                }
            }
            other => other,
        };
        let Content::Runs { pieces, .. } = &mut self.body else {
            return Ok(None);
        };
        let now = Instant::now();
        let read = self.timeouts.read;
        let read = read.map(|limit| (now + limit, ErrorKind::ReadTimeout));
        let total = self.deadline.map(|at| (at, ErrorKind::TotalTimeout));
        let limit = read.into_iter().chain(total).min_by_key(|(at, _)| *at);
        let next = match limit {
            None => pieces.next().await,
            Some((at, kind)) => tokio::select! {
                next = pieces.next() => next,
                () = sleep_until(at) => {
                    self.body = Content::End;
                    return Err(self.error(kind, late(self.library, kind, "")));
                }
            },
        };
        if let Some(Ok(piece)) = next {
            return Ok(Some(piece));
        }
        self.body = Content::End;
        match next.and_then(Result::err) {
            None => Ok(None),
            Some(error)
                if error
                    .get_ref()
                    .is_some_and(<dyn Error + Send + Sync>::is::<reqwest::Error>) =>
            {
                Err(self.broken(error))
            }
            // Python takes what it could unpack.
            Some(error) if error.kind() == io::ErrorKind::UnexpectedEof => Ok(None),
            Some(error) => Err(self.undecodable(error)),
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

    fn broken(&self, error: io::Error) -> WebError {
        let cause = cause_of(&error).filter(|cause| cause.raw_os_error().is_some());
        if let (Library::Httpx, Some(cause)) = (self.library, cause) {
            return of_io(self.library, cause).because(error);
        }
        let received = self.received.load(Ordering::Relaxed);
        let text = match (self.library, self.length) {
            (Library::Httpx, Some(length)) => format!(
                "peer closed connection without sending complete message body (received {received} bytes, expected {length})"
            ),
            (Library::Httpx, None) => {
                "peer closed connection without sending complete message body (incomplete chunked read)".to_owned()
            }
            (_, Some(length)) => format!(
                "Response payload is not completed: <ContentLengthError: 400, message='Not enough data to satisfy content \
                 length header (received {received} of {length} bytes).'>"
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
                self.body = Content::End;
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

/// The body without its packing: gzip, deflate, br and zstd. An unknown word changes nothing, as in Python.
///
/// `reqwest` can unpack too, but then it removes `Content-Encoding` and `Content-Length`, and Hermes reads them.
fn unpacked(answer: reqwest::Response, encoding: &str, received: &Arc<AtomicU64>) -> Pieces {
    let received = Arc::clone(received);
    let pieces = answer.bytes_stream().map_err(io::Error::other);
    let pieces = pieces.inspect_ok(move |piece| {
        received.fetch_add(piece.len() as u64, Ordering::Relaxed);
    });
    let words = encoding.split(',').map(str::trim);
    let known = |word: &&str| matches!(*word, "gzip" | "x-gzip" | "deflate" | "br" | "zstd");
    let words: Vec<_> = words.filter(known).map(str::to_owned).collect();
    if words.is_empty() {
        return Box::pin(pieces);
    }
    let unpack = async move {
        let mut packed: Packed = Box::pin(StreamReader::new(pieces));
        // The server packed with the last one at the end.
        for word in words.iter().rev() {
            packed = match word.as_str() {
                "br" => Box::pin(BufReader::new(BrotliDecoder::new(packed))),
                "zstd" => Box::pin(BufReader::new(ZstdDecoder::new(packed))),
                "deflate" => {
                    // The first byte says if it has the frame of zlib. Some servers leave it out.
                    let first = packed.fill_buf().await?.first().copied();
                    if first.is_none_or(|first| first & 0x0F == 8) {
                        Box::pin(BufReader::new(ZlibDecoder::new(packed)))
                    } else {
                        Box::pin(BufReader::new(DeflateDecoder::new(packed)))
                    }
                }
                _ => {
                    let mut gzip = GzipDecoder::new(packed);
                    gzip.multiple_members(true);
                    Box::pin(BufReader::new(gzip))
                }
            };
        }
        io::Result::Ok(ReaderStream::new(packed))
    };
    Box::pin(stream::once(unpack).try_flatten())
}

/// The answer never came.
pub(super) fn without_answer(
    library: Library,
    error: impl Into<Box<dyn Error + Send + Sync>>,
) -> WebError {
    let error = error.into();
    let is_parse = causes(&*error)
        .find_map(|cause| cause.downcast_ref::<hyper::Error>())
        .is_some_and(hyper::Error::is_parse);
    let known = if is_parse {
        let text = match library {
            Library::Httpx => "illegal status line",
            Library::Aiohttp => "400, message='Bad status line'",
            Library::Websockets => "did not receive a valid HTTP response",
        };
        WebError::new(library, ErrorKind::Protocol, text)
    } else if let Some(cause) = cause_of(&*error) {
        // The body of the request can come with an error of its own.
        let own = cause
            .get_ref()
            .and_then(|inner| inner.downcast_ref::<WebError>());
        own.map_or_else(
            || of_io(library, cause),
            |own| WebError::new(library, own.kind(), own.to_string()),
        )
    } else {
        let text = match library {
            Library::Httpx => "Server disconnected without sending a response.",
            Library::Aiohttp => "Server disconnected",
            Library::Websockets => "did not receive a valid HTTP response",
        };
        WebError::new(library, ErrorKind::Disconnected, text)
    };
    known.because(without_url(error))
}

/// The error of `reqwest` shows the address, and a token can be in it.
pub(super) fn without_url(error: Box<dyn Error + Send + Sync>) -> Box<dyn Error + Send + Sync> {
    match error.downcast::<reqwest::Error>() {
        Ok(error) => error.without_url().into(),
        Err(error) => error,
    }
}

/// The error of the system behind this one.
fn cause_of<'a>(error: &'a (dyn Error + 'static)) -> Option<&'a io::Error> {
    causes(error)
        .filter_map(|cause| cause.downcast_ref())
        .last()
}

/// A connection that broke.
fn of_io(library: Library, error: &io::Error) -> WebError {
    let text = match (library, error.raw_os_error()) {
        // `httpx` gives no text.
        (Library::Httpx, _) => String::new(),
        (_, Some(number)) => {
            let text = error.to_string();
            let text = text.split(" (os error").next().unwrap_or_default();
            format!("[Errno {number}] {text}")
        }
        (_, None) => error.to_string(),
    };
    WebError::new(library, ErrorKind::Read, text)
}
