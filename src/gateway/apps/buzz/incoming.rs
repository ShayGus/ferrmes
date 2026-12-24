//! An event that comes in: whether it is for the bot, who wrote it, and what the agent gets.

use serde_json::{Value, json};

use super::{
    app,
    channels::{about, kind_of, make_private, note, note_thread, time_of},
    events::{self, count, files, refusal_note},
    names::Me,
    own,
};
use crate::gateway::{
    apps::kit::text_of,
    commands::step::{Step, except, log_error, new, read},
    python::{first_letters, strip},
    rules::{
        Rule,
        live::Live,
        values::{Object, Plain, Set, Truth, Tuple, is_word},
    },
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    app!(
        "_handle_event",
        |bot, channel_id: String, event: Plain| async {
            take(bot, &channel_id, &bot.given("state"), &event.0).await
        }
    ),
    app!(
        "_dispatch_message",
        |bot,
         text: Value,
         chat_id: String,
         chat_type: Value,
         user_id: Value,
         user_name: Value,
         message_id: String,
         created_at: i64,
         thread_id: Value,
         reply_to_message_id: Value,
         reply_to_text: Value,
         reply_to_author_id: Value,
         reply_to_is_own_message: Value,
         media_urls: Option<Vec<Value>>,
         media_types: Option<Vec<Value>>,
         message_type: Value| async {
            if !bot.is_on("_message_handler").await? {
                return Ok(());
            }
            let mut files = Files {
                paths: media_urls.unwrap_or_default(),
                kinds: media_types.unwrap_or_default(),
                kind: message_type,
            };
            let named = json!({"user_id": user_id, "chat_type": chat_type, "chat_id": chat_id});
            let more = bot
                .call_named("_localize_inbound_media", (text, &message_id), named)
                .await?;
            let Tuple {
                items: (text, paths, kinds, kind),
            }: Tuple<(Value, Vec<Value>, Vec<Value>, Value)> = more;
            files.add(paths, kinds, kind);
            let chat: Value = bot.call("_channel_names.get", (&chat_id, &chat_id)).await?;
            let source = json!({
                "chat_id": chat_id, "chat_name": chat, "chat_type": chat_type, "user_id": user_id,
                "user_name": user_name, "thread_id": thread_id, "message_id": message_id,
            });
            let source = bot.part_of_named("build_source", (), source).await?;
            let time = if created_at == 0 {
                new("datetime:datetime.now", (), json!({}))
            } else {
                new("datetime:datetime.fromtimestamp", [created_at], json!({}))
            };
            let is_in_text = vec![false; files.paths.len()];
            let event = json!({
                "text": text, "message_type": files.kind, "source": source, "raw_message": bot.given("raw_message"),
                "message_id": message_id, "media_urls": files.paths, "media_types": files.kinds,
                "media_text_inlined": is_in_text, "timestamp": time, "reply_to_message_id": reply_to_message_id,
                "reply_to_text": reply_to_text, "reply_to_author_id": reply_to_author_id,
                "reply_to_is_own_message": reply_to_is_own_message,
            });
            let event = new(&format!("{}:MessageEvent", super::MODULE), (), event);
            bot.call::<Value>("handle_message", [event]).await?;
            // The person sees that the bot has the message.
            let seen = bot
                .call::<Value>("send_reaction", (&chat_id, &message_id, SEEN))
                .await;
            if let Err(error) = except(seen)? {
                let text = format!(
                    "Buzz: reaction failed for message {}",
                    first_letters(&message_id, 12)
                );
                log_error(bot, super::MODULE, "debug", &text, &error).await?;
            }
            Ok(())
        }
    ),
];

/// A message in a chat.
pub(super) const CHAT: i64 = 9;
/// The kinds of events that the agent gets: a message in a chat, a post in a forum, and an answer to a post.
pub(super) const KINDS: [i64; 3] = [CHAT, 45001, 45003];
const SEEN: &str = "👀";

/// The files of a message.
struct Files {
    paths: Vec<Value>,
    kinds: Vec<Value>,
    /// The kind of the whole message, such as a photo.
    kind: Value,
}

impl Files {
    /// Adds the files that were addresses in the text. Files of different kinds make the message a document, so that
    /// nobody takes a sound among them for a spoken message.
    fn add(&mut self, paths: Vec<Value>, kinds: Vec<Value>, kind: Value) {
        let has_more = !paths.is_empty();
        for (path, kind) in paths.into_iter().zip(kinds) {
            if !self.paths.contains(&path) {
                self.paths.push(path);
                self.kinds.push(kind);
            }
        }
        if is_word(&self.kind, "text") {
            self.kind = kind;
        } else if has_more && kind != self.kind && !is_word(&kind, "text") {
            self.kind = message_kind("DOCUMENT");
        }
    }
}

/// The name of a kind of messages, such as `PHOTO`.
pub(super) fn message_kind(name: &str) -> Value {
    Object::name(&format!("gateway.platforms.event:MessageType.{name}")).into()
}

/// The kind of a message for the kind of its file.
pub(super) fn kind_for(file: &str) -> &'static str {
    match file {
        "image" => "PHOTO",
        "video" => "VIDEO",
        "audio" => "AUDIO",
        _ => "DOCUMENT",
    }
}

/// Reads one event. The bot looks at each one only once.
async fn take(bot: &Live<'_>, channel: &str, state: &Live<'_>, event: &Value) -> Step<()> {
    let (id, time) = (text_of(event.get("id")), time_of(event)?);
    let seen = state.part_of("__getitem__", ["seen"]).await?;
    if id.is_empty() || seen.says("__contains__", [&id]).await? {
        return Ok(());
    }
    seen.put("", &id, Value::Null).await?;
    let last: i64 = state.call("__getitem__", ["last_ts"]).await?;
    state.put("", "last_ts", last.max(time)).await?;
    if !count(event, "kind").is_some_and(|kind| KINDS.contains(&kind)) {
        return Ok(());
    }
    let from = text_of(event.get("pubkey")).to_lowercase();
    let Some(text) = event
        .get("content")
        .and_then(Value::as_str)
        .filter(|_| !from.is_empty())
    else {
        return Ok(());
    };
    let (files, refused) = files(event);
    if strip(text).is_empty() && files.is_empty() && refused == 0 {
        return Ok(());
    }
    // Somebody can answer each event, also one of the bot or one that is not for it.
    note(state, event).await?;
    let me = Me::of(bot).await?;
    if from == me.id {
        return Ok(());
    }
    make_private(bot, &me, channel, state, event).await?;
    let kind = if kind_of(state).await? == "dm" {
        "dm"
    } else {
        "group"
    };
    let parent = events::parent(event);
    let answered = about(state, parent.as_deref()).await?;
    let is_to_bot = answered
        .as_ref()
        .is_some_and(|(author, _)| *author == me.id);
    if kind == "group" && !is_to_bot && !me.is_called(event) && bot.is_on("require_mention").await?
    {
        return Ok(());
    }
    if !may_write(bot, &from).await? {
        if may_get_sign(bot, &from).await? && me.has_tag(event) && me.is_in(text) {
            bot.call::<Value>("send_reaction", (channel, &id, SEEN))
                .await?;
        }
        tracing::debug!(
            "Buzz: ignoring message from unauthorized pubkey {}…",
            first_letters(&from, 8)
        );
        return Ok(());
    }
    note_thread(bot, &id, event).await?;
    let text = me.without(text);
    let sender = (from.as_str(), kind, channel);
    let (text, loaded) = with_files(bot, text, sender, files, refused).await?;
    let message = match loaded.as_slice() {
        [] => "TEXT",
        [first, others @ ..] if others.iter().all(|file| file.kind == first.kind) => {
            kind_for(&first.kind)
        }
        _ => "DOCUMENT",
    };
    let name: Value = bot.call("_resolve_user_name", [&from]).await?;
    let (paths, types): (Vec<_>, Vec<_>) = loaded
        .into_iter()
        .map(|file| (file.path, file.mime))
        .unzip();
    let (author, start) = answered.unzip();
    let named = json!({
        "text": text, "chat_id": channel, "chat_type": kind, "user_id": from, "user_name": name, "message_id": id,
        "created_at": time, "thread_id": events::thread(event), "reply_to_message_id": parent, "reply_to_text": start,
        "reply_to_author_id": author, "reply_to_is_own_message": is_to_bot, "media_urls": paths, "media_types": types,
        "message_type": message_kind(message), "raw_message": bot.given("event"),
    });
    bot.call_named::<Value>("_dispatch_message", (), named)
        .await?;
    Ok(())
}

/// Loads the files of a message. The text says which files are missing. `sender` is the person, the kind of the chat, and
/// the chat.
async fn with_files(
    bot: &Live<'_>,
    mut text: String,
    sender: (&str, &str, &str),
    files: Vec<Value>,
    refused: usize,
) -> Step<(String, Vec<Loaded>)> {
    // To load a file costs the disk of the person. Without a clear yes the agent gets only the text.
    let may_load = !files.is_empty()
        && own(bot, "authorization_ready")
            .call::<Truth>("", [bot])
            .await?
            .0
        && bot.call::<Value>("_is_sender_authorized", sender).await? == true;
    let count = files.len();
    let loaded = if may_load {
        load(bot, files).await?
    } else {
        Vec::new()
    };
    let mut lines = Vec::new();
    if refused > 0 {
        lines.push(refusal_note(refused));
    }
    let missing = count - loaded.len();
    if may_load && missing > 0 {
        lines.push(format!(
            "[{missing} Buzz attachment(s) could not be downloaded or failed integrity checks.]"
        ));
    }
    for line in lines {
        text = strip(&format!("{text}\n{line}")).into();
    }
    Ok((text, loaded))
}

/// Whether the settings of the bot let this person write. An empty list lets everybody write, and then the gateway
/// decides.
async fn may_write(bot: &Live<'_>, from: &str) -> Step<bool> {
    let Set { items, .. }: Set<String> = bot.field("_allowed_pubkeys").await?;
    Ok(items.is_empty() || items.iter().any(|id| id == from))
}

/// Whether this person at least sees that the bot has read the message.
async fn may_get_sign(bot: &Live<'_>, from: &str) -> Step<bool> {
    let Set { items, .. }: Set<String> = bot.field("_reaction_only_pubkeys").await?;
    Ok(items.iter().any(|id| id == from))
}

/// A file on the disk of the person.
struct Loaded {
    path: Value,
    mime: Value,
    kind: String,
}

async fn load(bot: &Live<'_>, files: Vec<Value>) -> Step<Vec<Loaded>> {
    let files = bot.part_of("_cache_inbound_attachments", [files]).await?;
    let mut loaded = Vec::new();
    for file in files.items().await? {
        let Tuple {
            items: (path, mime, kind),
        } = read(&file, &["path", "media_type", "kind"]).await?;
        loaded.push(Loaded { path, mime, kind });
    }
    Ok(loaded)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_of_two_kinds_are_a_document() {
        let kind = |word: &str| json!({"$enum": "gateway.platforms.event:MessageType", "v": word});
        let files = || Files {
            paths: vec![json!("a")],
            kinds: vec![json!("audio/ogg")],
            kind: kind("audio"),
        };
        let mut two = files();
        two.add(
            vec![json!("a"), json!("b")],
            vec![json!("x"), json!("image/png")],
            kind("photo"),
        );
        assert_eq!(
            (two.paths, two.kind),
            (vec![json!("a"), json!("b")], message_kind("DOCUMENT"))
        );
        let mut one = files();
        one.add(vec![], vec![], kind("text"));
        assert_eq!(one.kind, kind("audio"));
    }
}
