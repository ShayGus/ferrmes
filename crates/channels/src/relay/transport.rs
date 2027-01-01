//! One task owns all socket generations. A sender may wait for its platform
//! across a restart, but no frame is ever retried after a write.

use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use super::{
    LOG, RelayDescriptor,
    context::Context,
    driver::{Backoff, Driver, Failure, Opened, judge},
    settings::truth,
    socket,
};
use crate::ConnectError;
use serde_json::{Value, json};
use tokio::{
    sync::{mpsc, oneshot, watch},
    task::{JoinHandle, JoinSet},
    time::{Instant, timeout},
};
use tokio_util::sync::CancellationToken;

pub(super) const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Status {
    #[default]
    Down,
    Up,
    Closed,
    Revoked,
}

#[derive(Default)]
pub(super) struct Progress {
    pub generation: u64,
    pub status: Status,
    pub waking: bool,
    pub primary: Option<RelayDescriptor>,
    pub descriptors: HashMap<String, RelayDescriptor>,
    pub served: HashSet<String>,
}

impl Progress {
    pub fn closed(&self) -> bool {
        matches!(self.status, Status::Closed | Status::Revoked)
    }
    pub fn ready(&self, platform: &str) -> bool {
        self.status == Status::Up && self.descriptors.contains_key(platform)
    }
}

pub(super) enum Command {
    Request {
        generation: u64,
        action: Value,
        platform: Option<String>,
        reply: oneshot::Sender<Value>,
    },
    Idle {
        generation: u64,
        dormant: bool,
        reply: oneshot::Sender<bool>,
    },
    Interrupt {
        generation: u64,
        frame: Value,
        reply: oneshot::Sender<bool>,
    },
}

#[derive(Clone)]
pub(super) struct Wire {
    pub progress: watch::Receiver<Progress>,
    commands: mpsc::Sender<Command>,
    hold: watch::Sender<bool>,
    writes: Arc<AtomicU64>,
    shutdown: watch::Sender<Option<Duration>>,
}

pub(super) struct Running {
    pub wire: Wire,
    pub cancel: CancellationToken,
    task: JoinHandle<()>,
}

// The adapter can lose its disconnect budget during the idle handshake.
// The socket still owns its bounded drain, including any late acknowledgements.
struct GoingIdle<'a> {
    wire: &'a Wire,
    context: &'a Context,
    started: Instant,
}

impl Drop for GoingIdle<'_> {
    fn drop(&mut self) {
        let grace = self
            .context
            .settings
            .disconnect_grace(self.started.elapsed());
        self.wire.shutdown.send_replace(Some(grace));
    }
}

impl Running {
    pub async fn start(
        context: Arc<Context>,
        running: std::sync::Weak<std::sync::Mutex<Option<Running>>>,
    ) -> Result<(Self, oneshot::Receiver<Result<(), ConnectError>>), ConnectError> {
        let url = context.settings.url().ok_or_else(|| {
            ConnectError::Connection("RelayAdapter has no transport configured".into())
        })?;
        let url = socket::dial_url(&url);
        let writes = Arc::new(AtomicU64::new(0));
        let opened = match Opened::dial(&context, &url, &writes, false).await {
            Ok(opened) => opened,
            Err(Failure::Unreachable(error)) => return Err(error),
            Err(Failure::Closed { end, authenticated }) => {
                judge(&context, &url, &end, (authenticated, false, false))?;
                // Hermes plans the next dial, and then the gateway closes this connection.
                let mut backoff = Backoff::default();
                backoff.down(end.code);
                let _planned = backoff.announced();
                return Err(ConnectError::Connection(end.to_string()));
            }
        };
        let (tx, commands) = mpsc::channel(128);
        let (state, progress) = watch::channel(Progress::default());
        let hold = watch::Sender::new(false);
        let shutdown = watch::Sender::new(None);
        let (hello, handshake) = oneshot::channel();
        let cancel = CancellationToken::new();
        let driver = Driver {
            running,
            context,
            url,
            commands,
            state,
            hello: Some(hello),
            hold: hold.clone(),
            shutdown: shutdown.subscribe(),
            cancel: cancel.clone(),
            writes: Arc::clone(&writes),
            backoff: Backoff::default(),
            watched_since: Instant::now(),
            withdrawn: None,
            admissions: JoinSet::new(),
        };
        let task = tokio::spawn(driver.run(opened));
        let wire = Wire {
            progress,
            commands: tx,
            hold,
            writes,
            shutdown,
        };
        Ok((Self { wire, cancel, task }, handshake))
    }

    pub async fn shutdown(mut self, context: &Context) {
        let idle = GoingIdle {
            wire: &self.wire,
            context,
            started: Instant::now(),
        };
        self.wire.idle(false, Duration::from_secs(2)).await;
        drop(idle);
        let grace = (*self.wire.shutdown.borrow()).unwrap_or_default();
        match timeout(grace + Duration::from_secs(2), &mut self.task).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::warn!(target:LOG,"relay worker stopped: {error}"),
            Err(_) => {
                self.task.abort();
                drop((&mut self.task).await);
            }
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if self.wire.shutdown.borrow().is_none() {
            self.cancel.cancel();
        }
    }
}

pub(super) fn disconnected() -> Value {
    json!({"success":false,"error":"relay transport not connected"})
}

pub(super) fn closed() -> Value {
    json!({"success":false,"error":"relay transport closed"})
}

pub(super) fn delivery(action: &Value) -> bool {
    matches!(
        action["op"].as_str(),
        Some("send" | "send_media" | "edit" | "follow_up" | "prompt")
    ) || (action["op"] == "draft" && truth(&action["final"]))
}

impl Wire {
    pub fn write_attempts(&self) -> u64 {
        self.writes.load(Ordering::Relaxed)
    }

    pub fn hold(&self, held: bool) -> bool {
        if !self.progress.borrow().closed() {
            self.hold.send_replace(held);
            return true;
        }
        false
    }

    fn generation(&self) -> Option<u64> {
        let state = self.progress.borrow();
        (state.status == Status::Up).then_some(state.generation)
    }

    async fn ready(&self, context: &Context, action: &Value, platform: Option<&str>) -> bool {
        let platform = platform
            .filter(|p| context.bot(p).is_some())
            .unwrap_or(&context.identities[0].platform);
        let waking = {
            let current = self.progress.borrow();
            if !current.waking
                && (!delivery(action)
                    || !current.served.contains(platform)
                    || current.ready(platform))
            {
                return true;
            }
            current.waking
        };
        let mut updates = self.progress.clone();
        let changed = updates
            .wait_for(|state| state.closed() || state.ready(platform) || (waking && !state.waking));
        matches!(timeout(Duration::from_secs(5),changed).await,Ok(Ok(state)) if state.ready(platform))
    }

    pub async fn request(
        &self,
        context: &Context,
        action: Value,
        platform: Option<String>,
    ) -> Value {
        let ready = self.ready(context, &action, platform.as_deref()).await;
        if self.progress.borrow().status == Status::Closed {
            return closed();
        }
        let Some(generation) = self.generation().filter(|_| ready) else {
            return disconnected();
        };
        let (reply, answer) = oneshot::channel();
        let command = Command::Request {
            generation,
            action,
            platform,
            reply,
        };
        if self.commands.send(command).await.is_err() {
            return closed();
        }
        answer.await.unwrap_or_else(|_| closed())
    }

    pub async fn idle(&self, dormant: bool, budget: Duration) -> bool {
        let Some(generation) = self.generation() else {
            return false;
        };
        let (reply, answer) = oneshot::channel();
        let command = Command::Idle {
            generation,
            dormant,
            reply,
        };
        timeout(budget, async {
            self.commands.send(command).await.is_ok() && answer.await.unwrap_or(false)
        })
        .await
        .unwrap_or(false)
    }

    pub async fn interrupt(&self, key: &str, reason: Option<&str>) -> bool {
        let Some(generation) = self.generation() else {
            return false;
        };
        let frame = json!({"type":"interrupt","session_key":key,"reason":reason});
        let (reply, answer) = oneshot::channel();
        self.commands
            .send(Command::Interrupt {
                generation,
                frame,
                reply,
            })
            .await
            .is_ok()
            && answer.await.unwrap_or(false)
    }
}
