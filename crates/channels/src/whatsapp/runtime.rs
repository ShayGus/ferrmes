//! One supervisor owns the socket, HTTP listener, profile lock, and inbound
//! workers. Dropping an unfinished startup cancels the same supervisor.
use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, OnceLock, Weak},
    time::Duration,
};

use serde_json::Value;
use tokio::{
    net::TcpListener,
    sync::{Semaphore, oneshot},
    task::{JoinHandle, JoinSet, spawn_blocking},
    time::{Instant, sleep_until, timeout},
};
use tokio_util::sync::CancellationToken;
use tracing::{error, info, warn};

use super::{
    LOG,
    bridge::{self, Bridge, Status},
    inbound::Adapter,
    native::{self, Device},
    on,
    reservation::Reservation,
    s,
    session::{self, Files, storage_error},
    settings::Delays,
};
use crate::{ConnectError, Connected, MessageEvent, MessageKind, RawMessage};

#[derive(Clone)]
pub(super) enum Endpoint<B = Arc<Bridge>> {
    Local(B),
    Adopted(Arc<super::standalone::Sender>),
}

impl Endpoint {
    pub(super) async fn post(&self, route: &str, data: &Value) -> bridge::Reply {
        match self {
            Self::Local(bridge) => bridge.post(route, data).await,
            Self::Adopted(sender) => sender.request(route, Some(data)).await,
        }
    }
    pub(super) async fn chat(&self, chat: &str) -> Value {
        match self {
            Self::Local(bridge) => bridge.chat(chat).await,
            Self::Adopted(sender) => {
                let id =
                    percent_encoding::utf8_percent_encode(chat, percent_encoding::NON_ALPHANUMERIC);
                match sender.request(&format!("chat/{id}"), None).await {
                    Ok(value) => value,
                    Err(error) => {
                        warn!(target:LOG,"[Whatsapp] Chat lookup failed: {}",error.1);
                        Value::Null
                    }
                }
            }
        }
    }
    async fn read(&self, key: &Value) -> bridge::Reply {
        match self {
            Self::Local(bridge) => bridge.read(key).await,
            Self::Adopted(sender) => {
                sender
                    .request("read", Some(&serde_json::json!({"key":key})))
                    .await
            }
        }
    }
    async fn drain(&self) -> Result<Vec<Value>, String> {
        match self {
            Self::Local(bridge) => Ok(bridge.state().drain()),
            Self::Adopted(sender) => sender.messages().await,
        }
    }
}

pub(super) struct Running {
    bridge: Endpoint<Weak<Bridge>>,
    port: u16,
    stop: CancellationToken,
    failure: Arc<OnceLock<String>>,
    task: Option<JoinHandle<()>>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.cancel();
    }
}

impl Running {
    pub(super) async fn start(adapter: Arc<Adapter>) -> Result<Self, ConnectError> {
        let settings = adapter.settings.clone();
        let (early, paired) = spawn_blocking(move || {
            let binding = settings.secondary.then(|| session::bind(&settings));
            if let Some(Err((None, error))) = binding {
                return Err(error);
            }
            Ok((binding, session::paired(&settings.session)))
        })
        .await
        .map_err(storage_error)??;
        let settings = &adapter.settings;
        if !paired {
            warn!(target: LOG,"[Whatsapp] WhatsApp is enabled but not paired (no creds.json at {}). Pair from the dashboard or run `hermes whatsapp`; remove WHATSAPP_ENABLED from your .env to disable.",
                settings.session.join("creds.json").display());
            return Err(session::not_paired());
        }
        let lease = Reservation::acquire(settings).await?;
        // If startup is cancelled, token rotation still owns the lease until
        // the blocking worker returns, including any filesystem cleanup.
        let settings = adapter.settings.clone();
        let (binding, lease) =
            spawn_blocking(move || (early.unwrap_or_else(|| session::bind(&settings)), lease))
                .await
                .map_err(storage_error)?;
        let listener = match binding {
            Ok(listener) => {
                listener.set_nonblocking(true).map_err(storage_error)?;
                TcpListener::from_std(listener).map_err(storage_error)?
            }
            Err((None, error)) => return Err(error),
            Err((Some(port), error)) => {
                let settings = adapter.settings.clone();
                spawn_blocking(move || session::protect_existing(&settings))
                    .await
                    .map_err(storage_error)?
                    .map_err(storage_error)?;
                if let Some((sender, health)) =
                    super::standalone::Sender::adopt(&adapter.settings, port, error).await?
                {
                    let sender = Arc::new(sender);
                    let stop = CancellationToken::new();
                    let cancel = stop.clone();
                    let seconds = health["uptime"]
                        .as_f64()
                        .and_then(|n| Duration::try_from_secs_f64(n).ok())
                        .map(|d| d.as_secs());
                    let uptime = match seconds {
                        Some(n) if n >= 86400 => format!("{}d {}h", n / 86400, n / 3600 % 24),
                        Some(n) if n >= 3600 => format!("{}h {}m", n / 3600, n / 60 % 60),
                        Some(n) if n >= 60 => format!("{}m", n / 60),
                        Some(n) => format!("{n}s"),
                        None => "unknown".into(),
                    };
                    println!(
                        "[Whatsapp] Using existing bridge (status: connected, uptime: {uptime})"
                    );
                    let mut dispatcher =
                        Dispatcher::new(adapter, Endpoint::Adopted(sender.clone()));
                    dispatcher.health(&health["decrypt"]);
                    let task = tokio::spawn(async move {
                        let _ = cancel.run_until_cancelled(dispatcher.run()).await;
                        lease.release().await;
                    });
                    return Ok(Self {
                        bridge: Endpoint::Adopted(sender),
                        port,
                        stop,
                        failure: Arc::default(),
                        task: Some(task),
                    });
                }
                TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port))
                    .await
                    .map_err(storage_error)?
            }
        };
        let port = listener.local_addr().map_err(storage_error)?.port();
        let settings = adapter.settings.clone();
        let (files, lease) =
            spawn_blocking(move || Files::start(&settings, port).map(|files| (files, lease)))
                .await
                .map_err(storage_error)?
                .map_err(storage_error)?;
        let device = Device::start(&adapter.settings, false).await?;
        let bridge = Arc::new(Bridge::new(
            adapter.settings.clone(),
            device.transport(),
            files,
        ));
        let settings = &adapter.settings;
        let bot = settings.mode == super::settings::Mode::Bot;
        let mode = if bot { "bot" } else { "self-chat" };
        bridge
            .console(&format!(
                "🌉 WhatsApp bridge listening on port {port} (mode: {mode})"
            ))
            .await;
        bridge
            .console(&format!(
                "📁 Session stored in: {}",
                settings.session.display()
            ))
            .await;
        let allowed = super::identity::bridge_ids(&settings.direct.ids);
        if !allowed.is_empty() {
            bridge
                .console(&format!(
                    "🔒 Allowed users: {}",
                    allowed.into_iter().collect::<Vec<_>>().join(", ")
                ))
                .await;
        } else if !bot {
            bridge
                .console("🔒 Self-chat mode — only your own messages to yourself are processed.")
                .await;
        } else if settings.direct.policy == super::settings::Policy::Pairing {
            bridge.console("🤝 WHATSAPP_DM_POLICY=pairing — unknown DMs are forwarded for gateway pairing.").await;
        } else {
            bridge
                .console("🔒 No WHATSAPP_ALLOWED_USERS set — incoming messages are rejected.")
                .await;
            bridge
                .console("   Set WHATSAPP_ALLOWED_USERS=<phone> to authorize specific users,")
                .await;
            bridge
                .console("   or WHATSAPP_ALLOWED_USERS=* for an explicit open bot.")
                .await;
        }
        if bot && settings.forward_owner {
            bridge.console("👤 WHATSAPP_FORWARD_OWNER_MESSAGES=true — owner-typed messages will be forwarded with fromOwner:true").await;
        }
        bridge.console("").await;
        let stop = bridge.stopping.clone();
        let (ready, mut receive) = oneshot::channel();
        let weak = Arc::downgrade(&bridge);
        let name = adapter.settings.session.with_file_name("bridge.log");
        let failure = Arc::new(OnceLock::new());
        let owner = Supervisor {
            adapter,
            bridge,
            device,
            lease,
            stop: stop.clone(),
            failure: failure.clone(),
        };
        let task = tokio::spawn(owner.run(listener, ready));
        let channel = Self {
            bridge: Endpoint::Local(weak),
            port,
            stop,
            failure,
            task: Some(task),
        };
        let first = timeout(Duration::from_secs(15), &mut receive).await;
        let outcome = if first.is_err() {
            println!("[Whatsapp] Bridge HTTP ready, waiting for WhatsApp connection...");
            timeout(Duration::from_secs(15), &mut receive).await
        } else {
            first
        };
        match outcome {
            Ok(Ok(Ok(()))) => println!("[Whatsapp] Bridge ready (status: connected)"),
            Ok(Ok(Err(error))) => {
                channel.shutdown().await;
                return Err(error);
            }
            Ok(Err(_)) => {
                channel.shutdown().await;
                return Err(native::exited());
            }
            Err(_) => {
                println!("[Whatsapp] ⚠ WhatsApp not connected after 30s");
                println!("[Whatsapp]   Bridge log: {}", name.display());
                println!("[Whatsapp]   If session expired, re-pair: hermes whatsapp");
            }
        }
        println!("[Whatsapp] Bridge started on port {port}");
        Ok(channel)
    }

    #[cfg(test)]
    pub(super) fn fixture(bridge: &Arc<Bridge>) -> Self {
        Self {
            bridge: Endpoint::Local(Arc::downgrade(bridge)),
            port: bridge.settings.port,
            stop: bridge.stopping.clone(),
            failure: Arc::default(),
            task: None,
        }
    }

    pub(super) fn sending(&self) -> Result<Endpoint, crate::SendError> {
        self.bridge().ok_or_else(|| {
            crate::SendError::new(self.failure.get().map_or("Not connected", String::as_str))
        })
    }

    pub(super) fn bridge(&self) -> Option<Endpoint> {
        if self.stop.is_cancelled() {
            None
        } else {
            match &self.bridge {
                Endpoint::Local(bridge) => bridge.upgrade().map(Endpoint::Local),
                Endpoint::Adopted(sender) => Some(Endpoint::Adopted(sender.clone())),
            }
        }
    }

    pub(super) fn connected(&self) -> Connected {
        Connected {
            listener_url: Some(format!("http://127.0.0.1:{}", self.port)),
        }
    }

    pub(super) async fn shutdown(mut self) {
        self.stop.cancel();
        if let Some(task) = self.task.take()
            && let Err(error) = task.await
        {
            error!(target: LOG,"[Whatsapp] Error stopping bridge: {error}");
        }
    }
}

struct Supervisor {
    adapter: Arc<Adapter>,
    bridge: Arc<Bridge>,
    device: Device,
    lease: Reservation,
    stop: CancellationToken,
    failure: Arc<OnceLock<String>>,
}

type Startup = oneshot::Sender<Result<(), ConnectError>>;

impl Supervisor {
    async fn run(mut self, listener: TcpListener, ready: Startup) {
        let mut ready = Some(ready);
        let stop = self.stop.clone();
        let issue = {
            let server = axum::serve(listener, bridge::router(self.bridge.clone()))
                .with_graceful_shutdown(stop.clone().cancelled_owned())
                .into_future();
            tokio::pin!(server);
            let dispatcher =
                Dispatcher::new(self.adapter.clone(), Endpoint::Local(self.bridge.clone()));
            let (failure, listening) = tokio::select! {
                biased;
                ()=stop.cancelled()=>(None,true),
                result=&mut server=>(Some(result.err().map_or_else(native::exited,storage_error)),false),
                error=self.listen(&mut ready)=>(Some(error),true),
                ()=dispatcher.run()=>(Some(native::exited()),true),
            };
            if let Some(error) = &failure {
                self.failure.get_or_init(|| error.to_string());
            }
            stop.cancel();
            if listening && let Err(error) = server.await {
                error!(target:LOG,"[Whatsapp] Error stopping bridge listener: {error}");
            }
            failure
        };
        self.bridge.state().status = Status::Disconnected;
        if let Some(error) = issue {
            error!(target: LOG,"[Whatsapp] {error}");
            if let Some(tx) = ready {
                drop(tx.send(Err(error)));
            } else {
                self.adapter.gateway.notify_fatal_error(error);
            }
        }
        drop(self.bridge);
        self.device.shutdown().await;
        self.lease.release().await;
    }

    async fn listen(&mut self, ready: &mut Option<Startup>) -> ConnectError {
        loop {
            let event = match self.device.next().await {
                Ok(event) => event,
                Err(error) => return error,
            };
            if let Err(error) = self
                .device
                .update(&self.bridge, self.adapter.gateway.as_ref(), &event)
                .await
            {
                return error;
            }
            if self.bridge.state().status == Status::Connected
                && let Some(tx) = ready.take()
            {
                drop(tx.send(Ok(())));
            }
        }
    }
}

type Pending = HashMap<String, (Instant, MessageEvent)>;

async fn batch_key(adapter: &Adapter, event: &MessageEvent) -> String {
    let source = &event.source;
    let actor = event
        .user_id
        .as_deref()
        .or(source.user_id.as_deref())
        .unwrap_or_default();
    let mut key = if source.chat_kind == crate::ChatKind::Group {
        let mut group = format!("agent:main:whatsapp:group:{}", source.chat_id);
        if adapter.settings.source.group_per_user && !source.shared_session && !actor.is_empty() {
            group.push(':');
            group.push_str(&adapter.settings.canonical(actor).await);
        }
        group
    } else {
        let chat = if source.chat_id.is_empty() {
            actor
        } else {
            &source.chat_id
        };
        format!(
            "agent:main:whatsapp:dm:{}",
            adapter.settings.canonical(chat).await
        )
    };
    if !actor.is_empty() {
        key.push_str(":from:");
        key.push_str(actor);
    }
    key
}

fn append(event: &mut MessageEvent, mut next: MessageEvent) {
    if !next.text.is_empty() {
        if !event.text.is_empty() {
            event.text.push('\n');
        }
        event.text.push_str(&next.text);
    }
    if !next.attachments.is_empty() {
        event
            .media_text_inlined
            .resize(event.attachments.len(), None);
        next.media_text_inlined.resize(next.attachments.len(), None);
        event.media_text_inlined.extend(next.media_text_inlined);
        event.attachments.extend(next.attachments);
    }
    if event.reply_expected != Some(true) && next.reply_expected != Some(false) {
        event.reply_expected = next.reply_expected;
    }
}

/// One owner of pending batches means a superseded timer can never take
/// the message from its successor, even at the exact flush deadline.
fn batch(pending: &mut Pending, key: String, event: MessageEvent, now: Instant, delays: Delays) {
    let delay = if event.text.chars().count() >= 6000 {
        delays.split
    } else {
        delays.text
    };
    if let Some((due, held)) = pending.get_mut(&key) {
        *due = now + delay;
        append(held, event);
    } else {
        pending.insert(key, (now + delay, event));
    }
}

fn bypasses_order(text: &str) -> bool {
    let command = text
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .split('@')
        .next()
        .unwrap_or_default();
    matches!(
        command.to_ascii_lowercase().as_str(),
        "/stop" | "/approve" | "/deny"
    )
}

struct Dispatcher {
    adapter: Arc<Adapter>,
    bridge: Endpoint,
    health: super::health::Health,
    available: Arc<Semaphore>,
    tasks: JoinSet<(Option<String>, Option<MessageEvent>)>,
    chats: HashMap<String, VecDeque<Value>>,
    pending: Pending,
}

impl Dispatcher {
    fn new(adapter: Arc<Adapter>, bridge: Endpoint) -> Self {
        Self {
            adapter,
            bridge,
            health: Default::default(),
            available: Arc::new(Semaphore::new(4)),
            tasks: JoinSet::new(),
            chats: HashMap::new(),
            pending: Pending::new(),
        }
    }

    fn health(&mut self, data: &Value) {
        if let Some(change) = self.health.update(data) {
            change.notify(self.adapter.gateway.as_ref());
        }
    }
    async fn poll(&mut self) -> Duration {
        let records = match self.bridge.drain().await {
            Ok(records) => records,
            Err(error) => {
                println!("[Whatsapp] Poll error: {error}");
                return Duration::from_secs(6);
            }
        };
        if matches!(self.bridge, Endpoint::Adopted(_)) {
            for record in &records {
                if record["event"] == "session_health" {
                    self.health(record);
                }
            }
        }
        for data in records {
            match s(&data["event"]) {
                "session_health" => (),
                "delivery_status" => Bridge::log_delivery(&data),
                _ => self.inbound(data).await,
            }
        }
        Duration::from_secs(1)
    }
    async fn run(mut self) {
        let mut poll = Instant::now();
        loop {
            let next = self.pending.values().map(|(due, _)| *due).min();
            tokio::select! {
                ()=sleep_until(poll)=>{
                    let delay=self.poll().await;
                    poll=Instant::now()+delay;
                }
                Some(result)=self.tasks.join_next(),if !self.tasks.is_empty()=>{
                    match result {
                        Ok((chat,event))=>{
                            if let Some(event)=event {self.ready(event).await;}
                            if let Some(chat)=chat {self.next_chat(&chat);}
                        }
                        Err(error)=>error!(target: LOG,"[Whatsapp] Error building event: {error}"),
                    }
                }
                ()=sleep_until(next.unwrap_or_else(Instant::now)),if next.is_some()=>{
                    self.flush(Instant::now()).await;
                }
            }
        }
    }

    fn transcribes(&self, data: &Value) -> bool {
        on(&data["isGroup"]) && data["mediaType"] == "ptt" && self.adapter.settings.mentions.voice
    }

    async fn inbound(&mut self, data: Value) {
        let chat = s(&data["chatId"]).to_owned();
        if self.transcribes(&data)
            || (!chat.is_empty()
                && self.chats.contains_key(&chat)
                && !bypasses_order(s(&data["body"])))
        {
            if let Some(queue) = self.chats.get_mut(&chat) {
                queue.push_back(data);
            } else {
                self.chats.insert(chat.clone(), VecDeque::new());
                self.submit(chat, data);
            }
        } else if let Some(event) = self.adapter.receive(data).await {
            self.ready(event).await;
        }
    }

    fn next_chat(&mut self, chat: &str) {
        if let Some(data) = self.chats.get_mut(chat).and_then(VecDeque::pop_front) {
            self.submit(chat.to_owned(), data);
        } else {
            self.chats.remove(chat);
        }
    }

    fn submit(&mut self, chat: String, data: Value) {
        let adapter = self.adapter.clone();
        let admission = self.transcribes(&data);
        let slots = self.available.clone();
        self.tasks.spawn(async move {
            let _slot = if admission {
                slots.acquire().await.ok()
            } else {
                None
            };
            let event = adapter.receive(data).await;
            (Some(chat), event)
        });
    }

    async fn flush(&mut self, now: Instant) {
        for (key, (_, event)) in self.pending.extract_if(|_, (due, _)| *due <= now) {
            let digest = crate::log::hash_for_log(&self.adapter.settings.home, &key).await;
            info!(target: crate::channel::LOG,"[Whatsapp] Flushing text batch {digest} ({} chars)",event.text.chars().count());
            self.adapter.gateway.handle_message(event);
        }
    }

    async fn ready(&mut self, event: MessageEvent) {
        if self.adapter.settings.receipts
            && let RawMessage::Json(raw) = &event.raw
            && let Some(key) = raw.get("readReceiptKey").filter(|v| v.is_object())
        {
            let key = key.clone();
            let bridge = self.bridge.clone();
            self.tasks.spawn(async move {
                match timeout(Duration::from_secs(5),bridge.read(&key)).await {
                    Ok(Err(error))=>warn!(target: LOG,"[Whatsapp] WhatsApp read receipt failed with HTTP {}",error.0.as_u16()),
                    Err(error)=>warn!(target: LOG,"[Whatsapp] WhatsApp read receipt failed: {error}"),
                    Ok(Ok(_))=>(),
                }
                (None,None)
            });
        }
        if event.kind == MessageKind::Text {
            let key = batch_key(&self.adapter, &event).await;
            batch(
                &mut self.pending,
                key,
                event,
                Instant::now(),
                self.adapter.settings.delays,
            );
        } else {
            self.adapter.gateway.handle_message(event);
        }
    }
}

#[cfg(test)]
#[path = "tests/runtime.rs"]
mod tests;
