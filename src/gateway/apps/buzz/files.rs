//! The files of other people: the bot loads them from the servers of the community and looks at their check sums.

use std::path::Path;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{
    app,
    incoming::{kind_for, message_kind},
    links::{file_path, files_in, port_or_safe, without},
    orders::order,
    own,
};
use crate::gateway::{
    address::Address,
    apps::kit::mime_of,
    commands::step::{Step, except, is_a, new, read},
    pattern::group,
    python::{first_letters, integer, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::for_python,
        values::{Bytes, HermesPath, Set, Tuple},
    },
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    app!("_download_attachment", |bot, metadata: Value| async {
        download(bot, &metadata).await
    }),
    app!("_cache_inbound_attachments", |bot,
                                        metadata_items: Vec<
        Value,
    >| async {
        let mut loaded = Vec::new();
        for file in metadata_items {
            loaded.extend(bot.make("_download_attachment", [file]).await?);
        }
        Ok(loaded)
    }),
    app!(
        "_localize_inbound_media",
        |bot,
         text: String,
         message_id: String,
         user_id: String,
         chat_type: Value,
         chat_id: Value| async {
            let server: String = bot.field("relay_url").await?;
            let (urls, places) = files_in(&text, &server).ok_or_else(for_python)?;
            let nothing = |text: String| Tuple {
                items: (text, vec![], vec![], message_kind("TEXT")),
            };
            if urls.is_empty() {
                return Ok(nothing(text));
            }
            let who = (&user_id, chat_type, chat_id);
            if bot.call::<Value>("_is_sender_authorized", who).await? != true {
                tracing::warn!(
                    "Buzz: not localizing {} media reference(s) in message {} — sender {}… is not explicitly authorized",
                    urls.len(),
                    first_letters(&message_id, 12),
                    first_letters(if user_id.is_empty() { "?" } else { &user_id }, 8)
                );
                return Ok(nothing(text));
            }
            let mut text = without(&text, places);
            let (mut paths, mut types, mut kinds) = (
                Vec::<Value>::new(),
                Vec::<Value>::new(),
                Vec::<String>::new(),
            );
            for url in &urls {
                if let Some(file) = fetch(bot, url).await? {
                    let Tuple {
                        items: (path, mime, kind),
                    } = read(&file, &["path", "media_type", "kind"]).await?;
                    paths.push(path);
                    types.push(mime);
                    kinds.push(kind);
                }
            }
            if !paths.is_empty() {
                tracing::info!(
                    "Buzz: localized {} inbound media attachment(s) for message {}",
                    paths.len(),
                    first_letters(&message_id, 12)
                );
            }
            if text.is_empty() {
                let is_there = !paths.is_empty();
                text = String::from(if is_there {
                    "(attachment)"
                } else {
                    "(Buzz media attachment unavailable)"
                });
            }
            let first = ["image", "audio", "video"]
                .into_iter()
                .find(|kind| kinds.iter().any(|other| other == kind));
            let kind = if kinds.is_empty() {
                "TEXT"
            } else {
                kind_for(first.unwrap_or_default())
            };
            Ok(Tuple {
                items: (text, paths, types, message_kind(kind)),
            })
        }
    ),
];

/// Loads a file that the bot may have. `None` means that something is wrong with it, and the log says what.
async fn download<'a>(bot: &Live<'a>, file: &Value) -> Step<Option<Live<'a>>> {
    let field = |name| file.get(name).cloned().unwrap_or_default();
    let (url, size, sum) = (
        str_of(&field("url")),
        field("size").as_u64().unwrap_or_default(),
        field("sha256"),
    );
    let address = Address::parse(&url);
    let place = address.as_ref().and_then(|address| {
        let host = address.host().unwrap_or_default();
        Some((
            host.trim_end_matches('.').to_owned(),
            port_or_safe(address)?,
        ))
    });
    let is_safe = address.is_some_and(|address| address.scheme == "https");
    let (host, port) = place.unwrap_or_default();
    let Set { items: known, .. }: Set<Tuple<(String, u16)>> =
        bot.field("_attachment_origins").await?;
    if !is_safe
        || !known
            .iter()
            .any(|Tuple { items }| items.0 == host && items.1 == port)
    {
        let host = if host.is_empty() { "<missing>" } else { &host };
        tracing::warn!("Buzz: refusing attachment from untrusted origin {host}:{port}");
        return Ok(None);
    }
    let errors = [
        "builtins:TimeoutError",
        "httpx:HTTPError",
        "builtins:OSError",
        "builtins:ValueError",
    ];
    let bytes = match get(bot, &url, size).await {
        Ok(Some(bytes)) => bytes,
        Ok(None) => return Ok(None),
        Err(error) if is_a(bot, &error, &errors).await? => {
            tracing::warn!("Buzz: attachment download failed: {}", error.text());
            return Ok(None);
        }
        Err(error) => return Err(error),
    };
    let is_whole = u64::try_from(bytes.len()).is_ok_and(|count| count == size);
    if !is_whole || base16ct::lower::encode_string(&Sha256::digest(&bytes)) != str_of(&sum) {
        let what = if is_whole { "SHA-256" } else { "size" };
        tracing::warn!("Buzz: attachment {what} does not match imeta");
        return Ok(None);
    }
    let named = json!({"filename": field("filename"), "mime_type": field("mime_type")});
    match own(bot, "cache_media_bytes_async")
        .make_named("", [Bytes(bytes)], named)
        .await
    {
        Err(error) if is_a(bot, &error, &["builtins:OSError", "builtins:ValueError"]).await? => {
            tracing::warn!("Buzz: attachment cache write failed: {}", error.text());
            Ok(None)
        }
        file => file,
    }
}

/// The bytes at an address, in a limited time. An answer with another size than the event says stops at once.
async fn get(bot: &Live<'_>, url: &str, size: u64) -> Step<Option<Vec<u8>>> {
    let longest: f64 = own(bot, "_ATTACHMENT_DOWNLOAD_TIMEOUT").field("").await?;
    let named = json!({
        "follow_redirects": false, "timeout": new("httpx:Timeout", [longest], json!({})),
        "headers": {"Accept-Encoding": "identity"},
    });
    let work = async {
        let session = bot.other("httpx:AsyncClient").open("", (), named).await?;
        let client = session.object()?;
        let ask = async {
            let answer = client.open("stream", ("GET", url), json!({})).await?;
            let bytes = body(&answer.object()?, size).await;
            answer.leave(bytes).await
        };
        let bytes = ask.await;
        session.leave(bytes).await
    };
    own(bot, "asyncio.timeout")
        .within("", [longest], work)
        .await
}

async fn body(answer: &Live<'_>, size: u64) -> Step<Option<Vec<u8>>> {
    let status: i64 = answer.field("status_code").await?;
    if status != 200 {
        tracing::warn!("Buzz: attachment download returned HTTP {status}");
        return Ok(None);
    }
    let length: Option<String> = answer.call("headers.get", ["content-length"]).await?;
    if let Some(length) = length.filter(|length| !length.is_empty()) {
        let Some(length) = integer(&length) else {
            return Ok(None);
        };
        if u64::try_from(length) != Ok(size) {
            tracing::warn!("Buzz: attachment Content-Length does not match imeta size");
            return Ok(None);
        }
    }
    let mut bytes = Vec::new();
    let parts = answer
        .part_of("aiter_bytes", ())
        .await?
        .part_of("__aiter__", ())
        .await?;
    loop {
        match parts.call::<Bytes>("__anext__", ()).await {
            Ok(Bytes(more)) => bytes.extend(more),
            Err(error) if error.is("builtins:StopAsyncIteration") => return Ok(Some(bytes)),
            Err(error) => return Err(error),
        }
        if u64::try_from(bytes.len()).is_ok_and(|count| count > size) {
            tracing::warn!("Buzz: attachment exceeded its declared size");
            return Ok(None);
        }
    }
}

/// Loads a file of the own server. Only a member may have it, so the program `buzz` gets it.
async fn fetch<'a>(bot: &Live<'a>, url: &str) -> Step<Option<Live<'a>>> {
    let Some(address) = Address::parse(url) else {
        return Ok(None);
    };
    let Some(parts) = file_path(&address.path) else {
        return Ok(None);
    };
    let sum = first_letters(group(&parts, 1).unwrap_or_default(), 12);
    let name = format!("{sum}{}", group(&parts, 2).unwrap_or(".bin").to_lowercase());
    match except(load(bot, url, &name).await)? {
        Ok(Some(file)) => return Ok(Some(file)),
        Ok(None) => {}
        Err(error) => {
            tracing::warn!(
                "Buzz: failed to localize inbound media {name} ({})",
                error.class_name()
            );
        }
    }
    Ok(None)
}

async fn load<'a>(bot: &Live<'a>, url: &str, name: &str) -> Step<Option<Live<'a>>> {
    let folder = tempfile::Builder::new()
        .prefix("hermes-buzz-media-")
        .tempdir();
    let folder = folder.map_err(|error| HermesError::os(&error))?;
    let name_on_disk = format!("buzz_{name}");
    let path = folder.path().join(&name_on_disk);
    let printed = order(bot, json!(["media", "get", "-o", path, url])).await?;
    if printed.code != 0 || !path.is_file() {
        tracing::warn!(
            "Buzz: failed to localize inbound media {name} (exit {})",
            printed.code
        );
        return Ok(None);
    }
    let loaded = keep(bot, &path, &name_on_disk).await?;
    if loaded.is_none() {
        tracing::warn!("Buzz: rejected invalid inbound media {name}");
    }
    Ok(loaded)
}

/// Puts a file into the store of the gateway for files.
async fn keep<'a>(bot: &Live<'a>, path: &Path, name: &str) -> Step<Option<Live<'a>>> {
    let base = |name: &str| bot.other(&format!("gateway.platforms.base:{name}"));
    let size = path
        .metadata()
        .map_err(|error| HermesError::os(&error))?
        .len();
    let named = json!({"media_type": "Buzz media"});
    base("validate_inbound_media_size")
        .call_named::<Value>("", [size], named)
        .await?;
    let mime = mime_of(bot, name).await?;
    let mime = mime.unwrap_or_else(|| "application/octet-stream".to_owned());
    let file = bot
        .other("builtins:getattr")
        .part_of(
            "",
            (
                HermesPath {
                    path: path.to_owned(),
                },
                "read_bytes",
            ),
        )
        .await?;
    // The file can be large, so its bytes stay in Python.
    let bytes = own(bot, "asyncio.to_thread").part_of("", [file]).await?;
    base("cache_media_bytes_async")
        .make_named("", [bytes], json!({"filename": name, "mime_type": mime}))
        .await
}
