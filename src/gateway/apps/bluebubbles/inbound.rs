//! What people write to the bot in iMessage.

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value, json};

use super::{
    HERE,
    words::{Place, files_of, first_text, is_voice, message_in, mime_of, place_of},
};
use crate::gateway::{
    apps::things::{calls_the_bot, fields, start, table, without_the_call},
    commands::{
        function,
        step::{Step, except},
    },
    python::{NoValue, is_true, parse},
    rules::{
        Rule,
        live::Live,
        values::{Bytes, Plain},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter._handle_webhook",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let web = |name: &str| me.other(&format!("aiohttp.web:{name}"));
                let answer = match from_the_web(&me).await? {
                    Ok(()) => {
                        web("Response")
                            .part_of_named("", (), json!({"text": "ok"}))
                            .await?
                    }
                    Err((status, problem)) => {
                        let content = json!({"error": problem});
                        web("json_response")
                            .part_of_named("", [content], json!({"status": status}))
                            .await?
                    }
                };
                Step::Ok(json!(answer))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter._parse_webhook_body",
        |call| {
            let content: Bytes = call.get("raw")?;
            read_call(&Live::argument(&call, "raw"), &content.0).await
        }
    ),
    function!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter._collect_attachments",
        |call| {
            let message: Map<String, Value> = call.get("record")?;
            let me = Live::argument(&call, "self");
            async {
                let files = keep_files(&me, &message).await?;
                let kind = me.other(&format!("{HERE}MessageType.{}", files.kind));
                Step::Ok(json!({"$tuple": [files.paths, files.types, kind, files.voices]}))
            }
            .await
        }
    ),
];

/// The files of a message in the store of the gateway.
struct Files {
    paths: Vec<Value>,
    types: Vec<String>,
    /// The name in `MessageType` of Hermes.
    kind: &'static str,
    /// The voice messages among the files.
    voices: Vec<Value>,
}

impl Default for Files {
    fn default() -> Self {
        Self {
            paths: Vec::new(),
            types: Vec::new(),
            kind: "TEXT",
            voices: Vec::new(),
        }
    }
}

async fn from_json(any: &Live<'_>, text: &str) -> Step<Value> {
    match parse(text) {
        Ok(content) => Ok(Plain(content).into()),
        // Python also has the text of the problem.
        Err(_) => any.function("json:loads", [text]).await,
    }
}

/// Reads the content of a call: JSON, or a form with JSON in it.
async fn read_call(any: &Live<'_>, content: &[u8]) -> Step<Value> {
    let text = String::from_utf8_lossy(content);
    match parse(&text) {
        Ok(content) => return Ok(Plain(content).into()),
        Err(NoValue::OnlyPython) => return from_json(any, &text).await,
        Err(NoValue::Broken) => {}
    }
    let form: HashMap<String, Vec<String>> =
        any.function("urllib.parse:parse_qs", [&*text]).await?;
    let part = ["payload", "data", "message"]
        .iter()
        .find_map(|key| form.get(*key)?.first());
    match part {
        Some(text) => from_json(any, text).await,
        None => Ok(json!({})),
    }
}

async fn keep_files(me: &Live<'_>, message: &Map<String, Value>) -> Step<Files> {
    let mut kept = Files::default();
    for file in files_of(message)? {
        let Some(number) = file.get("guid").filter(|number| is_true(number)) else {
            continue;
        };
        let path: Value = me.call("_download_attachment", (number, file)).await?;
        if !is_true(&path) {
            continue;
        }
        let mut mime = mime_of(file);
        let is_voice = is_voice(file);
        if is_voice {
            kept.voices.push(path.clone());
            if !mime.starts_with("audio/") {
                "audio/x-caf".clone_into(&mut mime);
            }
        }
        kept.kind = if mime.starts_with("image/") {
            "PHOTO"
        } else if is_voice {
            "VOICE"
        } else if mime.starts_with("video/") {
            "VIDEO"
        } else {
            "DOCUMENT"
        };
        kept.paths.push(path);
        kept.types.push(mime);
    }
    let is_picture = |mime: &String| mime.split('/').next() == Some("image");
    if kept.paths.len() > 1 && kept.types.iter().any(is_picture) {
        kept.kind = "PHOTO";
    }
    Ok(kept)
}

/// Whether a message is only a small sign on another message, such as a heart.
fn is_sign(message: &Map<String, Value>) -> bool {
    let kind = message.get("associatedMessageType").and_then(Value::as_i64);
    kind.is_some_and(|kind| (2000..2006).contains(&kind) || (3000..3006).contains(&kind))
}

/// Why the call gets no "ok": the number of the answer, and the reason.
type Problem = (u16, &'static str);

/// Reads a call of the server.
async fn from_the_web(me: &Live<'_>) -> Step<Result<(), Problem>> {
    let request = me.given("request");
    // The secret goes from Python to Python.
    let given = me.make("_webhook_token", [&request]).await?;
    let args = (given, me.given("self._webhook_secret"));
    if !me
        .function::<bool>(&format!("{HERE}secrets_match"), args)
        .await?
    {
        return Ok(Err((401, "unauthorized")));
    }
    let work = async {
        let content: Bytes = request.call("read", ()).await?;
        read_call(&request, &content.0).await
    };
    let content = match except(work.await)? {
        Ok(content) => content,
        Err(error) => {
            tracing::error!("[bluebubbles] webhook parse error: {}", error.text());
            return Ok(Err((400, "invalid payload")));
        }
    };
    receive(me, &content).await
}

async fn receive(me: &Live<'_>, content: &Value) -> Step<Result<(), Problem>> {
    let call = table(content)?;
    let kind = first_text([call.get("type"), call.get("event")]);
    if kind.is_some_and(|kind| !["new-message", "message", "updated-message"].contains(&kind)) {
        return Ok(Ok(()));
    }
    let message = message_in(call);
    let is_own = ["isFromMe", "fromMe", "is_from_me"]
        .iter()
        .any(|key| message.get(*key).is_some_and(is_true));
    if is_own || is_sign(message) {
        return Ok(Ok(()));
    }
    let text = first_text([
        message.get("text"),
        message.get("message"),
        message.get("body"),
    ]);
    let mut text = text.unwrap_or_default().to_owned();
    let Place { chat, name, person } = place_of(call, message);
    let target = if is_true(&chat) { &chat } else { &name };
    let is_group = message.get("isGroup").is_some_and(is_true)
        || chat.as_str().is_some_and(|chat| chat.contains(";+;"));
    let known = fields(me, &["require_mention", "send_read_receipts"]).await?;
    let needs_name = is_group && is_true(&known[0]);
    let is_spoken = needs_name && text.is_empty() && can_be_spoken(me, message).await?;
    // This comes before the files: the bot loads nothing for a message that is not for it.
    if needs_name && !is_spoken {
        if !calls_the_bot(me, &text).await? {
            tracing::debug!(
                "[bluebubbles] ignoring group message (require_mention=true, no mention pattern matched)"
            );
            return Ok(Ok(()));
        }
        text = without_the_call(me, &text).await?;
    }
    let chat_kind = if is_group { "group" } else { "dm" };
    let may_write = async || {
        let known: Value = me
            .call("_is_sender_authorized", (&person, chat_kind, target))
            .await?;
        Step::Ok(known == true)
    };
    // To load a file costs space, and the server gets the password. So the bot does it only for a known person. The
    // message goes on without the file, and the gateway answers.
    let has_files = message.get("attachments").is_some_and(is_true);
    let mut files = Files::default();
    if has_files
        && me
            .function::<bool>(&format!("{HERE}authorization_ready"), [me])
            .await?
        && may_write().await?
    {
        files = keep_files(me, message).await?;
    }
    let source = json!({
        "chat_id": target, "chat_name": if is_true(&name) { &name } else { &person }, "chat_type": chat_kind,
        "user_id": person, "user_name": person, "chat_id_alt": name,
    });
    if is_spoken {
        if !was_called(me, &files, &source).await? {
            return Ok(Ok(()));
        }
        // A picture beside the voice message must not stop the bot from hearing it.
        files.kind = "VOICE";
    }
    if text.is_empty() && has_files {
        "(attachment)".clone_into(&mut text);
    }
    if !is_true(&person) || !(is_true(&chat) || is_true(&name)) || text.is_empty() {
        return Ok(Err((400, "missing message fields")));
    }
    let id = [
        message.get("guid"),
        message.get("messageGuid"),
        message.get("id"),
    ];
    let answered = [
        message.get("threadOriginatorGuid"),
        message.get("associatedMessageGuid"),
    ];
    let named = json!({
        "text": text, "message_type": me.other(&format!("{HERE}MessageType.{}", files.kind)),
        "source": me.part_of_named("build_source", (), source).await?, "raw_message": content,
        "message_id": first_text(id), "reply_to_message_id": first_text(answered),
        "media_urls": files.paths, "media_types": files.types,
    });
    let event = me
        .other(&format!("{HERE}MessageEvent"))
        .part_of_named("", (), named)
        .await?;
    start(me, HERE, "handle_message", [event]).await?;
    // The server works with the own account of a person. So a stranger must not see that the bot read the message.
    if is_true(&known[1]) && is_true(target) && may_write().await? {
        let read = me.later("mark_read", [target]).await?;
        me.other(&format!("{HERE}asyncio.create_task"))
            .later("", [read])
            .await?;
    }
    Ok(Ok(()))
}

/// Whether the voice in a message without a text can call the bot. The gateway hears it when the person who runs it
/// wants that.
async fn can_be_spoken(me: &Live<'_>, message: &Map<String, Value>) -> Step<bool> {
    if !files_of(message)?.into_iter().any(is_voice) {
        return Ok(false);
    }
    let hears = format!("{HERE}voice_mention_gate_enabled");
    me.function(&hears, [me.given("self.config.extra")]).await
}

/// Whether the voice in a message calls the bot. If not, the files go away.
async fn was_called(me: &Live<'_>, files: &Files, source: &Value) -> Step<bool> {
    let named = json!({
        "adapter": me, "source": me.part_of_named("build_source", (), source.clone()).await?,
    });
    let args = (&files.voices, me.given("self._mention_patterns"));
    let heard: Vec<Value> = me
        .other(&format!("{HERE}spoken_mention_clips"))
        .call_named("", args, named)
        .await?;
    if !heard.is_empty() {
        return Ok(true);
    }
    let voices: HashSet<_> = files.voices.iter().filter_map(Value::as_str).collect();
    let paths: HashSet<_> = files.paths.iter().filter_map(Value::as_str).collect();
    for path in paths.difference(&voices) {
        // Another program can remove the file first.
        if let Err(error) = tokio::fs::remove_file(path).await {
            tracing::debug!("[bluebubbles] could not remove {path}: {error}");
        }
    }
    tracing::debug!(
        "[bluebubbles] ignoring group voice memo (require_mention=true, no wake word spoken)"
    );
    Ok(false)
}
