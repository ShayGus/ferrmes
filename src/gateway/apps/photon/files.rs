//! The files of a message in iMessage. Their bytes stay in Python, because they can be large.

use serde_json::{Value, json};

use super::{
    HERE,
    content::{get, is_voice, kept_kind, kind, kind_of, shown, text},
};
use crate::gateway::{
    commands::{
        function,
        step::{Step, except, is_a, new},
    },
    python::{is_true, str_of, strip},
    rules::{Rule, live::Live},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.photon.adapter:_normalize_content",
        |call| {
            let content = Live::argument(&call, "content");
            async {
                let small = light(&content).await?;
                Step::Ok(of_content(&content, &small).await?.for_python(&content))
            }
            .await
        }
    )
    .keeps(&["content"]),
    function!(
        "plugins.platforms.photon.adapter:_normalize_binary_payload",
        |call| {
            let file = Live::argument(&call, "payload");
            async {
                let small = light(&file).await?;
                Step::Ok(of_file(&file, &small).await?.for_python(&file))
            }
            .await
        }
    )
    .keeps(&["payload"]),
    function!(
        "plugins.platforms.photon.adapter:_normalize_group_content",
        |call| {
            let content = Live::argument(&call, "content");
            async { Step::Ok(of_group(&content).await?.for_python(&content)) }.await
        }
    )
    .keeps(&["content"]),
    function!(
        "plugins.platforms.photon.adapter:_cache_inbound_attachment",
        |call| {
            let mime: Option<String> = call.get("mime")?;
            let (name, is_sound): (Value, bool) = (call.get("name")?, call.get("force_audio")?);
            let file = Live::argument(&call, "content");
            keep(
                &file,
                &name,
                &mime.unwrap_or_default().to_lowercase(),
                is_sound,
            )
            .await
        }
    )
    .keeps(&["content"]),
];

/// The fields of a message without its bytes.
const SMALL: [&str; 15] = [
    "type",
    "text",
    "url",
    "title",
    "summary",
    "name",
    "id",
    "mimeType",
    "duration",
    "targetMessageId",
    "targetDirection",
    "targetText",
    "emoji",
    "selected",
    "items",
];

/// A message without the bytes of its files, and without the message that it answers.
pub(super) async fn light(content: &Live<'_>) -> Step<Value> {
    let (last, names) = SMALL.split_last().unwrap_or((&"items", &[]));
    let values = get(content, names).await?;
    let known = names
        .iter()
        .zip(values)
        .filter(|(_, value)| !value.is_null());
    let mut small: Value = known
        .map(|(name, value)| ((*name).to_owned(), value))
        .collect::<serde_json::Map<_, _>>()
        .into();
    if kind(&small) == "group" {
        let mut items = Vec::new();
        for part in parts(content).await? {
            items.push(match part {
                Some(part) => json!({"content": Box::pin(light(&part)).await?}),
                None => Value::Null,
            });
        }
        small[*last] = items.into();
    }
    Ok(small)
}

/// The parts of a group. `None` stands for one that is broken.
async fn parts<'a>(content: &Live<'a>) -> Step<Vec<Option<Live<'a>>>> {
    let mut parts = Vec::new();
    let Some(items) = content.make("get", ["items"]).await? else {
        return Ok(parts);
    };
    let dictionary = ["builtins:dict"];
    for index in 0..items.length().await? {
        let item = items.item(index).await?;
        let part = match item {
            Some(item) if item.is_one_of(&dictionary).await? => {
                item.make("get", ["content"]).await?
            }
            _ => None,
        };
        parts.push(match part {
            Some(part) if part.is_one_of(&dictionary).await? => Some(part),
            _ => None,
        });
    }
    Ok(parts)
}

/// What a message gives to the agent.
struct Shown {
    text: String,
    /// The name in `MessageType` of Hermes.
    kind: &'static str,
    paths: Vec<Value>,
    kinds: Vec<String>,
}

impl Shown {
    const fn text(text: String) -> Self {
        Self {
            text,
            kind: "TEXT",
            paths: Vec::new(),
            kinds: Vec::new(),
        }
    }

    fn for_python(self, any: &Live<'_>) -> Value {
        let kind = any.other(&format!("{HERE}MessageType.{}", self.kind));
        json!({"$tuple": [self.text, kind, self.paths, self.kinds]})
    }
}

async fn of_content(content: &Live<'_>, small: &Value) -> Step<Shown> {
    match shown(small) {
        Some(text) => Ok(Shown::text(text)),
        None if kind(small) == "group" => of_group(content).await,
        None => of_file(content, small).await,
    }
}

async fn of_file(file: &Live<'_>, small: &Value) -> Step<Shown> {
    let is_voice = is_voice(small);
    let name = small.get("name").filter(|name| is_true(name)).cloned();
    let name = name.unwrap_or_else(|| if is_voice { "voice" } else { "(unnamed)" }.into());
    let mime = text(small, "mimeType");
    let what = if is_voice { "voice" } else { "attachment" };
    let named = json!({"force_audio": is_voice});
    let keep = file.other(&format!("{HERE}_cache_inbound_attachment"));
    let path: Value = keep.call_named("", (file, &name, mime), named).await?;
    let mut shown = Shown::text(format!("({what})"));
    shown.kind = if is_voice { "VOICE" } else { kind_of(mime) };
    if is_true(&path) {
        shown.paths.push(path);
        shown.kinds.push(kept_kind(small, mime, is_voice));
        return Ok(shown);
    }
    let time = small
        .get("duration")
        .filter(|time| time.is_number() || time.is_boolean());
    let time = time.map_or_else(String::new, |time| format!(", duration: {}s", str_of(time)));
    let mime = if mime.is_empty() {
        "unknown MIME"
    } else {
        mime
    };
    shown.text = format!("[Photon {what} received: {} ({mime}{time})]", str_of(&name));
    Ok(shown)
}

async fn of_group(content: &Live<'_>) -> Step<Shown> {
    let mut all = Shown::text(String::new());
    let mut texts = Vec::new();
    for part in parts(content).await?.into_iter().flatten() {
        let small = light(&part).await?;
        match kind(&small) {
            "attachment" | "voice" => {
                let file = of_file(&part, &small).await?;
                if all.kind == "TEXT" {
                    all.kind = file.kind;
                }
                if file.paths.is_empty() {
                    texts.push(file.text);
                }
                all.paths.extend(file.paths);
                all.kinds.extend(file.kinds);
            }
            "group" => texts.push("[Photon content type not handled: group]".to_owned()),
            // A part without a kind is nothing.
            _ if !small.get("type").is_some_and(is_true) => {}
            _ => texts.extend(shown(&small)),
        }
    }
    texts.retain(|text| !text.is_empty());
    let text = texts.join("\n");
    let text = strip(&text);
    let text = match text {
        "" if all.paths.is_empty() => "[Photon empty group received]",
        "" => "(attachment)",
        text => text,
    };
    text.clone_into(&mut all.text);
    Ok(all)
}

/// The end of a file name for the kind of a picture.
fn end_of_picture(mime: &str) -> &'static str {
    match mime {
        "image/png" => ".png",
        "image/gif" => ".gif",
        "image/webp" => ".webp",
        _ => ".jpg",
    }
}

/// The end of a file name for the kind of a sound.
fn end_of_sound(mime: &str, is_voice: bool) -> &'static str {
    match mime {
        "audio/mp3" | "audio/mpeg" => ".mp3",
        "audio/ogg" => ".ogg",
        "audio/wav" => ".wav",
        "audio/x-caf" => ".caf",
        "audio/mp4" | "audio/aac" => ".m4a",
        _ if is_voice => ".m4a",
        _ => ".mp3",
    }
}

/// Puts the bytes of a file into the store of the gateway. `None` is for a file without bytes and for a problem.
async fn keep(file: &Live<'_>, name: &Value, mime: &str, is_sound: bool) -> Step<Value> {
    const WRONG: [&str; 2] = ["builtins:ValueError", "builtins:TypeError"];
    let data = match file.make("get", ["data"]).await? {
        Some(data) if data.is_true().await? => data,
        _ => return Ok(Value::Null),
    };
    let content = file.other("base64:b64decode").part_of("", [data]).await;
    let content = match except(content)? {
        Ok(content) => content,
        Err(error) if is_a(file, &error, &WRONG).await? => {
            tracing::warn!(
                "[photon] failed to decode inbound attachment bytes: {}",
                error.text()
            );
            return Ok(Value::Null);
        }
        Err(error) => return Err(error),
    };
    let end = if is_true(name) {
        let path = new("pathlib:Path", [name], json!({}));
        file.function("builtins:getattr", (path, "suffix")).await?
    } else {
        String::new()
    };
    let or_end = |known: &str| if end.is_empty() { known } else { &end }.to_owned();
    let keep = async |what: &str, name: Value| -> Step<Value> {
        let keep = format!("gateway.platforms.base:cache_{what}_from_bytes");
        file.function(&keep, (&content, name)).await
    };
    let kept = async {
        if mime.starts_with("image/") {
            let kept = keep("image", or_end(end_of_picture(mime)).into()).await;
            return match except(kept)? {
                // The store does not take all kinds of pictures.
                Err(error) if is_a(file, &error, &WRONG[..1]).await? => {
                    keep("document", name.clone()).await
                }
                kept => kept,
            };
        }
        if is_sound || mime.starts_with("audio/") {
            return keep("audio", or_end(end_of_sound(mime, is_sound)).into()).await;
        }
        keep("document", name.clone()).await
    };
    match except(kept.await)? {
        Ok(path) => Ok(path),
        Err(error) => {
            tracing::warn!(
                "[photon] failed to cache inbound attachment {}: {}",
                str_of(name),
                error.text()
            );
            Ok(Value::Null)
        }
    }
}
