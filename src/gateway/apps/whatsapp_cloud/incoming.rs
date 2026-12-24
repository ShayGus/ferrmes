//! A message of a person in the form of the gateway.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::{
    media::{ending, keep_files},
    outgoing::remember,
    prompts::keep,
    taps::chosen,
};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    apps::{
        documents::{self, Content, MOST_BYTES},
        kit::{is_set, text_of, word_of},
    },
    commands::step::{Step, log_error},
    python::str_of,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Dict, Items, Object, Truth, Tuple, is_true},
    },
};

/// A function of the chat app.
macro_rules! app {
    ($name:literal, |$bot:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        flow!(
            concat!("plugins.platforms.whatsapp_cloud.adapter:WhatsAppCloudAdapter.", $name),
            |call $(, $param: $type)*| async move {
                let $bot = &Live::argument(call, "self");
                $work.await
            }
        )
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    app!(
        "_collect_inbound_media",
        |bot, msg_type_str: String, raw_message: Dict, body: String| async {
            let (files, body) = files(bot, &msg_type_str, &raw_message.0, body).await?;
            let (paths, types): (Vec<_>, Vec<_>) = files.into_iter().unzip();
            Ok(Tuple {
                items: (paths, types, body),
            })
        }
    ),
    flow!(
        "plugins.platforms.whatsapp_cloud.adapter:WhatsAppCloudAdapter._inject_document_text",
        |call, media_urls: Items<String>, body: String| async {
            let any = Live::name(call, "plugins.platforms.whatsapp_cloud.adapter:logger");
            let items = with_documents(&any, &media_urls.0, body).await?;
            Ok(Tuple { items })
        }
    ),
    app!(
        "_build_message_event_from_cloud",
        |bot, raw_message: Dict, contacts_by_waid: Dict, metadata: Dict| {
            event(bot, raw_message.0, contacts_by_waid.0, metadata.0)
        }
    ),
];

const FILES: [&str; 6] = ["image", "video", "audio", "voice", "document", "sticker"];
/// News about a number or a sign under a message. No person wrote a text there.
const EMPTY: [&str; 4] = ["system", "reaction", "unsupported", "unknown"];

/// The files of a message with their types, and the text of the message.
async fn files(
    bot: &Live<'_>,
    kind: &str,
    message: &Map<String, Value>,
    mut text: String,
) -> Step<(Vec<(String, String)>, String)> {
    let about = message.get(kind).and_then(Value::as_object);
    let word = |key| about.map_or_default(|about| word_of(about, key));
    let (id, mime) = (word("id"), word("mime_type"));
    if id.is_empty() {
        return Ok((Vec::new(), text));
    }
    let named = json!({"ext_hint": ending(bot, &mime).await?});
    let answer = bot
        .call_named("_download_media_to_cache", [&id], named)
        .await?;
    let Tuple {
        items: (path, found),
    }: Tuple<(Option<String>, Option<String>)> = answer;
    let path = path.filter(|path| !path.is_empty());
    if let Some(path) = &path {
        tracing::info!("[whatsapp_cloud] cached inbound {kind} media: {path}");
    } else {
        tracing::warn!(
            "[whatsapp_cloud] failed to download inbound {kind} (id={id}) — agent will see message metadata but not the \
             binary"
        );
    }
    let name = if kind == "document" {
        word("filename")
    } else {
        String::new()
    };
    if text.is_empty() && !name.is_empty() {
        text = format!("[Document: {name}]");
    }
    let types = [
        found.unwrap_or_default(),
        mime,
        "application/octet-stream".to_owned(),
    ];
    let mime = types
        .into_iter()
        .find(|mime| !mime.is_empty())
        .unwrap_or_default();
    Ok((
        path.into_iter().map(|path| (path, mime.clone())).collect(),
        text,
    ))
}

/// The text with the content of the documents before it, and for each file whether its content is there.
async fn with_documents(
    any: &Live<'_>,
    paths: &[String],
    mut text: String,
) -> Step<(String, Vec<bool>)> {
    let mut is_inside = vec![false; paths.len()];
    for (path, is_inside) in paths.iter().zip(&mut is_inside) {
        match documents::read(Path::new(path)) {
            None => {}
            Some(Ok(Content::TooLarge(size))) => tracing::info!(
                "[whatsapp_cloud] skipping text injection for {path} ({size} bytes > {MOST_BYTES})"
            ),
            Some(Ok(Content::Text(content))) => {
                let name = Path::new(path)
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy();
                text = documents::before(&name, &content, &text);
                *is_inside = true;
            }
            Some(Err(error)) => {
                let line = format!("[whatsapp_cloud] failed to read document text: {path}");
                log_error(any, super::MODULE, "error", &line, &HermesError::os(&error)).await?;
            }
        }
    }
    Ok((text, is_inside))
}

/// The words of a message. For a file it is the text under it, and for a button its title.
fn words(kind: &str, message: &Map<String, Value>) -> String {
    let field = match kind {
        "text" => "body",
        "button" => "text",
        "interactive" => return text_of(chosen(message).get("title")),
        kind if FILES.contains(&kind) => "caption",
        _ => return String::new(),
    };
    text_of(message.get(kind).and_then(|about| about.get(field)))
}

/// The `MessageType` of Hermes.
fn kind_of(kind: &str, message: &Map<String, Value>) -> Object {
    let is_sound_file =
        || message.get("audio").and_then(|audio| audio.get("voice")) == Some(&json!(false));
    Object::name(match kind {
        "image" | "sticker" => "gateway.platforms.event:MessageType.PHOTO",
        "video" => "gateway.platforms.event:MessageType.VIDEO",
        "audio" if is_sound_file() => "gateway.platforms.event:MessageType.AUDIO",
        "audio" | "voice" => "gateway.platforms.event:MessageType.VOICE",
        "document" => "gateway.platforms.event:MessageType.DOCUMENT",
        _ => "gateway.platforms.event:MessageType.TEXT",
    })
}

/// The files of the message that the person answers, with their types.
async fn files_of(bot: &Live<'_>, chat: &Value, quoted: &str) -> Step<Vec<(String, String)>> {
    let find = "plugins.platforms.whatsapp_cloud.adapter:rich_sent_store.lookup_media";
    let found: Vec<Tuple<(String, String)>> = bot.function(find, (chat, quoted)).await?;
    Ok(found.into_iter().map(|found| found.items).collect())
}

/// The message for the gateway, or nothing when nobody has to answer it.
async fn event(
    bot: &Live<'_>,
    message: Map<String, Value>,
    people: Map<String, Value>,
    about: Map<String, Value>,
) -> Step<Value> {
    let kind = message.get("type").filter(|kind| is_true(kind));
    let kind = kind.map_or_else(|| "text".to_owned(), |kind| str_of(kind).to_lowercase());
    let word = |key| str_of(message.get(key).unwrap_or(&Value::Null));
    let raw = Object::argument("raw_message");
    if EMPTY.contains(&kind.as_str()) {
        let id = word("id");
        tracing::debug!("[whatsapp_cloud] skipping contentless {kind} envelope (wamid={id})");
        return Ok(Value::Null);
    }
    if kind == "interactive" {
        // The one who asked waits for the choice, so it must not begin another answer.
        let args = (&raw, Object::argument("contacts_by_waid"));
        if bot
            .call::<Truth>("_dispatch_interactive_reply", args)
            .await?
            .0
        {
            return Ok(Value::Null);
        }
    }
    let mut text = words(&kind, &message);
    let sender = word_of(&message, "from");
    if is_set(&message, "chat") {
        tracing::warn!(
            "[whatsapp_cloud] received group-shaped message (chat={}, wamid={}) — group support is not yet implemented; \
             dropping. Use the Baileys whatsapp adapter for group chats.",
            word("chat"),
            word("id")
        );
        return Ok(Value::Null);
    }
    let data = json!({"chatId": sender, "senderId": sender, "isGroup": false, "body": text});
    if !bot
        .call::<Truth>("_should_process_message", [data])
        .await?
        .0
    {
        return Ok(Value::Null);
    }
    let has_files = FILES.contains(&kind.as_str());
    let (mut paths, mut types, mut is_inside) =
        (Vec::<String>::new(), Vec::<String>::new(), Vec::new());
    if has_files {
        let args = (&kind, &raw, &text);
        let found: Tuple<(Vec<String>, Vec<String>, String)> =
            bot.call("_collect_inbound_media", args).await?;
        (paths, types, text) = found.items;
        let is_command = "plugins.platforms.whatsapp_cloud.adapter:caption_is_command";
        if kind == "document"
            && !paths.is_empty()
            && !bot.function::<Truth>(is_command, [&text]).await?.0
        {
            let args = (&paths, &text);
            let found: Tuple<(String, Vec<bool>)> = bot.call("_inject_document_text", args).await?;
            (text, is_inside) = found.items;
        }
    }
    let quoted = Quoted::of(bot, &sender, &message, &about).await?;
    let id = Some(text_of(message.get("id"))).filter(|id| !id.is_empty());
    let chat = json!(sender);
    if let Some(id) = &id
        && !sender.is_empty()
    {
        let id = json!(id);
        let last = bot.part("_last_inbound_wamid_by_chat").await?;
        keep(bot, &last, &chat, &id).await?;
        if !text.is_empty() {
            remember(bot, &chat, &id, &text).await?;
        }
        if has_files && !paths.is_empty() {
            let files: Vec<_> = paths.iter().cloned().zip(types.iter().cloned()).collect();
            keep_files(bot, &chat, &id, &files).await?;
        }
    }
    if let Some(quoted) = &quoted.id {
        for (path, mime) in files_of(bot, &chat, quoted).await? {
            if !paths.contains(&path) {
                paths.push(path);
                types.push(mime);
            }
        }
    }
    let name = people.get(&sender).filter(|name| is_true(name));
    let named = json!({
        "chat_id": sender, "chat_name": name.unwrap_or(&chat), "chat_type": "dm", "user_id": sender, "user_name": name,
    });
    let source = bot.part_of_named("build_source", (), named).await?;
    Ok(json!({
        (NEW.as_str()): "plugins.platforms.whatsapp_cloud.adapter:MessageEvent", "args": [], "named": {
            "text": text, "message_type": kind_of(&kind, &message), "source": source, "raw_message": raw,
            "message_id": id, "reply_to_message_id": quoted.id, "reply_to_text": quoted.text,
            "reply_to_is_own_message": quoted.is_own, "media_urls": paths, "media_types": types,
            "media_text_inlined": is_inside,
        },
    }))
}

/// The message that a message answers. Meta gives only its number, so the text comes from the list of the gateway.
struct Quoted {
    id: Option<String>,
    text: Value,
    is_own: bool,
}

impl Quoted {
    async fn of(
        bot: &Live<'_>,
        chat: &str,
        message: &Map<String, Value>,
        about: &Map<String, Value>,
    ) -> Step<Self> {
        let context = message.get("context").and_then(Value::as_object);
        let word = |key| context.map_or_default(|context| word_of(context, key));
        let (id, from) = (word("id"), word("from"));
        if id.is_empty() {
            return Ok(Self {
                id: None,
                text: Value::Null,
                is_own: false,
            });
        }
        let find = "plugins.platforms.whatsapp_cloud.adapter:rich_sent_store.lookup";
        let text = bot.function(find, (chat, &id)).await?;
        let is_own = !from.is_empty() && from == word_of(about, "display_phone_number");
        Ok(Self {
            id: Some(id),
            text,
            is_own,
        })
    }
}
