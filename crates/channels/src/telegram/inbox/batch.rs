//! Merge only input that belongs to the same sender and destination.

use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use indexmap::IndexMap;
use serde_json::Value;
use tokio::time::Instant;

use crate::telegram::settings::Batching;
use crate::{MessageEvent, MessageKind, text::caption_is_command};

#[derive(Hash, PartialEq, Eq, Clone)]
pub(super) enum Family {
    Text,
    Photos,
    Album(String),
}

#[derive(Hash, PartialEq, Eq, Clone)]
struct Key {
    sender: Option<String>,
    topic: Option<String>,
    family: Family,
}

impl Family {
    pub(super) async fn log(&self, core: &crate::telegram::Core, event: &MessageEvent) {
        use crate::telegram::runtime::LOG;
        if matches!(self, Self::Album(_)) {
            return;
        }
        let settings = &core.settings;
        let profile = match settings.output.profile.as_deref() {
            None | Some("default") => "main",
            Some("main") => "main~",
            Some(name) => name,
        };
        let source = &event.source;
        let config = settings.batching;
        let direct = source.chat_kind == crate::ChatKind::Direct;
        let mut key = format!(
            "agent:{profile}:telegram:{}:{}",
            source.chat_kind.as_str(),
            source.chat_id
        );
        if let Some(topic) = &source.thread_id {
            let shared = direct
                && config.shared_dm
                && !settings.direct.iter().any(|chat| {
                    chat.id == source.chat_id
                        && chat
                            .topics
                            .iter()
                            .any(|v| crate::python::json_str(&v["thread_id"]) == *topic)
                });
            if !shared || matches!(self, Self::Text) {
                key.push_str(if shared { ":thread:" } else { ":" });
                key.push_str(topic);
            }
        }
        if !direct
            && config.group_per_user
            && !source.shared_session
            && (source.thread_id.is_none() || config.thread_per_user)
            && let Some(user) = &source.user_id
        {
            key.push(':');
            key.push_str(user);
        }
        if let Some(actor) = event
            .user_id
            .as_ref()
            .or(source.user_id.as_ref())
            .filter(|s| !s.is_empty())
        {
            key.push_str(":from:");
            key.push_str(actor);
        }
        if matches!(self, Self::Text) {
            let hash = crate::log::hash_for_log(core.cache.home(), &key).await;
            tracing::info!(target:LOG,"[Telegram] Flushing text batch {hash} ({} chars)",event.text.chars().count());
        } else {
            tracing::info!(target:LOG,"[Telegram] Flushing photo batch {key}:photo-burst with {} image(s)",event.attachments.len());
        }
    }
}

pub(super) struct Envelope {
    pub sequence: u64,
    pub event: MessageEvent,
}

struct MediaPending(Arc<AtomicUsize>);
impl MediaPending {
    fn track(counter: &Arc<AtomicUsize>) -> Self {
        counter.fetch_add(1, Ordering::Release);
        Self(Arc::clone(counter))
    }
}
impl Drop for MediaPending {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Release);
    }
}

struct Pending {
    _media: Option<MediaPending>,
    delivery: Envelope,
    caption: String,
    deadline: Instant,
    last: usize,
}

pub(super) struct Batches {
    media: Arc<AtomicUsize>,
    entries: IndexMap<Key, Pending>,
}

fn caption(current: &str, other: &str) -> String {
    if current.is_empty() {
        return other.to_owned();
    }
    if other.is_empty()
        || current
            .split("\n\n")
            .any(|part| crate::python::strip(part) == crate::python::strip(other))
    {
        return current.to_owned();
    }
    crate::python::strip(&format!("{current}\n\n{other}")).to_owned()
}

fn command_first(current: &str, other: &str) -> String {
    if caption_is_command(other) && !caption_is_command(current) {
        caption(other, current)
    } else {
        caption(current, other)
    }
}

fn note<'a>(event: &'a MessageEvent, body: &str) -> &'a str {
    if event.attachments.is_empty() {
        event
            .text
            .strip_prefix(body)
            .unwrap_or_default()
            .trim_start_matches('\n')
    } else {
        ""
    }
}

fn with_note(mut text: String, note: &str) -> String {
    if !note.is_empty() {
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        text.push_str(note);
    }
    text
}

fn combine(target: &mut MessageEvent, mut next: MessageEvent) {
    target.absorb_reply_expected(next.reply_expected);
    target
        .media_text_inlined
        .resize(target.attachments.len(), None);
    next.media_text_inlined.resize(next.attachments.len(), None);
    target
        .media_text_inlined
        .append(&mut next.media_text_inlined);
    target.attachments.append(&mut next.attachments);
}

impl Pending {
    fn extend(&mut self, next: MessageEvent, body: &str, text: bool) {
        let event = &mut self.delivery.event;
        self.last = next.text.chars().count();
        if text {
            if !next.text.is_empty() {
                if event.telegram_typed_text.is_some() || next.telegram_typed_text.is_some() {
                    let typed = |e: &MessageEvent| {
                        e.telegram_typed_text
                            .as_deref()
                            .unwrap_or(&e.text)
                            .trim()
                            .to_owned()
                    };
                    event.telegram_typed_text = Some(
                        [typed(event), typed(&next)]
                            .into_iter()
                            .filter(|v| !v.is_empty())
                            .collect::<Vec<_>>()
                            .join("\n"),
                    );
                    event.telegram_replied_voice |= next.telegram_replied_voice;
                }
                if !event.text.is_empty() {
                    event.text.push('\n');
                }
                event.text.push_str(&next.text);
            }
        } else {
            let note = note(&next, body);
            self.caption = with_note(command_first(&self.caption, body), note);
            event.text = with_note(
                caption(&event.text, if note.is_empty() { &next.text } else { body }),
                note,
            );
        }
        combine(event, next);
        if !text
            && caption_is_command(&self.caption)
            && event.media_text_inlined.contains(&Some(true))
        {
            event.text.clone_from(&self.caption);
            event
                .media_text_inlined
                .iter_mut()
                .flatten()
                .for_each(|flag| *flag = false);
        }
    }

    fn delay(&self, kind: &Family, timers: Batching) -> Duration {
        match kind {
            Family::Album(_) => timers.album,
            Family::Photos => timers.media,
            Family::Text if self.last >= 4000 => timers.split,
            Family::Text => match self.delivery.event.text.chars().count() {
                ..=320 => timers.text.min(Duration::from_millis(180)),
                321..=1024 => timers.text.min(Duration::from_millis(240)),
                _ => timers.text,
            },
        }
    }
}

impl Batches {
    pub fn new(media: Arc<AtomicUsize>) -> Self {
        Self {
            entries: IndexMap::new(),
            media,
        }
    }

    pub fn continues(&self, raw: &Value) -> bool {
        // A caption or attachment cannot extend a split text command.
        if raw["text"].as_str().is_none_or(str::is_empty) {
            return false;
        }
        let sender = raw["from"]["id"].as_i64().map(|id| id.to_string());
        self.entries.iter().any(|(key, entry)| {
            key.family == Family::Text
                && key.sender == sender
                && entry.delivery.event.kind == MessageKind::Command
                && entry.last >= 4000
        })
    }

    pub fn due(&self) -> Option<Instant> {
        self.entries.values().map(|entry| entry.deadline).min()
    }

    pub fn ready(&mut self, now: Instant) -> Vec<(Family, Envelope)> {
        let keys: Vec<_> = self
            .entries
            .iter()
            .filter(|(_, entry)| entry.deadline <= now)
            .map(|(key, _)| key.clone())
            .collect();
        keys.into_iter()
            .filter_map(|key| {
                self.entries
                    .shift_remove(&key)
                    .map(|entry| (key.family, entry.delivery))
            })
            .collect()
    }

    pub fn salvage(&mut self) -> impl Iterator<Item = (Envelope, &'static str)> + use<> {
        std::mem::take(&mut self.entries)
            .into_iter()
            .map(|(key, entry)| {
                (
                    entry.delivery,
                    match key.family {
                        Family::Text => "text-batch-teardown",
                        Family::Photos => "photo-batch-teardown",
                        Family::Album(_) => "media-group-teardown",
                    },
                )
            })
    }

    fn comment_key(&self, event: &MessageEvent) -> Option<Key> {
        let key = Key {
            sender: event.user_id.clone(),
            topic: event.source.thread_id.clone(),
            family: Family::Text,
        };
        let entry = self.entries.get(&key)?;
        let pending = &entry.delivery.event;
        (key.sender.as_ref().is_some_and(|s| !s.is_empty())
            && pending.kind == MessageKind::Text
            && pending.attachments.is_empty()
            && !matches!(event.kind, MessageKind::Text | MessageKind::Command))
        .then_some(key)
    }

    pub fn hold_media(&mut self, event: &MessageEvent, album: Option<&str>, pair: bool) {
        if let Some(group) = album
            && let Some(entry) = self.entries.get_mut(&Key {
                sender: event.user_id.clone(),
                topic: event.source.thread_id.clone(),
                family: Family::Album(group.into()),
            })
        {
            entry.deadline += Duration::from_secs(8);
        }
        if !pair {
            return;
        }
        if let Some(key) = self.comment_key(event)
            && let Some(entry) = self.entries.get_mut(&key)
        {
            entry.deadline += Duration::from_secs(8);
        }
    }

    pub fn absorb(&mut self, incoming: &mut Envelope, mut body: String) -> String {
        let event = &mut incoming.event;
        if let Some(key) = self.comment_key(event)
            && let Some(text) = self.entries.shift_remove(&key)
        {
            let comment = text.delivery.event;
            incoming.sequence = text.delivery.sequence;
            body = command_first(&comment.text, &body);
            event.text = command_first(&comment.text, &event.text);
            if event.reply_to.is_none() {
                event.reply_to = comment.reply_to;
            }
            event.absorb_reply_expected(comment.reply_expected);
        }
        body
    }

    pub fn add(
        &mut self,
        incoming: Envelope,
        album: Option<String>,
        body: String,
        timers: Batching,
    ) -> Option<Envelope> {
        let event = &incoming.event;
        let mut key = Key {
            sender: event.user_id.clone(),
            topic: event.source.thread_id.clone(),
            family: Family::Text,
        };
        if event.telegram_typed_text.is_none()
            && !matches!(event.kind, MessageKind::Text | MessageKind::Command)
        {
            key.family = if let Some(group) = album {
                Family::Album(group)
            } else if event.kind == MessageKind::Photo && !event.attachments.is_empty() {
                Family::Photos
            } else {
                return Some(incoming);
            };
        }
        let now = Instant::now();
        let last = event.text.chars().count();
        let entry = match self.entries.entry(key.clone()) {
            indexmap::map::Entry::Occupied(slot) => {
                let pending = slot.into_mut();
                pending.extend(incoming.event, &body, key.family == Family::Text);
                pending
            }
            indexmap::map::Entry::Vacant(slot) => slot.insert(Pending {
                _media: (key.family != Family::Text).then(|| MediaPending::track(&self.media)),
                caption: {
                    let suffix = note(event, &body);
                    with_note(body, suffix)
                },
                delivery: incoming,
                deadline: now,
                last,
            }),
        };
        entry.deadline = now
            .checked_add(entry.delay(&key.family, timers))
            .unwrap_or(now);
        None
    }
}

#[test]
fn hermes_album_deduplicates_each_caption() {
    assert_eq!(caption(&caption("A", "B"), " A "), "A\n\nB");
}
