//! Messages that belong together: the parts of a long text, the photos of an album, and a question with the photo that
//! comes just after it. The adapter waits a moment, and makes one message for the agent from them.
//!
//! Python keeps the messages that wait and their timers. Nothing else runs there between two steps of a function here,
//! see [`Rule::in_step`].

use serde_json::{Value, json};

use super::{
    ADAPTER, Done,
    adapter::{Adapter, settings},
    message::{Message, fields, needs},
    received::{change, with_note},
};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    access::is_command,
    delivery::with_caption,
    python::strip,
    rules::{
        Call, Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::{Object, is_true, is_word, to_text},
    },
};

const GROUP: &str = "plugins.platforms.telegram.telegram_media_group";
const PAIRS: &str = "plugins.platforms.telegram.telegram_text_photo_pairing";
/// The notes of one file in its event. They stay when the same text of two files becomes one.
const NOTES: &str = "_telegram_item_notes";
/// The text of a file without the content of the file.
const CAPTION: &str = "_telegram_caption_text";
/// The text that a person wrote, without the notes about an answered message.
const TYPED: &str = "_telegram_typed_text";
const TYPED_TO_VOICE: &str = "_telegram_replied_voice_typed_text";
const CLAIMS: &str = "_photo_text_claims";
/// What an event says about the message that it answers.
const REPLY: [&str; 5] = [
    "reply_to_message_id",
    "reply_to_text",
    "reply_to_author_id",
    "reply_to_author_name",
    "reply_to_is_own_message",
];

type Flags = Vec<Option<bool>>;

/// Some fields of an object with one step of Python. A missing one is `null`.
pub(super) async fn read<const N: usize>(object: &Live<'_>, names: [&str; N]) -> Done<[Value; N]> {
    let steps = names.map(|name| {
        let (object, name) = match name.rsplit_once('.') {
            Some((path, name)) => (get(&json!(object), path), name),
            None => (json!(object), name),
        };
        get(&object, name)
    });
    let found: Vec<Value> = object.function("builtins:list", [steps.to_vec()]).await?;
    found.try_into().map_err(|_| for_python())
}

fn get(object: &Value, name: &str) -> Value {
    json!({(NEW.as_str()): "builtins:getattr", "args": [object, name, null], "named": {}})
}

fn text_of(value: Value) -> Done<Option<String>> {
    match value {
        Value::Null => Ok(None),
        Value::String(text) => Ok(Some(text)),
        _ => Err(for_python()),
    }
}

fn flags_of(value: Value, files: &Value) -> Done<Flags> {
    let mut flags: Flags = serde_json::from_value(value).unwrap_or_default();
    let files = files.as_array().ok_or_else(for_python)?.len();
    flags.resize(files.max(flags.len()), None);
    Ok(flags)
}

/// The text of an event, and what belongs to its file.
struct Item {
    text: Option<String>,
    /// The text without the content of the file, if the text has this content.
    caption: Option<String>,
    notes: Vec<String>,
    flags: Flags,
}

impl Item {
    async fn of(event: &Live<'_>) -> Done<Self> {
        let names = ["text", CAPTION, NOTES, "media_text_inlined", "media_urls"];
        let [text, caption, notes, flags, files] = read(event, names).await?;
        Ok(Self {
            text: text_of(text)?,
            caption: text_of(caption)?,
            notes: serde_json::from_value(notes).unwrap_or_default(),
            flags: flags_of(flags, &files)?,
        })
    }

    fn caption(&self) -> &str {
        self.caption
            .as_deref()
            .or(self.text.as_deref())
            .unwrap_or_default()
    }

    /// Adds one text of this event to `text`. Two equal texts become one, but each file keeps its notes.
    fn added_to(&self, text: Option<String>, own: &str) -> Option<String> {
        added(text, &self.notes, own)
    }
}

fn added(mut text: Option<String>, notes: &[String], own: &str) -> Option<String> {
    let mut caption = own;
    let mut kept = Vec::new();
    for note in notes.iter().rev() {
        if let Some(rest) = caption.strip_suffix(&**note).filter(|_| !note.is_empty()) {
            caption = rest.trim_end_matches('\n');
            kept.push(note);
        }
    }
    if !caption.is_empty() {
        text = Some(with_caption(text.as_deref().unwrap_or_default(), caption));
    }
    for note in kept.into_iter().rev() {
        text = Some(with_note(text.as_deref().unwrap_or_default(), note));
    }
    text
}

/// Both texts with the command first. A command in the middle of a text is no command.
fn command_first(text: &str, next: &str) -> Option<String> {
    (!text.is_empty() && is_command(next) && !is_command(text)).then(|| with_caption(next, text))
}

/// The comment of a person, and then the text of the file. A command stays at the start.
fn with_comment(comment: &str, caption: Option<&str>) -> String {
    match caption.filter(|caption| !caption.is_empty()) {
        None => comment.to_owned(),
        Some(caption) if is_command(caption) => with_caption(caption, comment),
        Some(caption) => with_caption(comment, caption),
    }
}

/// The text that a person wrote in this event.
async fn typed(event: &Live<'_>) -> Done<(String, bool)> {
    let [spoken, typed, text] = read(event, [TYPED_TO_VOICE, TYPED, "text"]).await?;
    let (spoken, typed, text) = (text_of(spoken)?, text_of(typed)?, text_of(text)?);
    let is_to_voice = spoken.is_some();
    let typed = spoken
        .or(typed)
        .unwrap_or_else(|| strip(text.as_deref().unwrap_or_default()).to_owned());
    Ok((typed, is_to_voice))
}

/// A kind of batch: the names of its events, of its timers and of the method that sends it.
struct Lane {
    events: &'static str,
    timers: &'static str,
    send: &'static str,
    place: &'static str,
}

const PHOTOS: Lane = Lane {
    events: "_pending_photo_batches",
    timers: "_pending_photo_batch_tasks",
    send: "_flush_photo_batch",
    place: "photo-enqueue",
};
const ALBUMS: Lane = Lane {
    events: "_media_group_events",
    timers: "_media_group_tasks",
    send: "_flush_media_group_event",
    place: "media-group-enqueue",
};

/// A batch whose time is over.
struct Batch<'a> {
    events: Live<'a>,
    timers: Live<'a>,
    key: Value,
    place: String,
}

/// What the log says about a batch.
enum Line<'a> {
    None,
    Text,
    Photos,
    Given(Live<'a>),
}

impl<'a> Adapter<'a> {
    async fn is_stopping(&self) -> Done<bool> {
        self.it.call("_should_drop_delayed_delivery", ()).await
    }

    /// Keeps an event for later. Telegram does not send it again.
    async fn keep_for_later(&self, event: &Live<'a>, place: &str) -> Done<()> {
        self.it
            .call_named("_hold_inbound_event", [event], json!({"where": place}))
            .await
    }

    /// The session that decides which events belong together. An event without a source has none.
    async fn route(&self, event: &Live<'a>) -> Done<Value> {
        if event.child("source").await?.is_none() {
            return Ok(Value::Null);
        }
        self.session(event).await
    }

    async fn session(&self, event: &Live<'a>) -> Done<Value> {
        self.it.call("_event_session_key", [event]).await
    }

    /// Finds the topic of an event at the time when it comes. A batch waits some seconds, and in this time another
    /// topic can become the newest one. `again` looks again for an event without a topic.
    async fn find_topic(&self, event: &Live<'a>, again: bool) -> Done<()> {
        let names = [
            "source.thread_id",
            "_routing_pinned",
            "_routing_unbound",
            "metadata",
        ];
        let [before, is_found, is_without, others] = read(event, names).await?;
        if is_true(&is_found) && !(again && is_true(&is_without)) {
            return Ok(());
        }
        if before.is_null() && event.child("source").await?.is_none() {
            return Ok(());
        }
        let session = others
            .get("gateway_session_key")
            .filter(|key| is_true(key))
            .and_then(to_text);
        if session.is_none_or(|session| strip(&session).is_empty()) {
            self.it.call::<()>("_apply_topic_recovery", [event]).await?;
            let now: Value = event.field("source.thread_id").await?;
            event.set("_routing_unbound", now == before).await?;
        }
        event.set("_routing_pinned", true).await
    }

    /// Adds an event to the batch with this key, or begins a new one. All events of a batch are for the same session.
    async fn add(&self, events: &Live<'a>, key: String, event: &Live<'a>) -> Done<String> {
        self.find_topic(event, false).await?;
        let session = self.route(event).await?;
        let other = format!(
            "{key}|{}",
            to_text(&session).unwrap_or_else(|| "None".to_owned())
        );
        let first = events.later("get", [&key]).await?;
        let mut is_same = true;
        if let Some(first) = &first {
            is_same = self.route(first).await? == session;
            if !is_same {
                self.find_topic(first, true).await?;
                is_same = self.route(first).await? == session;
            }
        }
        let (key, batch) = match events.later("get", [&other]).await? {
            None if is_same => (key, first),
            batch => (other, batch),
        };
        let Some(batch) = batch else {
            events.put("", &key, event).await?;
            return Ok(key);
        };
        let (old, new) = (Item::of(&batch).await?, Item::of(event).await?);
        batch.call::<()>("absorb_reply_expected", [event]).await?;
        batch.call::<()>("extend_media", [event]).await?;
        let captions = command_first(old.caption(), new.caption());
        let own = || new.added_to(Some(old.caption().to_owned()), new.caption());
        let captions = captions.or_else(own).unwrap_or_default();
        let mut text = new.added_to(old.text.clone(), new.text.as_deref().unwrap_or_default());
        let mut flags = [old.flags, new.flags].concat();
        if old.caption.is_none() && new.caption.is_none() {
            change(
                &batch,
                [("media_text_inlined", json!(flags)), ("text", json!(text))],
            )
            .await?;
            return Ok(key);
        }
        if is_command(&captions) {
            // Only one file of an album has the text. The content of the others would become a part of the command, so
            // the agent reads these files itself.
            text = Some(captions.clone());
            for flag in &mut flags {
                *flag = flag.map(|_| false);
            }
        }
        let fields = [
            ("media_text_inlined", json!(flags)),
            ("text", json!(text)),
            (CAPTION, json!(captions)),
        ];
        change(&batch, fields).await?;
        Ok(key)
    }

    /// Adds an event to its batch, and starts the time of the batch again.
    async fn wait_for_more(&self, lane: &Lane, key: String, event: &Live<'a>) -> Done<()> {
        let near = &self.it;
        near.call::<()>("_note_arrival", [event]).await?;
        if self.is_stopping().await? {
            return self.keep_for_later(event, lane.place).await;
        }
        let key = self.add(&near.part(lane.events).await?, key, event).await?;
        near.call::<()>("_accept_update", ()).await?;
        let timers = near.part(lane.timers).await?;
        if let Some(timer) = timers.later("get", [&key]).await? {
            timer.call::<()>("cancel", ()).await?;
        }
        let send = near.later(lane.send, [&key]).await?;
        let timer = near.other("asyncio:create_task").later("", [send]).await?;
        timers.put("", key, timer).await
    }

    async fn photo_key(&self, event: &Live<'a>, album: &Value) -> Done<String> {
        let session = to_text(&self.session(event).await?).ok_or_else(for_python)?;
        let person = "gateway.platforms.event:shared_sender_suffix";
        let person: String = event.function(person, [event]).await?;
        Ok(if is_true(album) {
            format!(
                "{session}{person}:album:{}",
                to_text(album).ok_or_else(for_python)?
            )
        } else {
            format!("{session}{person}:photo-burst")
        })
    }

    /// Sends a photo to its album, or to the photos that come together.
    async fn batch_photo(&self, message: &Live<'a>, album: Value, event: &Live<'a>) -> Done<()> {
        // The key comes from the person, so the person must be clear first.
        if self.it.call("_drop_unresolved", [event]).await? {
            return Ok(());
        }
        // One burst has one key, also when the question before it comes into it.
        let is_album = is_true(&album);
        let key = if is_album {
            String::new()
        } else {
            self.photo_key(event, &Value::Null).await?
        };
        self.join_comment(message, event).await?;
        if is_album {
            let album = to_text(&album).ok_or_else(for_python)?;
            self.it
                .call("_queue_media_group_event", (album, event))
                .await
        } else {
            self.it.call("_enqueue_photo_event", (key, event)).await
        }
    }

    /// Keeps the text that waits, until the file that comes just after it is here.
    pub(super) async fn hold_comment(
        &self,
        message: &Message<'a>,
        it: &Live<'a>,
        event: &Live<'a>,
    ) -> Done<()> {
        let near = &self.it;
        let mut has_file = false;
        for file in [
            "photo[file_size]",
            "document",
            "video",
            "video_note",
            "voice",
            "audio",
        ] {
            has_file |= message.has(file)?;
        }
        let person = message.get("from_user.id")?;
        if !has_file || person.is_null() {
            return Ok(());
        }
        // The key changes the topic of the event.
        let copy = near.other("copy:copy").part_of("", [event]).await?;
        let key: Value = near.call("_text_batch_key", [copy]).await?;
        let Some(text) = near.later("_pending_text_batches.get", [&key]).await? else {
            return Ok(());
        };
        let writer: Value = text.call("sender_id", ()).await?;
        let [kind, files, claim] =
            read(&text, ["message_type", "media_urls", "_photo_claim"]).await?;
        let shown = |id: &Value| to_text(id).unwrap_or_else(|| "None".to_owned());
        if shown(&writer) != shown(&person)
            || !is_word(&kind, "text")
            || is_true(&files)
            || !claim.is_null()
        {
            return Ok(());
        }
        let done = near.other("asyncio:Event").part_of("", ()).await?;
        text.set("_photo_claim", &done).await?;
        let id: Value = near.function("builtins:id", [it]).await?;
        let claims: Live<'_> = near
            .part_of("__dict__.setdefault", (CLAIMS, json!({})))
            .await?;
        claims
            .put("", id, json!({"$tuple": [key, text, done]}))
            .await
    }

    /// Moves the text that waited for this file into the event of the file. Both must be for the same topic, and the
    /// event keeps this topic.
    pub(super) async fn join_comment(&self, message: &Live<'a>, event: &Live<'a>) -> Done<()> {
        let near = &self.it;
        let Some(claims) = near.child(CLAIMS).await? else {
            return Ok(());
        };
        let id: Value = near.function("builtins:id", [message]).await?;
        let Some(claim) = claims.later("get", [id]).await? else {
            return Ok(());
        };
        let key: Value = claim.value(0).await?;
        let text = claim.item(1).await?.ok_or_else(for_python)?;
        let Some(waiting) = near.later("_pending_text_batches.get", [&key]).await? else {
            return Ok(());
        };
        let found = near.other("copy:copy").part_of("", [event]).await?;
        if !waiting.same(&text).await?
            || near.call::<Value>("_text_batch_key", [&found]).await? != key
        {
            return Ok(());
        }
        let names = ["source.thread_id", "auto_skill", "channel_prompt"];
        let [topic, skill, prompt] = read(&found, names).await?;
        let before: Value = event.field("source.thread_id").await?;
        change(
            event,
            [
                ("_routing_unbound", (topic == before).into()),
                ("source", json!(found.part("source").await?)),
                ("auto_skill", skill),
                ("channel_prompt", prompt),
                ("_routing_pinned", true.into()),
            ],
        )
        .await?;
        near.call::<()>("_pending_text_batches.pop", (&key, None::<()>))
            .await?;
        if let Some(timer) = near
            .later("_pending_text_batch_tasks.pop", (&key, None::<()>))
            .await?
        {
            timer.call::<()>("cancel", ()).await?;
        }
        let comment = text_of(text.field("text").await?)?.unwrap_or_default();
        let item = Item::of(event).await?;
        event
            .set("text", with_comment(&comment, item.text.as_deref()))
            .await?;
        if let Some(caption) = item.caption {
            event
                .set(CAPTION, with_comment(&comment, Some(&caption)))
                .await?;
        }
        event.call::<()>("absorb_reply_expected", [&text]).await?;
        let reply = read(&text, REPLY).await?;
        let own: Value = event.field("reply_to_message_id").await?;
        if !is_true(&reply[0]) || is_true(&own) {
            return Ok(());
        }
        let mut names = REPLY.into_iter();
        change(
            event,
            reply.map(|value| (names.next().unwrap_or_default(), value)),
        )
        .await
    }

    /// Sends a batch to the agent after its time. When the gateway stops at that moment, the event stays for later.
    async fn send_batch(
        &self,
        batch: &Batch<'a>,
        line: Line<'a>,
        wait: impl Future<Output = Done<()>>,
    ) -> Done<()> {
        let near = &self.it;
        let Batch {
            events,
            timers,
            key,
            place,
        } = batch;
        let this = near
            .other("asyncio:current_task")
            .later("", ())
            .await?
            .ok_or_else(for_python)?;
        let running: Live<'_> = near
            .part_of("__dict__.setdefault", ("_committed_flush_tasks", json!({})))
            .await?;
        let own = json!({"$tuple": [place, key]});
        let mut held = None;
        let work = async {
            wait.await?;
            // A newer message started the time again just now.
            if let Some(timer) = timers.later("get", [key]).await?
                && !timer.same(&this).await?
            {
                return Ok(());
            }
            let Some(event) = events.later("pop", (key, None::<()>)).await? else {
                return Ok(());
            };
            held = Some(event.clone());
            // From now on a newer message begins a new batch, and does not stop this one.
            timers.later("pop", (key, None::<()>)).await?;
            let before = running.later("get", [&own]).await?;
            running.put("", &own, &this).await?;
            if let Some(before) = before
                && !before.call::<bool>("done", ()).await?
            {
                near.function::<()>("asyncio:wait", [json!({"$set": [before]})])
                    .await?;
            }
            if self.is_stopping().await? {
                self.keep_for_later(&event, &format!("{place}-flush"))
                    .await?;
                held = None;
                return Ok(());
            }
            self.log_batch(&line, key, &event).await?;
            near.call::<()>("handle_message", [&event]).await?;
            held = None;
            Ok(())
        };
        let mut done: Done<()> = work.await;
        if let Err(error) = &done
            && error.is_cancel()
            && let Some(event) = &held
        {
            let kept = self
                .keep_for_later(event, &format!("{place}-flush-cancelled"))
                .await;
            done = kept.and(done);
        }
        for (tasks, key) in [(&running, &own), (timers, key)] {
            if let Some(task) = tasks.later("get", [key]).await?
                && task.same(&this).await?
            {
                tasks.later("pop", (key, None::<()>)).await?;
            }
        }
        done
    }

    async fn log_batch(&self, line: &Line<'a>, key: &Value, event: &Live<'a>) -> Done<()> {
        match line {
            Line::None => {}
            Line::Given(log) => log.call("", [event]).await?,
            Line::Text => {
                let text = text_of(event.field("text").await?)?.unwrap_or_default();
                let key: String = event
                    .function(&format!("{ADAPTER}:hash_for_log"), [key])
                    .await?;
                tracing::info!(
                    "[Telegram] Flushing text batch {key} ({} chars)",
                    text.chars().count()
                );
            }
            Line::Photos => {
                let files = event.part("media_urls").await?.length().await?;
                let key = to_text(key).unwrap_or_default();
                tracing::info!("[Telegram] Flushing photo batch {key} with {files} image(s)");
            }
        }
        Ok(())
    }

    /// Drops the photos of a session that wait. A person who stops a work does not want an answer to them.
    async fn drop_waiting(&self, lane: &Lane, session: &Value) -> Done<usize> {
        let near = &self.it;
        let (events, timers) = (near.part(lane.events).await?, near.part(lane.timers).await?);
        let keys = events.part_of("keys", ()).await?;
        let keys: Vec<Value> = near.function("builtins:list", [keys]).await?;
        let mut dropped = 0;
        for key in keys {
            let Some(mut event) = events.later("get", [&key]).await? else {
                continue;
            };
            let [is_without] = read(&event, ["_routing_unbound"]).await?;
            if is_true(&is_without) {
                // The person can have a first topic since the photo came. The photo itself stays as it is.
                event = near.other("copy:copy").part_of("", [&event]).await?;
                near.call::<()>("_apply_topic_recovery", [&event]).await?;
            }
            if self.session(&event).await? != *session {
                continue;
            }
            events.call::<()>("pop", (&key, None::<()>)).await?;
            if let Some(timer) = timers.later("pop", (&key, None::<()>)).await? {
                timer.call::<()>("cancel", ()).await?;
            }
            dropped += 1;
        }
        Ok(dropped)
    }
}

/// The time of the batch of texts, and then the time that a file needs that belongs to the text.
async fn wait_for_file(near: &Live<'_>, key: &Value, wait: &Value) -> Done<()> {
    near.function::<()>("asyncio:sleep", [wait]).await?;
    let Some(text) = near.later("_pending_text_batches.get", [key]).await? else {
        return Ok(());
    };
    let Some(claim) = text.child("_photo_claim").await? else {
        return Ok(());
    };
    let work = claim.later("wait", ()).await?;
    let most = Object::name(&format!("{PAIRS}:CLAIM_MAX_WAIT_SECONDS"));
    match near.function::<()>("asyncio:wait_for", (work, most)).await {
        Err(error) if error.is("builtins:TimeoutError") => Ok(()),
        done => done,
    }
}

const DELAYS: &[&str] = &[
    "_SPLIT_THRESHOLD",
    "_TEXT_BATCH_FAST_DELAY_S",
    "_TEXT_BATCH_FAST_LEN",
    "_TEXT_BATCH_SHORT_DELAY_S",
    "_TEXT_BATCH_SHORT_LEN",
    "_text_batch_delay_seconds",
    "_text_batch_split_delay_seconds",
    ".pending.text",
    ".pending._last_chunk_len",
];

/// The time to wait for the next part of a text. Telegram cuts a long text, so after a part with nearly the full
/// length there is a next one.
fn delay(call: &Call) -> Option<Value> {
    let setting = |name: &str| call.need::<Value>(name);
    let length = |name: &str| setting(name).and_then(|value| value.as_u64());
    let last = call
        .maybe::<Value>(".pending._last_chunk_len")
        .ok()?
        .unwrap_or_default();
    let text = call
        .maybe::<Value>(".pending.text")
        .ok()?
        .unwrap_or_default();
    let text = match &text {
        Value::String(text) => text.chars().count(),
        Value::Null => 0,
        _ => return None,
    };
    if last.as_u64().unwrap_or_default() >= length("_SPLIT_THRESHOLD")? {
        return setting("_text_batch_split_delay_seconds");
    }
    let normal = setting("_text_batch_delay_seconds")?;
    for (most, wait) in [
        ("_TEXT_BATCH_FAST_LEN", "_TEXT_BATCH_FAST_DELAY_S"),
        ("_TEXT_BATCH_SHORT_LEN", "_TEXT_BATCH_SHORT_DELAY_S"),
    ] {
        if u64::try_from(text).ok()? <= length(most)? {
            let wait = setting(wait)?;
            return Some(if wait.as_f64()? < normal.as_f64()? {
                wait
            } else {
                normal
            });
        }
    }
    Some(normal)
}

/// Adds a text to the batch of its person.
async fn enqueue_text(call: &Call) -> Done<()> {
    let adapter = Adapter::of(call);
    let near = &adapter.it;
    let event = Live::argument(call, "event");
    near.call::<()>("_note_arrival", [&event]).await?;
    if adapter.is_stopping().await? {
        return adapter.keep_for_later(&event, "text-enqueue").await;
    }
    let key: Value = near.call("_text_batch_key", [&event]).await?;
    let batch = near.later("_pending_text_batches.get", [key]).await?;
    let own: Value = event.field("text").await?;
    let own = text_of(own)?.unwrap_or_default();
    let mut all = None;
    if let Some(batch) = batch {
        let before: Value = batch.field("text").await?;
        if !strip(&own).is_empty() {
            let ((old, is_spoken), (new, also)) = (typed(&batch).await?, typed(&event).await?);
            let parts = [old, new].into_iter().filter(|part| !part.is_empty());
            all = Some((
                batch,
                before,
                parts.collect::<Vec<_>>().join("\n"),
                is_spoken || also,
            ));
        }
    }
    let add = "gateway.platforms.base:BasePlatformAdapter._enqueue_text_event";
    near.function::<()>(add, (near, &event)).await?;
    // A new batch can take the place of the old one, and then nothing came into the old one.
    if let Some((batch, before, all, is_spoken)) = all
        && batch.field::<Value>("text").await? != before
    {
        batch.set(TYPED, &all).await?;
        if is_spoken {
            batch.set(TYPED_TO_VOICE, all).await?;
        }
    }
    near.call("_accept_update", ()).await
}

/// Waits for the other files of an album, also for the ones that still load.
async fn send_album(adapter: &Adapter<'_>, key: &str) -> Done<()> {
    let near = &adapter.it;
    let wait: Value = near
        .function(&format!("{GROUP}:media_group_wait_seconds"), [near])
        .await?;
    near.function::<()>("asyncio:sleep", [wait]).await?;
    let clock = || near.function::<f64>("time:monotonic", ());
    let most: f64 = near
        .other(&format!("{GROUP}:MEDIA_GROUP_MAX_WAIT_SECONDS"))
        .field("")
        .await?;
    let end = clock().await? + most;
    // A part of an album for another topic waits for the whole album too.
    let album = key.split('|').next().unwrap_or_default();
    loop {
        let loading: Option<Value> = near.known_field("_media_group_in_flight").await?;
        let loading = loading
            .as_ref()
            .and_then(|albums| albums.get(album))
            .and_then(Value::as_i64);
        if loading.unwrap_or_default() <= 0 || clock().await? >= end {
            break;
        }
        near.function::<()>("asyncio:sleep", [0.05]).await?;
    }
    let args = (
        near.part(ALBUMS.events).await?,
        near.part(ALBUMS.timers).await?,
        key,
        0,
        "media-group",
    );
    near.call("_flush_buffered", args).await
}

const FILES: &[&str] = needs!(
    settings!(".adapter."),
    fields!(
        ".msg.",
        "from_user.id",
        "photo[file_size]",
        "document",
        "video",
        "video_note",
        "voice",
        "audio"
    ),
);

/// These functions also do the work of the helpers that only they call:
/// - `plugins.platforms.telegram.telegram_media_group:caption_text` of Hermes
/// - `plugins.platforms.telegram.telegram_media_group:item_notes` of Hermes
/// - `plugins.platforms.telegram.telegram_text_photo_pairing:_carries_media` of Hermes
/// - `plugins.platforms.telegram.telegram_text_photo_pairing:with_comment` of Hermes
pub(super) const RULES: &[Rule] = &[
    plain!(
        "plugins.platforms.telegram.telegram_batching:pad_inline_flags",
        &[".event.media_text_inlined", ".event.media_urls"],
        |call| {
            let flags = call
                .need::<Value>(".event.media_text_inlined")
                .unwrap_or_default();
            flags_of(flags, &call.need(".event.media_urls")?).ok()?
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_media_group:add_item_note",
        |call, note: String| async {
            let event = Live::argument(call, "event");
            let [text, caption] = read(&event, ["text", CAPTION]).await?;
            let (text, caption) = (text_of(text)?.unwrap_or_default(), text_of(caption)?);
            event.set("text", with_note(&text, &note)).await?;
            event
                .call::<()>("__dict__.setdefault", (NOTES, json!([])))
                .await?;
            event
                .call::<()>(&format!("{NOTES}.append"), [&note])
                .await?;
            match caption {
                Some(caption) => event.set(CAPTION, with_note(&caption, &note)).await,
                None => Ok(()),
            }
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_media_group:inline_item_text",
        |call, injection: String| async {
            let event = Live::argument(call, "event");
            let text = text_of(event.field("text").await?)?.unwrap_or_default();
            let whole = with_note(&injection, &text);
            let fields = [
                (CAPTION, text.into()),
                ("text", whole.into()),
                ("media_text_inlined", json!([true])),
            ];
            change(&event, fields).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_media_group:queue_media_group_event",
        settings!(".adapter."),
        |call, media_group_id: String| async {
            Adapter::given(call)
                .wait_for_more(&ALBUMS, media_group_id, &Live::argument(call, "event"))
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._queue_media_group_event",
        settings!(""),
        |call, media_group_id: String| async {
            Adapter::of(call)
                .wait_for_more(&ALBUMS, media_group_id, &Live::argument(call, "event"))
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._flush_media_group_event",
        settings!(""),
        |call, media_group_id: String| async {
            send_album(&Adapter::of(call), &media_group_id).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_media_group:media_group_wait_seconds",
        |call| async {
            const LONGEST: f64 = 10.0;
            let adapter = Live::argument(call, "adapter");
            let usual = Object::argument("adapter.MEDIA_GROUP_WAIT_SECONDS");
            let args = ("media_group_wait_seconds", usual);
            let read = adapter.call_named::<Value>(
                "_coerce_float_extra",
                args,
                json!({"max_value": LONGEST}),
            );
            read.await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_media_group:flush_media_group_event",
        settings!(".adapter."),
        |call, media_group_id: String| async {
            send_album(&Adapter::given(call), &media_group_id).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_text_photo_pairing:claim_pending_text",
        FILES,
        |call| async {
            let (it, event) = (Live::argument(call, "msg"), Live::argument(call, "event"));
            Adapter::given(call)
                .hold_comment(&Message::new(call, ".msg."), &it, &event)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_text_photo_pairing:absorb_claimed_text",
        settings!(".adapter."),
        |call| async {
            let (it, event) = (Live::argument(call, "msg"), Live::argument(call, "event"));
            Adapter::given(call).join_comment(&it, &event).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_text_photo_pairing:wait_text_flush",
        |call, key: Value, delay: Value| async {
            wait_for_file(&Live::argument(call, "adapter"), &key, &delay).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_ingress:discard_session_media_buffers",
        settings!(".adapter."),
        |call, session_key: Value| async {
            let adapter = Adapter::given(call);
            let photos = adapter.drop_waiting(&PHOTOS, &session_key).await?;
            Ok(photos + adapter.drop_waiting(&ALBUMS, &session_key).await?)
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._enqueue_text_event",
        settings!(""),
        |call| async { enqueue_text(call).await }
    ),
    plain!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._text_batch_delay_for",
        DELAYS,
        |call| delay(call)?
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._photo_batch_key",
        needs!(settings!(""), &[".msg.media_group_id"]),
        |call| async {
            let adapter = Adapter::of(call);
            let album = adapter
                .outside::<Value>(".msg.media_group_id")
                .unwrap_or_default();
            adapter
                .photo_key(&Live::argument(call, "event"), &album)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._merge_into_pending",
        settings!(""),
        |call, key: String| async {
            let (events, event) = (
                Live::argument(call, "pending"),
                Live::argument(call, "event"),
            );
            Adapter::of(call).add(&events, key, &event).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._enqueue_photo_event",
        settings!(""),
        |call, batch_key: String| async {
            Adapter::of(call)
                .wait_for_more(&PHOTOS, batch_key, &Live::argument(call, "event"))
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._route_photo_event",
        needs!(settings!(""), &[".msg.media_group_id"]),
        |call| async {
            let adapter = Adapter::of(call);
            let album = adapter
                .outside::<Value>(".msg.media_group_id")
                .unwrap_or_default();
            let (it, event) = (Live::argument(call, "msg"), Live::argument(call, "event"));
            adapter.batch_photo(&it, album, &event).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._flush_buffered",
        settings!(""),
        |call, key: Value, delay: Value, r#where: String| async {
            let adapter = Adapter::of(call);
            let batch = Batch {
                events: Live::argument(call, "pending"),
                timers: Live::argument(call, "tasks"),
                key,
                place: r#where,
            };
            let line = Live::optional(call, "log_fn").map_or(Line::None, Line::Given);
            let pause = Live::optional(call, "pause");
            let pause = pause.unwrap_or_else(|| Live::name(call, "asyncio:sleep"));
            adapter
                .send_batch(&batch, line, pause.call::<()>("", [delay]))
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._flush_text_batch",
        settings!(""),
        |call, key: Value| async {
            let adapter = Adapter::of(call);
            let near = &adapter.it;
            let events = near.part("_pending_text_batches").await?;
            let text = events.later("get", [&key]).await?;
            let wait: Value = near.call("_text_batch_delay_for", [text]).await?;
            let timers = near.part("_pending_text_batch_tasks").await?;
            let batch = Batch {
                events,
                timers,
                key: key.clone(),
                place: "text".to_owned(),
            };
            adapter
                .send_batch(&batch, Line::Text, wait_for_file(near, &key, &wait))
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._flush_photo_batch",
        settings!(""),
        |call, batch_key: Value| async {
            let adapter = Adapter::of(call);
            let near = &adapter.it;
            let wait: Value = near.field("_media_batch_delay_seconds").await?;
            let batch = Batch {
                events: near.part(PHOTOS.events).await?,
                timers: near.part(PHOTOS.timers).await?,
                key: batch_key,
                place: "photo".to_owned(),
            };
            let pause = near.function::<()>("asyncio:sleep", [wait]);
            adapter.send_batch(&batch, Line::Photos, pause).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_ingress:TelegramContactMixin._discard_text_debounce",
        settings!(""),
        |call, session_key: Value| async {
            let adapter = Adapter::of(call);
            let drop = "gateway.platforms.base:BasePlatformAdapter._discard_text_debounce";
            adapter
                .it
                .function::<()>(drop, (&adapter.it, &session_key))
                .await?;
            adapter.drop_waiting(&PHOTOS, &session_key).await?;
            adapter
                .drop_waiting(&ALBUMS, &session_key)
                .await
                .map(|_| ())
        }
    ),
];
