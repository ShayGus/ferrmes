//! What happens with a file, a contact, a throw of a dice or a place that a person sends.

use serde_json::{Value, json};

use super::{
    ADAPTER, Done,
    adapter::{Adapter, settings},
    batches::read,
    errors::Problem,
    events::{TOPICS, whole},
    gates::GATES,
    groups::BOT,
    handlers::{New, handler, message_of},
    message::{Message, fields, needs},
    names,
    people::{RIGHTS, writer},
    received::{File, Sound, change, files},
};
use crate::{
    delivery::caught,
    python::{repr, str_of},
    rules::{
        Call, Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::{Object, Truth, Tuple, is_true, to_text},
    },
};

const DICE: &str = "plugins.platforms.telegram.telegram_dice";
/// The methods of the adapter whose work [`media`] does. When a test has its own one, Python does all of the work.
const INSIDE: [&str; 6] = [
    "_cache_inbound_av",
    "_cache_inbound_document",
    "_cache_observed_media",
    "_clean_bot_trigger_text",
    "_handle_sticker",
    "_media_message_type",
];

/// The kind of the event for the first file of a message.
fn kind(message: &Message<'_>) -> Done<&'static str> {
    for (field, kind) in [
        ("sticker", "STICKER"),
        ("photo[file_size]", "PHOTO"),
        ("video", "VIDEO"),
        ("video_note", "VIDEO"),
        ("audio", "AUDIO"),
        ("voice", "VOICE"),
    ] {
        if message.has(field)? {
            return Ok(kind);
        }
    }
    Ok("DOCUMENT")
}

impl<'a> New<'a, '_> {
    /// Whether the file is for the bot. The list has the voice message when only a spoken word wakes the bot.
    async fn admit(&mut self) -> Done<Option<Vec<String>>> {
        if self.wakes(false).await? {
            return Ok(Some(Vec::new()));
        }
        let (adapter, message) = (self.adapter, self.message);
        let patterns = adapter
            .setting::<Vec<Value>>("_mention_patterns")
            .unwrap_or_default();
        if message.get("voice")?.is_null() || message.has("caption")? || patterns.is_empty() {
            return Ok(None);
        }
        let gate = "utils:is_truthy_value";
        let gate = adapter.it.other(gate);
        let wish = self.gates.get("voice_mention_patterns");
        if !gate
            .call_named::<bool>("", [wish], json!({"default": false}))
            .await?
            || !self.wakes(true).await?
        {
            return Ok(None);
        }
        let voice = Sound::of(&message, "voice", ["voice message", "", "", ""])?;
        if adapter.too_large(&voice.size, &voice.label).is_some() {
            return Ok(None);
        }
        let name = adapter.name();
        let load = async {
            let (_, content) = adapter.load(&voice.it, "user voice").await?;
            let keep = adapter
                .it
                .other("gateway.platforms.base:cache_audio_from_bytes_async");
            keep.call_named::<String>("", [content], json!({"ext": ".ogg"}))
                .await
        };
        let path = match caught(load.await)? {
            Ok(path) => path,
            Err(error) => {
                // The path of a local file can have the token of the bot.
                let class = error.class_name();
                tracing::warn!(
                    "[{name}] Could not fetch group voice note for spoken mention check ({class})"
                );
                return Ok(None);
            }
        };
        let source = self
            .own_event("VOICE", false, None)
            .await?
            .part("source")
            .await?;
        let named = json!({"adapter": adapter.it, "source": source});
        let patterns = adapter.it.part("_mention_patterns").await?;
        let listen = adapter
            .it
            .other("gateway.platforms.helpers:spoken_mention_clips");
        let clips: Vec<String> = listen
            .call_named("", (json!([path]), patterns), named)
            .await?;
        let id = repr(&message.get("message_id")?);
        let found = if clips.is_empty() {
            "not found"
        } else {
            "matched"
        };
        tracing::info!("[{name}] Group voice note {id}: spoken wake word {found}");
        Ok(Some(clips).filter(|clips| !clips.is_empty()))
    }

    /// Keeps a file for the agent that is not for the bot.
    async fn observe_file(&self) -> Done<()> {
        let message = &self.message;
        let text = if message.text("caption")?.is_empty() {
            None
        } else {
            Some(names::without_name(&message.whole_text()?, &self.own.name))
        };
        let event = self.own_event(kind(message)?, false, text).await?;
        self.adapter.keep_observed(message.it(), &event).await?;
        let kind: Value = event.field("message_type").await?;
        self.observe(kind, &event).await
    }

    async fn observe(&self, kind: Value, event: &Live<'a>) -> Done<()> {
        let named = json!({"update_id": self.update, "event": event});
        let args = json!([self.it, kind]);
        self.adapter
            .it
            .call_named("_observe_unmentioned_group_message", args, named)
            .await
    }

    /// Takes the file of the message. `true` means that the event is on its way.
    async fn take_file(&self, event: &Live<'a>, clips: Vec<String>) -> Done<bool> {
        let (adapter, message, it) = (self.adapter, &self.message, &self.it);
        if let Some(photo) = File::photo(message).await? {
            let work = async {
                adapter.keep_photo(&photo, event).await?;
                adapter
                    .it
                    .call::<()>("_route_photo_event", (it, event))
                    .await
            };
            match caught(work.await)? {
                Ok(()) => return Ok(true),
                Err(error) => adapter.photo_failed(it, event, error).await?,
            }
        }
        let sound = if message.has("voice")? {
            if !clips.is_empty() {
                let forms = vec!["audio/ogg"; clips.len()];
                let fields = [
                    ("media_urls", json!(clips)),
                    ("media_types", json!(forms)),
                    // The person said the name of the bot.
                    ("reply_expected", true.into()),
                ];
                change(event, fields).await?;
                return Ok(false);
            }
            ("voice", ["voice message", "voice", ".ogg", "audio/ogg"])
        } else if message.has("audio")? {
            ("audio", ["audio file", "audio", ".mp3", "audio/mp3"])
        } else if message.has("video")? {
            ("video", ["video file", "video", ".mp4", "video/mp4"])
        } else if message.has("video_note")? {
            ("video_note", ["video note", "video", ".mp4", "video/mp4"])
        } else if message.has("document")? {
            return adapter.keep_document(message, it, event).await;
        } else {
            return Ok(false);
        };
        let sound = Sound::of(message, sound.0, sound.1)?;
        adapter.keep_sound(it, event, &sound).await?;
        Ok(false)
    }
}

async fn media(call: &Call) -> Done<()> {
    let Some(message) = message_of(call)? else {
        return Ok(());
    };
    let adapter = Adapter::of(call);
    if INSIDE.iter().any(|method| !adapter.own(method)) {
        return Err(for_python());
    }
    let mut new = New::of(call, &adapter, message).await?;
    if !new.has_right().await? {
        tracing::info!(
            "[Telegram] Blocked media from unauthorized user {}",
            new.writer()?
        );
        return Ok(());
    }
    let Some(clips) = new.admit().await? else {
        if new.is_to_observe().await? {
            new.observe_file().await?;
        }
        return Ok(());
    };
    let event = new.own_event(kind(&message)?, true, None).await?;
    if message.has("sticker")? {
        // The name of the person goes before the words about the sticker.
        adapter.read_sticker(&message, &event).await?;
        return adapter
            .it
            .call("handle_message", [new.shared(event).await?])
            .await;
    }
    let event = new.shared(event).await?;
    adapter.hold_comment(&message, &new.it, &event).await?;
    if new.take_file(&event, clips).await? {
        return Ok(());
    }
    adapter.join_comment(&new.it, &event).await?;
    let album = message.get("media_group_id")?;
    if is_true(&album) {
        let album = to_text(&album).ok_or_else(for_python)?;
        return adapter
            .it
            .call("_queue_media_group_event", (album, event))
            .await;
    }
    adapter.it.call("handle_message", [event]).await
}

/// A message without a text, such as a contact. `text` makes the words for the agent.
async fn told(
    call: &Call,
    field: &str,
    text: impl AsyncFn(&Live<'_>, &Message<'_>) -> Done<String>,
) -> Done<()> {
    let Some(message) = message_of(call)? else {
        return Ok(());
    };
    if message.get(field)?.is_null() {
        return Ok(());
    }
    let adapter = Adapter::of(call);
    let mut new = New::of(call, &adapter, message).await?;
    if !new.may_write().await? {
        return Ok(());
    }
    let is_for_us = new.wakes(false).await?;
    if !is_for_us && !new.is_to_observe().await? {
        return Ok(());
    }
    let text = text(&adapter.it, &message).await?;
    let event = new.own_event("TEXT", false, Some(text)).await?;
    if !is_for_us {
        return new
            .observe(super::received::kind_of_event("TEXT"), &event)
            .await;
    }
    adapter
        .it
        .call("handle_message", [new.shared(event).await?])
        .await
}

/// Takes the power from the signs in a text that a person did not write, such as `@file`.
async fn inert(near: &Live<'_>, text: &str) -> Done<String> {
    near.function("agent.context_references:inert_references", [text])
        .await
}

/// A field of a contact, as `f"{value}"`, if it has a value.
fn shown(value: &Value) -> Done<Option<String>> {
    is_true(value)
        .then(|| to_text(value).ok_or_else(for_python))
        .transpose()
}

async fn contact(near: &Live<'_>, get: impl Fn(&str) -> Done<Value>) -> Done<String> {
    let mut lines = vec!["[The user shared a contact card.]".to_owned()];
    let names = [shown(&get("first_name")?)?, shown(&get("last_name")?)?];
    let name = names.into_iter().flatten().collect::<Vec<_>>().join(" ");
    let fields = [
        ("Name", Some(name).filter(|name| !name.is_empty())),
        ("Phone", shown(&get("phone_number")?)?),
        ("Telegram user id", shown(&get("user_id")?)?),
    ];
    for (label, value) in fields {
        lines.extend(value.map(|value| format!("{label}: {value}")));
    }
    if let Some(card) = shown(&get("vcard")?)? {
        lines.extend(["vCard:".to_owned(), card]);
    }
    inert(near, &lines.join("\n")).await
}

const CONTACT: &[&str] = &[
    ".contact.first_name",
    ".contact.last_name",
    ".contact.phone_number",
    ".contact.user_id",
    ".contact.vcard",
];

/// A throw of a dice. It has no text and no file, only an emoji and a number.
async fn dice(call: &Call) -> Done<()> {
    let [adapter, update] = ["adapter", "update"].map(|name| Live::argument(call, name));
    let Some(message) = adapter.make("_effective_update_message", [&update]).await? else {
        return Ok(());
    };
    let [emoji, value] = read(&message, ["dice.emoji", "dice.value"]).await?;
    if message.child("dice").await?.is_none() {
        return Ok(());
    }
    let ready = adapter.other(&format!("{DICE}:authorization_ready"));
    let is_known = ready.call::<Truth>("", [&adapter]).await?.0
        && adapter
            .call::<Truth>("_is_user_authorized_from_message", [&message])
            .await?
            .0;
    if !is_known {
        return adapter.call("_log_blocked_user", [message]).await;
    }
    let is_for_us = adapter
        .call::<Truth>("_should_process_message", [&message])
        .await?
        .0;
    let observes = "_should_observe_unmentioned_group_message";
    if !is_for_us && !adapter.call::<Truth>(observes, [&message]).await?.0 {
        return Ok(());
    }
    let id: Value = update.field("update_id").await?;
    let kind = super::received::kind_of_event("TEXT");
    let args = json!([message, kind]);
    let event = adapter
        .part_of_named("_build_message_event", &args, json!({"update_id": id}))
        .await?;
    let [emoji, value] = [emoji, value].map(|part| str_of(&part));
    event
        .set(
            "text",
            format!("[The user sent a Telegram dice: {emoji} rolled {value}.]"),
        )
        .await?;
    if !is_for_us {
        let named = json!({"update_id": id, "event": event});
        return adapter
            .call_named("_observe_unmentioned_group_message", args, named)
            .await;
    }
    let event = adapter
        .part_of("_apply_telegram_group_observe_attribution", [event])
        .await?;
    adapter.call("handle_message", [event]).await
}

/// The distance of two places on the earth in meters.
fn meters([north, east]: [f64; 2], [other_north, other_east]: [f64; 2]) -> f64 {
    let (from, to) = (north.to_radians(), other_north.to_radians());
    let (up, side) = (to - from, (other_east - east).to_radians());
    let part = (up / 2.0).sin().powi(2) + from.cos() * to.cos() * (side / 2.0).sin().powi(2);
    2.0 * 6_371_000.0 * part.min(1.0).sqrt().asin()
}

/// Whether a shared place that moves is nearly the same as before. Telegram edits its message all the time.
async fn is_same_place(call: &Call, place: [f64; 2]) -> Done<bool> {
    const SHARES: &str = "_telegram_live_location_shares";
    const LEAST_METERS: f64 = 75.0;
    const LEAST_SECONDS: f64 = 900.0;
    const MOST_SHARES: usize = 256;
    let near = Live::argument(call, "adapter");
    let message = Message::new(call, ".msg.");
    let time = async |field: &str| -> Done<Option<f64>> {
        let message = Live::argument(call, "msg");
        if message
            .child(&format!("{field}.timestamp"))
            .await?
            .is_none()
        {
            return Ok(None);
        }
        message
            .call(&format!("{field}.timestamp"), ())
            .await
            .map(Some)
    };
    let edited = if message.get("edit_date")?.is_null() {
        None
    } else {
        time("edit_date").await?
    };
    let moves = call
        .need::<Value>(".location.live_period")
        .is_some_and(|period| !period.is_null());
    if !moves && edited.is_none() {
        return Ok(false);
    }
    let chat = [message.get("chat.id")?, message.get("chat_id")?]
        .into_iter()
        .find(is_true);
    let chat = chat
        .as_ref()
        .map_or_else(|| Some("None".to_owned()), to_text)
        .ok_or_else(for_python)?;
    let key = json!({"$tuple": [chat, message.written("message_id")?]});
    if near.child(SHARES).await?.is_none() {
        let new = near
            .other("collections:OrderedDict")
            .part_of("", ())
            .await?;
        near.set(SHARES, new).await?;
    }
    let shares = near.part(SHARES).await?;
    if !moves {
        // The person stopped to share the place.
        shares.call::<()>("pop", (&key, None::<()>)).await?;
        return Ok(true);
    }
    let now = if edited.is_none() {
        time("date").await?
    } else {
        edited
    };
    let before: Option<Tuple<(Option<f64>, f64, f64)>> = shares.call("get", [&key]).await?;
    let is_same = edited.is_some()
        && before.as_ref().is_none_or(
            |Tuple {
                 items: (then, north, east),
             }| {
                let is_soon = now
                    .zip(*then)
                    .is_some_and(|(now, then)| now - then < LEAST_SECONDS);
                is_soon && meters([*north, *east], place) < LEAST_METERS
            },
        );
    if !is_same || before.is_none() {
        shares
            .put("", &key, json!({"$tuple": [now, place[0], place[1]]}))
            .await?;
        shares.call::<()>("move_to_end", [&key]).await?;
        while shares.length().await? > MOST_SHARES {
            shares
                .call_named::<()>("popitem", (), json!({"last": false}))
                .await?;
        }
    }
    Ok(is_same)
}

/// Writes a message of a group that is not for the bot into the memory of the group.
async fn observe(call: &Call, kind: Value, update: Value) -> Done<()> {
    let adapter = Adapter::of(call);
    let near = &adapter.it;
    let Some(store) = near.child("_session_store").await? else {
        return Ok(());
    };
    if !store.is_true().await? {
        return Ok(());
    }
    let name = adapter.name();
    let message = Message::new(call, ".message.");
    let work = async {
        let event = if let Some(event) = Live::optional(call, "event") {
            event
        } else {
            let named = json!({"update_id": update});
            near.part_of_named("_build_message_event", (message.it(), kind), named)
                .await?
        };
        let source = event.part("source").await?;
        let shared = near
            .part_of("_telegram_group_observe_shared_source", [&source])
            .await?;
        let session = store.part_of("get_or_create_session", [shared]).await?;
        let text: Value = near
            .call("_telegram_group_observe_attributed_text", [&event])
            .await?;
        let time: f64 = near.function(&format!("{ADAPTER}:time.time"), ()).await?;
        let mut entry =
            json!({"role": "user", "content": text, "timestamp": time, "observed": true});
        let media: Value = event
            .known_field("_observed_media")
            .await?
            .unwrap_or_default();
        if is_true(&media) {
            entry["display_metadata"] = json!({"observed_media": media});
        }
        let id: Value = event.field("message_id").await?;
        if is_true(&id) {
            entry["message_id"] = to_text(&id).ok_or_else(for_python)?.into();
        }
        near.call::<()>("_accept_update", ()).await?;
        let session: Value = session.field("session_id").await?;
        store
            .call::<()>("append_to_transcript", (session, entry))
            .await?;
        let person: Value = source.field("user_id").await?;
        let person = shown(&person)?.unwrap_or_else(|| "unknown".to_owned());
        tracing::info!(
            "[{name}] Telegram group message observed (no bot trigger): chat={} from={person}",
            message.chat_id()?
        );
        Ok(())
    };
    if let Err(error) = caught(work.await)? {
        near.call::<()>("_fail_update_preparation", ()).await?;
        let error = Problem::new(near, error).await?.shown;
        tracing::warn!("[{name}] Failed to observe Telegram group message: {error}");
    }
    Ok(())
}

/// The place of a message in the memory of the group, without its person.
async fn shared_place<'a>(source: &Live<'a>) -> Done<Live<'a>> {
    let nobody =
        json!({"user_id": null, "user_name": null, "user_id_alt": null, "shared_session": true});
    source
        .other("dataclasses:replace")
        .part_of_named("", [source], nobody)
        .await
}

/// The text of a message for the memory of the group. It starts with the name of the person, and a name cannot look like
/// a sign of Hermes.
async fn with_person(event: &Live<'_>) -> Done<String> {
    let [text, id, name] = read(event, ["text", "source.user_id", "source.user_name"]).await?;
    let id = Some(id)
        .filter(is_true)
        .map_or_else(|| "unknown".to_owned(), |id| str_of(&id));
    let name = Some(name)
        .filter(is_true)
        .unwrap_or_else(|| id.clone().into());
    let name: String = event
        .function("gateway.platforms.helpers:tag_safe_display_name", [name])
        .await?;
    let text = if is_true(&text) {
        str_of(&text)
    } else {
        String::new()
    };
    Ok(format!("[{name}|{id}]\n{text}"))
}

/// The new message of an update. `None` is a message of a private chat between the owner and somebody else, or of a chat
/// without the bot.
async fn message_for_the_bot<'a>(update: &Live<'a>) -> Done<Option<Live<'a>>> {
    let message = match update.child("effective_message").await? {
        Some(message) => Some(message),
        None => update.child("message").await?,
    };
    let Some(message) = message else {
        return Ok(None);
    };
    for name in [
        "business_message",
        "edited_business_message",
        "guest_message",
    ] {
        if let Some(other) = update.child(name).await?
            && message.same(&other).await?
        {
            return Ok(None);
        }
    }
    Ok(Some(message))
}

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.telegram_intake:effective_update_message",
        |call| async { message_for_the_bot(&Live::argument(call, "update")).await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._telegram_group_observe_shared_source",
        |call| async { shared_place(&Live::argument(call, "source")).await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._telegram_group_observe_attributed_text",
        |call| async { with_person(&Live::argument(call, "event")).await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._handle_media_message",
        needs!(
            handler!(
                "photo[file_size]",
                "video",
                "video.file_name",
                "video.file_size",
                "video_note.file_name",
                "video_note.file_size",
                "voice.file_name",
                "voice.file_size",
                "audio.file_name",
                "audio.file_size",
                "document",
                "document.file_name",
                "document.file_size",
                "document.mime_type",
                "sticker",
                "sticker.emoji",
                "sticker.set_name",
                "sticker.is_animated",
                "sticker.is_video",
                "sticker.file_unique_id",
                "media_group_id",
            ),
            &[
                "_max_doc_bytes",
                "_cache_inbound_av.__qualname__",
                "_cache_inbound_document.__qualname__",
                "_cache_observed_media.__qualname__",
                "_clean_bot_trigger_text.__qualname__",
                "_handle_sticker.__qualname__",
                "_media_message_type.__qualname__",
            ],
        ),
        |call| async { media(call).await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_ingress:TelegramContactMixin._handle_contact_message",
        handler!(
            "contact",
            "contact.first_name",
            "contact.last_name",
            "contact.phone_number",
            "contact.user_id",
            "contact.vcard",
        ),
        |call| async {
            told(call, "contact", async |near, message| {
                contact(near, |name| message.get(&format!("contact.{name}"))).await
            })
            .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_dice:handle_dice_message",
        |call| async { dice(call).await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_ingress:contact_text",
        CONTACT,
        |call| async {
            let near = Live::argument(call, "contact");
            contact(&near, |name| {
                Ok(call.need(&format!(".contact.{name}")).unwrap_or_default())
            })
            .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_ingress:venue_lines",
        &[".venue.title", ".venue.address"],
        |call| async {
            let near = Live::argument(call, "venue");
            let mut lines = Vec::new();
            for (label, field) in [("Venue", ".venue.title"), ("Address", ".venue.address")] {
                let value = call
                    .maybe::<Value>(field)
                    .map_err(|_| for_python())?
                    .unwrap_or_default();
                if let Some(value) = shown(&value)? {
                    lines.push(inert(&near, &format!("{label}: {value}")).await?);
                }
            }
            Ok(lines)
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_live_location:is_redundant_live_refresh",
        needs!(
            fields!(".msg.", "chat.id", "chat_id", "message_id", "edit_date"),
            &[".location.live_period"],
        ),
        |call, lat: f64, lon: f64| async { is_same_place(call, [lat, lon]).await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._observe_unmentioned_group_message",
        needs!(settings!(""), fields!(".message.", "chat.id")),
        |call, msg_type: Value, update_id: Value| async {
            observe(call, msg_type, update_id).await
        }
    ),
    plain!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._media_message_type",
        needs!(files!(".msg."), fields!(".msg.", "sticker")),
        |call| Object::name(&format!(
            "gateway.platforms.event:MessageType.{}",
            kind(&Message::new(call, ".msg.")).ok()?
        ))
    ),
];
