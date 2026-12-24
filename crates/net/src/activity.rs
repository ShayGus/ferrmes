//! What happens on a connection right now, to know which time limit counts and what went wrong.

use std::{
    io,
    pin::Pin,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    task::{Context, Poll, ready},
    time::Duration,
};

use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    sync::Notify,
    time::{Instant, sleep_until},
};

use super::error::{ErrorKind, Library, WebError};

/// So much of an answer is kept, for the text of an error.
const KEPT: usize = 200;

#[derive(Debug)]
pub(super) struct Activity {
    state: Mutex<State>,
    changed: Notify,
}

#[derive(Debug)]
struct State {
    /// The other side does not take more bytes since this time.
    blocked: Option<Instant>,
    /// All of the request is given to the connection.
    is_sent: bool,
    /// The last time that bytes went out or came in.
    moved: Instant,
    /// The begin of the answer.
    begin: Vec<u8>,
}

impl Activity {
    pub(super) fn new() -> Arc<Self> {
        let state = State {
            blocked: None,
            is_sent: false,
            moved: Instant::now(),
            begin: Vec::new(),
        };
        Arc::new(Self {
            state: Mutex::new(state),
            changed: Notify::new(),
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A new request starts on this connection.
    pub(super) fn begin(&self) {
        let mut state = self.state();
        state.is_sent = false;
        state.moved = Instant::now();
        state.begin.clear();
    }

    /// The connection has the last byte of the body.
    pub(super) fn is_sent(&self) {
        let mut state = self.state();
        state.is_sent = true;
        state.moved = Instant::now();
        drop(state);
        self.changed.notify_one();
    }

    /// Ends when the other side takes no bytes for longer than `write`, or gives none for longer than `read`.
    pub(super) async fn stops(&self, read: Option<Duration>, write: Option<Duration>) -> ErrorKind {
        loop {
            let next = {
                let state = self.state();
                match state.blocked {
                    Some(since) => write.map(|limit| (since + limit, ErrorKind::WriteTimeout)),
                    None if state.is_sent => {
                        read.map(|limit| (state.moved + limit, ErrorKind::ReadTimeout))
                    }
                    None => None,
                }
            };
            let Some((at, kind)) = next else {
                self.changed.notified().await;
                continue;
            };
            if at <= Instant::now() {
                return kind;
            }
            tokio::select! {
                () = sleep_until(at) => {}
                () = self.changed.notified() => {}
            }
        }
    }

    fn wrote<T>(&self, result: &Poll<io::Result<T>>) {
        let mut state = self.state();
        let was_blocked = state.blocked.is_some();
        if result.is_pending() {
            state.blocked.get_or_insert_with(Instant::now);
        } else {
            state.blocked = None;
            state.moved = Instant::now();
        }
        let is_new = was_blocked != state.blocked.is_some();
        drop(state);
        if is_new {
            self.changed.notify_one();
        }
    }

    fn read(&self, bytes: &[u8]) {
        let mut state = self.state();
        state.moved = Instant::now();
        let room = KEPT.saturating_sub(state.begin.len());
        state.begin.extend(bytes.iter().take(room));
    }

    /// The first line of the answer.
    fn first_line(&self) -> Vec<u8> {
        let state = self.state();
        let line = state
            .begin
            .split(|byte| *byte == b'\n')
            .next()
            .unwrap_or_default();
        line.trim_ascii_end().to_vec()
    }
}

/// A connection that tells its [`Activity`].
#[derive(Debug)]
pub(super) struct Watched<T> {
    inner: T,
    activity: Arc<Activity>,
}

impl<T> Watched<T> {
    pub(super) fn new(inner: T, activity: Arc<Activity>) -> Self {
        Self { inner, activity }
    }
}

impl<T: AsyncRead + Unpin> AsyncRead for Watched<T> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        to: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let before = to.filled().len();
        ready!(Pin::new(&mut self.inner).poll_read(context, to))?;
        self.activity.read(&to.filled()[before..]);
        Poll::Ready(Ok(()))
    }
}

impl<T: AsyncWrite + Unpin> AsyncWrite for Watched<T> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let result = Pin::new(&mut self.inner).poll_write(context, bytes);
        self.activity.wrote(&result);
        result
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        let result = Pin::new(&mut self.inner).poll_flush(context);
        // To flush nothing is no sign of life.
        if result.is_pending() || self.activity.state().blocked.is_some() {
            self.activity.wrote(&result);
        }
        result
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(context)
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        parts: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        let result = Pin::new(&mut self.inner).poll_write_vectored(context, parts);
        self.activity.wrote(&result);
        result
    }

    fn is_write_vectored(&self) -> bool {
        self.inner.is_write_vectored()
    }
}

/// An error of `hyper` before there is an answer.
pub(super) fn of_hyper(
    library: Library,
    error: &hyper::Error,
    activity: Option<&Activity>,
) -> WebError {
    use std::error::Error as _;

    if let Some(own) = find::<WebError>(error) {
        // The body of the request came with an error.
        return WebError::new(library, own.kind(), own.to_string());
    }
    if error.is_parse() {
        let line = activity.map_or_else(Vec::new, Activity::first_line);
        let shown = line.escape_ascii();
        let text = match library {
            Library::Httpx => format!("illegal status line: bytearray(b'{shown}')"),
            Library::Aiohttp => {
                format!(
                    "400, message=\"Bad status line:\\n  Expected HTTP/, RTSP/ or ICE/:\\n\\n  b'{shown}'\\n    ^\""
                )
            }
            Library::Websockets => "did not receive a valid HTTP response".to_owned(),
        };
        return WebError::new(library, ErrorKind::Protocol, text);
    }
    if let Some(broken) = find::<io::Error>(error).filter(|_| error.source().is_some()) {
        return of_io(library, broken);
    }
    let text = match library {
        Library::Httpx => "Server disconnected without sending a response.",
        Library::Aiohttp => "Server disconnected",
        Library::Websockets => "did not receive a valid HTTP response",
    };
    WebError::new(library, ErrorKind::Disconnected, text)
}

/// A connection that broke.
pub(super) fn of_io(library: Library, error: &io::Error) -> WebError {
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

/// The first cause of this type.
fn find<T: std::error::Error + 'static>(error: &hyper::Error) -> Option<&T> {
    let mut cause = std::error::Error::source(error);
    while let Some(error) = cause {
        if let Some(found) = error.downcast_ref() {
            return Some(found);
        }
        cause = error.source();
    }
    None
}
