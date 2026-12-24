//! Files, pictures and voice messages that the bot sends to Matrix.

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::{
    HERE,
    markdown::relate,
    send::{has_keys, id, text_of},
    words::address_in_log,
};
use crate::{
    apps::things::{failed, result, say},
    commands::{
        function,
        loose::dict,
        step::{Step, except, is_a, new},
    },
    python::{integer, is_true, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Bytes, Tuple},
    },
};

/// The most bytes of one step of a download.
const PART: usize = 65_536;

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.matrix.media_download:read_body_capped",
        |call, limit: u64| async {
            let answer = Live::argument(call, "headers");
            read(&answer, &answer.given("chunks"), limit).await
        }
    ),
    flow!(
        "plugins.platforms.matrix.media_download:download_mxc_capped",
        |call, mxc_url: String, limit: u64| async {
            download(&Live::argument(call, "client"), &mxc_url, limit).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter.send_image",
        |call| {
            let address: String = call.get("image_url")?;
            picture(&Live::argument(&call, "self"), &address).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._download_external_media_with_cap",
        |call| {
            let address: String = call.get("url")?;
            let me = Live::argument(&call, "self");
            // Without this library, Hermes uses another one.
            me.other("aiohttp:ClientSession").part("").await.ok()?;
            load(&me, address).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter.send_image_file",
        |call| {
            let me = Live::argument(&call, "self");
            file(&me, "image_path", "m.image", json!({})).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter.send_document",
        |call| {
            let me = Live::argument(&call, "self");
            let more = json!({"file_name": me.given("file_name")});
            file(&me, "file_path", "m.file", more).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter.send_video",
        |call| {
            let me = Live::argument(&call, "self");
            file(&me, "video_path", "m.video", json!({})).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter.send_voice",
        |call| {
            let (path, is_voice): (Value, Option<bool>) =
                (call.get("audio_path")?, call.get("is_voice")?);
            let me = Live::argument(&call, "self");
            if is_voice == Some(false) {
                file(&me, "audio_path", "m.audio", json!({"is_voice": false})).await
            } else {
                sound(&me, &str_of(&path)).await
            }
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter.send_multiple_images",
        |call| {
            let images: Vec<Value> = call.get("images")?;
            let pause: f64 = call.get("human_delay")?;
            pictures(&Live::argument(&call, "self"), &images, pause).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._upload_and_send",
        |call| {
            let file = File {
                name: call.get("filename")?,
                mime: call.get("content_type")?,
                kind: call.get("msgtype")?,
                caption: call.get("caption")?,
                is_voice: call.get("is_voice")?,
                voice: call.get("voice_metadata")?,
            };
            let (room, answered, metadata): (Value, Value, Value) = (
                call.get("room_id")?,
                call.get("reply_to")?,
                call.get("metadata")?,
            );
            let me = Live::argument(&call, "self");
            upload(&me, &room, &me.given("data"), &file, &answered, &metadata).await
        }
    )
    .keeps(&["data"]),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._room_needs_encrypted_upload",
        |call| {
            let room: Value = call.get("room_id")?;
            is_encrypted(&Live::argument(&call, "self"), &room).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._media_too_large",
        |call| {
            let size: u64 = call.get("size")?;
            too_large(&Live::argument(&call, "self"), size).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._send_local_file",
        |call| {
            let (path, kind): (Value, String) = (call.get("file_path")?, call.get("msgtype")?);
            let (name, is_voice): (Option<String>, bool) =
                (call.get("file_name")?, call.get("is_voice")?);
            local(
                &Live::argument(&call, "self"),
                &path,
                kind,
                name.filter(|name| !name.is_empty()),
                is_voice,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._mxc_to_http",
        |call| {
            let address: String = call.get("mxc_url")?;
            let me = Live::argument(&call, "self");
            async {
                let Some(file) = address.strip_prefix("mxc://") else {
                    return Ok(address);
                };
                let server: String = me.field("_homeserver").await?;
                Step::Ok(format!("{server}/_matrix/client/v1/media/download/{file}"))
            }
            .await
        }
    ),
];

/// What the bot sends with a file.
struct File {
    name: String,
    mime: String,
    kind: String,
    caption: Option<String>,
    is_voice: bool,
    /// The length and the form of a voice message.
    voice: Value,
}

/// Sends a file of this computer. `from` is the argument with its path.
async fn file(me: &Live<'_>, from: &str, kind: &str, mut more: Value) -> Step<Value> {
    more["metadata"] = json!(me.given("metadata"));
    let args = (
        me.given("chat_id"),
        me.given(from),
        kind,
        me.given("caption"),
        me.given("reply_to"),
    );
    me.part_of_named("_send_local_file", args, more)
        .await
        .map(|sent| json!(sent))
}

/// Sends a sound as a voice message. For this it has to be Ogg/Opus, so another sound is changed first.
async fn sound(me: &Live<'_>, path: &str) -> Step<Value> {
    let is_ready = [".ogg", ".oga", ".opus"]
        .iter()
        .any(|ending| path.to_lowercase().ends_with(ending));
    if is_ready {
        return file(me, "audio_path", "m.audio", json!({"is_voice": true})).await;
    }
    let args = (
        me.other(&format!("{HERE}transcode_to_ogg_opus")),
        me.given("audio_path"),
    );
    let named = json!({"bitrate": "48k", "timeout": 30});
    let changed: Option<String> = me
        .other(&format!("{HERE}asyncio.to_thread"))
        .call_named("", args, named)
        .await?;
    let Some(changed) = changed.filter(|path| !path.is_empty()) else {
        // Without the program ffmpeg the sound goes as it is.
        return file(me, "audio_path", "m.audio", json!({"is_voice": true})).await;
    };
    let name: String = me
        .other("pathlib:Path")
        .part_of("", [path])
        .await?
        .part_of("with_suffix", [".ogg"])
        .await?
        .field("name")
        .await?;
    let args = (
        me.given("chat_id"),
        &changed,
        "m.audio",
        me.given("caption"),
        me.given("reply_to"),
    );
    let named = json!({"file_name": name, "metadata": me.given("metadata"), "is_voice": true});
    let sent = me.part_of_named("_send_local_file", args, named).await;
    let removed = me
        .function::<IgnoredAny>(&format!("{HERE}os.unlink"), [&changed])
        .await;
    if let Err(error) = removed
        && !is_a(me, &error, &["builtins:OSError"]).await?
    {
        return Err(error);
    }
    sent.map(|sent| json!(sent))
}

/// Sends pictures, one message for each.
async fn pictures(me: &Live<'_>, images: &[Value], pause: f64) -> Step<Value> {
    if images.is_empty() {
        return Ok(failed("no images to send"));
    }
    let count = images.len();
    // `is_told` says that the person has the address of a picture as a text, so another note is of no use.
    let (mut is_sent, mut is_told) = (false, false);
    for (index, image) in images.iter().enumerate() {
        let number = index + 1;
        if pause > 0.0 && number > 1 {
            me.function::<IgnoredAny>(&format!("{HERE}asyncio.sleep"), [pause])
                .await?;
        }
        let image = crate::rules::values::members(image);
        let part = |index: usize| {
            image
                .and_then(|image| image.get(index))
                .filter(|part| is_true(part))
                .map_or_default(str_of)
        };
        let (address, text) = (part(0), part(1));
        let caption = match text.as_str() {
            "" => None,
            text if count > 1 => Some(format!("{text} ({number}/{count})")),
            text => Some(text.to_owned()),
        };
        let mut named = json!({
            "chat_id": me.given("chat_id"), "caption": caption, "metadata": me.given("metadata"),
        });
        let sent = if let Some(path) = address.strip_prefix("file://") {
            let path: String = me.function("urllib.parse:unquote", [path]).await?;
            named["image_path"] = path.into();
            me.part_of_named("send_image_file", (), named).await?
        } else {
            named["image_url"] = address.into();
            me.part_of_named("send_image", (), named).await?
        };
        let Tuple {
            items: (is_good, is_only_a_link, problem),
        } = crate::commands::step::read::<Tuple<(bool, bool, Value)>>(
            &sent,
            &["success", "link_fallback", "error"],
        )
        .await?;
        if !is_good {
            tracing::warn!(
                "Matrix: failed to send image {number}/{count}: {}",
                str_of(&problem)
            );
        }
        is_sent |= is_good && !is_only_a_link;
        is_told |= is_good;
    }
    let problem = (!is_sent).then_some("all images failed to send");
    Ok(result(
        json!({"success": is_sent, "error": problem, "link_fallback": is_told && !is_sent}),
    ))
}

/// Sends a picture from an address.
async fn picture(me: &Live<'_>, address: &str) -> Step<Value> {
    let (chat, caption) = (me.given("chat_id"), me.given("caption"));
    let (answered, metadata) = (me.given("reply_to"), me.given("metadata"));
    if !me
        .function::<bool>("utils.url_safety:is_safe_url", [address])
        .await?
    {
        tracing::warn!("Matrix: blocked unsafe image URL (SSRF protection)");
        let sent = me
            .other(&format!("{HERE}BasePlatformAdapter.send_image"))
            .part_of_named(
                "",
                (me, chat, address, caption, answered),
                json!({"metadata": metadata}),
            )
            .await?;
        return Ok(json!(sent));
    }
    let loaded = me
        .part_of("_download_external_media_with_cap", [address])
        .await;
    let loaded = match except(loaded)? {
        Ok(loaded) => loaded,
        Err(error) => {
            tracing::warn!(
                "Matrix: failed to download image {}: {}",
                address_in_log(me, address).await?,
                error.text()
            );
            let text = say(me, "platform.matrix.media.image_download_failed", json!({})).await?;
            let named = json!({"caption": caption, "reply_to": answered, "metadata": metadata});
            let sent = me
                .part_of_named("emit_media_warning", (chat, text), named)
                .await?;
            return Ok(json!(sent));
        }
    };
    let args = (
        chat,
        loaded.item(0).await?,
        loaded.item(2).await?,
        loaded.item(1).await?,
        "m.image",
        caption,
        answered,
        metadata,
    );
    let sent = me.part_of("_upload_and_send", args).await?;
    Ok(json!(sent))
}

fn refused(text: &str) -> HermesError {
    HermesError::new("builtins:ValueError", text)
}

/// Loads a picture from another server. Each new address is checked before the bot goes there, because a public
/// address can send the bot to a server in the own network.
async fn load(me: &Live<'_>, address: String) -> Step<Value> {
    const NEW_ADDRESS: [i64; 5] = [301, 302, 303, 307, 308];
    const MOST: usize = 20;
    let is_safe = async |address: &str| {
        me.function::<bool>("utils.url_safety:is_safe_url", [address])
            .await
    };
    if !is_safe(&address).await? {
        return Err(refused("blocked unsafe media URL"));
    }
    let name = address.rsplit('/').next().unwrap_or_default();
    let name = match name.split('?').next().unwrap_or_default() {
        "" => "image.png".to_owned(),
        name => name.to_owned(),
    };
    let ways = me
        .other(&format!("{HERE}proxy_kwargs_for_aiohttp"))
        .part_of("", [me.given("self._proxy_url")])
        .await?;
    let (for_all, for_one): (Map<String, Value>, Map<String, Value>) =
        (ways.value(0).await?, ways.value(1).await?);
    let session = me
        .other("aiohttp:ClientSession")
        .open("", (), for_all.into())
        .await?;
    let work = async {
        let session = session.object()?;
        let mut address = address;
        let mut named = for_one;
        let time = new("aiohttp:ClientTimeout", (), json!({"total": 30}));
        named.insert("timeout".to_owned(), time);
        named.insert("allow_redirects".to_owned(), false.into());
        for _ in 0..MOST {
            let scope = session
                .open("get", [&address], named.clone().into())
                .await?;
            let work = async {
                let answer = scope.object()?;
                let head = answer.part("headers").await?;
                if NEW_ADDRESS.contains(&answer.field("status").await?) {
                    let next: Value = head.call("get", ["Location"]).await?;
                    if !is_true(&next) {
                        return Err(refused("redirect missing Location"));
                    }
                    let next: String = me
                        .function("urllib.parse:urljoin", (&address, next))
                        .await?;
                    if !is_safe(&next).await? {
                        return Err(refused("blocked unsafe redirect URL"));
                    }
                    return Ok((Some(next), None));
                }
                answer.call::<IgnoredAny>("raise_for_status", ()).await?;
                let kind: Option<Value> = answer.known_field("content_type").await?;
                let kind = if let Some(kind) = kind.filter(is_true) {
                    kind
                } else {
                    let usual = ("content-type", "application/octet-stream");
                    head.call("get", usual).await?
                };
                let chunks = answer.part_of("content.iter_chunked", [PART]).await?;
                let content = me
                    .other(&format!("{HERE}read_body_capped"))
                    .part_of("", (&head, chunks, me.given("self._max_media_bytes")))
                    .await?;
                let kind = str_of(&kind);
                let kind = strip(kind.split(';').next().unwrap_or_default()).to_lowercase();
                if !kind.starts_with("image/") {
                    return Err(refused("external media is not an image"));
                }
                Ok((None, Some(json!({"$tuple": [content, kind, name]}))))
            };
            let done = work.await;
            match scope.leave(done).await? {
                (_, Some(picture)) => return Ok(picture),
                (Some(next), None) => address = next,
                (None, None) => {}
            }
        }
        Err(refused("too many redirects"))
    };
    let done = work.await;
    session.leave(done).await
}

/// The content of an answer. It must not be larger than `limit`, also when its head tells another size.
async fn read(head: &Live<'_>, parts: &Live<'_>, limit: u64) -> Step<Bytes> {
    let refused = |size: &str| {
        let text = format!("media exceeds Matrix limit ({size}> {limit} bytes)");
        HermesError::new(
            "plugins.platforms.matrix.media_download:MatrixMediaTooLarge",
            text,
        )
    };
    for name in ["Content-Length", "content-length"] {
        let size: Value = head.call("get", [name]).await?;
        if is_true(&size) {
            let size = integer(&str_of(&size)).unwrap_or_default();
            if u64::try_from(size).is_ok_and(|size| size > limit) {
                return Err(refused(&format!("{size} ")));
            }
            break;
        }
    }
    let parts = parts.part_of("__aiter__", ()).await?;
    let mut content = Vec::new();
    loop {
        match parts.call::<Bytes>("__anext__", ()).await {
            Ok(Bytes(part)) => content.extend(part),
            Err(error) if error.is("builtins:StopAsyncIteration") => return Ok(Bytes(content)),
            Err(error) => return Err(error),
        }
        if u64::try_from(content.len()).is_ok_and(|size| size > limit) {
            return Err(refused(""));
        }
    }
}

/// Loads a file of Matrix. The library itself has no limit for the size.
async fn download(client: &Live<'_>, address: &str, limit: u64) -> Step<Bytes> {
    let api = client.part("api").await?;
    let versions = client.part_of("versions", ()).await?;
    let needs_token: bool = versions.call("supports", ["v1.11"]).await?;
    let named = json!({"authenticated": needs_token});
    let url: Value = api.call_named("get_download_url", [address], named).await?;
    let mut query = json!({"allow_redirect": "true"});
    let mut head = json!({});
    if needs_token {
        let token: Value = api.field("token").await?;
        head["Authorization"] = format!("Bearer {}", str_of(&token)).into();
        let user: Value = api.field("as_user_id").await?;
        if is_true(&user) {
            query["user_id"] = user;
        }
    }
    let number: Value = api.call("log_download_request", (&url, &query)).await?;
    let clock = async || {
        let clock = "plugins.platforms.matrix.media_download:time.monotonic";
        api.function::<f64>(clock, ()).await
    };
    let start = clock().await?;
    let named = json!({"params": query, "headers": head});
    let session = api.part("session").await?;
    let scope = session.open("get", [&url], named).await?;
    let answer = scope.object()?;
    let work = async {
        answer.call::<IgnoredAny>("raise_for_status", ()).await?;
        let parts = answer.part_of("content.iter_chunked", [PART]).await?;
        read(&answer.part("headers").await?, &parts, limit).await
    };
    let done = work.await;
    let end = async {
        let took = clock().await? - start;
        let status: Value = answer.field("status").await?;
        api.run("log_download_request_done", (url, number, took, status))
            .await
    };
    scope.leave(end.await.and(done)).await
}

async fn too_large(me: &Live<'_>, size: u64) -> Step<Value> {
    let most: i64 = me.field("_max_media_bytes").await?;
    Ok(failed(&format!(
        "Media file exceeds Matrix limit ({size} > {most} bytes)"
    )))
}

/// Whether the bot must encrypt a file for this room.
async fn is_encrypted(me: &Live<'_>, room: &Value) -> Step<bool> {
    if !has_keys(me).await? {
        return Ok(false);
    }
    let Some(store) = me.child("_client.state_store").await? else {
        return Ok(false);
    };
    if !store.is_true().await? {
        return Ok(false);
    }
    let answer = store
        .call::<Value>("is_encrypted", [id("RoomID", room)])
        .await;
    Ok(except(answer)?.is_ok_and(|answer| is_true(&answer)))
}

/// Gives a file to the server and sends a message with it.
async fn upload(
    me: &Live<'_>,
    room: &Value,
    data: &Live<'_>,
    file: &File,
    answered: &Value,
    metadata: &Value,
) -> Step<Value> {
    let size = u64::try_from(data.length().await?).unwrap_or(u64::MAX);
    let most: i64 = me.field("_max_media_bytes").await?;
    if u64::try_from(most).is_ok_and(|most| size > most) || most < 0 {
        return too_large(me, size).await;
    }
    let (mut content, mut keys, mut sent_size) = (None, None, size);
    if me.call("_room_needs_encrypted_upload", [room]).await? {
        let work = async {
            let made = me
                .other("mautrix.crypto.attachments:encrypt_attachment")
                .part_of("", [data])
                .await?;
            Step::Ok((made.item(0).await?, made.item(1).await?))
        };
        match except(work.await)? {
            Ok((new, about)) => {
                if let Some(new) = &new {
                    sent_size = u64::try_from(new.length().await?).unwrap_or(u64::MAX);
                }
                (content, keys) = (new, about);
            }
            Err(error) => {
                let problem = error.text();
                tracing::error!("Matrix: attachment encryption failed: {problem}");
                return Ok(failed(&problem));
            }
        }
    }
    let named = json!({"mime_type": file.mime, "filename": file.name, "size": sent_size});
    let address = async {
        let address: Value = me
            .call_named(
                "_client.upload_media",
                [content.as_ref().unwrap_or(data)],
                named,
            )
            .await?;
        text_of(me, address).await
    };
    let address = match except(address.await)? {
        Ok(address) => address,
        Err(error) => {
            let problem = error.text();
            tracing::error!("Matrix: upload failed: {problem}");
            return Ok(failed(&problem));
        }
    };
    let caption = file.caption.as_deref().filter(|text| !text.is_empty());
    let mut message = Map::new();
    let mut info = json!({"mimetype": file.mime, "size": size});
    message.insert("msgtype".to_owned(), file.kind.as_str().into());
    message.insert("body".to_owned(), caption.unwrap_or(&file.name).into());
    if let Some(keys) = keys {
        let mut keys: Map<String, Value> = keys.call("serialize", ()).await?;
        keys.insert("url".to_owned(), address.into());
        message.insert("file".to_owned(), keys.into());
    } else {
        message.insert("url".to_owned(), address.into());
    }
    if file.is_voice {
        message.insert("org.matrix.msc3245.voice".to_owned(), json!({}));
        let known = dict(&file.voice).into_iter().flatten();
        let about: Map<String, Value> = known
            .filter(|(name, value)| {
                ["duration", "waveform"].contains(&name.as_str()) && !value.is_null()
            })
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect();
        if let Some(duration) = about.get("duration") {
            info["duration"] = duration.clone();
        }
        if !about.is_empty() {
            message.insert("org.matrix.msc1767.audio".to_owned(), about.into());
        }
    }
    message.insert("info".to_owned(), info);
    relate(&mut message, answered, metadata);
    me.part_of("_send_content_event", (room, message))
        .await
        .map(|sent| json!(sent))
}

/// Reads a file of this computer and sends it.
async fn local(
    me: &Live<'_>,
    path: &Value,
    kind: String,
    name: Option<String>,
    is_voice: bool,
) -> Step<Value> {
    let (room, caption) = (me.given("room_id"), me.given("caption"));
    let (answered, metadata) = (me.given("reply_to"), me.given("metadata"));
    let file = me
        .other("pathlib:Path")
        .part_of("", [path])
        .await?
        .part_of("expanduser", ())
        .await?;
    if !file.call::<bool>("exists", ()).await? {
        // The path is of this computer, so the chat must not see it.
        let app: Value = me.field("name").await?;
        tracing::warn!(
            "[{}] upload fallback: media file not found for {}",
            str_of(&app),
            str_of(path)
        );
        let text = say(me, "platform.shared.media.attachment_failed", json!({})).await?;
        let named = json!({"caption": caption, "reply_to": answered, "metadata": metadata});
        let sent = me
            .part_of_named("emit_media_warning", (room, text), named)
            .await?;
        return Ok(json!(sent));
    }
    let size = async {
        file.part_of("stat", ())
            .await?
            .field::<u64>("st_size")
            .await
    };
    let size = match size.await {
        Ok(size) => size,
        Err(error) if is_a(me, &error, &["builtins:OSError"]).await? => 0,
        Err(error) => return Err(error),
    };
    let most: i64 = me.field("_max_media_bytes").await?;
    if i64::try_from(size).is_ok_and(|size| size > most) {
        return too_large(me, size).await;
    }
    let name = match name {
        Some(name) => name,
        None => file.field("name").await?,
    };
    let voice: Value = if is_voice {
        // The programs that read the sound can take some seconds.
        let measure = me.other(&format!("{HERE}_matrix_voice_metadata_for_file"));
        me.other(&format!("{HERE}asyncio.to_thread"))
            .call("", (measure, &file))
            .await?
    } else {
        Value::Null
    };
    let content = file.part_of("read_bytes", ()).await?;
    let guess = me
        .other(&format!("{HERE}mimetypes.guess_type"))
        .part_of("", [&name])
        .await?;
    let mime: Option<String> = guess.value(0).await?;
    let mime = mime
        .filter(|mime| !mime.is_empty())
        .unwrap_or_else(|| "application/octet-stream".to_owned());
    let args = json!([
        room, content, name, mime, kind, caption, answered, metadata, is_voice, voice
    ]);
    let sent = me.part_of("_upload_and_send", args).await?;
    Ok(json!(sent))
}
