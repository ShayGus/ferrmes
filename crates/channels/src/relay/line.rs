//! A line correlates request ids and parses newline-delimited JSON independently
//! of WebSocket message boundaries. Only this generation can settle its sends.

use super::{
    RelayDescriptor, SOCKET_LOG,
    context::{Arrival, Context},
    diagnostics::close_frame,
    discord,
    driver::Driver,
    event::Incoming,
    settings::text,
    socket::{self, Socket},
    transport::{Command, REQUEST_TIMEOUT, disconnected},
};
use crate::{
    Admission,
    python::{strip, truth},
};
use futures_util::{FutureExt as _, SinkExt as _};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, VecDeque},
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
use tokio::{
    sync::oneshot,
    time::{Instant, sleep_until, timeout},
};
use uuid::Uuid;
use yawc::{Frame, OpCode};

struct Pending {
    ambiguous_on_loss: bool,
    deadline: Instant,
    reply: oneshot::Sender<Value>,
}

#[derive(Default)]
pub(super) struct Line {
    buffer: String,
    acknowledgements: tokio::task::JoinSet<()>,
    pending: HashMap<String, Pending>,
    idle: Option<(bool, oneshot::Sender<bool>)>,
    pulse: Pulse,
    /// What came while a message waited for its files.
    waiting: VecDeque<Result<Frame, End>>,
}

impl Drop for Line {
    fn drop(&mut self) {
        // A forced task abort can interrupt even the reader's final drain.
        // Only fully written requests are in pending.
        for (_, pending) in self.pending.drain() {
            let _delivered = pending.reply.send(json!({
                "success":false,"error":"relay send failed: relay transport closed","ambiguous":true
            }));
        }
    }
}

/// The library of Hermes reads no more than this ahead (`max_queue`).
const FRAMES_AHEAD: usize = 16;
const BETWEEN_PINGS: Duration = Duration::from_secs(30);
const ANSWER_TO_A_PING: Duration = Duration::from_secs(60);
/// The time that a connector without an answer gets to close (`close_timeout`).
const TIME_TO_CLOSE: Duration = Duration::from_secs(10);
const SILENT: (u16, &str) = (1011, "keepalive ping timeout");

/// The pings of the agent, which go out also while a message waits for its files (`keepalive` in websockets 15.0.1).
struct Pulse {
    next: Instant,
    sent: Option<(Vec<u8>, Instant)>,
}

impl Default for Pulse {
    fn default() -> Self {
        Self {
            next: Instant::now() + BETWEEN_PINGS,
            sent: None,
        }
    }
}

impl Pulse {
    /// The next frame of the connector.
    async fn frame(&mut self, socket: &mut Socket) -> Result<Frame, End> {
        loop {
            tokio::select! {
                frame = socket.next_frame() => {
                    let frame = frame.map_err(|_| End::default())?;
                    let is_answer = |sent: &mut (Vec<u8>, Instant)| {
                        frame.opcode() == OpCode::Pong && sent.0 == frame.payload().as_ref()
                    };
                    if let Some((_, at)) = self.sent.take_if(is_answer) {
                        self.next = at + BETWEEN_PINGS;
                    }
                    return Ok(frame);
                }
                () = sleep_until(self.next) => {
                    if self.sent.is_some() {
                        return Err(End { is_silent: true, ..End::default() });
                    }
                    let (data, now) = (rand::random::<[u8; 4]>().to_vec(), Instant::now());
                    self.sent = Some((data.clone(), now));
                    self.next = now + ANSWER_TO_A_PING;
                    let sent = socket.send(Frame::ping(data)).await;
                    sent.map_err(|_| End::default())?;
                }
            }
        }
    }
}

/// How a connection ended.
#[derive(Debug, Default)]
pub(super) struct End {
    /// The code of the connector. None: it did not say that it closes.
    pub code: Option<u16>,
    pub dormant: bool,
    pub reason: String,
    /// The connector did not answer a ping.
    pub is_silent: bool,
}

impl End {
    fn of_close(frame: &Frame) -> Self {
        Self {
            // A close without a code.
            code: Some(frame.close_code().map_or(1005, u16::from)),
            reason: frame
                .close_reason()
                .ok()
                .flatten()
                .unwrap_or_default()
                .to_owned(),
            ..Self::default()
        }
    }

    pub fn is_clean(&self) -> bool {
        self.dormant || matches!(self.code, Some(1000 | 1001 | 1005))
    }
}

/// As the error of websockets 15.0.1 says it.
impl std::fmt::Display for End {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.is_silent {
            let sent = close_frame(SILENT.0, SILENT.1);
            return write!(f, "sent {sent}; no close frame received");
        }
        let Some(code) = self.code else {
            return f.write_str("no close frame received or sent");
        };
        let close = close_frame(code, &self.reason);
        write!(f, "received {close}; then sent {close}")
    }
}

/// Tells the connector who we are. A close that came together with the answer to the
/// upgrade ends this dial. A frame that came before the first word is for [`Line::serve`].
pub(super) async fn greet(
    context: &Context,
    writes: &AtomicU64,
    socket: &mut Socket,
) -> Result<Option<Frame>, End> {
    let first = match socket.next_frame().now_or_never() {
        None => None,
        Some(Ok(frame)) if frame.opcode() == OpCode::Close => {
            let _flushed = socket.flush().await;
            return Err(End::of_close(&frame));
        }
        Some(Ok(frame)) => Some(frame),
        Some(Err(_)) => return Err(End::default()),
    };
    for identity in &context.identities {
        writes.fetch_add(1, Ordering::Relaxed);
        if socket::send(socket, &identity.hello()).await.is_err() {
            return Err(End::default());
        }
    }
    Ok(first)
}

/// Waits for the end of the first request without an answer.
async fn expiry(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => sleep_until(deadline).await,
        None => std::future::pending().await,
    }
}

impl Line {
    async fn write(driver: &Driver, socket: &mut Socket, frame: &Value) -> Result<(), String> {
        driver.writes.fetch_add(1, Ordering::Relaxed);
        socket::send(socket, frame).await
    }

    /// Tells the connector that the message is safe. False: the socket is gone.
    async fn acknowledge(driver: &Driver, socket: &mut Socket, buffer: &Value) -> bool {
        if !truth(buffer) {
            return true;
        }
        let ack = json!({"type":"inbound_ack","bufferId":text(buffer)});
        Self::write(driver, socket, &ack).await.is_ok()
    }

    pub async fn serve(
        &mut self,
        driver: &mut Driver,
        socket: &mut Socket,
        first: Option<Frame>,
    ) -> End {
        let end = self.listen(driver, socket, first).await;
        if end.is_silent {
            let goodbye = async {
                let frame = Frame::close(SILENT.0.into(), SILENT.1);
                if socket.send(frame).await.is_ok() {
                    while socket.next_frame().await.is_ok() {}
                }
            };
            timeout(TIME_TO_CLOSE, goodbye).await.ok();
        }
        end
    }

    async fn read(&mut self, socket: &mut Socket) -> Result<Frame, End> {
        match self.waiting.pop_front() {
            Some(frame) => frame,
            None => self.pulse.frame(socket).await,
        }
    }

    async fn listen(
        &mut self,
        driver: &mut Driver,
        socket: &mut Socket,
        first: Option<Frame>,
    ) -> End {
        // Without a socket nobody heard of these. The connector sends them again.
        driver.admissions.detach_all();
        if let Some(frame) = first
            && let Some(end) = self.frame(driver, socket, &frame).await
        {
            return end;
        }
        loop {
            let deadline = self.deadline();
            tokio::select! {
                frame=self.read(socket)=>{
                    let frame=match frame{Ok(frame)=>frame,Err(end)=>return end};
                    if let Some(end)=self.frame(driver,socket,&frame).await{return end;}
                }
                command=driver.commands.recv()=>{
                    let Some(command)=command else{return End::default();};
                    if !self.command(driver,socket,command).await{return End::default();}
                }
                Some(admitted)=driver.admissions.join_next()=>{
                    if let Ok((buffer,admission))=admitted
                        && admission!=Admission::Retry
                        && !Self::acknowledge(driver,socket,&buffer).await{
                        return End::default();
                    }
                }
                ()=expiry(deadline)=>self.expire(Instant::now()),
            }
        }
    }

    fn deadline(&self) -> Option<Instant> {
        self.pending.values().map(|p| p.deadline).min()
    }

    fn expire(&mut self, now: Instant) {
        let ids = self
            .pending
            .iter()
            .filter(|(_, p)| p.deadline <= now || p.reply.is_closed())
            .map(|(id, _)| id.clone())
            .collect::<Vec<_>>();
        for id in ids {
            if let Some(pending) = self.pending.remove(&id) {
                let _delivered = pending.reply.send(
                    json!({"success":false,"error":"relay outbound timed out","ambiguous":true}),
                );
            }
        }
    }

    pub async fn drain(&mut self, driver: &mut Driver, socket: &mut Socket, grace: Duration) {
        if !grace.is_zero() {
            let _within_budget = timeout(grace, async {
                while !self.pending.is_empty() {
                    let Ok(frame) = self.read(socket).await else {
                        break;
                    };
                    if self.frame(driver, socket, &frame).await.is_some() {
                        break;
                    }
                }
            })
            .await;
        }
        self.lost();
    }

    pub fn lost(&mut self) {
        for (_, pending) in self.pending.drain() {
            let mut result = json!({"success":false,"error":"relay transport connection lost"});
            if pending.ambiguous_on_loss {
                result["ambiguous"] = Value::Bool(true);
            }
            let _delivered = pending.reply.send(result);
        }
        self.idle.take();
    }

    async fn command(&mut self, driver: &Driver, socket: &mut Socket, command: Command) -> bool {
        let current = driver.state.borrow().generation;
        match command {
            Command::Idle {
                generation,
                dormant,
                reply,
            } => {
                if current != generation || reply.is_closed() {
                    return true;
                }
                self.idle = Some((dormant, reply));
                Self::write(driver, socket, &json!({"type":"going_idle"}))
                    .await
                    .is_ok()
            }
            Command::Interrupt {
                generation,
                frame,
                reply,
            } => {
                if current != generation || reply.is_closed() {
                    return true;
                }
                let sent = Self::write(driver, socket, &frame).await.is_ok();
                let _delivered = reply.send(sent);
                sent
            }
            Command::Request {
                generation,
                action,
                platform,
                reply,
            } => {
                if current != generation || reply.is_closed() {
                    let _delivered = reply.send(disconnected());
                    return true;
                }
                let id = Uuid::new_v4().simple().to_string();
                let mut frame = json!({"type":"outbound","requestId":id,"action":action});
                if let Some(platform) = platform.filter(|p| !p.is_empty()) {
                    let bot = driver.context.bot(&platform).filter(|bot| !bot.is_empty());
                    frame["platform"] = Value::String(platform);
                    if let Some(bot) = bot {
                        frame["botId"] = json!(bot);
                    }
                }
                if let Err(error) = Self::write(driver, socket, &frame).await {
                    let _delivered = reply.send(
                        json!({"success":false,"error":format!("relay send failed: {error}")}),
                    );
                    return false;
                }
                self.pending.insert(
                    id,
                    Pending {
                        ambiguous_on_loss: action["op"] == "send_media",
                        deadline: Instant::now() + REQUEST_TIMEOUT,
                        reply,
                    },
                );
                true
            }
        }
    }

    async fn frame(
        &mut self,
        driver: &mut Driver,
        socket: &mut Socket,
        frame: &Frame,
    ) -> Option<End> {
        match frame.opcode() {
            OpCode::Close => {
                let _flushed = socket.flush().await;
                return Some(End::of_close(frame));
            }
            OpCode::Text | OpCode::Binary => {}
            _ => return None,
        }
        let Ok(data) = std::str::from_utf8(frame.payload()) else {
            return Some(End::default());
        };
        for part in data.split_inclusive('\n') {
            self.buffer.push_str(part);
            if !part.ends_with('\n') {
                break;
            }
            let line = std::mem::take(&mut self.buffer);
            if strip(&line).is_empty() {
                continue;
            }
            let Ok(value) = crate::web_client::json::parse(&line) else {
                tracing::warn!(target:SOCKET_LOG,"relay: skipping malformed frame");
                continue;
            };
            if !value.is_object() {
                return Some(End::default());
            }
            if let Some(end) = self.dispatch(driver, socket, value).await {
                return Some(end);
            }
        }
        None
    }

    async fn dispatch(
        &mut self,
        driver: &mut Driver,
        socket: &mut Socket,
        mut frame: Value,
    ) -> Option<End> {
        match frame["type"].as_str() {
            Some("descriptor") => {
                let Ok(descriptor) = serde_json::from_value(frame["descriptor"].take()) else {
                    return Some(End::default());
                };
                Self::announce(driver, descriptor);
            }
            Some("inbound") => {
                let event = Incoming::from_wire(
                    &frame["event"],
                    &driver.context.settings.config,
                    Some(driver.context.gateway.as_ref()),
                );
                let Some(arrival) = self.inbound(driver, socket, event).await else {
                    return Some(End::default());
                };
                let buffer = frame["bufferId"].take();
                match arrival {
                    Arrival::Refused => {}
                    Arrival::Admitting(admission) => {
                        driver
                            .admissions
                            .spawn(async move { (buffer, admission.await) });
                    }
                    Arrival::Taken => {
                        if !Self::acknowledge(driver, socket, &buffer).await {
                            return Some(End::default());
                        }
                    }
                }
            }
            Some("going_idle_ack") => {
                if let Some((dormant, reply)) = self.idle.take()
                    && reply.send(true).is_ok()
                    && dormant
                {
                    return Some(End {
                        dormant: true,
                        ..End::default()
                    });
                }
            }
            Some("outbound_result") => {
                if let Some(id) = frame["requestId"].as_str()
                    && let Some(pending) = self.pending.remove(id)
                {
                    let result = frame
                        .get_mut("result")
                        .map_or_else(|| json!({}), Value::take);
                    let _delivered = pending.reply.send(result);
                }
            }
            Some("interrupt_inbound") => driver
                .context
                .gateway
                .interrupt_relay(&text(&frame["session_key"]), &text(&frame["chat_id"])),
            Some("passthrough_forward") => {
                if let Some(event) = discord::interaction(&frame["forward"]) {
                    driver.context.interaction(event).await;
                } else {
                    let forward = &frame["forward"];
                    tracing::info!(target:super::INTERACTION_LOG,"relay passthrough_forward dropped (no handler): platform={} method={} path={}",text(&forward["platform"]),forward["method"].as_str().unwrap_or("?"),forward["path"].as_str().unwrap_or("?"));
                }
            }
            _ => {}
        }
        let replies = std::mem::take(&mut driver.context.routing().prompts.acks);
        for (chat, content, thread) in replies {
            while self.acknowledgements.try_join_next().is_some() {}
            let Some(running) = driver.running.upgrade() else {
                break;
            };
            let channel = super::RelayChannel {
                context: driver.context.clone(),
                running,
                lifecycle: std::sync::Mutex::default(),
                startup: tokio::sync::Mutex::default(),
            };
            self.acknowledgements.spawn(async move {
                let mut to = crate::Recipient::chat(chat);
                to.thread_id = thread;
                if let Err(error) = channel
                    .send_with_metadata(&to, &content, json!({"_interim_send":true}))
                    .await
                {
                    tracing::debug!(target:super::ADAPTER_LOG,"relay lifecycle ack failed: {error}");
                }
            });
        }
        None
    }

    // Hermes awaits media downloads on its reader, while independent senders
    // can still write. Preserve that ordering and their post-write deadlines.
    // Its library answers pings in that time, and keeps the other frames for later.
    async fn inbound(
        &mut self,
        driver: &mut Driver,
        socket: &mut Socket,
        event: Incoming,
    ) -> Option<Arrival> {
        let admitting = driver.context.inbound(event);
        tokio::pin!(admitting);
        loop {
            let deadline = self.deadline();
            let reads =
                self.waiting.len() <= FRAMES_AHEAD && !matches!(self.waiting.back(), Some(Err(_)));
            tokio::select! {
                admitted = &mut admitting => return Some(admitted),
                frame = self.pulse.frame(socket), if reads => self.waiting.push_back(frame),
                command = driver.commands.recv(), if !driver.state.borrow().closed() => {
                    if !self.command(driver, socket, command?).await {
                        return None;
                    }
                }
                () = expiry(deadline) => self.expire(Instant::now()),
            }
        }
    }

    fn announce(driver: &mut Driver, descriptor: RelayDescriptor) {
        driver.backoff.up();
        let mut ready = None;
        driver.state.send_modify(|state| {
            if state.primary.is_none() {
                state.primary = Some(descriptor.clone());
            }
            let platform = &descriptor.platform;
            if driver.context.bot(platform).is_some() {
                state.served.insert(platform.clone());
                if !state.closed() && !state.descriptors.contains_key(platform) {
                    ready = Some(platform.clone());
                }
            }
            if !platform.is_empty() {
                state.descriptors.insert(platform.clone(), descriptor);
            }
            if state.waking {
                state.waking = driver
                    .context
                    .identities
                    .iter()
                    .any(|id| !state.descriptors.contains_key(&id.platform));
            }
        });
        // A callback may immediately ask the channel for its capabilities.
        // Release the watch sender's write guard before notifying the runner.
        if let Some(platform) = ready {
            driver.context.gateway.relay_platform_ready(&platform);
        }
        if let Some(hello) = driver.hello.take() {
            let _delivered = hello.send(Ok(()));
        }
    }
}
