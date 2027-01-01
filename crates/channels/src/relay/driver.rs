//! Redial policy and the sequential lifetime of socket generations.
//! Port of Hermes Agent v1.0.8 gateway/relay (MIT, see `hermes/relay_LICENSE`).

use super::{
    ADAPTER_LOG, SOCKET_LOG,
    context::Context,
    line::{End, Line, greet},
    socket::{self, Socket},
    transport::{Command, Progress, Status, disconnected},
};
use crate::{Admission, ConnectError};
use serde_json::Value;
use std::{
    sync::{Arc, atomic::AtomicU64},
    time::Duration,
};
use tokio::{
    sync::{mpsc, oneshot, watch},
    task::JoinSet,
    time::{Instant, sleep, sleep_until, timeout},
};
use tokio_util::sync::CancellationToken;
use yawc::Frame;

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

    /// The random time until the next dial, which the log has too unless the connector only sleeps.
    pub fn announced(&mut self) -> Duration {
        let delay = self.next(rand::random_range(0.0..=1.0));
        if self.dormant.is_none() {
            tracing::info!(target:SOCKET_LOG,"relay ws re-dialing in {:.1}s (attempt {})",
                delay.as_secs_f64(), self.attempt);
        }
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

/// A connection whose connector knows who we are.
pub(super) struct Opened {
    socket: Socket,
    authenticated: bool,
    first: Option<Frame>,
}

/// Why a dial gave no connection.
pub(super) enum Failure {
    Unreachable(ConnectError),
    /// The connector closed before it heard who we are.
    Closed {
        end: End,
        authenticated: bool,
    },
}

impl Opened {
    pub async fn dial(
        context: &Context,
        url: &str,
        writes: &AtomicU64,
        seen: bool,
    ) -> Result<Self, Failure> {
        let (mut socket, authenticated) = socket::dial(&context.settings, url, seen)
            .await
            .map_err(Failure::Unreachable)?;
        match greet(context, writes, &mut socket).await {
            Ok(first) => Ok(Self {
                socket,
                authenticated,
                first,
            }),
            Err(end) => Err(Failure::Closed { end, authenticated }),
        }
    }
}

/// Logs how a connection ended, and says what comes next.
pub(super) fn judge(
    context: &Context,
    url: &str,
    end: &End,
    (authenticated, seen, fresh): (bool, bool, bool),
) -> Result<Redial, ConnectError> {
    let next = redial(end, authenticated, seen, fresh);
    match next {
        Redial::Missing => {
            let error = context.settings.credentials_missing(url);
            tracing::warn!(target:SOCKET_LOG,"{error}");
            return Err(error);
        }
        Redial::Revoked => {
            tracing::warn!(target:SOCKET_LOG,"relay ws closed 4401 (unauthorized) again on a re-dial with a freshly minted token — treating as a revoked relay credential (opt-out); not reconnecting");
        }
        Redial::Immediate => {
            tracing::warn!(target:SOCKET_LOG,"relay ws closed 4401 (unauthorized) after a successful handshake — re-dialing once with a fresh upgrade token before treating it as a revoked credential (the token may simply have expired)");
        }
        Redial::Backoff if seen && end.code == Some(4401) => {
            tracing::warn!(target:SOCKET_LOG,"relay ws closed 4401 with reason 'expired' — upgrade token expired, not revoked; reconnecting normally");
        }
        Redial::Backoff if end.is_clean() => {}
        Redial::Backoff => {
            tracing::warn!(target:SOCKET_LOG,"relay ws read loop ended: {end}");
        }
    }
    Ok(next)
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
    /// Hermes looks once in a second, from here on, whether the access was withdrawn.
    pub watched_since: Instant,
    pub withdrawn: Option<Instant>,
    /// The messages that the gateway saves now, with what the connector calls each one.
    pub admissions: JoinSet<(Value, Admission)>,
}

impl Driver {
    pub async fn run(mut self, mut opened: Opened) {
        let mut fresh = false;
        loop {
            self.state.send_modify(|state| {
                state.generation += 1;
                state.status = Status::Up;
                state.descriptors.clear();
            });
            let Opened {
                mut socket,
                authenticated,
                first,
            } = opened;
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
                ()=noticed(self.withdrawn)=>{
                    self.disable();
                    break;
                }
                end=line.serve(&mut self,&mut socket,first)=>end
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
            let facts = (authenticated, self.hello.is_none(), fresh);
            let next = match judge(&self.context, &self.url, &end, facts) {
                Ok(next) => next,
                Err(error) => {
                    self.answer(Err(error));
                    break;
                }
            };
            if next == Redial::Revoked {
                self.withdraw();
                self.parked().await;
                break;
            }
            fresh = next == Redial::Immediate;
            let Some(next) = self.reconnect(&mut fresh).await else {
                break;
            };
            opened = next;
        }
        self.state.send_modify(|state| {
            if !state.closed() {
                state.status = Status::Closed;
            }
        });
    }

    fn answer(&mut self, result: Result<(), ConnectError>) {
        if let Some(sender) = self.hello.take() {
            let _delivered = sender.send(result);
        }
    }

    /// The access is gone. The gateway hears of it when Hermes looks the next time.
    fn withdraw(&mut self) {
        let second = Duration::from_secs(1).as_nanos();
        let passed = self.watched_since.elapsed().as_nanos() % second;
        let rest = Duration::from_nanos(u64::try_from(second - passed).unwrap_or_default());
        self.withdrawn.get_or_insert_with(|| Instant::now() + rest);
    }

    fn disable(&self) {
        tracing::warn!(target:ADAPTER_LOG,"relay credential revoked (opt-out) — marking the relay adapter disabled");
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

    /// Dials no more, and waits for the moment in which the gateway hears of it.
    async fn parked(&mut self) {
        let withdrawn = self.withdrawn;
        if self.offline(noticed(withdrawn)).await.is_some() {
            self.disable();
        }
    }

    /// Waits without a connection, and refuses what is to go out. None: the gateway closes.
    async fn offline<T>(&mut self, work: impl Future<Output = T>) -> Option<T> {
        tokio::pin!(work);
        loop {
            tokio::select! {
                ()=self.cancel.cancelled()=>return None,
                _=self.shutdown.changed()=>return None,
                command=self.commands.recv()=>{
                    match command?{
                        Command::Request{reply,..}=>{let _delivered=reply.send(disconnected());}
                        Command::Interrupt{reply,..}|Command::Idle{reply,..}=>{let _delivered=reply.send(false);}
                    }
                }
                result=&mut work=>return Some(result)
            }
        }
    }

    /// `fresh`: the next accepted dial proves whether the access was withdrawn.
    async fn reconnect(&mut self, fresh: &mut bool) -> Option<Opened> {
        let mut immediate = *fresh;
        loop {
            let now = std::mem::take(&mut immediate);
            let delay = if now {
                Duration::ZERO
            } else {
                self.backoff.announced()
            };
            let held = self.hold.clone();
            let seen = self.hello.is_none();
            let (context, writes) = (Arc::clone(&self.context), Arc::clone(&self.writes));
            let url = self.url.clone();
            let withdrawn = self.withdrawn;
            let opening = Box::pin(async move {
                let dialed = async {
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
                    Opened::dial(&context, &url, &writes, seen).await
                };
                tokio::select! {
                    ()=noticed(withdrawn)=>None,
                    result=dialed=>Some(result)
                }
            });
            let Some(result) = self.offline(opening).await? else {
                self.disable();
                return None;
            };
            let error = match result {
                Ok(opened) => {
                    if now {
                        tracing::info!(target:SOCKET_LOG,"relay ws re-dialed with a fresh upgrade token after 4401");
                    } else {
                        tracing::info!(target:SOCKET_LOG,"relay ws reconnected");
                    }
                    return Some(opened);
                }
                Err(Failure::Unreachable(error @ ConnectError::Fatal { .. })) => {
                    self.answer(Err(error));
                    return None;
                }
                Err(Failure::Unreachable(error)) => error.to_string(),
                Err(Failure::Closed { end, authenticated }) => {
                    self.backoff.down(end.code);
                    let facts = (authenticated, seen, std::mem::take(fresh));
                    match judge(&self.context, &self.url, &end, facts) {
                        Err(error) => {
                            self.answer(Err(error));
                            return None;
                        }
                        Ok(Redial::Immediate) => {
                            tracing::warn!(target:SOCKET_LOG,"relay ws fresh-token re-dial rejected with 4401 — treating as a revoked relay credential (opt-out); not reconnecting");
                            self.withdraw();
                            self.parked().await;
                            return None;
                        }
                        // As with Hermes, this dialer goes on until the gateway closes it.
                        Ok(Redial::Revoked) => self.withdraw(),
                        Ok(Redial::Backoff | Redial::Missing) => {}
                    }
                    end.to_string()
                }
            };
            if now {
                tracing::warn!(target:SOCKET_LOG,"relay ws fresh-token re-dial failed: {error}");
            } else {
                tracing::warn!(target:SOCKET_LOG,"relay ws reconnect failed: {error}");
            }
        }
    }
}

/// The moment in which the gateway hears that the access was withdrawn.
async fn noticed(withdrawn: Option<Instant>) {
    match withdrawn {
        Some(moment) => sleep_until(moment).await,
        None => std::future::pending().await,
    }
}
