//! The files that people send to the bot. The agent gets the path of a copy on this computer, because the web addresses
//! of the apps work only for a short time.
//!
//! The content of a file can be big, so it stays in Python. Rust gets only its size and its first bytes.

use std::{fs::OpenOptions, os::unix::fs::OpenOptionsExt as _, path::Path, time::UNIX_EPOCH};

use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::{Result, ending};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    delivery::{caught, objects::in_thread, python_text::strip},
    files::resolve,
    pattern::Pattern,
    python::{first_letters, quoted, repr, whole_number},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        values::{Bytes, HermesPath, is_true},
    },
};

const BASE: &str = "gateway.platforms.base";
const SIZE: &str = ".data.__len__()";
/// 128 MiB, when the user set no other limit.
const MOST_BYTES: i64 = 128 * 1024 * 1024;
const KNOWN_FOLDERS: &str = ":_CACHE_DIR_IMPORT_DEFAULTS";
/// Three signs show that an address did not answer in time.
const TOO_SLOW: [&str; 5] = [
    "httpx:TimeoutException",
    "httpx:ConnectTimeout",
    "httpx:ReadTimeout",
    "httpx:WriteTimeout",
    "httpx:PoolTimeout",
];

/// The two functions for the folder of one kind of files: one gives the folder, the other one deletes old files in it.
/// It is `gateway.platforms.base:_cache_dir_accessors` of Hermes.
macro_rules! folder {
    ($get:literal, $clean:literal, $constant:literal, $folder:literal, $old:literal) => {
        [
            flow!($get, &[KNOWN_FOLDERS, $constant], |call| async {
                let any = Live::name(call, "gateway.platforms.base:get_hermes_dir");
                let mut folder: HermesPath = any.call("", ($folder, $old)).await?;
                let known: Map<String, Value> = call.need(KNOWN_FOLDERS).unwrap_or_default();
                let now: Value = call.need($constant).unwrap_or_default();
                // A test can give another folder.
                if let Some(known) = known.get(&$constant[1..]).filter(|known| !known.is_null())
                    && !now.is_null()
                    && now != *known
                {
                    folder = any.function("pathlib:Path", [now]).await?;
                }
                protect(&any, &folder).await?;
                Ok(folder)
            }),
            flow!(
                $clean,
                &[":time.time()"],
                |call, max_age_hours: f64| async {
                    let HermesPath { path } = Live::name(call, $get).call("", ()).await?;
                    let now: f64 = call.need(":time.time()").unwrap_or_default();
                    Ok(delete_old(&path, now - max_age_hours * 3600.0))
                }
            ),
        ]
    };
}

const IMAGES: [Rule; 2] = folder!(
    "gateway.platforms.base:get_image_cache_dir",
    "gateway.platforms.base:cleanup_image_cache",
    ":IMAGE_CACHE_DIR",
    "cache/images",
    "image_cache"
);
const SOUNDS: [Rule; 2] = folder!(
    "gateway.platforms.base:get_audio_cache_dir",
    "gateway.platforms.base:cleanup_audio_cache",
    ":AUDIO_CACHE_DIR",
    "cache/audio",
    "audio_cache"
);
const VIDEOS: [Rule; 2] = folder!(
    "gateway.platforms.base:get_video_cache_dir",
    "gateway.platforms.base:cleanup_video_cache",
    ":VIDEO_CACHE_DIR",
    "cache/videos",
    "video_cache"
);
const DOCUMENTS: [Rule; 2] = folder!(
    "gateway.platforms.base:get_document_cache_dir",
    "gateway.platforms.base:cleanup_document_cache",
    ":DOCUMENT_CACHE_DIR",
    "cache/documents",
    "document_cache"
);
const SCREENS: [Rule; 2] = folder!(
    "gateway.platforms.base:get_screenshot_cache_dir",
    "gateway.platforms.base:cleanup_screenshot_cache",
    ":SCREENSHOT_CACHE_DIR",
    "cache/screenshots",
    "browser_screenshots"
);

pub(super) const FOLDER_RULES: [&[Rule]; 5] = [&IMAGES, &SOUNDS, &VIDEOS, &DOCUMENTS, &SCREENS];

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.platforms.base:get_inbound_media_max_bytes",
        &[],
        |call| async {
            let settings = Live::name(call, "gateway.platforms.base:_config_section");
            let settings: Map<String, Value> = settings.call("", ["gateway"]).await?;
            let most = settings.get("max_inbound_media_bytes");
            Ok(most.and_then(whole_number).unwrap_or(MOST_BYTES))
        }
    ),
    flow!(
        "gateway.platforms.base:validate_inbound_media_size",
        &[],
        |call, size: i64, media_type: String, max_bytes: Option<i64>| async {
            check_size(&Live::argument(call, "size"), size, &media_type, max_bytes).await
        }
    ),
    flow!(
        "gateway.platforms.base:read_httpx_body_with_limit",
        &[],
        |call, media_type: String| async {
            read(
                &Live::argument(call, "response"),
                Live::optional(call, "body"),
                &media_type,
            )
            .await
        }
    )
    .keeps(&["body"]),
    flow!(
        "gateway.platforms.base:_secure_media_cache_dir",
        &[],
        |call, cache_dir: HermesPath| async {
            protect(&Live::argument(call, "cache_dir"), &cache_dir).await
        }
    ),
    flow!(
        "gateway.platforms.base:_write_cache_file",
        &[],
        |call, cache_dir: HermesPath, prefix: String, ext: String| async {
            write(&Live::argument(call, "data"), &cache_dir, &prefix, &ext).await
        }
    )
    .keeps(&["data"]),
    flow!(
        "gateway.platforms.base_image_sniff:_looks_like_image",
        &[SIZE],
        |call| async {
            let data = Live::argument(call, "data");
            let start = first_bytes(&data).await?;
            is_image(&data, &start, call.need(SIZE).unwrap_or_default()).await
        }
    )
    .keeps(&["data"]),
    flow!(
        "gateway.platforms.base:cache_image_from_bytes",
        &[SIZE],
        |call, ext: String| async {
            let data = Live::argument(call, "data");
            let size: i64 = call.need(SIZE).unwrap_or_default();
            check_size(&data, size, "image", None).await?;
            let start = first_bytes(&data).await?;
            if !is_image(&data, &start, size).await? {
                let start = quoted(&String::from_utf8_lossy(&start));
                let text =
                    format!("Refusing to cache non-image data as {ext} (starts with: {start})");
                return Err(HermesError::new("builtins:ValueError", text));
            }
            let folder = folder(&data, "image");
            write(&data, &folder.await?, "img", &ext).await
        }
    )
    .keeps(&["data"]),
    flow!(
        "gateway.platforms.base:cache_audio_from_bytes",
        &[SIZE],
        |call| async {
            let data = Live::argument(call, "data");
            check_size(&data, call.need(SIZE).unwrap_or_default(), "audio", None).await?;
            let folder = folder(&data, "audio");
            let folder = folder.await?;
            let ext = data.function(
                "speech.audio_container:sniff_audio_ext",
                (&data, data.given("ext")),
            );
            let ext: String = ext.await?;
            write(&data, &folder, "audio", &ext).await
        }
    )
    .keeps(&["data"]),
    flow!(
        "gateway.platforms.base:cache_video_from_bytes",
        &[SIZE],
        |call, ext: String| async {
            let data = Live::argument(call, "data");
            check_size(&data, call.need(SIZE).unwrap_or_default(), "video", None).await?;
            let folder = folder(&data, "video");
            write(&data, &folder.await?, "video", &ext).await
        }
    )
    .keeps(&["data"]),
    flow!(
        "gateway.platforms.base:cache_document_from_bytes",
        &[],
        |call, filename: Option<String>| async {
            let data = Live::argument(call, "data");
            let folder = folder(&data, "document");
            let HermesPath { path: folder } = folder.await?;
            let filename = filename.unwrap_or_default();
            let path = folder.join(format!("doc_{}_{}", short_id(), document_name(&filename)));
            if !resolve(&path).starts_with(resolve(&folder)) {
                let text = format!("Path traversal rejected: {}", quoted(&filename));
                return Err(HermesError::new("builtins:ValueError", text));
            }
            fill(&data, &path).await
        }
    )
    .keeps(&["data"]),
    flow!(
        "gateway.platforms.base:cache_image_from_bytes_async",
        &[],
        |call, ext: Value| async { cache_in_thread(call, "cache_image_from_bytes", ext).await }
    )
    .keeps(&["data"]),
    flow!(
        "gateway.platforms.base:cache_audio_from_bytes_async",
        &[],
        |call, ext: Value| async { cache_in_thread(call, "cache_audio_from_bytes", ext).await }
    )
    .keeps(&["data"]),
    flow!(
        "gateway.platforms.base:cache_video_from_bytes_async",
        &[],
        |call, ext: Value| async { cache_in_thread(call, "cache_video_from_bytes", ext).await }
    )
    .keeps(&["data"]),
    flow!(
        "gateway.platforms.base:cache_document_from_bytes_async",
        &[],
        |call, filename: Value| async {
            cache_in_thread(call, "cache_document_from_bytes", filename).await
        }
    )
    .keeps(&["data"]),
    flow!(
        "gateway.platforms.base:_cache_media_from_url",
        &[],
        |call| async { load(call).await }
    ),
    flow!(
        "gateway.platforms.base:cache_image_from_url",
        &[],
        |call| async {
            let kind = "image";
            let accept = "image/*,*/*;q=0.8";
            load_as(call, kind, accept, "cache_image_from_bytes", "Media").await
        }
    ),
    flow!(
        "gateway.platforms.base:cache_audio_from_url",
        &[],
        |call| async {
            let kind = "audio";
            let accept = "audio/*,*/*;q=0.8";
            load_as(call, kind, accept, "cache_audio_from_bytes", "Audio").await
        }
    ),
    flow!(
        "gateway.platforms.base:ssrf_redirect_guard",
        &[],
        |call| async {
            // A public address can send us on to one inside this network.
            let any = Live::argument(call, "response");
            let next = "utils.url_safety:redirect_target_from_response";
            let next: Value = any.function(next, [&any]).await?;
            let check = any.other("utils.url_safety:is_safe_url");
            if !is_true(&next) || check.says("", [&next]).await? {
                return Ok(());
            }
            let next = any.function::<String>("gateway.platforms.base:safe_url_for_log", [next]);
            let text = format!(
                "Blocked redirect to private/internal address: {}",
                next.await?
            );
            Err(HermesError::new("builtins:ValueError", text))
        }
    ),
    flow!(
        "gateway.platforms.base:CachedMedia.context_note",
        &["kind", "display_name"],
        |call, guidance: String| async {
            let any = Live::name(
                call,
                "terminal_backends.credential_files:to_agent_visible_cache_path",
            );
            let own = Live::argument(call, "self.path");
            let mut path: Option<String> = any.call("", [&own]).await?;
            let is_known = |path: &Option<String>| path.as_ref().is_some_and(|p| !p.is_empty());
            if !guidance.is_empty() && !is_known(&path) {
                let is_shared = any.other("gateway.platforms.base:is_multiplex_active");
                if is_shared.says("", ()).await? {
                    let find = "terminal_backends.credential_files:map_cache_path_to_container";
                    path = any.function(find, [&own]).await?;
                }
            }
            let kind: String = call.need("kind").unwrap_or_default();
            let name: String = call.need("display_name").unwrap_or_default();
            Ok(match path.filter(|path| !path.is_empty()) {
                Some(path) => format!("[{kind} '{name}' saved at: {path}]{guidance}"),
                None => format!("[{kind} '{name}' unavailable in this sandbox]"),
            })
        }
    ),
    flow!(
        "gateway.platforms.base:_resolve_media_ext",
        &[],
        |call, filename: Option<String>, mime_type: Option<String>| async {
            let any = Live::argument(call, "filename");
            ending_of(
                &any,
                &filename.unwrap_or_default(),
                &mime_type.unwrap_or_default(),
            )
            .await
        }
    ),
    flow!(
        "gateway.platforms.base:cache_media_bytes",
        &[],
        |call,
         filename: Option<String>,
         mime_type: Option<String>,
         default_kind: Option<String>| async {
            let data = Live::argument(call, "data");
            let (name, kind) = (filename.unwrap_or_default(), mime_type.unwrap_or_default());
            keep(&data, &name, &kind, default_kind.as_deref()).await
        }
    )
    .keeps(&["data"]),
    flow!(
        "gateway.platforms.base:cache_media_bytes_async",
        &[],
        |call| async {
            let any = Live::name(call, "asyncio:to_thread");
            let names = ["filename", "mime_type", "default_kind"];
            let named = names.map(|name| (name.to_owned(), json!(any.given(name))));
            let work = any.other("gateway.platforms.base:cache_media_bytes");
            let named = Value::Object(named.into_iter().collect());
            any.make_named("", (work, any.given("data")), named).await
        }
    )
    .keeps(&["data"]),
];

/// The folder for one kind of files.
async fn folder(any: &Live<'_>, kind: &str) -> Result<HermesPath> {
    any.function(&format!("{BASE}:get_{kind}_cache_dir"), ())
        .await
}

fn short_id() -> String {
    let id = Uuid::new_v4().simple().to_string();
    first_letters(&id, 12).to_owned()
}

/// The first bytes of a file. They show which kind of file it is.
async fn first_bytes(data: &Live<'_>) -> Result<Vec<u8>> {
    let start = data.other("builtins:slice").part_of("", (0, 80)).await?;
    let Bytes(start) = data.call("__getitem__", [start]).await?;
    Ok(start)
}

pub(super) async fn is_image(any: &Live<'_>, start: &[u8], size: i64) -> Result<bool> {
    let begins = |sign: &[u8]| start.starts_with(sign);
    let is_known = begins(b"\x89PNG\r\n\x1a\n")
        || begins(b"\xff\xd8\xff")
        || begins(b"GIF87a")
        || begins(b"GIF89a")
        || begins(b"BM")
        || (begins(b"RIFF") && start.get(8..12) == Some(b"WEBP"));
    if size >= 4 && is_known {
        return Ok(true);
    }
    // The photos of an iPhone. The first four bytes are the size of the first part, and it must fit.
    let (Some(first), Some(b"ftyp")) = (start.first_chunk(), start.get(4..8)) else {
        return Ok(false);
    };
    let first = i64::from(u32::from_be_bytes(*first));
    if first < 16 || size < first {
        return Ok(false);
    }
    let kind = "agent.image_routing:_sniff_mime_from_bytes";
    let start = Bytes(start.iter().take(16).copied().collect());
    let kind: Option<String> = any.function(kind, [start]).await?;
    Ok(kind.is_some_and(|kind| ["image/heic", "image/avif"].contains(&kind.as_str())))
}

/// A very big file must not fill the memory of the gateway.
async fn check_size(any: &Live<'_>, size: i64, kind: &str, most: Option<i64>) -> Result<()> {
    let most = if let Some(most) = most {
        most
    } else {
        any.function("gateway.platforms.base:get_inbound_media_max_bytes", ())
            .await?
    };
    if most != 0 && size > most {
        let text = format!("Inbound {kind} payload is too large ({size} bytes > {most} bytes)");
        return Err(HermesError::new("builtins:ValueError", text));
    }
    Ok(())
}

/// Reads an answer of a web server and stops when it is too big.
async fn read<'a>(answer: &Live<'a>, body: Option<Live<'a>>, kind: &str) -> Result<Live<'a>> {
    let most = "gateway.platforms.base:get_inbound_media_max_bytes";
    let most: i64 = answer.function(most, ()).await?;
    let said: Value = answer.call("headers.get", ["content-length"]).await?;
    if is_true(&said) {
        let size = match &said {
            Value::String(_) => whole_number(&said),
            other => answer.function("builtins:int", [other]).await?,
        };
        if let Some(size) = size {
            check_size(answer, size, kind, Some(most)).await?;
        } else {
            let said = repr(&said);
            tracing::debug!("Ignoring invalid Content-Length for inbound {kind}: {said}");
        }
    }
    let body = match body {
        Some(body) => body,
        None => answer.part_of("aiter_bytes", ()).await?,
    };
    let body = body.part_of("__aiter__", ()).await?;
    let (mut parts, mut size) = (Vec::new(), 0);
    loop {
        let part = match body.make("__anext__", ()).await {
            Err(error) if error.is("builtins:StopAsyncIteration") => break,
            part => part?,
        };
        let Some(part) = part else { continue };
        size += i64::try_from(part.length().await?).unwrap_or(i64::MAX);
        check_size(answer, size, kind, Some(most)).await?;
        parts.push(part);
    }
    let join = answer.other("builtins:bytes.join");
    join.part_of("", (Bytes(Vec::new()), parts)).await
}

/// Makes the folder for files of people. Only the user of this gateway can read it.
async fn protect(any: &Live<'_>, folder: &HermesPath) -> Result<()> {
    let about = json!({"parents": true, "exist_ok": true});
    let make = any.other("pathlib:Path.mkdir");
    let managed = any.other("hermes_cli.config:is_managed");
    let is_managed = caught(managed.says("", ()).await)?.unwrap_or_default();
    if !is_managed {
        // The user can let a program of the system take care of the rights of the folders.
        let own = any.other("gateway.platforms.base:make_user_dir");
        let named = json!({"parents": true, "exist_ok": true, "mode": 0o700});
        let Err(error) = caught(own.run_named("", [folder], named).await)? else {
            let protect = any.other("hermes_cli.config:_secure_dir");
            if let Err(error) = caught(protect.run("", [folder]).await)? {
                let error = error.text();
                tracing::debug!("media cache dir chmod skipped: {error}");
            }
            return Ok(());
        };
        let (error, path) = (error.text(), folder.path.display());
        tracing::debug!("media cache dir creation failed for {path}: {error}");
    }
    make.run_named("", [folder], about).await
}

/// Deletes the files that did not change since a time, and gives their number.
fn delete_old(folder: &Path, since: f64) -> usize {
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let is_old = |path: &Path| {
        let about = std::fs::metadata(path).ok()?;
        let changed = about.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
        Some(about.is_file() && changed.as_secs_f64() < since)
    };
    files
        .map(|file| file.path())
        .filter(|path| is_old(path) == Some(true) && std::fs::remove_file(path).is_ok())
        .count()
}

/// Writes a new file with a name that nobody can guess. Only the user of this gateway can read it.
async fn write(data: &Live<'_>, folder: &HermesPath, kind: &str, ext: &str) -> Result<String> {
    let path = folder.path.join(format!("{kind}_{}{ext}", short_id()));
    let mut file = OpenOptions::new();
    // When this fails, Python tries it too and gives the error.
    drop(
        file.write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&path),
    );
    fill(data, &path).await
}

async fn fill(data: &Live<'_>, path: &Path) -> Result<String> {
    let path = path.to_path_buf();
    let text = path.to_string_lossy().into_owned();
    let write = data.other("pathlib:Path.write_bytes");
    write.run("", (HermesPath { path }, data)).await?;
    Ok(text)
}

/// The name of a document without a folder. The agent reads the path in a text, where `@` has a meaning.
fn document_name(name: &str) -> String {
    let mut parts = name.split('/').rev();
    let name = parts.find(|part| !part.is_empty() && *part != ".");
    let name = name.unwrap_or_default().replace('\0', "").replace('@', "_");
    match strip(&name) {
        "" | "." | ".." => "document".to_owned(),
        name => name.to_owned(),
    }
}

async fn cache_in_thread(call: &Call, function: &str, more: Value) -> Result<Value> {
    let data = Live::argument(call, "data");
    in_thread(call, &format!("{BASE}:{function}"), json!([data, more])).await
}

async fn load_as(
    call: &Call,
    kind: &str,
    accept: &str,
    function: &str,
    label: &str,
) -> Result<Value> {
    let any = Live::name(call, "gateway.platforms.base:_cache_media_from_url");
    let about = json!({
        "media_type": kind, "accept": accept, "log_label": label,
        "cache_fn": any.other(&format!("{BASE}:{function}")),
    });
    let args = (any.given("url"), any.given("ext"), any.given("retries"));
    any.call_named("", args, about).await
}

/// Loads a file from a web address. When the server is slow or busy, it tries again.
async fn load(call: &Call) -> Result<Value> {
    let url = Live::argument(call, "url");
    let safe = || url.function::<String>("gateway.platforms.base:safe_url_for_log", [&url]);
    if !url
        .other("utils.url_safety:is_safe_url")
        .says("", [&url])
        .await?
    {
        let text = format!("Blocked unsafe URL (SSRF protection): {}", safe().await?);
        return Err(HermesError::new("builtins:ValueError", text));
    }
    let headers = json!({
        "User-Agent": "Mozilla/5.0 (compatible; HermesAgent/1.0)", "Accept": url.given("accept"),
    });
    let check = url.other("gateway.platforms.base:ssrf_redirect_guard");
    let about = json!({
        "timeout": 30.0, "follow_redirects": true, "event_hooks": {"response": [check]},
    });
    let client = url.other("utils.url_safety:create_ssrf_safe_async_client");
    let client = client.open("", (), about).await?;
    let work = async {
        let server = client.object()?;
        let retries: i64 = call.get("retries").unwrap_or_default();
        let mut attempt = 0;
        loop {
            let work = async {
                let about = json!({"headers": headers});
                let answer = server.open("stream", ("GET", &url), about).await?;
                let work = async {
                    let answer = answer.object()?;
                    answer.run("raise_for_status", ()).await?;
                    let read = url.other("gateway.platforms.base:read_httpx_body_with_limit");
                    let about = json!({"media_type": url.given("media_type")});
                    read.part_of_named("", [answer], about).await
                };
                let content = work.await;
                let content = answer.leave(content).await?;
                let args = (url.given("cache_fn"), content, url.given("ext"));
                let in_thread = url.other("asyncio:to_thread");
                in_thread.call::<Value>("", args).await
            };
            let error = match work.await {
                Err(error) if may_end(call, &error).await? && attempt < retries => error,
                done => return done,
            };
            attempt += 1;
            let wait = 1.5 * f64::from(u32::try_from(attempt).unwrap_or(u32::MAX));
            let label: String = call.get("log_label").unwrap_or_default();
            let (error, safe) = (error.text(), safe().await?);
            tracing::debug!(
                "{label} cache retry {attempt}/{retries} for {safe} ({wait:.1}s): {error}"
            );
            url.other("asyncio:sleep").run("", [wait]).await?;
        }
    };
    let done = work.await;
    client.leave(done).await
}

/// Whether a problem of a server can end alone.
async fn may_end(call: &Call, error: &HermesError) -> Result<bool> {
    if TOO_SLOW.iter().any(|slow| error.is(slow)) {
        return Ok(true);
    }
    if !error.is("httpx:HTTPStatusError") {
        return Ok(false);
    }
    let Ok(answer) = serde_json::from_value(error.field("response").clone()) else {
        return Ok(false);
    };
    let status: Option<i64> = call.field(&answer, "status_code").await?;
    Ok(status.is_some_and(|status| status >= 429))
}

/// The ending of a name, or the one for a kind of file.
async fn ending_of(any: &Live<'_>, name: &str, mime: &str) -> Result<String> {
    let ending = ending(name);
    if !ending.is_empty() {
        return Ok(ending);
    }
    let mime = mime.to_lowercase();
    any.function("gateway.platforms.base:_MIME_TO_EXT.get", (mime, ""))
        .await
}

/// Keeps one file from a chat and says what it is. `None` for a picture that is no picture.
async fn keep(
    data: &Live<'_>,
    name: &str,
    mime: &str,
    default_kind: Option<&str>,
) -> Result<Option<Value>> {
    static OTHER: Pattern = Pattern::new(r"[^\w.\- ]", "");
    let ext = ending_of(data, name, mime).await?;
    let mime = mime.to_lowercase();
    let shown = if !name.is_empty() {
        OTHER.replace(name, |_| "_".to_owned())
    } else if ext.trim_start_matches('.').is_empty() {
        "file".to_owned()
    } else {
        ext.trim_start_matches('.').to_owned()
    };
    let media = |path: Value, mime: Value, kind: &str| {
        let args = json!([path, mime, kind, shown]);
        json!({(NEW.as_str()): "gateway.platforms.base:CachedMedia", "args": args, "named": {}})
    };
    for (kind, table, default, keep, keeps_mime) in [
        (
            "image",
            "SUPPORTED_IMAGE_DOCUMENT_TYPES",
            ".jpg",
            "cache_image_from_bytes",
            true,
        ),
        (
            "video",
            "SUPPORTED_VIDEO_TYPES",
            ".mp4",
            "cache_video_from_bytes",
            false,
        ),
        (
            "audio",
            "_AUDIO_MIME_TYPES",
            ".ogg",
            "cache_audio_from_bytes",
            true,
        ),
    ] {
        let table = data.other(&format!("{BASE}:{table}"));
        let known: Value = table.call("get", [&ext]).await?;
        let is_kind = mime.starts_with(&format!("{kind}/"));
        if !is_kind && known.is_null() && default_kind != Some(kind) {
            continue;
        }
        let (ext, known) = if known.is_null() {
            (default, table.call("get", [default]).await?)
        } else {
            (ext.as_str(), known)
        };
        let keep = data.other(&format!("{BASE}:{keep}"));
        let path = match keep.call_named("", [data], json!({"ext": ext})).await {
            Err(error) if kind == "image" && error.is("builtins:ValueError") => return Ok(None),
            path => path?,
        };
        let mime = if keeps_mime && is_kind {
            mime.into()
        } else {
            known
        };
        return Ok(Some(media(path, mime, kind)));
    }
    // Each other file is a document. The agent gets it too, and looks at it with its tools.
    let name = match (name, ext.as_str()) {
        ("", "") => "document.bin".to_owned(),
        ("", ext) => format!("document{ext}"),
        (name, _) => name.to_owned(),
    };
    let keep = "gateway.platforms.base:cache_document_from_bytes";
    let path = data.function(keep, (data, name)).await?;
    let known = "gateway.platforms.base:SUPPORTED_DOCUMENT_TYPES.get";
    let known: Value = data.function(known, [&ext]).await?;
    let mime = if is_true(&known) {
        known
    } else if mime.is_empty() {
        "application/octet-stream".into()
    } else {
        mime.into()
    };
    Ok(Some(media(path, mime, "document")))
}
