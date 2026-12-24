//! Files for LINE. It loads each file from an address of the gateway, so the bot makes a secret address for it that
//! works for a short time.

use std::path::Path;

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{HERE, send::is_connected, words::message};
use crate::gateway::{
    apps::things::failed,
    commands::{
        function,
        loose::Float,
        step::{Step, except, new},
    },
    python::{is_true, str_of},
    rules::{Rule, live::Live, values::Tuple},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.line.adapter:LineAdapter._register_media",
        |call| {
            let (path, is_ours): (Value, bool) = (call.get("file_path")?, call.get("cleanup")?);
            register(&Live::argument(&call, "self"), &path, is_ours).await
        }
    ),
    function!(
        "plugins.platforms.line.adapter:LineAdapter._media_url",
        |call| {
            let (token, name): (String, Value) = (call.get("token")?, call.get("filename")?);
            address(&Live::argument(&call, "self"), &token, &name).await
        }
    ),
    function!(
        "plugins.platforms.line.adapter:LineAdapter._serve_file",
        |call| { serve(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.line.adapter:LineAdapter._expire_link",
        |call| {
            let path: Value = call.get("path")?;
            let me = Live::argument(&call, "self");
            async {
                if me.call("_media_temp_paths.__contains__", [&path]).await? {
                    me.call::<IgnoredAny>("_media_temp_paths.discard", [&path])
                        .await?;
                    me.function::<IgnoredAny>(&format!("{HERE}_unlink_quietly"), [path])
                        .await?;
                }
                Step::Ok(())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.line.adapter:LineAdapter._missing_public_url",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                if base(&me).await?.is_some() {
                    return Ok(false);
                }
                let host: Option<String> = me.field("webhook_host").await?;
                Step::Ok(host.is_none_or(|host| ["0.0.0.0", "::", ""].contains(&&*host)))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.line.adapter:LineAdapter._check_media_file",
        |call| {
            let (kind, path): (String, String) = (call.get("kind")?, call.get("file_path")?);
            let me = Live::argument(&call, "self");
            async {
                Step::Ok(match problem_with(&me, &kind, &path).await? {
                    Some(problem) => json!({"$tuple": [null, failed(&problem)]}),
                    None => json!({"$tuple": [new("pathlib:Path", [path], json!({})), null]}),
                })
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.line.adapter:LineAdapter._handle_media",
        |call| { show(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.line.adapter:LineAdapter.send_image_file",
        |call| {
            let caption: Option<String> = call.get("caption")?;
            let me = Live::argument(&call, "self");
            async {
                let file = me
                    .part_of("_check_media_file", ("image", me.given("image_path")))
                    .await?;
                if let Some(problem) = file.item(1).await? {
                    return Ok(json!(problem));
                }
                let url: String = me.call("_serve_file", [file.item(0).await?]).await?;
                if !url.to_lowercase().starts_with("https://") {
                    return Ok(failed(&format!("LINE image URL must be HTTPS: {url}")));
                }
                let mut messages = vec![
                    json!({"type": "image", "originalContentUrl": url, "previewImageUrl": url}),
                ];
                let caption = caption.filter(|caption| !caption.is_empty());
                messages.extend(caption.map(|caption| message(&caption)));
                send(&me, &messages).await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.line.adapter:LineAdapter.send_voice",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let file = me
                    .part_of("_check_media_file", ("audio", me.given("audio_path")))
                    .await?;
                if let Some(problem) = file.item(1).await? {
                    return Ok(json!(problem));
                }
                let url: String = me.call("_serve_file", [file.item(0).await?]).await?;
                let time: Value = me
                    .function("builtins:int", [me.given("duration_ms")])
                    .await?;
                let message = json!({"type": "audio", "originalContentUrl": url, "duration": time});
                send(&me, &[message]).await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.line.adapter:LineAdapter.send_video",
        |call| {
            let picture: Option<String> = call.get("preview_path")?;
            video(&Live::argument(&call, "self"), picture).await
        }
    ),
];

const MEGABYTE: u64 = 1024 * 1024;

async fn send(me: &Live<'_>, messages: &[Value]) -> Step<Value> {
    me.part_of("_send_messages", (me.given("chat_id"), messages))
        .await
        .map(|sent| json!(sent))
}

/// The start of the address that LINE can reach. The second one is for a profile that shares its web server.
async fn base(me: &Live<'_>) -> Step<Option<String>> {
    let own: Value = me.field("public_base_url").await?;
    if is_true(&own) {
        return Ok(Some(str_of(&own)));
    }
    let shared: Option<Value> = me.known_field("_shared_ingress_base").await?;
    Ok(shared.filter(is_true).map(|shared| str_of(&shared)))
}

/// The secret name of a file, with its path and the time when the name ends.
type Kept = Tuple<(String, Tuple<(Value, Float)>)>;

/// Keeps a file under a new secret name, and forgets the old names.
async fn register(me: &Live<'_>, path: &Value, is_ours: bool) -> Step<String> {
    let now: Float = me.function(&format!("{HERE}time.time"), ()).await?;
    let known = me.part_of("_media_tokens.items", ()).await?;
    let known: Vec<Kept> = known.function("builtins:list", [&known]).await?;
    for Tuple {
        items: (token, kept),
    } in known
    {
        let (path, end) = kept.items;
        if now.0 > end.0 {
            me.call::<IgnoredAny>("_media_tokens.pop", (token, Value::Null))
                .await?;
            me.call::<IgnoredAny>("_expire_link", [path]).await?;
        }
    }
    let path: String = me.function("os.path:realpath", [path]).await?;
    let token: String = me
        .function(&format!("{HERE}secrets.token_urlsafe"), [32])
        .await?;
    let time: Float = me.field("_media_ttl").await?;
    let kept = json!({"$tuple": [path, now.0 + time.0]});
    me.put("_media_tokens", &token, kept).await?;
    if is_ours {
        me.call::<IgnoredAny>("_media_temp_paths.add", [path])
            .await?;
    }
    Ok(token)
}

async fn address(me: &Live<'_>, token: &str, name: &Value) -> Step<String> {
    let base = if let Some(base) = base(me).await? {
        base
    } else {
        // Nobody can reach this computer by this address. It is only a well-formed one.
        let host = if me.call("_missing_public_url", ()).await? {
            "127.0.0.1".to_owned()
        } else {
            str_of(&me.field("webhook_host").await?)
        };
        match me.field::<Value>("webhook_port").await? {
            port if port == 443 => format!("https://{host}"),
            port => format!("https://{host}:{}", str_of(&port)),
        }
    };
    let name: String = me
        .other(&format!("{HERE}_urlquote"))
        .call_named("", [name], json!({"safe": ""}))
        .await?;
    Ok(format!("{base}/line/media/{token}/{name}"))
}

/// Gives a file an address.
async fn serve(me: &Live<'_>) -> Step<String> {
    let path = me.given("path");
    let name: String = path.field("name").await?;
    let full: String = me.function("os.path:realpath", [&path]).await?;
    let staged = me.part_of("staged_media_paths.get", ()).await?;
    if !staged.call::<bool>("__contains__", [&full]).await? {
        let token: String = me.call("_register_media", [full]).await?;
        return me.call("_media_url", (token, name)).await;
    }
    // LINE loads the file later, and the gateway removes its own copy after this message. So the file gets a second
    // name in another folder.
    let folder: String = me
        .function(&format!("{HERE}tempfile.gettempdir"), ())
        .await?;
    let folder: String = me.function("os.path:realpath", [folder]).await?;
    let word: String = me
        .function(&format!("{HERE}secrets.token_hex"), [16])
        .await?;
    let end = crate::gateway::apps::text::ending(&full);
    let link = format!("{folder}/line-{word}{end}");
    me.function::<IgnoredAny>(&format!("{HERE}os.link"), (full, &link))
        .await?;
    let token: String = me
        .call_named("_register_media", [&link], json!({"cleanup": true}))
        .await?;
    let time = me.given("self._media_ttl");
    let forget = me.given("self._expire_link");
    me.other(&format!("{HERE}asyncio.get_running_loop"))
        .part_of("", ())
        .await?
        .later("call_later", (time, forget, link))
        .await?;
    me.call("_media_url", (token, name)).await
}

/// Why the bot cannot send a file.
async fn problem_with(me: &Live<'_>, kind: &str, path: &str) -> Step<Option<String>> {
    let (most, size_problem, address_problem) = match kind {
        "image" => (
            10 * MEGABYTE,
            "image exceeds 10 MB LINE limit",
            "LINE_PUBLIC_URL must be set to send images (LINE only accepts publicly reachable HTTPS URLs)",
        ),
        "audio" => (
            200 * MEGABYTE,
            "audio exceeds 200 MB LINE limit",
            "LINE_PUBLIC_URL must be set to send audio",
        ),
        _ => (
            200 * MEGABYTE,
            "video exceeds 200 MB LINE limit",
            "LINE_PUBLIC_URL must be set to send video",
        ),
    };
    let about = tokio::fs::metadata(Path::new(path)).await;
    let problem = match about {
        Ok(about) if about.is_file() => {
            if about.len() > most {
                size_problem
            } else if !is_connected(me).await? {
                "LINE adapter not connected"
            } else if me.call("_missing_public_url", ()).await? {
                address_problem
            } else {
                return Ok(None);
            }
        }
        _ => return Ok(Some(format!("{kind} file not found: {path}"))),
    };
    Ok(Some(problem.to_owned()))
}

/// Gives a file to LINE. Only files in the folder for short files and in the folder of Hermes go out.
async fn show(me: &Live<'_>) -> Step<Value> {
    let answer = async |status: u16, text: &str| {
        let named = json!({"status": status, "text": text});
        me.other("aiohttp.web:Response")
            .part_of_named("", (), named)
            .await
            .map(|answer| json!(answer))
    };
    let token: Value = me
        .given("request")
        .call("match_info.__getitem__", ["token"])
        .await?;
    let kept: Option<Tuple<(String, Float)>> = me.call("_media_tokens.get", [&token]).await?;
    let Some(Tuple { items: (path, end) }) = kept.filter(|kept| !kept.items.0.is_empty()) else {
        return answer(404, "not found").await;
    };
    let now: Float = me.function(&format!("{HERE}time.time"), ()).await?;
    if now.0 > end.0 {
        me.call::<IgnoredAny>("_media_tokens.pop", (token, Value::Null))
            .await?;
        return answer(410, "gone").await;
    }
    let is_file = tokio::fs::metadata(&path)
        .await
        .is_ok_and(|about| about.is_file());
    if !is_file {
        return answer(404, "not found").await;
    }
    let real = async |path: Value| me.function::<String>("os.path:realpath", [path]).await;
    let home = async {
        let home: Value = me.function("hermes_constants:get_hermes_home", ()).await?;
        real(home).await
    };
    let home = if let Ok(home) = except(home.await)? {
        home
    } else {
        let usual = me.function("os.path:expanduser", ["~/.hermes"]).await?;
        real(usual).await?
    };
    let short: Value = me
        .function(&format!("{HERE}tempfile.gettempdir"), ())
        .await?;
    let folders = [real(short).await?, real("/tmp".into()).await?, home];
    let full = real(path.as_str().into()).await?;
    if !folders
        .iter()
        .any(|folder| Path::new(&full).starts_with(folder))
    {
        tracing::warn!("LINE: refusing to serve outside allowed roots: {full}");
        return answer(403, "forbidden").await;
    }
    let mime: Option<String> = me
        .other(&format!("{HERE}mimetypes.guess_type"))
        .part_of("", [&path])
        .await?
        .value(0)
        .await?;
    let mime = mime.as_deref().unwrap_or("application/octet-stream");
    let file = new("pathlib:Path", [path], json!({}));
    let named = json!({"headers": {"Content-Type": mime}});
    me.other("aiohttp.web:FileResponse")
        .part_of_named("", [file], named)
        .await
        .map(|answer| json!(answer))
}

/// Sends a film. LINE wants a picture for it, and without one the bot sends a picture with one empty point.
async fn video(me: &Live<'_>, picture: Option<String>) -> Step<Value> {
    let file = me
        .part_of("_check_media_file", ("video", me.given("video_path")))
        .await?;
    if let Some(problem) = file.item(1).await? {
        return Ok(json!(problem));
    }
    let picture = picture.filter(|path| !path.is_empty() && Path::new(path).is_file());
    let shown: String = if let Some(path) = picture {
        me.call("_serve_file", [new("pathlib:Path", [path], json!({}))])
            .await?
    } else {
        let named = json!({"suffix": ".png", "delete": false});
        let empty = me
            .other(&format!("{HERE}tempfile.NamedTemporaryFile"))
            .part_of_named("", (), named)
            .await?;
        let path: String = empty.field("name").await?;
        let work = async {
            let point = me.other(&format!("{HERE}_FALLBACK_PNG_PREVIEW"));
            empty.call::<IgnoredAny>("write", [point]).await?;
            empty.call::<IgnoredAny>("close", ()).await?;
            let token: String = me
                .call_named("_register_media", [&path], json!({"cleanup": true}))
                .await?;
            me.call("_media_url", (token, "preview.png")).await
        };
        match work.await {
            Ok(url) => url,
            Err(error) => {
                me.function::<IgnoredAny>(&format!("{HERE}_unlink_quietly"), [path])
                    .await?;
                return Err(error);
            }
        }
    };
    let url: String = me.call("_serve_file", [file.item(0).await?]).await?;
    let message = json!({"type": "video", "originalContentUrl": url, "previewImageUrl": shown});
    send(me, &[message]).await
}
