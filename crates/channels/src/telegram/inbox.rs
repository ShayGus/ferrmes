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
    incoming::{Prepared, Routing},
    settings::Batching,
};
use batch::{Batches, Envelope};
use receipts::{Claim, Receipts};

static NEXT: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
struct Held {
    queue: VecDeque<Envelope>,
    successor: Weak<Inbox>,
}

#[derive(Default)]
pub(super) struct Inbox {
    pub(super) dispatched: Arc<AtomicU64>,
    held: Mutex<Held>,
    arrival: Notify,
    routing: Mutex<Routing>,
    media: Arc<AtomicUsize>,
}

impl Inbox {
    fn hold(&self, envelope: Envelope, wake: bool) {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(next) = held.successor.upgrade() {
            drop(held);
            next.hold(envelope, wake);
            return;
        }
        let queued = &mut held.queue;
        if queued.len() >= 64 {
            queued.pop_front();
            warn!("Telegram held inbound queue full, dropping oldest event");
        }
        let pos = queued.partition_point(|e| e.sequence < envelope.sequence);
        queued.insert(pos, envelope);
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
        predecessor.successor = Arc::downgrade(self);
        for event in predecessor.queue.drain(..) {
            self.hold(event, false);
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
        batches: &mut Batches,
        envelope: Envelope,
        album: Option<String>,
        caption: String,
        timers: Batching,
        stopped: bool,
    ) -> Option<Envelope> {
        if stopped {
            self.hold(envelope, true);
            None
        } else {
            batches.add(envelope, album, caption, timers)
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
    fn lane(&self) -> Lane {
        let (message, topic) = match self {
            Self::Message(item, _) => (&item.raw, item.topic),
            Self::Inline(query) | Self::Callback(query) => (&query["message"], None),
        };
        let chat = message["chat"]["id"].as_i64().unwrap_or(0);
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
        Lane {
            chat,
            topic,
            private_root,
        }
    }
}

impl Core {
    async fn prepare_update(&self, mut update: Value) -> Option<Update> {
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
        let Ok(prepared) = routing.prepare(&gates, &mut update, &|user, kind, chat| {
            self.gateway.is_sender_authorized(user, kind, chat)
        }) else {
            warn!("Ignoring malformed Telegram update");
            return None;
        };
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
        let receipts = Receipts::open(self.cache.home(), id, &mut writer).await;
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
                        self.redispatch(&worker.stop);
                        let _ack=barrier.send(delivered);
                        continue;
                    }
                    None=>break,
                },
                ()=self.inbox.arrival.notified(), if !worker.stop.is_cancelled()=>{
                    self.redispatch(&worker.stop);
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
            let Some(update) = self.prepare_update(update).await else {
                continue;
            };
            let lane = update.lane();
            let key = (lane.chat, lane.topic);
            let item = Item {
                completion,
                update,
                claim,
                root: lane.private_root.then(|| roots.register(lane.chat)),
                sequence: NEXT.fetch_add(1, Ordering::Relaxed),
            };
            let item = if let Some(sender) = lanes.get(&key) {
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
                lanes.insert(key, sender);
                jobs.spawn(worker.clone().lane(receiver));
            }
        }
        drop(lanes);
        drop(receipts);
        finish(&mut jobs).await;
        finish(&mut writer).await;
    }

    fn redispatch(&self, stop: &CancellationToken) {
        let mut arrivals = std::mem::take(
            &mut self
                .inbox
                .held
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .queue,
        );
        while let Some(envelope) = arrivals.pop_front() {
            if stop.is_cancelled()
                || self.gateway.admit_message(envelope.event.clone()) == Admission::Retry
            {
                self.inbox.hold(envelope, false);
                for other in arrivals {
                    self.inbox.hold(other, false);
                }
                break;
            }
        }
    }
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
    fn dispatch(&self, envelope: Envelope) {
        if self.stop.is_cancelled()
            || self.core.gateway.admit_message(envelope.event.clone()) == Admission::Retry
        {
            self.core.inbox.hold(envelope, true);
        }
    }

    async fn lane(self, mut queue: mpsc::UnboundedReceiver<Item>) {
        let mut batches = Batches::new(Arc::clone(&self.core.inbox.media));
        loop {
            let due = batches.due();
            let wake = due.unwrap_or_else(|| Instant::now() + Duration::from_secs(30));
            tokio::select! {
                item=queue.recv()=>{
                    let Some(item)=item else{break;};
                    Box::pin(self.handle(item,&mut batches)).await;
                }
                ()=sleep_until(wake)=>{
                    if due.is_none(){
                        // Close before the last read to avoid losing a racing send
                        // between an idle check and this task's exit.
                        queue.close();
                        while let Some(item)=queue.recv().await{Box::pin(self.handle(item,&mut batches)).await;}
                        break;
                    }
                    for envelope in batches.ready(Instant::now()){self.dispatch(envelope);}
                }
            }
        }
        // A restart marker closes the lanes without fencing delivery.
        // Keep the original debounce deadline until disconnect intervenes.
        while let Some(due) = batches.due() {
            if self
                .stop
                .run_until_cancelled(sleep_until(due))
                .await
                .is_none()
            {
                break;
            }
            for envelope in batches.ready(Instant::now()) {
                self.dispatch(envelope);
            }
        }
        for envelope in batches.drain() {
            self.dispatch(envelope);
        }
    }

    async fn handle(&self, mut item: Item, batches: &mut Batches) {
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
                if self.core.inline(&self.api, &query).await {
                    claim.complete();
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
        let sender = prepared.raw["from"]["id"].as_i64().map(|id| id.to_string());
        let carries = ["photo", "document", "video", "video_note", "voice", "audio"]
            .iter()
            .any(|field| !prepared.raw[*field].is_null());
        let continues = batches.continues(&prepared.raw);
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
        self.restore_reply(event).await;
        if incoming.observed {
            if media::attachment(event.kind) {
                self.core.attach(&self.api, event, true).await;
            }
            self.core.gateway.observe_message(incoming.event);
        } else {
            if matches!(event.kind, MessageKind::Text | MessageKind::Command) {
                let chat = &incoming.message.chat;
                self.core
                    .forum_menu(&self.api, chat.id, chat.is_forum == Some(true))
                    .await;
            }
            let caption = event.text.clone();
            if media::attachment(event.kind) {
                batches.hold_media(
                    event,
                    album.as_deref(),
                    carries && sender == event.user_id && !incoming.immediate,
                );
                let download = async {
                    if event.attachments.is_empty() {
                        self.core.attach(&self.api, event, false).await;
                    }
                };
                tokio::pin!(download);
                loop {
                    let Some(due) = batches.due() else {
                        download.await;
                        break;
                    };
                    tokio::select! {
                        biased;
                        ()=sleep_until(due)=>for envelope in batches.ready(Instant::now()){self.dispatch(envelope);},
                        ()=&mut download=>break,
                    }
                }
            }
            let kind = event.kind;
            let mut envelope = Envelope {
                sequence,
                event: incoming.event,
            };
            if incoming.immediate
                || kind == MessageKind::Sticker
                || kind == MessageKind::Command && envelope.event.text.chars().count() < 4000
            {
                self.dispatch(envelope);
            } else {
                let caption = if carries && sender == envelope.event.user_id {
                    batches.absorb(&mut envelope, caption)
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
                    self.dispatch(event);
                }
            }
        }
        claim.complete();
    }

    async fn restore_reply(&self, event: &mut MessageEvent) {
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
        if matches!(event.kind, MessageKind::Text | MessageKind::Command) {
            event.attachments = self.core.output.index.lookup_media(chat, id).await;
        }
    }
}

#[cfg(test)]
mod tests;
