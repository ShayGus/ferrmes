//! Redial policy and the sequential lifetime of socket generations.
//! Port of Hermes Agent v1.0.8 gateway/relay (MIT, see `hermes/relay_LICENSE`).

use super::{
    SOCKET_LOG,
    context::Context,
    line::{End, Line},
    socket::{self, Socket},
    transport::{Command, Progress, Status, disconnected},
};
use crate::ConnectError;
use std::{
    sync::{Arc, atomic::AtomicU64},
    time::Duration,
};
use tokio::{
    sync::{mpsc, oneshot, watch},
    time::{Instant, sleep, timeout},
};
use tokio_util::sync::CancellationToken;

#[derive(Default)]
pub(super) struct Backoff {
    attempt: u32,
    connected: Option<Instant>,
    dormant: Option<Duration>,
}

impl Backoff {
    pub fn up(&mut self) {
        self.connected.get_or_insert_with(Instant::now);
        self.dormant = None;
    }

    pub fn down(&mut self, close_code: Option<u16>) {
        if self
            .connected
            .take()
            .is_some_and(|start| start.elapsed() >= Duration::from_secs(60))
        {
            self.attempt = 0;
        }
        if close_code == Some(1013) {
            self.attempt = self.attempt.saturating_add(1);
        }
    }

    pub fn window(&self) -> u64 {
        (5u64 << self.attempt.min(30)).min(60)
    }

    pub fn next(&mut self, fraction: f64) -> Duration {
        if let Some(delay) = self.dormant {
            self.dormant = Some((delay * 2).min(Duration::from_secs(60)));
            return delay;
        }
        let delay = Duration::from_secs(self.window()).mul_f64(fraction);
        self.attempt = self.attempt.saturating_add(1);
        delay
    }
}

#[derive(PartialEq, Eq, Debug)]
pub(super) enum Redial {
    Backoff,
    Immediate,
    Missing,
    Revoked,
}

pub(super) fn redial(end: &End, authenticated: bool, seen: bool, fresh: bool) -> Redial {
    if end.code != Some(4401) {
        return Redial::Backoff;
    }
    if !seen && !authenticated {
        return Redial::Missing;
    }
    if !seen || end.reason == "expired" {
        return Redial::Backoff;
    }
    if fresh {
        Redial::Revoked
    } else {
        Redial::Immediate
    }
}

pub(super) struct Driver {
    pub running: std::sync::Weak<std::sync::Mutex<Option<super::transport::Running>>>,
    pub context: Arc<Context>,
    pub url: String,
    pub commands: mpsc::Receiver<Command>,
    pub state: watch::Sender<Progress>,
    pub hello: Option<oneshot::Sender<Result<(), ConnectError>>>,
    pub hold: watch::Sender<bool>,
    pub shutdown: watch::Receiver<Option<Duration>>,
    pub cancel: CancellationToken,
    pub writes: Arc<AtomicU64>,
    pub backoff: Backoff,
}

impl Driver {
    pub async fn run(mut self, mut socket: Socket, mut authenticated: bool) {
        let mut fresh = false;
        loop {
            self.state.send_modify(|state| {
                state.generation += 1;
                state.status = Status::Up;
                state.descriptors.clear();
            });
            let mut line = Line::default();
            let mut stopping = self.shutdown.clone();
            let cancel = self.cancel.clone();
            let end = tokio::select! {
                biased;
                ()=cancel.cancelled()=>break,
                _=stopping.changed()=>{
                    self.state.send_modify(|state|state.status=Status::Closed);
                    let grace=(*stopping.borrow()).unwrap_or_default();
                    line.drain(&mut self,&mut socket,grace).await;
                    socket::close(&mut socket).await;
                    break;
                }
                end=line.serve(&mut self,&mut socket)=>end
            };
            self.state.send_modify(|state| {
                state.status = Status::Down;
                if end.dormant {
                    state.waking = true;
                } else if state.waking && self.backoff.dormant.is_none() {
                    state.waking = false;
                }
            });
            line.lost();
            self.backoff.down(end.code);
            if end.dormant {
                self.backoff.dormant = Some(Duration::from_secs(1));
                socket::close(&mut socket).await;
            }
            drop(socket);
            let next = redial(&end, authenticated, self.hello.is_none(), fresh);
            match next {
                Redial::Missing => {
                    let error = self.context.settings.credentials_missing(&self.url);
                    tracing::warn!(target:SOCKET_LOG,"{error}");
                    if let Some(sender) = self.hello.take() {
                        let _delivered = sender.send(Err(error));
                    }
                    break;
                }
                Redial::Revoked => {
                    tracing::warn!(target:SOCKET_LOG,"relay ws closed 4401 (unauthorized) again on a re-dial with a freshly minted token — treating as a revoked relay credential (opt-out); not reconnecting");
                    self.revoked();
                    break;
                }
                Redial::Immediate => {
                    tracing::warn!(target:SOCKET_LOG,"relay ws closed 4401 (unauthorized) after a successful handshake — re-dialing once with a fresh upgrade token before treating it as a revoked credential (the token may simply have expired)");
                }
                Redial::Backoff if self.hello.is_none() && end.code == Some(4401) => {
                    tracing::warn!(target:SOCKET_LOG,"relay ws closed 4401 with reason 'expired' — upgrade token expired, not revoked; reconnecting normally");
                }
                Redial::Backoff => {
                    if let Some(code) = end.code.filter(|code| !matches!(code, 1000 | 1001 | 1005))
                    {
                        let close = super::diagnostics::close_frame(code, &end.reason);
                        tracing::warn!(target:SOCKET_LOG,"relay ws read loop ended: received {close}; then sent {close}");
                    }
                }
            }
            fresh = next == Redial::Immediate;
            let Some(opened) = self.reconnect(fresh).await else {
                break;
            };
            (socket, authenticated) = opened;
        }
        self.state.send_modify(|state| {
            if !state.closed() {
                state.status = Status::Closed;
            }
        });
    }

    fn revoked(&self) {
        self.state
            .send_modify(|state| state.status = Status::Revoked);
        self.context
            .gateway
            .notify_fatal_error(ConnectError::Fatal {
                code: "relay_disabled",
                text: "Relay disabled (opted out — recreate the instance to re-enable)".into(),
                is_retryable: false,
            });
    }

    async fn reconnect(&mut self, mut immediate: bool) -> Option<(Socket, bool)> {
        loop {
            let now = std::mem::take(&mut immediate);
            let delay = if now {
                Duration::ZERO
            } else {
                let delay = self.backoff.next(rand::random_range(0.0..=1.0));
                if self.backoff.dormant.is_none() {
                    tracing::info!(target:SOCKET_LOG,"relay ws re-dialing in {:.1}s (attempt {})",
                        delay.as_secs_f64(), self.backoff.attempt);
                }
                delay
            };
            let held = self.hold.clone();
            let seen = self.hello.is_none();
            let opening = async {
                if !now {
                    sleep(delay).await;
                    if *held.borrow() {
                        let mut released = held.subscribe();
                        if timeout(Duration::from_secs(60), released.wait_for(|held| !*held))
                            .await
                            .is_err()
                        {
                            tracing::info!(target:SOCKET_LOG,"relay: brokered suspend did not land, reconnecting");
                        }
                        held.send_replace(false);
                    }
                }
                socket::dial(&self.context.settings, &self.url, seen).await
            };
            tokio::pin!(opening);
            let result = loop {
                tokio::select! {
                    ()=self.cancel.cancelled()=>return None,
                    _=self.shutdown.changed()=>return None,
                    command=self.commands.recv()=>{
                        match command?{
                            Command::Request{reply,..}=>{let _delivered=reply.send(disconnected());}
                            Command::Interrupt{reply,..}|Command::Idle{reply,..}=>{let _delivered=reply.send(false);}
                        }
                    }
                    result=&mut opening=>break result
                }
            };
            match result {
                Ok(socket) => {
                    if now {
                        tracing::info!(target:SOCKET_LOG,"relay ws re-dialed with a fresh upgrade token after 4401");
                    } else {
                        tracing::info!(target:SOCKET_LOG,"relay ws reconnected");
                    }
                    return Some(socket);
                }
                Err(error @ ConnectError::Fatal { .. }) => {
                    if let Some(sender) = self.hello.take() {
                        let _delivered = sender.send(Err(error));
                    }
                    return None;
                }
                Err(error) if now => {
                    tracing::warn!(target:SOCKET_LOG,"relay ws fresh-token re-dial failed: {error}");
                }
                Err(error) => {
                    tracing::warn!(target:SOCKET_LOG,"relay ws reconnect failed: {error}");
                }
            }
        }
    }
}
