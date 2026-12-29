//! The write deadline applies while uploading, then the read deadline
//! restarts on every successful socket read, including partial HTTP headers.
//! Bytes or the end of the connection that wait in the socket when the read
//! deadline is noticed still count, as in httpx: anyio does not cancel a read
//! that can already finish. A reset does not, because asyncio reports it later.

use std::{
    io,
    pin::Pin,
    sync::{Arc, Mutex, PoisonError},
    task::{Context, Poll},
};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    sync::{mpsc, oneshot, watch},
    time::{Instant, sleep_until},
};

use super::{ErrorKind, HttpError, Timeouts};

pub(super) trait Transport: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Transport for T {}
pub(super) type Stream = Box<dyn Transport>;

pub(super) struct Metered {
    io: Stream,
    progress: Progress,
}
#[derive(Clone)]
pub(super) struct Progress {
    current: watch::Sender<(Stage, Instant)>,
    first_line: Arc<Mutex<Vec<u8>>>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Writing,
    Reading,
}

/// Reaches the task that reads and writes a connection.
pub(super) struct Driver(mpsc::Sender<oneshot::Sender<()>>);

impl Driver {
    /// The second value runs the connection, in a task of its own.
    pub(super) fn new<T>(connection: impl Future<Output = T>) -> (Self, impl Future<Output = T>) {
        let (sender, mut questions) = mpsc::channel::<oneshot::Sender<()>>(1);
        let run = async move {
            tokio::pin!(connection);
            loop {
                tokio::select! {
                    // The connection goes first, so an answer means that it has read, if there was something to read.
                    biased;
                    result = &mut connection => return result,
                    Some(question) = questions.recv() => {
                        // The request can be gone by now, and then nobody needs the answer.
                        question.send(()).ok();
                    }
                }
            }
        };
        (Self(sender), run)
    }

    /// Returns when the connection has read what is there, or has ended.
    async fn catch_up(&self) {
        let (question, answer) = oneshot::channel();
        if self.0.send(question).await.is_ok() {
            tokio::select! {
                _ = answer => {}
                // A connection that ends during the send can leave the question in the channel, without an answer.
                () = self.0.closed() => {}
            }
        }
    }
}

impl Progress {
    pub(super) fn new(io: Stream) -> (Self, Metered) {
        let progress = Self {
            current: watch::Sender::new((Stage::Writing, Instant::now())),
            first_line: Arc::default(),
        };
        let stream = Metered {
            io,
            progress: progress.clone(),
        };
        (progress, stream)
    }
    fn advance(&self, stage: Stage) {
        self.current.send_replace((stage, Instant::now()));
    }
    pub(super) fn error(&self, error: &hyper::Error) -> HttpError {
        let bytes = self
            .first_line
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let line = bytes
            .split(|ch| matches!(ch, b'\r' | b'\n'))
            .next()
            .unwrap_or_default();
        HttpError::remote(error, line)
    }
    /// `driver` is for a connection that another task runs. Without it, `work` runs the connection itself.
    pub(super) async fn limit<T>(
        &self,
        limits: Timeouts,
        driver: Option<&Driver>,
        work: impl Future<Output = Result<T, HttpError>>,
    ) -> Result<T, HttpError> {
        self.first_line
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        self.advance(Stage::Writing);
        let mut changes = self.current.subscribe();
        tokio::pin!(work);
        loop {
            let (stage, at) = *changes.borrow_and_update();
            let (limit, kind) = match stage {
                Stage::Writing => (limits.write, ErrorKind::WriteTimeout),
                Stage::Reading => (limits.read, ErrorKind::ReadTimeout),
            };
            tokio::select! {
                biased;
                result=&mut work=>return result,
                _=changes.changed()=>continue,
                ()=sleep_until(at+limit)=>{},
            }
            // After a time in which no thread was free, the runtime can run this task before the one that reads. An upload does
            // not ask, because in httpx an answer that waits does not save it.
            if stage == Stage::Reading
                && let Some(driver) = driver
            {
                driver.catch_up().await;
            }
            if !changes.has_changed().unwrap_or(false) {
                return Err(HttpError::timeout(kind));
            }
        }
    }
}

impl AsyncRead for Metered {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let start = buf.filled().len();
        let result = Pin::new(&mut self.io).poll_read(cx, buf);
        if matches!(result, Poll::Ready(Ok(()))) && buf.filled().len() > start {
            let mut line = self
                .progress
                .first_line
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if !line.contains(&b'\n') {
                let bytes = &buf.filled()[start..];
                let length = bytes
                    .iter()
                    .position(|c| *c == b'\n')
                    .map_or(bytes.len(), |n| n + 1);
                let keep = length.min(8192usize.saturating_sub(line.len()));
                line.extend_from_slice(&bytes[..keep]);
            }
        }
        if matches!(result, Poll::Ready(Ok(()))) {
            self.progress.advance(Stage::Reading);
        }
        result
    }
}

impl AsyncWrite for Metered {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let result = Pin::new(&mut self.io).poll_write(cx, buf);
        if matches!(result,Poll::Ready(Ok(n)) if n>0) {
            self.progress.advance(Stage::Writing);
        }
        result
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let result = Pin::new(&mut self.io).poll_flush(cx);
        if matches!(result, Poll::Ready(Ok(())))
            && self.progress.current.borrow().0 == Stage::Writing
        {
            self.progress.advance(Stage::Reading);
        }
        result
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_shutdown(cx)
    }
}

impl Metered {
    pub(super) fn unmetered(self) -> Stream {
        self.io
    }
}
