//! Python can stop the Hermes event loop by keeping the interpreter lock in native code.
//!
//! The ordinary path through the Rust listener does not enter Python. When the lock is held, one blocking thread takes
//! a turn at the lock on behalf of all the waiting sockets and the signal handler.

use std::{
    future::{Future, poll_fn},
    io,
    pin::Pin,
    sync::atomic::{AtomicBool, Ordering},
    task::{Context, Poll, ready},
};

use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    sync::{Notify, futures::Notified},
};

static RELEASED: Notify = Notify::const_new();
static WAITING: AtomicBool = AtomicBool::new(false);
static IMPORTING_HOOKS: AtomicBool = AtomicBool::new(false);

pub(super) fn with_hook_import<T>(import: impl FnOnce() -> T) -> T {
    struct Importing;
    impl Drop for Importing {
        fn drop(&mut self) {
            IMPORTING_HOOKS.store(false, Ordering::Release);
            RELEASED.notify_waiters();
        }
    }

    // Hermes discovers and imports hooks on its event loop, even when their import code releases the lock.
    IMPORTING_HOOKS.store(true, Ordering::Release);
    let _importing = Importing;
    import()
}

pub(super) async fn wait() {
    let mut gate = Gate::default();
    poll_fn(|cx| gate.poll(cx)).await;
}

#[derive(Default)]
struct Gate(Option<Pin<Box<Notified<'static>>>>);

impl Gate {
    fn poll(&mut self, cx: &mut Context<'_>) -> Poll<()> {
        loop {
            if let Some(wait) = &mut self.0 {
                ready!(wait.as_mut().poll(cx));
                self.0 = None;
            }
            let importing = IMPORTING_HOOKS.load(Ordering::Acquire);
            let held = ferrmes_python_sys::gil_is_held();
            if !importing && !held {
                return Poll::Ready(());
            }
            let mut wait = Box::pin(RELEASED.notified());
            // Subscribe before checking again: the import or interpreter lock can be released at any point.
            wait.as_mut().enable();
            if !IMPORTING_HOOKS.load(Ordering::Acquire) {
                if !ferrmes_python_sys::gil_is_held() {
                    return Poll::Ready(());
                }
                if !WAITING.swap(true, Ordering::AcqRel) {
                    tokio::task::spawn_blocking(|| {
                        ferrmes_python_sys::wait_for_gil();
                        WAITING.store(false, Ordering::Release);
                        RELEASED.notify_waiters();
                    });
                }
            }
            self.0 = Some(wait);
        }
    }
}

pub(super) struct Stream<T> {
    io: T,
    read: Gate,
    write: Gate,
}

impl<T> Stream<T> {
    pub(super) fn new(io: T) -> Self {
        Self {
            io,
            read: Gate::default(),
            write: Gate::default(),
        }
    }
}

impl<T: AsyncRead + Unpin> AsyncRead for Stream<T> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        ready!(self.read.poll(cx));
        Pin::new(&mut self.io).poll_read(cx, buf)
    }
}

impl<T: AsyncWrite + Unpin> AsyncWrite for Stream<T> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        ready!(self.write.poll(cx));
        Pin::new(&mut self.io).poll_write(cx, buf)
    }

    fn is_write_vectored(&self) -> bool {
        self.io.is_write_vectored()
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        ready!(self.write.poll(cx));
        Pin::new(&mut self.io).poll_write_vectored(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        ready!(self.write.poll(cx));
        Pin::new(&mut self.io).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        ready!(self.write.poll(cx));
        Pin::new(&mut self.io).poll_shutdown(cx)
    }
}
