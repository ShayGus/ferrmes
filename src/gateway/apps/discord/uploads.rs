//! Sends files, pictures and voice messages to Discord.

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::{
    HERE,
    files::Way,
    id, result, say,
    words::{ending_of_a_picture, start_of},
};
use crate::gateway::{
    commands::{
        function,
        loose::dict,
        step::{Step, except, is_a, new},
    },
    python::{is_true, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Bytes, Tuple},
    },
};

const MOST_NEW_ADDRESSES: usize = 10;

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.discord.adapter:_read_url_image_with_redirect_guard",
        |call| {
            load_with_care(&Live::name(
                &call,
                "plugins.platforms.discord.adapter:is_safe_url",
            ))
            .await
        }
    ),
    Rule::plain(
        "plugins.platforms.discord.adapter_media:_ogg_opus_duration",
        &[],
        |call| Some(seconds_of(&call.get::<Bytes>("data")?.0).into()),
    ),
    function!(
        "plugins.platforms.discord.adapter_media:DiscordMediaMixin.reply_message_count",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let text: String = me.call("format_message", [me.given("content")]).await?;
                let most: usize = me.field("MAX_MESSAGE_LENGTH").await?;
                if text.chars().count() <= most {
                    return Ok(1);
                }
                Step::Ok(
                    me.part_of("truncate_message", (text, most))
                        .await?
                        .length()
                        .await?,
                )
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_media:DiscordMediaMixin.send_reply_document",
        |call| { long_answer(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.discord.adapter_media:DiscordMediaMixin.delete_message",
        |call| { remove(&Live::argument(&call, "self"), &call.get("message_id")?).await }
    ),
    function!(
        "plugins.platforms.discord.adapter_media:DiscordMediaMixin._discord_upload_limit_bytes",
        |call| { most_bytes(&Live::argument(&call, "channel")).await }
    ),
    function!(
        "plugins.platforms.discord.adapter_media:DiscordMediaMixin._reject_oversized_upload",
        |call| {
            let (path, name): (String, String) = (call.get("file_path")?, call.get("filename")?);
            refuse_a_large_one(&Live::argument(&call, "self"), &path, &name).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_media:DiscordMediaMixin._send_file_attachment",
        |call| {
            let (path, name): (String, Option<String>) =
                (call.get("file_path")?, call.get("file_name")?);
            upload(&Live::argument(&call, "self"), &path, name).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_media:DiscordMediaMixin.send_multiple_images",
        |call| {
            let images: Pictures = call.get("images")?;
            let pause: f64 = call.get("human_delay")?;
            pictures(&Live::argument(&call, "self"), images, pause).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_media:DiscordMediaMixin.send_voice",
        |call| {
            let (me, is_voice): (_, Option<bool>) =
                (Live::argument(&call, "self"), call.get("is_voice")?);
            if is_voice == Some(false) {
                local(&me, "audio_path", "Audio file not found", "audio").await
            } else {
                sound_message(&me, &call.get::<String>("audio_path")?).await
            }
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_media:DiscordMediaMixin._ogg_opus_voice_payload",
        |call| {
            let any = Live::name(
                &call,
                "plugins.platforms.discord.adapter_media:_ogg_opus_duration",
            );
            as_opus(&any, &call.get("audio_path")?).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_media:DiscordMediaMixin._post_voice_message",
        |call| {
            let seconds: f64 = call.get("duration_secs")?;
            post_a_voice(&Live::argument(&call, "self"), seconds).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_media:DiscordMediaMixin._send_local_file",
        |call| {
            let (missing, kind): (String, String) = (call.get("not_found")?, call.get("kind")?);
            let me = Live::argument(&call, "self");
            async {
                let named =
                    json!({"file_name": me.given("file_name"), "metadata": me.given("metadata")});
                let args = (me.given("chat_id"), me.given("path"), me.given("caption"));
                let failed = match me.part_of_named("_send_file_attachment", args, named).await {
                    Ok(done) => return Ok(json!(done)),
                    Err(error) if is_a(&me, &error, &["builtins:FileNotFoundError"]).await? => {
                        let path: Value = me.given("path").field("").await?;
                        format!("{missing}: {}", str_of(&path))
                    }
                    Err(error) => {
                        let error = except(Err::<(), _>(error))?
                            .err()
                            .map_or_default(|error| error.text());
                        let name: String = me.field("name").await?;
                        tracing::error!("[{name}] Failed to send {kind}: {error}");
                        error
                    }
                };
                Step::Ok(result(json!({"success": false, "error": failed})))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_media:DiscordMediaMixin.send_image_file",
        |call| {
            local(
                &Live::argument(&call, "self"),
                "image_path",
                "Image file not found",
                "local image",
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_media:DiscordMediaMixin.send_video",
        |call| {
            local(
                &Live::argument(&call, "self"),
                "video_path",
                "Video file not found",
                "local video",
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_media:DiscordMediaMixin.send_document",
        |call| {
            let me = Live::argument(&call, "self");
            async {
            let args = (me.given("chat_id"), me.given("file_path"), me.given("caption"));
            let named = json!({
                "file_name": me.given("file_name"), "not_found": "File not found", "kind": "document",
                "metadata": me.given("metadata"),
            });
            me.part_of_named("_send_local_file", args, named).await.map(|done| json!(done))
        }
        .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_media:DiscordMediaMixin.send_image",
        |call| {
            from_an_address(
                &Live::argument(&call, "self"),
                "image_url",
                "image",
                "send_image",
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_media:DiscordMediaMixin.send_animation",
        |call| {
            from_an_address(
                &Live::argument(&call, "self"),
                "animation_url",
                "animation",
                "send_animation",
            )
            .await
        }
    ),
];

type Pictures = Vec<Tuple<(String, Option<String>)>>;

/// The names of a file of Hermes that has more code for Discord.
const BASE: &str = "gateway.platforms.base:BasePlatformAdapter.";
/// The most bytes of a file outside a server that pays Discord for more. Since 2026-09-03.
const USUAL_MOST: u64 = 20 * 1024 * 1024;

/// The length of a voice message in Ogg/Opus. Discord shows it, and the size of the file does not say it.
fn seconds_of(data: &[u8]) -> Option<f64> {
    let head = 27 + usize::from(*data.get(26)?);
    let start = data.get(head..head + 12)?;
    if !data.starts_with(b"OggS") || !start.starts_with(b"OpusHead") {
        return None;
    }
    let skipped = i64::from(u16::from_le_bytes([start[10], start[11]]));
    let (mut end, mut at) = (None, 0);
    // The letters `OggS` can also be inside a page, so the length of each page counts.
    while let Some(page) = data
        .get(at..)
        .filter(|page| page.starts_with(b"OggS") && page.len() >= 27)
    {
        let body = 27 + usize::from(page[26]);
        let Some(lengths) = page.get(27..body) else {
            break;
        };
        let place = page
            .get(6..14)
            .and_then(|place| place.try_into().ok())
            .map(i64::from_le_bytes)?;
        // No part ends on a page with -1.
        if place != -1 {
            end = Some(place);
        }
        at += body + lengths.iter().copied().map(usize::from).sum::<usize>();
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "a voice message has far less than 2^52 steps"
    )]
    let seconds = (end? - skipped) as f64 / 48_000.0;
    (seconds > 0.0).then_some(seconds)
}

/// The channel or the thread for a file.
async fn place<'a>(me: &Live<'a>) -> Step<Option<Live<'a>>> {
    let args = (me.given("chat_id"), me.given("metadata"));
    let place: Value = me
        .function(&format!("{HERE}_prompt_target_id"), args)
        .await?;
    let channel = me.make("_resolve_channel", [place]).await?;
    Ok(match channel {
        Some(channel) if channel.is_true().await? => Some(channel),
        _ => None,
    })
}

async fn no_channel(me: &Live<'_>) -> Step<Value> {
    let chat: Value = me.given("chat_id").field("").await?;
    Ok(result(
        json!({"success": false, "error": format!("Channel {} not found", str_of(&chat))}),
    ))
}

async fn is_ready(me: &Live<'_>) -> Step<bool> {
    Ok(me.child("_client").await?.is_some())
}

fn not_connected() -> Value {
    result(json!({"success": false, "error": "Not connected"}))
}

async fn sent(message: &Live<'_>) -> Step<Value> {
    let number: Value = message.field("id").await?;
    Ok(result(
        json!({"success": true, "message_id": str_of(&number)}),
    ))
}

/// Sends a long answer as a file. When Discord took the message without the file, the message goes away again.
async fn long_answer(me: &Live<'_>) -> Step<Value> {
    let args = (
        me.given("chat_id"),
        me.given("file_path"),
        me.given("caption"),
    );
    let named = json!({
        "file_name": me.given("file_name"), "not_found": "File not found", "kind": "reply file",
        "metadata": me.given("metadata"),
    });
    let done = me.part_of_named("_send_local_file", args, named).await?;
    let message: Value = done.field("message_id").await?;
    if done.field("success").await? || !is_true(&message) {
        return Ok(json!(done));
    }
    let raw: Option<Value> = done.field("raw_response").await?;
    let thread = raw
        .as_ref()
        .and_then(dict)
        .and_then(|raw| raw.get("thread_id"))
        .filter(|thread| is_true(thread));
    if let Some(thread) = thread
        && let Some(metadata) = me.given_or_none("metadata")
        && is_true(&metadata.call("get", ["_interim_send"]).await?)
    {
        // The next text goes to the thread that this message started.
        metadata.put("", "thread_id", thread).await?;
        return Ok(json!(done));
    }
    me.call::<IgnoredAny>("delete_message", (me.given("chat_id"), str_of(&message)))
        .await?;
    done.set("message_id", Value::Null).await?;
    Ok(json!(done))
}

async fn remove(me: &Live<'_>, message: &Value) -> Step<bool> {
    if !is_ready(me).await? {
        return Ok(false);
    }
    let work = async {
        let args = (me.given("chat_id"), Value::Null);
        let place: Value = me
            .function(&format!("{HERE}_prompt_target_id"), args)
            .await?;
        let Some(channel) = me.make("_resolve_channel", [place]).await? else {
            return Ok(false);
        };
        let number: Value = me.function("builtins:int", [message]).await?;
        channel
            .part_of("get_partial_message", [number])
            .await?
            .call::<IgnoredAny>("delete", ())
            .await?;
        Step::Ok(true)
    };
    match except(work.await)? {
        Ok(is_gone) => Ok(is_gone),
        Err(error) => {
            let name: String = me.field("name").await?;
            tracing::debug!(
                "[{name}] Could not delete Discord message {}: {}",
                str_of(message),
                error.text()
            );
            Ok(false)
        }
    }
}

/// The most bytes of a file in this channel. The number of `discord.py` can be older than that of Discord.
async fn most_bytes(channel: &Live<'_>) -> Step<u64> {
    let most: Option<Value> = channel.known_field("guild.filesize_limit").await?;
    Ok(most
        .as_ref()
        .and_then(Value::as_u64)
        .map_or(USUAL_MOST, |most| most.max(USUAL_MOST)))
}

fn megabytes(bytes: u64) -> f64 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "a file has far less than 2^52 bytes, and this number is shown"
    )]
    let bytes = bytes as f64;
    bytes / f64::from(1024 * 1024)
}

async fn size_of(me: &Live<'_>, path: &str) -> Step<Result<u64, HermesError>> {
    match me.function("os.path:getsize", [path]).await {
        Ok(size) => Ok(Ok(size)),
        Err(error) if is_a(me, &error, &["builtins:OSError"]).await? => Ok(Err(error)),
        Err(error) => Err(error),
    }
}

/// The result for a file that Discord would refuse. The person reads why. `None` means that the file can go.
async fn refuse_a_large_one(me: &Live<'_>, path: &str, filename: &str) -> Step<Value> {
    let channel = me.given("channel");
    let size = match size_of(me, path).await? {
        Ok(size) => size,
        Err(error) => {
            let text = format!("Cannot stat file {filename}: {}", error.text());
            return Ok(result(json!({"success": false, "error": text})));
        }
    };
    let most: u64 = me.call("_discord_upload_limit_bytes", [&channel]).await?;
    if size <= most {
        return Ok(Value::Null);
    }
    let (size, most) = (
        format!("{:.1}", megabytes(size)),
        format!("{:.0}", megabytes(most)),
    );
    let error =
        format!("File too large for Discord upload: {filename} is {size} MB (limit {most} MB)");
    let name: String = me.field("name").await?;
    tracing::warn!("[{name}] {error}");
    let named = json!({"filename": filename, "size_mb": size, "limit_mb": most});
    let notice = say(me, "platform.discord.media.upload_too_large", named).await?;
    let caption = id(Some(&me.given("caption").field("").await?));
    let tell = async {
        let is_shown: bool = me.call("warning_notifications_enabled", ()).await?;
        if !is_shown && caption.is_empty() {
            return Ok(());
        }
        let is_forum: bool = me.call("_is_forum_parent", [&channel]).await?;
        match (is_shown, is_forum) {
            (true, true) => Ok(()),
            (false, true) => me
                .call::<IgnoredAny>("_send_to_forum", (&channel, caption))
                .await
                .map(|_| ()),
            (_, false) => {
                let text = if is_shown { notice } else { caption };
                channel
                    .call_named::<IgnoredAny>("send", (), json!({"content": text}))
                    .await
                    .map(|_| ())
            }
        }
    };
    if except(tell.await)?.is_err() {
        tracing::debug!("[{name}] Failed to send oversized-file notice for {filename}");
    }
    Ok(result(json!({"success": false, "error": error})))
}

/// The last part of a path, as `os.path.basename` gives it.
fn name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or_default()
}

/// Sends a file. In a forum it starts a thread.
async fn upload(me: &Live<'_>, path: &str, filename: Option<String>) -> Step<Value> {
    if !is_ready(me).await? {
        return Ok(not_connected());
    }
    if !me.function::<bool>("os.path:isfile", [path]).await? {
        return Ok(result(
            json!({"success": false, "error": format!("File not found: {path}")}),
        ));
    }
    let Some(channel) = place(me).await? else {
        return no_channel(me).await;
    };
    let filename = filename
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| name_of(path).to_owned());
    let caption = me.given("caption");
    let named = json!({"caption": caption});
    let refused: Value = me
        .make_named(
            "_reject_oversized_upload",
            (&channel, path, &filename),
            named,
        )
        .await?
        .map_or(Value::Null, |refused| json!(refused));
    if !refused.is_null() {
        return Ok(refused);
    }
    let (name, chat): (String, Value) = (
        me.field("name").await?,
        me.given("chat_id").field("").await?,
    );
    let ending = filename
        .rsplit_once('.')
        .filter(|(start, _)| !start.is_empty());
    let ending = ending.map_or_else(
        || "no-ext".to_owned(),
        |(_, ending)| format!(".{}", ending.to_lowercase()),
    );
    tracing::info!(
        "[{name}] Sending file attachment {filename} ({ending}) to {}",
        str_of(&chat)
    );
    // With a path, `discord.py` opens the file itself. An open file can be empty after a group of pictures.
    let file = me.other(&format!("{HERE}discord.File"));
    let file = file
        .part_of_named("", [path], json!({"filename": filename}))
        .await?;
    let caption = id(Some(&caption.field("").await?));
    if me.call("_is_forum_parent", [&channel]).await? {
        let named = json!({"content": strip(&caption), "files": [file]});
        return me
            .part_of_named("_forum_post_file", [&channel], named)
            .await
            .map(|done| json!(done));
    }
    let named =
        json!({"content": Some(caption).filter(|caption| !caption.is_empty()), "files": [file]});
    let message = channel.part_of_named("send", (), named).await?;
    let has_files = match message.child("attachments").await? {
        Some(files) => files.is_true().await?,
        None => false,
    };
    if has_files {
        return sent(&message).await;
    }
    let number: Value = message.known_field("id").await?.unwrap_or_default();
    let number = id(Some(&number));
    tracing::warn!("[{name}] Discord returned message {number} with no attachments for {filename}");
    let error = format!("Discord accepted the message but attached no files ({filename})");
    let number = Some(number).filter(|number| !number.is_empty());
    Ok(result(
        json!({"success": false, "error": error, "message_id": number}),
    ))
}

/// `me._send_local_file(chat, path, caption)` for one kind of file.
async fn local(me: &Live<'_>, path: &str, missing: &str, kind: &str) -> Step<Value> {
    let args = (me.given("chat_id"), me.given(path), me.given("caption"));
    let named = json!({"not_found": missing, "kind": kind, "metadata": me.given("metadata")});
    me.part_of_named("_send_local_file", args, named)
        .await
        .map(|done| json!(done))
}

/// Sends pictures, up to 10 in one message. When that fails, each picture goes alone.
async fn pictures(me: &Live<'_>, images: Pictures, pause: f64) -> Step<Value> {
    const MOST: usize = 10;
    if !is_ready(me).await? {
        return Ok(not_connected());
    }
    if images.is_empty() {
        return Ok(result(
            json!({"success": false, "error": "no images to send"}),
        ));
    }
    let name: String = me.field("name").await?;
    let one_by_one = async |images: Value, named: Value| {
        let args = (me, me.given("chat_id"), images, me.given("metadata"));
        me.other(&format!("{BASE}send_multiple_images"))
            .part_of_named("", args, named)
            .await
    };
    let channel = match except(place(me).await)? {
        Ok(Some(channel)) => channel,
        Ok(None) => {
            let chat: Value = me.given("chat_id").field("").await?;
            tracing::warn!(
                "[{name}] Channel {} not found for multi-image send",
                str_of(&chat)
            );
            return no_channel(me).await;
        }
        Err(error) => {
            tracing::warn!(
                "[{name}] Failed to resolve channel for multi-image send: {}",
                error.text()
            );
            let all = one_by_one(json!(me.given("images")), json!({"human_delay": pause})).await?;
            return Ok(json!(all));
        }
    };
    // `is_told` says that the person reads why a picture is missing, or has its address.
    let (mut is_sent, mut is_told) = (false, false);
    let count = images.len().div_ceil(MOST);
    for (index, part) in images.chunks(MOST).enumerate() {
        if pause > 0.0 && index > 0 {
            me.function::<()>("asyncio:sleep", [pause]).await?;
        }
        let mut group = Group {
            me,
            channel: &channel,
            name: &name,
            files: Vec::new(),
            notices: Vec::new(),
        };
        let work = group.send(part, index + 1, count).await;
        match except(work)? {
            Ok((sent, told)) => (is_sent, is_told) = (is_sent || sent, is_told || told),
            Err(error) => {
                tracing::warn!(
                    "[{name}] Multi-image Discord send failed (chunk {}/{count}), falling back to per-image: {}",
                    index + 1,
                    error.text()
                );
                let part = one_by_one(json!(part), json!({"human_delay": pause})).await?;
                is_sent = is_sent || part.field("success").await?;
                is_told = is_told || part.field("link_fallback").await?;
            }
        }
    }
    let error = (!is_sent).then_some("all images failed to send");
    Ok(result(
        json!({"success": is_sent, "error": error, "link_fallback": is_told && !is_sent}),
    ))
}

/// The pictures for one message.
struct Group<'a, 'b> {
    me: &'b Live<'a>,
    channel: &'b Live<'a>,
    name: &'b str,
    files: Vec<Live<'a>>,
    notices: Vec<String>,
}

impl Group<'_, '_> {
    /// Whether the pictures are in the chat, and whether the person reads why one is missing.
    async fn send(
        &mut self,
        images: &[Tuple<(String, Option<String>)>],
        number: usize,
        count: usize,
    ) -> Step<(bool, bool)> {
        let mut session = None;
        let mut result = Ok(());
        for Tuple {
            items: (address, _),
        } in images
        {
            result = if let Some(path) = address.strip_prefix("file://") {
                self.add_local(path).await
            } else {
                self.add_from(address, &mut session).await
            };
            if result.is_err() {
                break;
            }
        }
        let captions = images
            .iter()
            .filter_map(|Tuple { items: (_, text) }| text.as_deref());
        let caption = captions
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
            .next();
        let done = match result {
            Ok(()) => self.post(caption, number, count).await,
            Err(error) => Err(error),
        };
        if let Some(session) = session {
            // The pictures are sent, so a problem at the end changes nothing.
            except(session.call::<IgnoredAny>("close", ()).await)?.ok();
        }
        done
    }

    async fn post(
        &self,
        caption: Option<String>,
        number: usize,
        count: usize,
    ) -> Step<(bool, bool)> {
        let (me, channel, name) = (self.me, self.channel, self.name);
        let is_forum: bool = me.call("_is_forum_parent", [channel]).await?;
        let write = async |text: String| {
            channel
                .call_named::<IgnoredAny>("send", (), json!({"content": text}))
                .await
                .map(|_| ())
        };
        if self.files.is_empty() {
            let is_shown: bool = me.call("warning_notifications_enabled", ()).await?;
            if let Some(caption) = caption.filter(|_| !is_shown) {
                if is_forum {
                    me.call::<IgnoredAny>("_send_to_forum", (channel, caption))
                        .await?;
                } else {
                    write(caption).await?;
                }
            }
            if self.notices.is_empty() || !is_shown || is_forum {
                return Ok((false, false));
            }
            let is_told = except(write(self.notices.join("\n")).await)?.is_ok();
            if !is_told {
                tracing::debug!("[{name}] Failed to send oversized-image notices");
            }
            return Ok((false, is_told));
        }
        let mut text = json!(caption);
        if !self.notices.is_empty() {
            let lines: Vec<&str> = caption
                .iter()
                .chain(&self.notices)
                .map(String::as_str)
                .collect();
            text = me.call("warning_text", (lines.join("\n"), caption)).await?;
        }
        let files = &self.files;
        tracing::info!(
            "[{name}] Sending {} image(s) as single Discord message (chunk {number}/{count})",
            files.len()
        );
        if is_forum {
            let text = id(Some(&text));
            let named = json!({"content": strip(&text), "files": files});
            me.call_named::<IgnoredAny>("_forum_post_file", [channel], named)
                .await?;
        } else {
            channel
                .call_named::<IgnoredAny>("send", (), json!({"content": text, "files": files}))
                .await?;
        }
        Ok((true, false))
    }

    async fn add(&mut self, content: impl serde::Serialize, filename: &str) -> Step<()> {
        let file = self.me.other("discord:File");
        self.files.push(
            file.part_of_named("", [content], json!({"filename": filename}))
                .await?,
        );
        Ok(())
    }

    async fn add_local(&mut self, address: &str) -> Step<()> {
        let (me, name) = (self.me, self.name);
        let path: String = me.function("urllib.parse:unquote", [address]).await?;
        if !me.function::<bool>("os.path:exists", [&path]).await? {
            tracing::warn!("[{name}] Skipping missing image: {path}");
            return Ok(());
        }
        let size = match size_of(me, &path).await? {
            Ok(size) => size,
            Err(error) => {
                tracing::warn!(
                    "[{name}] Skipping unreadable image {path}: {}",
                    error.text()
                );
                return Ok(());
            }
        };
        let most: u64 = me
            .call("_discord_upload_limit_bytes", [self.channel])
            .await?;
        let filename = name_of(&path);
        if size <= most {
            return self.add(&path, filename).await;
        }
        let (size, most) = (
            format!("{:.1}", megabytes(size)),
            format!("{:.0}", megabytes(most)),
        );
        tracing::warn!(
            "[{name}] Skipping oversized image in batch: {filename} is {size} MB (limit {most} MB)"
        );
        let named = json!({"filename": filename, "size_mb": size, "limit_mb": most});
        self.notices
            .push(say(me, "platform.discord.media.image_skipped_too_large", named).await?);
        Ok(())
    }
}

impl<'a> Group<'a, '_> {
    /// Loads a picture, because Discord does not always show one from an address.
    async fn add_from(&mut self, address: &str, session: &mut Option<Live<'a>>) -> Step<()> {
        let (me, name) = (self.me, self.name);
        if !me
            .function::<bool>(&format!("{HERE}is_safe_url"), [address])
            .await?
        {
            tracing::warn!("[{name}] Blocked unsafe image URL in batch");
            return Ok(());
        }
        let work = async {
            let way = Way::to_discord(me).await?;
            let session = match session {
                Some(session) => session,
                None => session.insert(
                    me.other("aiohttp:ClientSession")
                        .part_of_named("", (), way.session.into())
                        .await?,
                ),
            };
            let picture = Picture::load(me, session, address, way.request).await?;
            if picture.status != 200 {
                tracing::warn!(
                    "[{name}] Failed to download image (HTTP {}) in batch: {}",
                    picture.status,
                    start_of(address)
                );
                return Ok(());
            }
            let filename = format!("image_{}.{}", self.files.len(), picture.ending());
            self.add(new("io:BytesIO", [&picture.content], json!({})), &filename)
                .await
        };
        if let Err(error) = except(work.await)? {
            tracing::warn!(
                "[{name}] Download failed for {}: {}",
                start_of(address),
                error.text()
            );
        }
        Ok(())
    }
}

/// Loads a picture. Each new address that the server names must be safe too: else a server outside could make the bot read
/// from the network of the owner.
async fn load_with_care(me: &Live<'_>) -> Step<Value> {
    const NEW_ADDRESS: [i64; 5] = [301, 302, 303, 307, 308];
    let refused = |text: &str| HermesError::new("builtins:ValueError", text);
    let is_safe = async |address: &str| {
        let check = format!("{HERE}is_safe_url");
        me.function::<bool>(&check, [address]).await
    };
    let session = me.given("session");
    let mut address: String = me.given("url").field("").await?;
    let mut named: Map<String, Value> = me.given("request_kwargs").field("").await?;
    named.insert("timeout".to_owned(), json!(me.given("timeout")));
    named.insert("allow_redirects".to_owned(), false.into());
    for _ in 0..=MOST_NEW_ADDRESSES {
        if !is_safe(&address).await? {
            return Err(refused("Blocked unsafe image URL redirect"));
        }
        let scope = session.open("get", [&address], json!(named)).await?;
        let work = async {
            let answer = scope.object()?;
            let head: Option<Live<'_>> = answer.child("headers").await?;
            let head: Map<String, Value> = match head {
                Some(head) if head.is_true().await? => me.function("builtins:dict", [head]).await?,
                _ => Map::new(),
            };
            let head: Map<String, Value> = head
                .into_iter()
                .map(|(key, value)| (key.to_lowercase(), value))
                .collect();
            let status: Option<i64> = answer.known_field("status").await?;
            let status = status.unwrap_or_default();
            if !NEW_ADDRESS.contains(&status) {
                let content = answer.part_of("read", ()).await?;
                return Ok((None, json!({"$tuple": [status, content, head]})));
            }
            let Some(next) = head.get("location").filter(|next| is_true(next)) else {
                return Ok((None, json!({"$tuple": [status, Bytes(Vec::new()), head]})));
            };
            let next: String = me
                .function("urllib.parse:urljoin", (&address, str_of(next)))
                .await?;
            if !is_safe(&next).await? {
                return Err(refused("Blocked redirect to private/internal address"));
            }
            Ok((Some(next), Value::Null))
        };
        let done = work.await;
        match scope.leave(done).await? {
            (Some(next), _) => address = next,
            (None, answer) => return Ok(answer),
        }
    }
    Err(refused("Too many image URL redirects"))
}

/// A picture from an address.
struct Picture<'a> {
    status: i64,
    content: Live<'a>,
    head: Map<String, Value>,
}

impl<'a> Picture<'a> {
    async fn load(
        me: &Live<'a>,
        session: &Live<'a>,
        address: &str,
        way: Map<String, Value>,
    ) -> Step<Self> {
        let named = json!({
            "timeout": new("aiohttp:ClientTimeout", (), json!({"total": 30})), "request_kwargs": way,
        });
        let load = me.other(&format!("{HERE}_read_url_image_with_redirect_guard"));
        let answer = load.part_of_named("", (session, address), named).await?;
        let missing = || HermesError::new("builtins:TypeError", "the answer has no content");
        Ok(Self {
            status: answer.value(0).await?,
            content: answer.item(1).await?.ok_or_else(missing)?,
            head: answer.value(2).await?,
        })
    }

    fn ending(&self) -> &'static str {
        ending_of_a_picture(
            self.head
                .get("content-type")
                .and_then(Value::as_str)
                .unwrap_or("image/png"),
        )
    }
}

async fn read_bytes<'a>(me: &Live<'a>, path: &str) -> Step<Live<'a>> {
    let read = me
        .other("pathlib:Path")
        .part_of("", [path])
        .await?
        .part("read_bytes")
        .await?;
    me.other("asyncio:to_thread").part_of("", [read]).await
}

/// Sends a sound as a voice message. Discord plays only Ogg/Opus so; another sound goes as a file.
async fn sound_message(me: &Live<'_>, path: &str) -> Step<Value> {
    match except(try_sound(me, path).await)? {
        Ok(done) => Ok(done),
        Err(error) => {
            let (name, problem): (String, _) = (me.field("name").await?, error.text());
            tracing::error!("[{name}] Failed to send audio: {problem}");
            Ok(result(json!({"success": false, "error": problem})))
        }
    }
}

async fn try_sound(me: &Live<'_>, path: &str) -> Step<Value> {
    let Some(channel) = place(me).await? else {
        return no_channel(me).await;
    };
    if !me.function::<bool>("os.path:exists", [path]).await? {
        return Ok(result(
            json!({"success": false, "error": format!("Audio file not found: {path}")}),
        ));
    }
    let filename = name_of(path);
    let caption = me.given("caption");
    let named = json!({"caption": caption});
    if let Some(refused) = me
        .make_named(
            "_reject_oversized_upload",
            (&channel, path, filename),
            named,
        )
        .await?
    {
        return Ok(json!(refused));
    }
    let to = me.given("reply_to");
    let anchor = me
        .make("_reply_reference_for_send", (&to, &channel))
        .await?;
    let file = async || {
        let content = new("io:BytesIO", [read_bytes(me, path).await?], json!({}));
        me.other(&format!("{HERE}discord.File"))
            .part_of_named("", [content], json!({"filename": filename}))
            .await
    };
    if me.call("_is_forum_parent", [&channel]).await? {
        let caption = id(Some(&caption.field("").await?));
        let named = json!({"content": strip(&caption), "file": file().await?});
        return me
            .part_of_named("_forum_post_file", [&channel], named)
            .await
            .map(|done| json!(done));
    }
    if let Some(voice) = me.make("_ogg_opus_voice_payload", [path]).await? {
        let args = (&channel, voice.item(0).await?, voice.item(1).await?);
        let named = json!({"reply_to": to, "reference": anchor});
        match except(me.part_of_named("_post_voice_message", args, named).await)? {
            Ok(done) => return Ok(json!(done)),
            Err(error) => tracing::debug!(
                "Voice message flag failed, falling back to file: {}",
                error.text()
            ),
        }
    } else {
        let name: String = me.field("name").await?;
        tracing::warn!(
            "[{name}] {filename} is not Ogg/Opus and could not be transcoded (install ffmpeg for voice messages); \
             sending it as an audio attachment"
        );
    }
    let file = file().await?;
    let write = async |anchor: Option<&Live<'_>>| {
        channel
            .part_of_named("send", (), json!({"file": file, "reference": anchor}))
            .await
    };
    let message = match except(write(anchor.as_ref()).await)? {
        Ok(message) => message,
        Err(error)
            if anchor.is_some() && me.call("_is_reply_reference_rejected", [&error]).await? =>
        {
            write(None).await?
        }
        Err(error) => return Err(error),
    };
    sent(&message).await
}

/// A sound as Ogg/Opus, with its length. `ffmpeg` changes another kind.
async fn as_opus(any: &Live<'_>, path: &Value) -> Step<Value> {
    let path = str_of(path);
    let content = read_bytes(any, &path).await?;
    let length = async |content: &Live<'_>| any.call::<Option<f64>>("", [content]).await;
    if let Some(seconds) = length(&content).await? {
        return Ok(json!({"$tuple": [content, seconds]}));
    }
    let change = any.other("gateway.platforms.base:transcode_to_ogg_opus");
    let named = json!({"bitrate": "48k", "timeout": 30});
    let other: Option<String> = any
        .other("asyncio:to_thread")
        .call_named("", (change, path), named)
        .await?;
    let Some(other) = other.filter(|other| !other.is_empty()) else {
        return Ok(Value::Null);
    };
    let content = read_bytes(any, &other).await;
    match any.function::<()>("os:unlink", [&other]).await {
        Err(error) if !is_a(any, &error, &["builtins:OSError"]).await? => return Err(error),
        _ => {}
    }
    let content = content?;
    Ok(length(&content)
        .await?
        .map_or(Value::Null, |seconds| json!({"$tuple": [content, seconds]})))
}

/// Sends a voice message. `discord.py` has no function for it.
async fn post_a_voice(me: &Live<'_>, seconds: f64) -> Step<Value> {
    const IS_VOICE: u32 = 8192;
    // 256 bytes of 128 in base64: a flat line in place of the form of the sound.
    let line = format!("{}gA==", "gICA".repeat(85));
    let seconds: f64 = me.function("builtins:round", (seconds, 2)).await?;
    let mut about = json!({
        "flags": IS_VOICE,
        "attachments": [{
            "id": "0", "filename": "voice-message.ogg", "duration_secs": seconds, "waveform": line,
        }],
    });
    if me.given_or_none("reference").is_some() {
        let to: Value = me.given("reply_to").field("").await?;
        about["message_reference"] =
            json!({"message_id": str_of(&to), "fail_if_not_exists": false});
    }
    let about = crate::gateway::python::json_dumps(&about)
        .map_err(|error| HermesError::new("builtins:ValueError", error.to_string()))?;
    let form = json!([
        {"name": "payload_json", "value": about},
        {
            "name": "files[0]", "value": me.given("data"), "filename": "voice-message.ogg",
            "content_type": "audio/ogg",
        },
    ]);
    let channel: Value = me.given("channel").field("id").await?;
    let way = me.other(&format!("{HERE}discord.http.Route"));
    let way = way
        .part_of_named(
            "",
            ("POST", "/channels/{channel_id}/messages"),
            json!({"channel_id": channel}),
        )
        .await?;
    let message = me
        .part_of_named("_client.http.request", [way], json!({"form": form}))
        .await?;
    let number: Value = message.call("__getitem__", ["id"]).await?;
    Ok(result(
        json!({"success": true, "message_id": str_of(&number)}),
    ))
}

/// Loads a picture and sends it as a file. When that fails, the person gets the address.
/// `plugins.platforms.discord.adapter_media:DiscordMediaMixin._send_url_media` of Hermes.
async fn from_an_address(me: &Live<'_>, address: &str, kind: &str, base: &str) -> Step<Value> {
    if !is_ready(me).await? {
        return Ok(not_connected());
    }
    let name: String = me.field("name").await?;
    let place_of_file = me.given(address);
    let address: String = place_of_file.field("").await?;
    let as_text = async || {
        let args = (
            me,
            me.given("chat_id"),
            &place_of_file,
            me.given("caption"),
            me.given("reply_to"),
        );
        let base = me.other(&format!("{BASE}{base}"));
        base.part_of_named("", args, json!({"metadata": me.given("metadata")}))
            .await
            .map(|done| json!(done))
    };
    if !me
        .function::<bool>(&format!("{HERE}is_safe_url"), [&address])
        .await?
    {
        tracing::warn!("[{name}] Blocked unsafe {kind} URL during Discord send_{kind}");
        return as_text().await;
    }
    let work = async {
        let Some(channel) = place(me).await? else {
            return no_channel(me).await;
        };
        let way = Way::to_discord(me).await?;
        let session = me
            .other("aiohttp:ClientSession")
            .open("", (), way.session.into())
            .await?;
        let post = async {
            let picture = Picture::load(me, &session.object()?, &address, way.request).await?;
            if picture.status != 200 {
                let text = format!("Failed to download {kind}: HTTP {}", picture.status);
                return Err(HermesError::new("builtins:Exception", text));
            }
            let filename = if kind == "image" {
                format!("image.{}", picture.ending())
            } else {
                "animation.gif".to_owned()
            };
            let content = new("io:BytesIO", [&picture.content], json!({}));
            let file = me.other(&format!("{HERE}discord.File"));
            let file = file
                .part_of_named("", [content], json!({"filename": filename}))
                .await?;
            let caption = id(Some(&me.given("caption").field("").await?));
            if me.call("_is_forum_parent", [&channel]).await? {
                let named = json!({"content": strip(&caption), "file": file});
                return me
                    .part_of_named("_forum_post_file", [&channel], named)
                    .await
                    .map(|done| json!(done));
            }
            let text = Some(caption).filter(|caption| !caption.is_empty());
            sent(
                &channel
                    .part_of_named("send", (), json!({"content": text, "file": file}))
                    .await?,
            )
            .await
        };
        let done = post.await;
        session.leave(done).await
    };
    match except(work.await)? {
        Ok(done) => Ok(done),
        Err(error) => {
            tracing::error!(
                "[{name}] Failed to send {kind} attachment, falling back to URL: {}",
                error.text()
            );
            as_text().await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::seconds_of;

    fn page(place: i64, body: &[u8]) -> Vec<u8> {
        let mut page = b"OggS\0\0".to_vec();
        page.extend(place.to_le_bytes());
        page.extend([0; 12]);
        page.extend([1, u8::try_from(body.len()).expect("a short page")]);
        page.extend(body);
        page
    }

    #[test]
    fn the_length_is_in_the_last_page() {
        let mut data = page(0, b"OpusHead\x01\x01\x38\x01\x80\xbb\0\0\0\0\0");
        data.extend(page(48_312, b"OggS inside"));
        data.extend(page(-1, b"open"));
        assert_eq!(seconds_of(&data), Some(1.0));
        assert_eq!(seconds_of(b"RIFF"), None);
    }
}
