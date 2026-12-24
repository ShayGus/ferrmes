//! Pictures, sounds, films and documents, in both directions. The service of Meta keeps each file under a number.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::{
    MODULE,
    outgoing::{is_sent, payload, problem, remember},
};
use crate::gateway::{
    apps::kit::{failed, text_of},
    commands::step::{Step, except, is_a, log_error},
    python::{first_letters, quoted, str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{HermesPath, Truth, Tuple, is_true},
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

/// A function that sends a file, with the parameter that has the path or the address of the file.
macro_rules! file {
    ($name:literal, $source:ident, $kind:literal) => {
        app!($name, |bot, $source: Value, chat_id: Value, caption: Value, reply_to: Value| async {
            let named = json!({"caption": caption, "reply_to": reply_to});
            let send = "_send_media_from_path_or_link";
            bot.call_named::<Value>(send, (chat_id, $source, $kind), named).await
        })
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.whatsapp_cloud.adapter:_ext_for_mime",
        |call, mime: String| async {
            let any = Live::name(
                call,
                "plugins.platforms.whatsapp_cloud.adapter:ext_for_mime",
            );
            ending(&any, &mime).await
        }
    ),
    app!(
        "_upload_media",
        |bot, file_path: String, media_kind: String, mime_type: Option<String>| async {
            let items = match upload(bot, &file_path, &media_kind, mime_type).await? {
                Ok(id) => (id, Value::Null),
                Err(why) => (Value::Null, why.into()),
            };
            Ok(Tuple { items })
        }
    ),
    app!("_send_media", |bot,
                         chat_id: Value,
                         media_kind: String,
                         media_id: Value,
                         media_link: Value,
                         caption: Value,
                         filename: Value,
                         reply_to: Value| async {
        if bot.child("_http_client").await?.is_none() {
            return Ok(failed("Not connected"));
        }
        let mut block = match (is_true(&media_id), is_true(&media_link)) {
            (true, false) => json!({"id": media_id}),
            (false, true) => json!({"link": media_link}),
            _ => return Ok(failed("Exactly one of media_id or media_link must be set")),
        };
        if is_true(&caption) && ["image", "video", "document"].contains(&media_kind.as_str()) {
            block["caption"] = caption;
        }
        if is_true(&filename) && media_kind == "document" {
            block["filename"] = filename;
        }
        let named = json!({
            "fail_log": "[whatsapp_cloud] media send failed",
            "reject_log": "[whatsapp_cloud] media send rejected (status=%d, kind=%s): %s",
            "reject_args": {"$tuple": [media_kind]},
        });
        let content = payload(&chat_id, &media_kind, &block, &reply_to);
        bot.call_named("_post_message_result", [content], named)
            .await
    }),
    app!("_send_media_from_path_or_link", |bot,
                                           chat_id: Value,
                                           source: String,
                                           media_kind: String,
                                           caption: Value,
                                           filename: Value,
                                           reply_to: Value,
                                           mime_type: Option<
        String,
    >| async {
        let mut named = Map::from_iter([
            ("caption".to_owned(), caption.clone()),
            ("filename".to_owned(), filename),
            ("reply_to".to_owned(), reply_to),
        ]);
        let is_link = is_link(&source);
        if is_link {
            named.insert("media_link".to_owned(), json!(source));
        } else {
            let args = (&source, &media_kind, &mime_type);
            let answer: Tuple<(Value, Value)> = bot.call("_upload_media", args).await?;
            let (id, why) = answer.items;
            if is_true(&why) {
                return Ok(failed(why));
            }
            named.insert("media_id".to_owned(), id);
        }
        let args = (&chat_id, &media_kind);
        let result = bot.part_of_named("_send_media", args, named.into()).await?;
        let id: Value = result.field("message_id").await?;
        if !is_link && is_true(&id) && is_sent(&result).await? {
            // A later message can quote this file.
            let mime = mime_of(bot, &source, &media_kind, mime_type).await?;
            keep_files(bot, &chat_id, &id, &[(source, mime)]).await?;
            if is_true(&caption) {
                remember(bot, &chat_id, &id, &str_of(&caption)).await?;
            }
        }
        Ok(json!(result))
    }),
    file!("send_image", image_url, "image"),
    file!("send_image_file", image_path, "image"),
    file!("send_video", video_path, "video"),
    app!(
        "send_document",
        |bot,
         chat_id: Value,
         file_path: String,
         caption: Value,
         file_name: Value,
         reply_to: Value| async {
            let name = Some(file_name).filter(is_true);
            let name = name.unwrap_or_else(|| name_of(&file_path).into());
            let named = json!({"caption": caption, "filename": name, "reply_to": reply_to});
            let send = "_send_media_from_path_or_link";
            bot.call_named::<Value>(send, (chat_id, file_path, "document"), named)
                .await
        }
    ),
    app!("send_voice", |bot,
                        chat_id: Value,
                        audio_path: String,
                        caption: Value,
                        reply_to: Value,
                        is_voice: Value| async {
        say(
            bot,
            chat_id,
            &audio_path,
            caption,
            reply_to,
            is_voice != false,
        )
        .await
    }),
    app!("_convert_to_opus", |bot, mp3_path: String| async {
        let program = bot.other("plugins.platforms.whatsapp_cloud.adapter:_FFMPEG_PATH");
        if is_true(&program.field("").await?) {
            let start = mp3_path
                .rsplit_once('.')
                .map_or(mp3_path.as_str(), |(start, _)| start);
            let convert =
                bot.other("plugins.platforms.whatsapp_cloud.adapter:transcode_to_ogg_opus");
            let run = bot.other("plugins.platforms.whatsapp_cloud.adapter:asyncio.to_thread");
            let named = json!({"output_path": format!("{start}.ogg")});
            return run
                .call_named::<Value>("", (convert, &mp3_path), named)
                .await;
        }
        if !bot.field::<Truth>("_warned_no_ffmpeg").await?.0 {
            bot.set("_warned_no_ffmpeg", true).await?;
            tracing::warn!(
                "[whatsapp_cloud] ffmpeg not found on PATH — voice messages will be delivered as MP3 audio attachments \
                 instead of native voice notes (green waveform bubble). Install ffmpeg to enable: Windows `winget \
                 install Gyan.FFmpeg`, macOS `brew install ffmpeg`, Linux package manager."
            );
        }
        Ok(Value::Null)
    }),
    app!("_graph_get", |bot,
                        url: Value,
                        headers: Value,
                        what: String,
                        media_id: Value| async {
        let client = bot.part("_http_client").await?;
        let id = str_of(&media_id);
        let answer = client
            .part_of_named("get", [url], json!({"headers": headers}))
            .await;
        let answer = match except(answer)? {
            Ok(answer) => answer,
            Err(error) => {
                let line = format!("[whatsapp_cloud] media {what} fetch raised (id={id})");
                log_error(bot, MODULE, "error", &line, &error).await?;
                return Ok(Value::Null);
            }
        };
        let status: Value = answer.field("status_code").await?;
        if status == 200 {
            return Ok(json!(answer));
        }
        let status = str_of(&status);
        tracing::warn!("[whatsapp_cloud] media {what} fetch failed (id={id}, status={status})");
        Ok(Value::Null)
    }),
    app!(
        "_download_media_to_cache",
        |bot, media_id: Value, ext_hint: Option<String>| async {
            let items = load(bot, &str_of(&media_id), ext_hint).await?;
            let items = items.map_or((None, None), |(path, mime)| (Some(path), mime));
            Ok(Tuple { items })
        }
    ),
];

const UNKNOWN: &str = "application/octet-stream";

fn is_link(source: &str) -> bool {
    ["http://", "https://"]
        .iter()
        .any(|start| source.starts_with(start))
}

fn name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// The most bytes that Meta takes, and the type of a file that has no known name.
fn kind(kind: &str) -> (u64, &'static str) {
    const MB: u64 = 1024 * 1024;
    match kind {
        "image" => (5 * MB, "image/jpeg"),
        "video" => (16 * MB, "video/mp4"),
        "audio" => (16 * MB, "audio/mpeg"),
        "sticker" => (100 * 1024, "image/webp"),
        _ => (100 * MB, UNKNOWN),
    }
}

/// The end of the name for a file of this type. Python knows rare ones, such as `.oga`, that other programs do not take.
pub(super) async fn ending(any: &Live<'_>, mime: &str) -> Step<Option<String>> {
    let known = "plugins.platforms.whatsapp_cloud.adapter:_WHATSAPP_MIME_EXTENSION_OVERRIDES";
    if mime.is_empty() {
        return Ok(None);
    }
    let named = json!({
        "overrides": any.other(known), "use_defaults": false, "use_mimetypes": true, "fallback": null,
    });
    let find = any.other("plugins.platforms.whatsapp_cloud.adapter:ext_for_mime");
    find.call_named("", [mime], named).await
}

async fn mime_of(bot: &Live<'_>, path: &str, media: &str, given: Option<String>) -> Step<String> {
    if let Some(given) = given.filter(|given| !given.is_empty()) {
        return Ok(given);
    }
    let guess = "plugins.platforms.whatsapp_cloud.adapter:mimetypes.guess_type";
    let guess: Tuple<(Option<String>, Value)> = bot.function(guess, [path]).await?;
    let found = guess.items.0.filter(|mime| !mime.is_empty());
    Ok(found.unwrap_or_else(|| kind(media).1.to_owned()))
}

/// Keeps the files of a message, so that the gateway finds them when a later message quotes it.
pub(super) async fn keep_files(
    bot: &Live<'_>,
    chat: &Value,
    id: &Value,
    files: &[(String, String)],
) -> Step<()> {
    let files: Vec<_> = files.iter().map(|items| Tuple { items }).collect();
    let keep = "plugins.platforms.whatsapp_cloud.adapter:rich_sent_store.record_media_async";
    bot.function::<Value>(keep, (chat, id, files))
        .await
        .map(drop)
}

/// Gives a file to Meta, and gets its number or the reason why not.
async fn upload(
    bot: &Live<'_>,
    path: &str,
    media: &str,
    mime: Option<String>,
) -> Step<Result<Value, String>> {
    if bot.child("_http_client").await?.is_none() {
        return Ok(Err("Not connected".into()));
    }
    let Ok(about) = Path::new(path).metadata() else {
        return Ok(Err(format!("File not found: {path}")));
    };
    let (size, (most, _)) = (about.len(), kind(media));
    let name = name_of(path);
    if size > most {
        let why = format!("File {name} is {size} bytes; Cloud API {media} cap is {most} bytes");
        return Ok(Err(why));
    }
    let mime = mime_of(bot, path, media, mime).await?;
    let answer = match except(post(bot, path, name, &mime).await)? {
        Ok(answer) => answer,
        Err(error) => {
            let line = "[whatsapp_cloud] media upload failed";
            log_error(bot, MODULE, "error", line, &error).await?;
            return Ok(Err(error.text()));
        }
    };
    if answer.field::<Value>("status_code").await? != 200 {
        return problem(&answer).await.map(Err);
    }
    let answer = except(answer.call::<Value>("json", ()).await)?.unwrap_or_default();
    let id = answer.get("id").filter(|id| is_true(id));
    Ok(id
        .cloned()
        .ok_or_else(|| "Upload response missing 'id'".to_owned()))
}

async fn post<'a>(bot: &Live<'a>, path: &str, name: &str, mime: &str) -> Step<Live<'a>> {
    let file = bot
        .other("builtins:open")
        .open("", (path, "rb"), json!({}))
        .await?;
    let work = async {
        let place: String = bot.call("_graph_url", ["media"]).await?;
        let headers = bot.call_named::<Value>("_auth_headers", (), json!({"json_body": false}));
        let files = json!({
            "file": {"$tuple": [name, file.object()?, mime]},
            "messaging_product": {"$tuple": [null, "whatsapp"]}, "type": {"$tuple": [null, mime]},
        });
        let named = json!({"headers": headers.await?, "files": files});
        bot.part("_http_client")
            .await?
            .part_of_named("post", [place], named)
            .await
    };
    let answer = work.await;
    file.leave(answer).await
}

/// Sends a sound. WhatsApp shows only one format as a voice message, so an MP3 of the bot changes to it first.
async fn say(
    bot: &Live<'_>,
    chat: Value,
    path: &str,
    caption: Value,
    answered: Value,
    is_voice: bool,
) -> Step<Value> {
    let mut named = json!({"caption": caption, "reply_to": answered, "mime_type": null});
    let send = "_send_media_from_path_or_link";
    if path.to_lowercase().ends_with(".mp3") {
        let is_here = is_voice && !is_link(path) && Path::new(path).exists();
        if is_here
            && let voice = bot.call::<Value>("_convert_to_opus", [path]).await?
            && is_true(&voice)
        {
            named["mime_type"] = json!("audio/ogg; codecs=opus");
            let done = bot.call_named(send, (chat, &voice, "audio"), named).await;
            // Nobody needs the changed file any more.
            let gone = bot.function::<Value>("os:unlink", [voice]).await;
            if let Err(error) = gone
                && !is_a(bot, &error, &["builtins:OSError"]).await?
            {
                return Err(error);
            }
            return done;
        }
        if is_here || !is_voice {
            named["mime_type"] = json!("audio/mpeg");
        }
    }
    bot.call_named(send, (chat, path, "audio"), named).await
}

/// Gets a file that a person sent. Meta gives an address for the number of the file first, and it works for some
/// minutes. The answer has the path and the type of the file.
async fn load(
    bot: &Live<'_>,
    id: &str,
    ending: Option<String>,
) -> Step<Option<(String, Option<String>)>> {
    if bot.child("_http_client").await?.is_none() {
        return Ok(None);
    }
    let id = strip(id);
    // The number becomes a part of an address and of a file name.
    let is_good = |letter: char| letter.is_ascii_alphanumeric() || "._-".contains(letter);
    if id.is_empty() || !id.chars().all(is_good) {
        let id = quoted(first_letters(id, 64));
        tracing::warn!("[whatsapp_cloud] refusing malformed media id {id}");
        return Ok(None);
    }
    let headers: Value = bot
        .call_named("_auth_headers", (), json!({"json_body": false}))
        .await?;
    let server = bot.other("plugins.platforms.whatsapp_cloud.adapter:GRAPH_API_BASE");
    let (server, version): (String, Value) =
        (server.field("").await?, bot.field("_api_version").await?);
    let place = format!("{server}/{}/{id}", str_of(&version));
    let Some(answer) = bot
        .make("_graph_get", (place, &headers, "metadata", id))
        .await?
    else {
        return Ok(None);
    };
    let about = except(answer.call::<Value>("json", ()).await)?.unwrap_or_default();
    let Some(place) = about.get("url").filter(|place| is_true(place)) else {
        return Ok(None);
    };
    let mime = text_of(about.get("mime_type"));
    let Some(answer) = bot
        .make("_graph_get", (place, headers, "bytes", id))
        .await?
    else {
        return Ok(None);
    };
    let ending = match ending.filter(|ending| !ending.is_empty()) {
        Some(ending) => ending,
        None => self::ending(bot, &mime)
            .await?
            .unwrap_or_else(|| ".bin".into()),
    };
    let folder = bot.other("plugins.platforms.whatsapp_cloud.adapter:_INBOUND_MEDIA_CACHE");
    let place: HermesPath = folder.field("").await?;
    let path = HermesPath {
        path: place.path.join(format!("{id}{ending}")),
    };
    let write = async {
        // The folder of a profile that is gone does not come back for a file.
        let make = "plugins.platforms.whatsapp_cloud.adapter:mkdir_under_hermes_home";
        bot.function::<Value>(make, [&folder]).await?;
        let bytes = answer.part("content").await?;
        bot.function::<Value>("pathlib:Path.write_bytes", (&path, bytes))
            .await
    };
    match write.await {
        Err(error) if is_a(bot, &error, &["builtins:OSError"]).await? => {
            let line = format!("[whatsapp_cloud] failed to write cached media (id={id})");
            log_error(bot, MODULE, "error", &line, &error).await?;
            Ok(None)
        }
        done => {
            done?;
            let path = path.path.to_string_lossy().into_owned();
            Ok(Some((path, Some(mime).filter(|mime| !mime.is_empty()))))
        }
    }
}
