//! The words in messages of iMessage, and the many forms of a call of the server.

use serde_json::{Map, Value, json};

use crate::gateway::{
    access::app_text::plain_text,
    apps::{text::strip_start, things::table},
    commands::{
        function,
        step::{Step, new},
    },
    pattern::Pattern,
    python::{is_true, strip},
    rules::{Rule, live::Live},
};

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "plugins.platforms.bluebubbles.adapter:_redact",
        &[],
        |call| Some(hidden(&call.get::<String>("text")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter.format_message",
        &[],
        // iMessage makes a link only of a bare address.
        |call| Some(plain_text(&call.get::<String>("content")?, true).into()),
    ),
    function!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter.truncate_message",
        |call| {
            let content = Live::argument(&call, "content");
            let args = (&content, content.given("max_length"));
            async {
                let parts: Vec<String> = content
                    .function(
                        "gateway.platforms.base:BasePlatformAdapter.truncate_message",
                        args,
                    )
                    .await?;
                let parts = parts.iter().map(|part| NUMBER.remove(part));
                Step::Ok(parts.collect::<Vec<_>>())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter._message_matches_mention_patterns",
        |call| {
            let text: String = call.get("text")?;
            calls_the_bot(&Live::argument(&call, "self"), &text).await
        }
    ),
    function!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter._clean_mention_text",
        |call| {
            let text: String = call.get("text")?;
            without_the_call(&Live::argument(&call, "self"), &text).await
        }
    ),
    function!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter._webhook_url",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let named = |name: &str, default: Value| {
                    new("builtins:getattr", (&me, name, default), json!({}))
                };
                let known = [
                    named("advertised_webhook_url", "".into()),
                    named("_shared_ingress_url", Value::Null),
                ];
                let known: Vec<Value> = me.function("builtins:list", [known]).await?;
                if let Some(address) = known.into_iter().find(is_true) {
                    return Ok(address);
                }
                let host: String = me.field("webhook_host").await?;
                let host = if ["0.0.0.0", "127.0.0.1", "localhost", "::"].contains(&&*host) {
                    "localhost"
                } else {
                    &host
                };
                let port: i64 = me.field("webhook_port").await?;
                let path: String = me.field("webhook_path").await?;
                Step::Ok(format!("http://{host}:{port}{path}").into())
            }
            .await
        }
    ),
];

/// The number of a part, such as "(1/3)", that the gateway writes behind each part of a long text.
static NUMBER: Pattern = Pattern::new(r"\s*\(\d+/\d+\)$", "");

/// A text for the log, without phone numbers and mail addresses.
pub(super) fn hidden(text: &str) -> String {
    static PHONE: Pattern = Pattern::new(r"\+?\d{7,15}", "");
    static MAIL: Pattern = Pattern::new(r"[\w.+-]+@[\w-]+\.[\w.]+", "");
    let mark = |_: &_| "[REDACTED]".to_owned();
    MAIL.replace(&PHONE.replace(text, mark), mark)
}

/// Whether a text has a word that calls the bot. A person can write a pattern that only `re` knows.
pub(super) async fn calls_the_bot(me: &Live<'_>, text: &str) -> Step<bool> {
    if text.is_empty() {
        return Ok(false);
    }
    let patterns = me.part("_mention_patterns").await?;
    for number in 0..patterns.length().await? {
        if let Some(pattern) = patterns.item(number).await?
            && pattern.make("search", [text]).await?.is_some()
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The text without a word at its start that calls the bot. The same word later in the text can be a normal word.
pub(super) async fn without_the_call(me: &Live<'_>, text: &str) -> Step<String> {
    let start = strip_start(text);
    let patterns = me.part("_mention_patterns").await?;
    for number in 0..patterns.length().await? {
        if let Some(pattern) = patterns.item(number).await?
            && let Some(found) = pattern.make("match", [start]).await?
        {
            let end: usize = found.call("end", ()).await?;
            let rest: String = start.chars().skip(end).collect();
            let rest = rest.trim_start_matches([' ', ',', ':', '-']);
            return Ok(if rest.is_empty() { text } else { rest }.to_owned());
        }
    }
    Ok(text.to_owned())
}

/// The first of the values that is a text with letters. It is
/// `plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter._value` of Hermes.
pub(super) fn first_text<'v>(
    values: impl IntoIterator<Item = Option<&'v Value>>,
) -> Option<&'v str> {
    let mut texts = values
        .into_iter()
        .filter_map(|value| Some(strip(value?.as_str()?)));
    texts.find(|text| !text.is_empty())
}

/// The part of a call of the server that has the message. It is
/// `plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter._extract_payload_record` of Hermes.
pub(super) fn message_in(content: &Map<String, Value>) -> &Map<String, Value> {
    let is_filled = |thing: &&Map<String, Value>| !thing.is_empty();
    match content.get("data") {
        Some(Value::Object(data)) => return data,
        Some(Value::Array(all)) => {
            let first = all.iter().find_map(Value::as_object).filter(is_filled);
            if let Some(first) = first {
                return first;
            }
        }
        _ => {}
    }
    match content.get("message") {
        Some(Value::Object(message)) => message,
        _ => content,
    }
}

/// Where a message comes from.
pub(super) struct Place {
    pub(super) chat: Value,
    pub(super) name: Value,
    pub(super) person: Value,
}

/// Finds the chat and the person in the many forms of a call. It is
/// `plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter._resolve_chat_and_sender` of Hermes.
pub(super) fn place_of(call: &Map<String, Value>, message: &Map<String, Value>) -> Place {
    let text = |found: Option<&str>| found.map_or(Value::Null, Value::from);
    let mut chat = text(first_text([
        message.get("chatGuid"),
        call.get("chatGuid"),
        message.get("chat_guid"),
        call.get("chat_guid"),
        call.get("guid"),
    ]));
    if chat.is_null()
        && let Some(first) = message.get("chats").and_then(|chats| chats.get(0))
        && first.is_object()
    {
        // Newer servers have the chat only here.
        let known = first.get("guid").filter(|chat| is_true(chat));
        chat = known
            .or_else(|| first.get("chatGuid"))
            .cloned()
            .unwrap_or_default();
    }
    let mut name = text(first_text([
        message.get("chatIdentifier"),
        message.get("identifier"),
        call.get("chatIdentifier"),
        call.get("identifier"),
    ]));
    let handle = message
        .get("handle")
        .and_then(|handle| handle.get("address"));
    let person = first_text([
        handle,
        message.get("sender"),
        message.get("from"),
        message.get("address"),
    ]);
    let person = person.map_or_else(
        || if name.is_null() { &chat } else { &name }.clone(),
        Value::from,
    );
    if !is_true(&chat) && name.is_null() && is_true(&person) {
        name = person.clone();
    }
    Place { chat, name, person }
}

/// The kind of a file in small letters, such as "image/png".
pub(super) fn mime_of(file: &Map<String, Value>) -> String {
    let mime = file.get("mimeType").and_then(Value::as_str);
    mime.unwrap_or_default().to_lowercase()
}

/// Whether a file is a voice message. A `.caf` file is one too, and it can come with another kind. It is
/// `plugins.platforms.bluebubbles.adapter:_is_voice_attachment` of Hermes.
pub(super) fn is_voice(file: &Map<String, Value>) -> bool {
    let kind = file.get("uti").and_then(Value::as_str);
    mime_of(file).starts_with("audio/") || kind.is_some_and(|kind| kind.ends_with("caf"))
}

/// The ending of the file for a picture or a sound. It is `plugins.platforms.bluebubbles.adapter:_closed_ext` of
/// Hermes, and its lists have the oldest names of the bot.
pub(super) fn ending_of(mime: &str) -> &'static str {
    let mime = strip(mime.split(';').next().unwrap_or_default());
    match mime {
        "image/png" => ".png",
        "image/gif" => ".gif",
        "image/webp" => ".webp",
        "audio/ogg" => ".ogg",
        "audio/wav" => ".wav",
        "audio/mp4" | "audio/aac" => ".m4a",
        mime if mime.starts_with("audio/") => ".mp3",
        _ => ".jpg",
    }
}

/// The files of a message.
pub(super) fn files_of(message: &Map<String, Value>) -> Step<Vec<&Map<String, Value>>> {
    let files = message.get("attachments").and_then(Value::as_array);
    files.into_iter().flatten().map(table).collect()
}
