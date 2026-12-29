//! Python can stop the Hermes event loop by keeping the interpreter lock in native code.
//!
//! The ordinary path through the Rust listener does not enter Python. When the lock is held, one blocking thread takes
//! a turn at the lock on behalf of all the waiting sockets and the signal handler. That turn is the one that the event
//! loop of Hermes gets: it lets them go on, also when a plugin that computes takes the lock back at once.

use std::{
    cell::Cell,
    future::{Future, poll_fn},
    io,
    pin::{Pin, pin},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    task::{Context, Poll, ready},
    time::Duration,
};

use ferrmes_plugins::Loader;
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    sync::Notify,
    time::{Instant, sleep},
};
use tokio_util::sync::CancellationToken;

static HAD_A_TURN: Notify = Notify::const_new();
static IS_WAITING_FOR_A_TURN: AtomicBool = AtomicBool::new(false);
static LOOP_LOADER: OnceLock<&'static Loader> = OnceLock::new();
static LOOP_BUSY: AtomicBool = AtomicBool::new(false);
static HAD_A_LOOP_TURN: Notify = Notify::const_new();
static IS_WAITING_FOR_A_LOOP_TURN: AtomicBool = AtomicBool::new(false);
static IMPORTED_HOOKS: Notify = Notify::const_new();
static IMPORTING_HOOKS: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// Whether the gate held back what this thread polls now.
    static HELD_A_WRITE: Cell<bool> = const { Cell::new(false) };
}

/// Registers the loader whose hook event loop shares Hermes's main event loop.
pub(super) fn register_loop(loader: &'static Loader) {
    LOOP_LOADER.set(loader).ok();
}

/// Updates whether the hook event loop is idle (`0`), running callbacks (`1`), or closed (`2`).
pub(super) fn set_loop_state(state: u8) {
    match state {
        0 => LOOP_BUSY.store(false, Ordering::Release),
        1 => LOOP_BUSY.store(true, Ordering::Release),
        _ => {
            LOOP_BUSY.store(false, Ordering::Release);
            IS_WAITING_FOR_A_LOOP_TURN.store(false, Ordering::Release);
            HAD_A_LOOP_TURN.notify_waiters();
        }
    }
}

/// Keeps the gate closed while the gateway imports hooks. Hermes discovers and imports them on its event loop, even when
/// their import code releases the lock.
pub(super) struct HookImport(());

impl HookImport {
    pub(super) fn begin() -> Self {
        IMPORTING_HOOKS.store(true, Ordering::Release);
        Self(())
    }
}

impl Drop for HookImport {
    fn drop(&mut self) {
        IMPORTING_HOOKS.store(false, Ordering::Release);
        IMPORTED_HOOKS.notify_waiters();
    }
}

fn is_importing() -> bool {
    IMPORTING_HOOKS.load(Ordering::Acquire)
}

fn is_loop_busy() -> bool {
    LOOP_BUSY.load(Ordering::Acquire)
}

fn is_open() -> bool {
    !is_importing() && !is_loop_busy() && !ferrmes_python_sys::gil_is_held()
}

pub(super) async fn wait() {
    while !is_open() {
        // Enable each notified future before the check that follows it, so no notification can be missed in between.
        let mut imported = pin!(IMPORTED_HOOKS.notified());
        imported.as_mut().enable();
        if is_importing() {
            imported.await;
            continue;
        }
        if is_loop_busy() {
            let mut had_a_turn = pin!(HAD_A_LOOP_TURN.notified());
            had_a_turn.as_mut().enable();
            if !is_loop_busy() {
                continue;
            }
            if !IS_WAITING_FOR_A_LOOP_TURN.swap(true, Ordering::AcqRel) {
                if let Some(&loader) = LOOP_LOADER.get() {
                    tokio::task::spawn_blocking(move || {
                        loader.take_loop_turn(|| {
                            IS_WAITING_FOR_A_LOOP_TURN.store(false, Ordering::Release);
                            HAD_A_LOOP_TURN.notify_waiters();
                        });
                    });
                } else {
                    IS_WAITING_FOR_A_LOOP_TURN.store(false, Ordering::Release);
                    HAD_A_LOOP_TURN.notify_waiters();
                }
            }
            had_a_turn.await;
            if !is_importing() {
                return;
            }
            continue;
        }
        let mut had_a_turn = pin!(HAD_A_TURN.notified());
        had_a_turn.as_mut().enable();
        if !IS_WAITING_FOR_A_TURN.swap(true, Ordering::AcqRel) {
            tokio::task::spawn_blocking(|| {
                // While the thread has the lock, so that no turn from before a block opens the gate during that block.
                ferrmes_python_sys::take_turn(|| {
                    IS_WAITING_FOR_A_TURN.store(false, Ordering::Release);
                    HAD_A_TURN.notify_waiters();
                });
            });
        }
        had_a_turn.await;
        if !is_importing() && !is_loop_busy() {
            return;
        }
    }
}

/// Like [`tokio::time::timeout`], but the time in which the gate holds back the bytes of `work` does not count. `None`
/// when the time is over.
///
/// A send of Hermes begins only when the event loop runs. A loop that stood still first lets a send go on, and then
/// looks at the clock.
pub(super) async fn timeout<T>(limit: Duration, work: impl Future<Output = T>) -> Option<T> {
    let mut work = pin!(work);
    let mut clock = pin!(sleep(limit));
    let mut gate = Gate::default();
    let mut held_since = None;
    poll_fn(|cx| {
        HELD_A_WRITE.set(false);
        if let Poll::Ready(output) = work.as_mut().poll(cx) {
            return Poll::Ready(Some(output));
        }
        if HELD_A_WRITE.get() {
            held_since.get_or_insert_with(Instant::now);
            return Poll::Pending;
        }
        if let Some(since) = held_since.take() {
            let deadline = clock.deadline() + since.elapsed();
            clock.as_mut().reset(deadline);
        }
        ready!(clock.as_mut().poll(cx));
        gate.poll(cx).map(|()| None)
    })
    .await
}

#[derive(Default)]
struct Gate(Option<Pin<Box<dyn Future<Output = ()> + Send>>>);

impl Gate {
    fn poll(&mut self, cx: &mut Context<'_>) -> Poll<()> {
        if self.0.is_none() && is_open() {
            return Poll::Ready(());
        }
        let wait = self.0.get_or_insert_with(|| Box::pin(wait()));
        ready!(wait.as_mut().poll(cx));
        self.0 = None;
        Poll::Ready(())
    }
}

pub(super) struct Stream<T> {
    io: T,
    read: Gate,
    write: Gate,
    hang_up: CancellationToken,
    had_a_request: Arc<AtomicBool>,
}

impl<T> Stream<T> {
    /// After `hang_up`, a client that did not finish its first request cannot say more. Hyper would wait for the rest of
    /// it, and the server of Hermes closes such a connection.
    pub(super) fn new(io: T, hang_up: CancellationToken) -> Self {
        Self {
            io,
            read: Gate::default(),
            write: Gate::default(),
            hang_up,
            had_a_request: Arc::default(),
        }
    }

    /// Who gets the first request of this connection sets it.
    pub(super) fn had_a_request(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.had_a_request)
    }

    fn poll_write_gate(&mut self, cx: &mut Context<'_>) -> Poll<()> {
        let gate = self.write.poll(cx);
        if gate.is_pending() {
            HELD_A_WRITE.set(true);
        }
        gate
    }
}

impl<T: AsyncRead + Unpin> AsyncRead for Stream<T> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        ready!(self.read.poll(cx));
        if self.hang_up.is_cancelled() && !self.had_a_request.load(Ordering::Relaxed) {
            return Poll::Ready(Ok(()));
        }
        Pin::new(&mut self.io).poll_read(cx, buf)
    }
}

impl<T: AsyncWrite + Unpin> AsyncWrite for Stream<T> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        ready!(self.poll_write_gate(cx));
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
        ready!(self.poll_write_gate(cx));
        Pin::new(&mut self.io).poll_write_vectored(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        ready!(self.poll_write_gate(cx));
        Pin::new(&mut self.io).poll_shutdown(cx)
    }
}
