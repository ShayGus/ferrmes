//! The text and the files of a mail.

use std::path::Path;

use serde_json::{Value, json};

use super::{file, own, say};
use crate::gateway::{
    commands::step::{Step, except, is_a},
    pattern::Pattern,
    python::strip,
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{Bytes, Items, Truth},
    },
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    file!(
        "_safe_decode",
        |any, payload: Bytes, charset: Option<String>| async {
            decode(any, &payload.0, charset.as_deref()).await
        }
    ),
    file!("_decode_header_value", |any, raw: Value| async {
        header(any, &raw).await
    }),
    flow!(
        "plugins.platforms.email.adapter:_first_body_part",
        |call, content_type: String| async {
            first_text(&Live::argument(call, "msg"), &content_type).await
        }
    ),
    flow!(
        "plugins.platforms.email.adapter:_extract_text_body",
        |call| async { body(&Live::argument(call, "msg")).await }
    ),
    plain!(
        "plugins.platforms.email.adapter:_strip_html",
        &[],
        |call, html: String| without_html(html)
    ),
    flow!(
        "plugins.platforms.email.adapter:_extract_attachments",
        |call, skip_attachments: Truth| async {
            files(&Live::argument(call, "msg"), skip_attachments.0).await
        }
    ),
    flow!(
        "plugins.platforms.email.adapter:_attach_file",
        |call, filename: String| async {
            let path = Live::argument(call, "path");
            attach(&Live::argument(call, "msg"), &path, &filename).await
        }
    ),
];

const PICTURES: &[&str] = &["jpg", "jpeg", "png", "gif", "webp"];

/// What the text of a mail in HTML becomes, step by step.
static HTML: [(Pattern, &str); 9] = [
    (Pattern::new(r"<br\s*/?>", "i"), "\n"),
    (Pattern::new("<p[^>]*>", "i"), "\n"),
    (Pattern::new("</p>", "i"), "\n"),
    (Pattern::new("<[^>]+>", ""), ""),
    (Pattern::new("&nbsp;", ""), " "),
    (Pattern::new("&amp;", ""), "&"),
    (Pattern::new("&lt;", ""), "<"),
    (Pattern::new("&gt;", ""), ">"),
    (Pattern::new(r"\n{3,}", ""), "\n\n"),
];

/// The text of these bytes. It never fails: an unknown or wrong name of the charset means UTF-8.
async fn decode(any: &Live<'_>, bytes: &[u8], charset: Option<&str>) -> Step<String> {
    let label = strip(charset.unwrap_or_default());
    let label = label.trim_matches(['"', '\'']).to_lowercase();
    let label = match label.as_str() {
        "" | "unknown-8bit" | "unknown" | "x-unknown" | "default" => "utf-8",
        "ansi_x3.110-1983" => "latin-1",
        "cp-850" => "cp850",
        // The larger set also has the signs that these two do not have.
        "gb2312" | "gbk" => "gb18030",
        "ks_c_5601-1987" => "cp949",
        label => label,
    };
    let utf8 = || String::from_utf8_lossy(bytes).into_owned();
    match label {
        "utf-8" | "utf8" => return Ok(utf8()),
        "latin-1" | "iso-8859-1" => return Ok(bytes.iter().copied().map(char::from).collect()),
        "ascii" | "us-ascii" => {
            let letter = |byte: &u8| {
                if byte.is_ascii() {
                    char::from(*byte)
                } else {
                    char::REPLACEMENT_CHARACTER
                }
            };
            return Ok(bytes.iter().map(letter).collect());
        }
        _ => {}
    }
    let args = (Bytes(bytes.to_vec()), label, "replace");
    match any.function("builtins:bytes.decode", args).await {
        Err(error)
            if is_a(
                any,
                &error,
                &["builtins:LookupError", "builtins:ValueError"],
            )
            .await? =>
        {
            Ok(utf8())
        }
        text => text,
    }
}

/// The text of a header, which can hold words in another charset (RFC 2047).
pub(super) async fn header(any: &Live<'_>, raw: &Value) -> Step<String> {
    if let Value::String(raw) = raw
        && !raw.contains("=?")
    {
        return Ok(raw.clone());
    }
    let parts = any
        .function::<Vec<Items<Value>>>("email.header:decode_header", [raw])
        .await;
    let Ok(parts) = except(parts)? else {
        return say(any, raw).await;
    };
    let mut words = Vec::with_capacity(parts.len());
    for Items(part) in parts {
        let mut part = part.into_iter();
        let word = part.next().unwrap_or_default();
        words.push(match serde_json::from_value::<Bytes>(word.clone()) {
            Ok(Bytes(word)) => {
                let charset = part.next().unwrap_or_default();
                decode(any, &word, charset.as_str()).await?
            }
            Err(_) => say(any, &word).await?,
        });
    }
    Ok(words.join(" "))
}

/// All parts of a mail, also those inside of others.
async fn parts<'a>(mail: &Live<'a>) -> Step<Vec<Live<'a>>> {
    let all = mail.part_of("walk", ()).await?;
    let all = mail.other("builtins:list").part_of("", [all]).await?;
    let mut parts = Vec::new();
    for index in 0..all.length().await? {
        parts.extend(all.item(index).await?);
    }
    Ok(parts)
}

/// Whether the sender calls the part a file.
async fn place_of(part: &Live<'_>) -> Step<String> {
    let place: Value = part.call("get", ("Content-Disposition", "")).await?;
    say(part, &place).await
}

async fn kind_of(part: &Live<'_>) -> Step<String> {
    part.call("get_content_type", ()).await
}

/// The text of a part that is not a file.
async fn text_of(part: &Live<'_>) -> Step<Option<String>> {
    let bytes: Option<Bytes> = part
        .call_named("get_payload", (), json!({"decode": true}))
        .await?;
    let Some(Bytes(bytes)) = bytes.filter(|bytes| !bytes.0.is_empty()) else {
        return Ok(None);
    };
    let charset: Option<String> = part.call("get_content_charset", ()).await?;
    decode(part, &bytes, charset.as_deref()).await.map(Some)
}

/// The text of the first part of this kind, or an empty text.
async fn first_text(mail: &Live<'_>, kind: &str) -> Step<String> {
    for part in parts(mail).await? {
        if place_of(&part).await?.contains("attachment") || kind_of(&part).await? != kind {
            continue;
        }
        if let Some(text) = text_of(&part).await? {
            return Ok(text);
        }
    }
    Ok(String::new())
}

/// The text of a mail. A part in HTML counts only when there is no plain text.
pub(super) async fn body(mail: &Live<'_>) -> Step<String> {
    if mail.call("is_multipart", ()).await? {
        let text = first_text(mail, "text/plain").await?;
        if !text.is_empty() {
            return Ok(text);
        }
        return first_text(mail, "text/html").await.map(without_html);
    }
    let text = text_of(mail).await?.unwrap_or_default();
    let is_html = kind_of(mail).await? == "text/html";
    Ok(if is_html { without_html(text) } else { text })
}

fn without_html(mut html: String) -> String {
    for (pattern, new) in &HTML {
        html = pattern.replace(&html, |_| (*new).to_owned());
    }
    strip(&html).to_owned()
}

/// Saves the files of a mail and says where they are.
async fn files(mail: &Live<'_>, is_off: bool) -> Step<Vec<Value>> {
    let mut files = Vec::new();
    if is_off || !mail.call::<bool>("is_multipart", ()).await? {
        return Ok(files);
    }
    for part in parts(mail).await? {
        let (place, kind) = (place_of(&part).await?, kind_of(&part).await?);
        let is_text = ["text/plain", "text/html"].contains(&kind.as_str());
        let is_file = place.contains("attachment") || place.contains("inline") && !is_text;
        if !is_file {
            continue;
        }
        let name: Option<Value> = part.call("get_filename", ()).await?;
        let name = if let Some(name) = name.filter(|name| name != "") {
            header(&part, &name).await?
        } else {
            let kind: String = part.call("get_content_subtype", ()).await?;
            format!("attachment.{}", if kind.is_empty() { "bin" } else { &kind })
        };
        let decoded = json!({"decode": true});
        let bytes = part.make_named("get_payload", (), decoded).await?;
        let Some(bytes) = bytes else { continue };
        if !bytes.is_true().await? {
            continue;
        }
        let ending = Path::new(&name).extension();
        let ending = ending.map(|ending| ending.to_string_lossy().to_lowercase());
        let picture = ending.filter(|ending| PICTURES.contains(&ending.as_str()));
        let (path, what) = if let Some(ending) = picture {
            let save = own(&part, "cache_image_from_bytes");
            let saved = save.call::<Value>("", (bytes, format!(".{ending}"))).await;
            match saved {
                Err(error) if is_a(&part, &error, &["builtins:ValueError"]).await? => {
                    tracing::debug!("Skipping non-image attachment {name} (invalid magic bytes)");
                    continue;
                }
                path => (path?, "image"),
            }
        } else {
            let save = own(&part, "cache_document_from_bytes");
            (save.call("", (bytes, &name)).await?, "document")
        };
        files.push(json!({"path": path, "filename": name, "type": what, "media_type": kind}));
    }
    Ok(files)
}

/// Puts a file into a mail.
pub(super) async fn attach(mail: &Live<'_>, path: &Live<'_>, name: &str) -> Step<()> {
    let bytes = path.part_of("read_bytes", ()).await?;
    let part = own(mail, "MIMEBase");
    let part = part.part_of("", ("application", "octet-stream")).await?;
    part.call::<Value>("set_payload", [bytes]).await?;
    mail.function::<Value>("email.encoders:encode_base64", [&part])
        .await?;
    let place = format!("attachment; filename={name}");
    part.call::<Value>("add_header", ("Content-Disposition", place))
        .await?;
    mail.call::<Value>("attach", [part]).await?;
    Ok(())
}
