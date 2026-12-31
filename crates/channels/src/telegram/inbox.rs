//! Inbound updates keep their order within one chat/topic while a slow
//! attachment in another chat is being downloaded.

mod batch;
mod media;
mod receipts;

use std::{
    collections::{HashMap, VecDeque},
    sync::{
        Arc, Mutex, PoisonError, Weak,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
    time::Duration,
};

use serde_json::Value;
use tokio::{
    sync::{Notify, Semaphore, mpsc, oneshot},
    task::JoinSet,
    time::{Instant, sleep_until},
};
use tokio_util::sync::CancellationToken;
use tracing::warn;

use crate::{Admission, MessageEvent, MessageKind};

use super::{
    Core,
    api::Api,
    entities::Bot,
    incoming::{Incoming, Prepared, Routing},
    settings::Batching,
};
use batch::{Batches, Envelope};
use receipts::Claim;

static NEXT: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
struct Held {
    offline: bool,
    permanent: bool,
    lanes: Vec<Weak<Mutex<Batches>>>,
    queue: VecDeque<Envelope>,
    successor: Weak<Inbox>,
}

#[derive(Default)]
pub(super) struct Inbox {
    pub(super) dispatched: Arc<AtomicU64>,
    held: Mutex<Held>,
    receipts: receipts::Cache,
    arrival: Notify,
    routing: Mutex<Routing>,
    media: Arc<AtomicUsize>,
}

impl Inbox {
    pub fn set_offline(&self, offline: bool) {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.offline = offline;
        if !offline {
            held.permanent = false;
        }
    }

    pub fn permanent(&self, code: &str) {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.permanent = true;
        for lane in held.lanes.iter().filter_map(Weak::upgrade) {
            drop(
                lane.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .salvage(),
            );
        }
        let count = held.queue.len();
        if count > 0 {
            held.queue.clear();
            warn!(target:super::runtime::LOG,"[Telegram] Non-retryable fatal ({code}); discarding {count} held inbound message(s)");
        }
    }

    fn batches(&self) -> Arc<Mutex<Batches>> {
        let batches = Arc::new(Mutex::new(Batches::new(self.media.clone())));
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.lanes.retain(|lane| lane.strong_count() > 0);
        held.lanes.push(Arc::downgrade(&batches));
        batches
    }

    fn hold(&self, envelope: Envelope, wake: bool, reason: &str) {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        self.insert(&mut held, envelope, wake, reason);
    }

    fn insert(&self, held: &mut Held, envelope: Envelope, wake: bool, reason: &str) {
        let chars = envelope.event.text.chars().count();
        if held.permanent {
            warn!(target:super::runtime::LOG,"[Telegram] Discarding inbound under non-retryable fatal ({reason}, {chars} chars)");
            return;
        }
        if let Some(next) = held.successor.upgrade() {
            next.hold(envelope, wake, &format!("{reason}-forwarded"));
            return;
        }
        let queued = &mut held.queue;
        if queued.len() >= 64
            && let Some(old) = queued.pop_front()
        {
            warn!(target:super::runtime::LOG,"[Telegram] Held-inbound queue full (64); dropping oldest ({} chars)",old.event.text.chars().count());
        }
        let pos = queued.partition_point(|e| e.sequence < envelope.sequence);
        queued.insert(pos, envelope);
        let suffix = if held.offline {
            " - will redispatch on reconnect"
        } else if wake {
            " - scheduling redispatch"
        } else {
            ""
        };
        warn!(target:super::runtime::LOG,"[Telegram] Holding inbound ({reason}, {chars} chars, queue={}){suffix}",queued.len());
        if wake {
            self.arrival.notify_one();
        }
    }

    pub fn take_from(self: &Arc<Self>, previous: &Arc<Self>) {
        // A replacement can itself be replaced. Serialize only link updates
        // so even concurrent takeovers cannot create a cycle of successors.
        static HANDOVER: Mutex<()> = Mutex::new(());
        if Arc::ptr_eq(self, previous) {
            return;
        }
        let _guard = HANDOVER.lock().unwrap_or_else(PoisonError::into_inner);
        self.held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .successor = Weak::new();
        let mut predecessor = previous.held.lock().unwrap_or_else(PoisonError::into_inner);
        for lane in std::mem::take(&mut predecessor.lanes)
            .into_iter()
            .filter_map(|w| w.upgrade())
        {
            let events = lane
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .salvage();
            for (event, reason) in events {
                previous.insert(&mut predecessor, event, false, reason);
            }
        }
        predecessor.successor = Arc::downgrade(self);
        for event in predecessor.queue.drain(..) {
            self.hold(event, false, "adopted");
        }
        self.arrival.notify_one();
    }

    pub fn pending(&self) -> bool {
        self.media.load(Ordering::Acquire) > 0
            || !self
                .held
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .queue
                .is_empty()
    }

    fn enqueue(
        &self,
        batches: &Mutex<Batches>,
        envelope: Envelope,
        album: Option<String>,
        caption: String,
        timers: Batching,
        stopped: bool,
    ) -> Option<Envelope> {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        if stopped || held.permanent || held.successor.upgrade().is_some() {
            let reason = if album.is_some() {
                "media-group-enqueue"
            } else if envelope.event.kind == MessageKind::Photo {
                "photo-enqueue"
            } else {
                "text-enqueue"
            };
            self.insert(&mut held, envelope, true, reason);
            None
        } else {
            batches
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .add(envelope, album, caption, timers)
        }
    }
}

pub(super) enum Fetched {
    Update(Value),
    Settle(oneshot::Sender<bool>),
}

enum Update {
    Message(Prepared, Arc<super::settings::Gates>),
    Inline(Value),
    Callback(Value),
}

// Count every fetched update, including ignored and duplicate updates.
struct Dispatch(Arc<AtomicU64>);

impl Drop for Dispatch {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::Release);
    }
}

struct Item {
    completion: Dispatch,
    update: Update,
    claim: Claim,
    sequence: u64,
    root: Option<Root>,
}

/// A thread-less opener adopted by a topic queues with that topic and
/// keeps its position among the chat's other root messages. Drop the
/// receiver on handler exit to release the next root, even on early return.
struct Root {
    previous: Option<oneshot::Sender<()>>,
    _release: oneshot::Receiver<()>,
}

#[derive(Default)]
struct Roots(HashMap<i64, oneshot::Sender<()>>);

impl Roots {
    fn register(&mut self, chat: i64) -> Root {
        if self.0.len() >= 512 {
            self.0.retain(|_, held| !held.is_closed());
        }
        let (held, release) = oneshot::channel();
        Root {
            previous: self.0.insert(chat, held),
            _release: release,
        }
    }
}

#[derive(Clone)]
struct Worker {
    core: Arc<Core>,
    api: Arc<Api>,
    bot: Arc<Mutex<Bot>>,
    stop: CancellationToken,
    semaphore: Arc<Semaphore>,
}

struct Lane {
    chat: i64,
    topic: Option<i64>,
    private_root: bool,
}

impl Update {
    fn lane(&self) -> Option<Lane> {
        let (message, topic) = match self {
            Self::Message(item, _) => (&item.raw, item.topic),
            Self::Inline(query) | Self::Callback(query) => (&query["message"], None),
        };
        let chat = message["chat"]["id"].as_i64()?;
        let raw = message["message_thread_id"].as_i64();
        // In an ordinary group, thread_id can point to a reply anchor.
        let explicit =
            if message["is_topic_message"] == true && !message["forum_topic_created"].is_object() {
                raw
            } else {
                None
            };
        let private_root = message["chat"]["type"] == "private" && explicit.is_none();
        let topic = if private_root && raw.is_none() {
            topic.map(i64::from)
        } else {
            explicit
        };
        Some(Lane {
            chat,
            topic,
            private_root,
        })
    }
}

impl Core {
    async fn prepare_update(&self, mut update: Value, observed: bool) -> Option<Update> {
        if update["callback_query"].is_object() {
            let mut query = update["callback_query"].take();
            self.controls.restore(&mut query);
            return Some(Update::Callback(query));
        }
        if update["inline_query"].is_object() {
            return Some(Update::Inline(update["inline_query"].take()));
        }
        let gates = self.gates().await;
        let mut routing = self
            .inbox
            .routing
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let Ok(prepared) = routing.prepare(&gates, &mut update, &|user, kind, chat, bot, topic| {
            self.gateway
                .telegram_authorized(user, kind, chat, bot, topic, gates.senders.allow_bots)
        }) else {
            warn!("Ignoring malformed Telegram update");
            return None;
        };
        if prepared.is_none() && !observed {
            fn names(value: &Value) -> Vec<&str> {
                let mut fields: Vec<_> = value
                    .as_object()
                    .into_iter()
                    .flatten()
                    .filter(|(_, v)| **v != false && !v.is_null())
                    .map(|(key, _)| key.as_str())
                    .collect();
                fields.sort_unstable();
                fields
            }
            let fields = names(&update)
                .into_iter()
                .map(|key| {
                    if update[key].is_object() {
                        format!("{key}({})", names(&update[key]).join(","))
                    } else {
                        key.to_owned()
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            tracing::info!(target:"plugins.platforms.telegram.update_admission","[Telegram] Update {} matched no core handler; not receipted (fields: {fields})", update["update_id"]);
        }
        prepared.map(|item| Update::Message(item, gates))
    }

    pub async fn receive(
        self: Arc<Self>,
        api: Arc<Api>,
        bot: Arc<Mutex<Bot>>,
        mut queue: mpsc::UnboundedReceiver<Fetched>,
        stop: CancellationToken,
    ) {
        let mut jobs = JoinSet::new();
        let id = bot.lock().unwrap_or_else(PoisonError::into_inner).id;
        let mut writer = JoinSet::new();
        let receipts = self
            .inbox
            .receipts
            .open(self.cache.home(), id, &mut writer)
            .await;
        let worker = Worker {
            core: Arc::clone(&self),
            api,
            bot,
            stop,
            semaphore: Arc::new(Semaphore::new(self.settings.max_concurrent_updates)),
        };
        // One retry on connection, then only retries triggered by new holds.
        self.inbox.arrival.notify_one();
        let mut lanes = HashMap::<_, mpsc::UnboundedSender<Item>>::new();
        let mut roots = Roots::default();
        loop {
            let update = tokio::select! {
                update=queue.recv()=>match update{
                    Some(Fetched::Update(update))=>update,
                    Some(Fetched::Settle(barrier))=>{
                        lanes.clear();
                        let delivered=finish(&mut jobs).await;
                        self.redispatch(&worker.stop).await;
                        let _ack=barrier.send(delivered);
                        continue;
                    }
                    None=>break,
                },
                ()=self.inbox.arrival.notified(), if !worker.stop.is_cancelled()=>{
                    self.redispatch(&worker.stop).await;
                    continue;
                }
            };
            let completion = Dispatch(Arc::clone(&self.inbox.dispatched));
            let Some(claim) = update["update_id"]
                .as_i64()
                .and_then(|id| receipts.claim(id))
            else {
                continue;
            };
            let observed = super::incoming::platform_event(&update)
                .is_some_and(|(event, source)| self.gateway.platform_event(event, source));
            let Some(update) = self.prepare_update(update, observed).await else {
                if observed {
                    claim.complete();
                }
                continue;
            };
            let lane = update.lane();
            let key = lane.as_ref().map(|l| (l.chat, l.topic));
            let item = Item {
                completion,
                update,
                claim,
                root: lane
                    .filter(|l| l.private_root)
                    .map(|l| roots.register(l.chat)),
                sequence: NEXT.fetch_add(1, Ordering::Relaxed),
            };
            let item = if let Some(sender) = key.and_then(|k| lanes.get(&k)) {
                match sender.send(item) {
                    Ok(()) => continue,
                    Err(err) => err.0,
                }
            } else {
                item
            };
            while let Some(result) = jobs.try_join_next() {
                if let Err(error) = result {
                    warn!("Telegram update handler stopped: {error}");
                }
            }
            if lanes.len() >= 512 {
                lanes.retain(|_, sender| !sender.is_closed());
            }
            let (sender, receiver) = mpsc::unbounded_channel();
            if sender.send(item).is_ok() {
                if let Some(key) = key {
                    lanes.insert(key, sender);
                }
                jobs.spawn(worker.clone().lane(receiver));
            }
        }
        drop(lanes);
        drop(receipts);
        finish(&mut jobs).await;
        finish(&mut writer).await;
    }

    async fn admit(&self, event: &mut MessageEvent) -> Admission {
        let src = &event.source;
        if self.settings.auto_transfer
            && src.chat_kind == crate::ChatKind::Direct
            && is_outside_topics(src)
            && event.kind != MessageKind::Command
            && !crate::text::caption_is_command(&event.text)
            && !(event.allow_gateway_control
                && event.text.trim().eq_ignore_ascii_case("restart gateway"))
            && self.gateway.telegram_authorized(
                src.user_id.as_deref().unwrap_or_default(),
                src.chat_kind,
                &src.chat_id,
                src.is_bot,
                None,
                self.gates().await.senders.allow_bots,
            ) != Some(false)
            && let Some((thread, created)) = self.gateway.telegram_topic_transfer(src).await
        {
            if created {
                event.source.message_id = None;
                event.reply_anchor_override = Some(String::new());
            }
            self.move_to_topic(event, thread).await;
        }
        self.gateway.admit_message(event.clone())
    }

    /// Puts a direct message from outside the topics into the one where its conversation goes on.
    async fn recover_topic(&self, event: &mut MessageEvent) {
        let src = &event.source;
        if self.settings.auto_transfer
            || src.chat_kind != crate::ChatKind::Direct
            || !is_outside_topics(src)
        {
            return;
        }
        if let Some(thread) = self.gateway.telegram_topic_recovery(src).await
            && src.thread_id.as_ref() != Some(&thread)
        {
            self.move_to_topic(event, thread).await;
        }
    }

    /// The message also gets the name, the skill and the prompt of the topic, as if it was written there.
    async fn move_to_topic(&self, event: &mut MessageEvent, thread: String) {
        event.channel_prompt = [&thread, &event.source.chat_id]
            .into_iter()
            .filter_map(|id| self.settings.gates.prompts.get(id))
            .map(|value| crate::python::strip(value))
            .find(|value| !value.is_empty())
            .map(str::to_owned);
        event.source.thread_id = Some(thread);
        event.source.chat_topic = None;
        event.auto_skill = None;
        self.bind_topic(event, None).await;
    }

    async fn redispatch(&self, stop: &CancellationToken) {
        let mut arrivals = std::mem::take(
            &mut self
                .inbox
                .held
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .queue,
        );
        if !arrivals.is_empty() {
            warn!(target:super::runtime::LOG,"[Telegram] Redispatching {} held inbound message(s)",arrivals.len());
        }
        while let Some(mut envelope) = arrivals.pop_front() {
            if stop.is_cancelled() || self.admit(&mut envelope.event).await == Admission::Retry {
                let reason = if stop.is_cancelled() {
                    "redispatch-interrupted"
                } else {
                    tracing::error!(target:super::runtime::LOG,"[Telegram] Failed to redispatch held inbound ({} chars); re-holding",envelope.event.text.chars().count());
                    "redispatch-failed"
                };
                self.inbox.hold(envelope, false, reason);
                for other in arrivals {
                    self.inbox.hold(other, false, reason);
                }
                break;
            }
        }
    }
}

/// The main chat has no topic, or the topic "General" with the number 1.
fn is_outside_topics(source: &crate::SessionSource) -> bool {
    matches!(source.thread_id.as_deref(), None | Some("" | "1"))
}

async fn finish(tasks: &mut JoinSet<()>) -> bool {
    let mut completed = true;
    while let Some(result) = tasks.join_next().await {
        if let Err(error) = result {
            warn!("Telegram inbound worker stopped: {error}");
            completed = false;
        }
    }
    completed
}

impl Worker {
    async fn dispatch(&self, mut envelope: Envelope) {
        if self.stop.is_cancelled()
            || self.core.admit(&mut envelope.event).await == Admission::Retry
        {
            let reason = if envelope.event.kind == MessageKind::Photo {
                "photo-batch-flush"
            } else {
                "text-batch-flush"
            };
            self.core.inbox.hold(envelope, true, reason);
        }
    }

    async fn flush(&self, batches: &Mutex<Batches>) {
        let ready = batches
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .ready(Instant::now());
        for (family, envelope) in ready {
            family.log(&self.core, &envelope.event).await;
            self.dispatch(envelope).await;
        }
    }

    async fn lane(self, mut queue: mpsc::UnboundedReceiver<Item>) {
        let batches = self.core.inbox.batches();
        loop {
            let due = batches.lock().unwrap_or_else(PoisonError::into_inner).due();
            let wake = due.unwrap_or_else(|| Instant::now() + Duration::from_secs(30));
            tokio::select! {
                item=queue.recv()=>{
                    let Some(item)=item else{break;};
                    self.handle(item,&batches).await;
                }
                ()=sleep_until(wake)=>{
                    if due.is_none(){
                        // Close before the last read to avoid losing a racing send
                        // between an idle check and this task's exit.
                        queue.close();
                        while let Some(item)=queue.recv().await{self.handle(item,&batches).await;}
                        break;
                    }
                    self.flush(&batches).await;
                }
            }
        }
        // A restart marker closes the lanes without fencing delivery.
        // Keep the original debounce deadline until disconnect intervenes.
        loop {
            let Some(due) = batches.lock().unwrap_or_else(PoisonError::into_inner).due() else {
                break;
            };
            if self
                .stop
                .run_until_cancelled(sleep_until(due))
                .await
                .is_none()
            {
                break;
            }
            self.flush(&batches).await;
        }
        let inbox = &self.core.inbox;
        let mut held = inbox.held.lock().unwrap_or_else(PoisonError::into_inner);
        let events = batches
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .salvage();
        for (event, reason) in events {
            inbox.insert(&mut held, event, true, reason);
        }
    }

    async fn handle(&self, item: Item, batches: &Mutex<Batches>) {
        let mut work = Box::pin(self.prepare_and_dispatch(item, batches));
        loop {
            let deadline = batches.lock().unwrap_or_else(PoisonError::into_inner).due();
            let Some(due) = deadline else {
                return work.await;
            };
            tokio::select! {
                biased;
                ()=sleep_until(due)=>{
                    self.flush(batches).await;
                }
                ()=&mut work=>return,
            }
        }
    }

    async fn prepare_and_dispatch(&self, mut item: Item, batches: &Mutex<Batches>) {
        // Never consume a concurrency permit waiting for another lane.
        if let Some(previous) = item.root.as_mut().and_then(|root| root.previous.as_mut()) {
            previous.closed().await;
        }
        let Ok(_permit) = self.semaphore.acquire().await else {
            return;
        };
        let Item {
            update,
            claim,
            sequence,
            root: _root,
            completion: _completion,
        } = item;
        let (prepared, gates) = match update {
            Update::Inline(query) => {
                if let Some((form, authorized)) = self.core.inline(&query).await {
                    claim.complete();
                    if self.api.call("answerInlineQuery", &form).await.is_err() {
                        let answer = if authorized { "answer" } else { "empty answer" };
                        tracing::debug!(target:super::runtime::LOG,"[Telegram] inline picker {answer} failed");
                    }
                }
                return;
            }
            Update::Callback(query) => {
                self.core.callback(&self.api, &query).await;
                claim.complete();
                return;
            }
            Update::Message(prepared, gates) => (prepared, gates),
        };
        if prepared.accepts_code()
            && self
                .core
                .consume_vault_code_reply(&self.api, &prepared.raw)
                .await
        {
            claim.complete();
            return;
        }
        let original_message = prepared.original_message;
        let sender = prepared.raw["from"]["id"].as_i64().map(|id| id.to_string());
        let carries = ["photo", "document", "video", "video_note", "voice", "audio"]
            .iter()
            .any(|field| !prepared.raw[*field].is_null());
        let continues = batches
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .continues(&prepared.raw);
        let result = {
            let mut routing = self
                .core
                .inbox
                .routing
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let mut bot = self.bot.lock().unwrap_or_else(PoisonError::into_inner);
            routing.admit(&mut bot, &gates, prepared, continues)
        };
        let Some(mut incoming) = result else {
            claim.complete();
            return;
        };
        if incoming.check_voice {
            if self
                .core
                .spoken(&self.api, &mut incoming.event, &gates)
                .await
            {
                incoming.observed = false;
                incoming.event.reply_expected = Some(true);
            } else if !incoming.observed {
                claim.complete();
                return;
            }
        }
        Box::pin(self.deliver(
            incoming,
            batches,
            sequence,
            original_message,
            carries,
            sender.as_deref(),
        ))
        .await;
        claim.complete();
    }

    async fn deliver(
        &self,
        mut incoming: Incoming,
        batches: &Mutex<Batches>,
        sequence: u64,
        original_message: bool,
        carries: bool,
        sender: Option<&str>,
    ) {
        let album = incoming.message.media_group_id.clone();
        let event = &mut incoming.event;
        self.core
            .bind_topic(
                event,
                incoming
                    .message
                    .forum_topic_created
                    .as_ref()
                    .map(|topic| topic.name.as_str()),
            )
            .await;
        if !incoming.observed {
            self.core.recover_topic(event).await;
        }
        let original_kind = event.kind;
        self.restore_reply(event, !incoming.observed).await;
        if incoming.observed {
            if media::attachment(event.kind) {
                self.core.context_media(&self.api, event, false).await;
            }
            self.core.gateway.observe_message(incoming.event);
        } else {
            if original_kind == MessageKind::Command
                || (original_message && original_kind == MessageKind::Text && !incoming.immediate)
            {
                let chat = &incoming.message.chat;
                self.core
                    .forum_menu(&self.api, chat.id, chat.is_forum == Some(true))
                    .await;
            }
            let caption = event.text.clone();
            if media::attachment(original_kind) {
                batches
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .hold_media(
                        event,
                        album.as_deref(),
                        carries && sender == event.user_id.as_deref() && !incoming.immediate,
                    );
                if event.attachments.is_empty() {
                    self.core.attach(&self.api, event).await;
                }
            }
            let kind = original_kind;
            let mut envelope = Envelope {
                sequence,
                event: incoming.event,
            };
            if incoming.immediate
                || kind == MessageKind::Sticker
                || kind == MessageKind::Command && envelope.event.text.chars().count() < 4000
            {
                self.dispatch(envelope).await;
            } else {
                let caption = if carries && sender == envelope.event.user_id.as_deref() {
                    batches
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .absorb(&mut envelope, caption)
                } else {
                    caption
                };
                if let Some(event) = self.core.inbox.enqueue(
                    batches,
                    envelope,
                    album,
                    caption,
                    self.core.settings.batching,
                    self.stop.is_cancelled(),
                ) {
                    self.dispatch(event).await;
                }
            }
        }
    }

    async fn restore_reply(&self, event: &mut MessageEvent, addressed: bool) {
        let Some(reply) = event.reply_to.as_mut() else {
            return;
        };
        let Some(id) = reply.message_id.as_deref() else {
            return;
        };
        let chat = &event.source.chat_id;
        if reply.text.as_ref().is_none_or(String::is_empty) {
            reply.text = self.core.output.index.lookup(chat, id).await;
        }
        if addressed && matches!(event.kind, MessageKind::Text | MessageKind::Command) {
            event.telegram_typed_text = Some(event.text.trim().into());
            event.attachments = self.core.output.index.lookup_media(chat, id).await;
            if event.attachments.is_empty() {
                self.core.context_media(&self.api, event, true).await;
            }
        }
    }
}

#[cfg(test)]
mod tests;
