//! A line correlates request ids and parses newline-delimited JSON independently
//! of WebSocket message boundaries. Only this generation can settle its sends.

use super::{
    RelayDescriptor, SOCKET_LOG, discord,
    driver::Driver,
    event::Incoming,
    settings::text,
    socket::{self, Socket},
    transport::{Command, REQUEST_TIMEOUT, disconnected},
};
use crate::python::{strip, truth};
use futures_util::SinkExt as _;
use serde_json::{Value, json};
use std::{collections::HashMap, sync::atomic::Ordering, time::Duration};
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

#[derive(Debug, Default)]
pub(super) struct End {
    pub code: Option<u16>,
    pub dormant: bool,
    pub reason: String,
}

impl Line {
    async fn write(driver: &Driver, socket: &mut Socket, frame: &Value) -> Result<(), String> {
        driver.writes.fetch_add(1, Ordering::Relaxed);
        socket::send(socket, frame).await
    }

    pub async fn serve(&mut self, driver: &mut Driver, socket: &mut Socket) -> End {
        for identity in &driver.context.identities {
            if Self::write(driver, socket, &identity.hello())
                .await
                .is_err()
            {
                return End::default();
            }
        }
        let mut ping = Instant::now() + Duration::from_secs(30);
        let mut outstanding = None;
        loop {
            let deadline = self.deadline().unwrap_or(ping);
            tokio::select! {
                frame=socket.next_frame()=>{
                    let Ok(frame)=frame else{return End::default();};
                    if frame.opcode()==OpCode::Pong && outstanding.as_deref()==Some(frame.payload().as_ref()){
                        outstanding=None;
                        ping=Instant::now()+Duration::from_secs(30);
                    }
                    if let Some(end)=self.frame(driver,socket,&frame).await{return end;}
                }
                command=driver.commands.recv()=>{
                    let Some(command)=command else{return End::default();};
                    if !self.command(driver,socket,command).await{return End::default();}
                }
                ()=sleep_until(deadline.min(ping))=>{
                    let now=Instant::now();
                    self.expire(now);
                    if now>=ping{
                        if outstanding.is_some(){return End::default();}
                        let data=rand::random::<[u8;4]>().to_vec();
                        if socket.send(Frame::ping(data.clone())).await.is_err(){return End::default();}
                        outstanding=Some(data);
                        ping=now+Duration::from_secs(60);
                    }
                }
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
                    let Ok(frame) = socket.next_frame().await else {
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
                        ambiguous_on_loss: matches!(
                            action["op"].as_str(),
                            Some("send_media" | "draft")
                        ),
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
                let code = frame.close_code().map(u16::from);
                let reason = frame
                    .close_reason()
                    .ok()
                    .flatten()
                    .unwrap_or_default()
                    .to_owned();
                let _flushed = socket.flush().await;
                return Some(End {
                    code,
                    reason,
                    dormant: false,
                });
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
                let Some(admitted) = self.inbound(driver, socket, event).await else {
                    return Some(End::default());
                };
                if admitted && truth(&frame["bufferId"]) {
                    let ack = json!({"type":"inbound_ack","bufferId":text(&frame["bufferId"])});
                    if Self::write(driver, socket, &ack).await.is_err() {
                        return Some(End::default());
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
                    tracing::info!(target:super::LOG,"relay passthrough_forward dropped (no handler): platform={} method={} path={}",text(&forward["platform"]),forward["method"].as_str().unwrap_or("?"),forward["path"].as_str().unwrap_or("?"));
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
                    tracing::debug!(target:super::LOG,"relay lifecycle ack failed: {error}");
                }
            });
        }
        None
    }

    // Hermes awaits media downloads on its reader, while independent senders
    // can still write. Preserve that ordering and their post-write deadlines.
    async fn inbound(
        &mut self,
        driver: &mut Driver,
        socket: &mut Socket,
        event: Incoming,
    ) -> Option<bool> {
        let admitting = driver.context.inbound(event);
        tokio::pin!(admitting);
        loop {
            let deadline = self
                .deadline()
                .unwrap_or_else(|| Instant::now() + REQUEST_TIMEOUT);
            tokio::select! {
                admitted = &mut admitting => return Some(admitted),
                command = driver.commands.recv(), if !driver.state.borrow().closed() => {
                    if !self.command(driver, socket, command?).await {
                        return None;
                    }
                }
                () = sleep_until(deadline) => self.expire(Instant::now()),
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
