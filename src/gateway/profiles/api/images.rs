//! The images in a request. The gateway saves their bytes as files, because the agent works after the request has its
//! place in the list, and that can be after a restart. It is `gateway/session_api_media.py` of Hermes.

use std::{fs, path::Path, process};

use base16ct::lower;
use base64::{
    Engine, alphabet,
    engine::{GeneralPurpose, GeneralPurposeConfig},
    prelude::BASE64_STANDARD,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::gateway::{
    profiles::http::{Halt, ask, finish, is_a, later, made, or_python, refusal},
    python::{is_true, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{HermesPath, Object, Plain},
    },
};

macro_rules! images {
    ($name:literal) => {
        concat!("gateway.session_api_media:", $name)
    };
}

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(images!("commit_api_images"), &[], |call| {
        Box::pin(async move { finish(save(&call).await) })
    }),
    Rule::flow(images!("restore_api_images"), &[], |call| {
        Box::pin(async move { finish(with_places(&call).await) })
    }),
    Rule::flow(images!("compact_settled_api_payloads"), &[], |call| {
        Box::pin(async move { Some(Answer::result(compact(&call).await)) })
    }),
    Rule::flow(images!("rehydrate_api_images"), &[], |call| {
        Box::pin(async move { finish(with_bytes(&call).await) })
    }),
];

/// The most images in one request.
const MOST: usize = 10;
/// The kinds of images that a request can have, with the ends of their file names.
const KINDS: [(&str, &str); 4] = [
    ("image/png", "png"),
    ("image/jpeg", "jpg"),
    ("image/gif", "gif"),
    ("image/webp", "webp"),
];
/// The address of an image in a request whose work is ready. The bytes are only in the file then.
const SAVED: &str = "hermes-retained:";
const READ: &str = "gateway.session_ingress_media:restore_native_media";

/// The addresses of the images in a message, in their order.
fn addresses(parts: &[Value]) -> Result<Vec<&str>, Halt> {
    let images = parts.iter().filter(|part| is_kind(part, "image_url"));
    images.map(|part| or_python(address(part))).collect()
}

/// `None` is something that is no address.
fn address(part: &Value) -> Option<&str> {
    let image = part.get("image_url").filter(|image| is_true(image));
    let Some(image) = image else {
        return Some("");
    };
    image
        .as_object()?
        .get("url")
        .map_or(Some(""), Value::as_str)
}

fn is_kind(part: &Value, kind: &str) -> bool {
    part.get("type").and_then(Value::as_str) == Some(kind)
}

/// The bytes of an image that is in its address, such as `data:image/png;base64,...`. An address of a server has none.
fn bytes(address: &str) -> Option<Vec<u8>> {
    /// Python takes a last sign with more bits than the image needs.
    const AS_PYTHON: GeneralPurpose = GeneralPurpose::new(
        &alphabet::STANDARD,
        GeneralPurposeConfig::new().with_decode_allow_trailing_bits(true),
    );
    let (start, text) = address.split_once(',').unwrap_or((address, ""));
    let kind = start
        .get(..5)
        .filter(|start| start.eq_ignore_ascii_case("data:"))
        .and(start.get(5..))?;
    let kind = kind.split(';').next().unwrap_or_default().to_lowercase();
    let is_known = KINDS.iter().any(|(known, _)| *known == strip(&kind));
    if !is_known || !start.to_lowercase().contains(";base64") {
        return None;
    }
    AS_PYTHON.decode(text).ok()
}

/// The end of the name for a file with these bytes. The kind in the address is often wrong, so only the bytes count.
fn ending(image: &[u8]) -> Option<&'static str> {
    match image {
        [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n', ..] => Some("png"),
        [0xff, 0xd8, 0xff, ..] => Some("jpg"),
        [b'G', b'I', b'F', b'8', b'7' | b'9', b'a', ..] => Some("gif"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some("webp"),
        _ => None,
    }
}

/// Saves the images of a request. The same image always gets the same name, so that a request that comes again is still
/// the same request. No file is there before all images are checked.
async fn save(call: &Call) -> Result<Value, Halt> {
    let Plain(content) = or_python(call.get("content"))?;
    let images = addresses(or_python(content.as_array())?)?;
    let images: Vec<_> = images.into_iter().filter_map(bytes).collect();
    let largest = "gateway.platforms.base:get_inbound_media_max_bytes";
    let largest: i64 = ask(call, largest, json!([])).await?;
    let largest = usize::try_from(largest).unwrap_or(0);
    let size: usize = images.iter().map(Vec::len).sum();
    let endings: Option<Vec<_>> = images.iter().map(|image| ending(image)).collect();
    let is_too_much = images.len() > MOST || (largest > 0 && size > largest);
    let Some(endings) = endings.filter(|_| !is_too_much) else {
        return Err(refusal("invalid_params", None, None).into());
    };
    let mut files = Vec::new();
    if !images.is_empty() {
        let folder = made("gateway.platforms.base:get_image_cache_dir", json!([]));
        let folder = made("pathlib:Path", json!([folder]));
        let folder = later(folder, "resolve", json!([]), json!({}));
        let HermesPath { path: folder } = ask(call, "pathlib:Path", json!([folder])).await?;
        for (image, ending) in images.iter().zip(endings) {
            let sum = lower::encode_string(&Sha256::digest(image));
            let file = folder.join(format!("api_{}.{ending}", &sum[..32]));
            write(&file, image).map_err(|error| HermesError::os(&error))?;
            files.push(HermesPath { path: file });
        }
    }
    let keep = "gateway.session_ingress_media:capture_native_media";
    Ok(ask(call, keep, json!([files])).await?)
}

/// Writes the file, if it is not there. Another program sees all of it or nothing.
fn write(file: &Path, image: &[u8]) -> std::io::Result<()> {
    if file.exists() {
        return Ok(());
    }
    let mut first = file.as_os_str().to_owned();
    first.push(format!(".{}.tmp", process::id()));
    fs::write(&first, image)?;
    fs::rename(&first, file)
}

/// The message with the places of its files in the text, so that the saved chat shows what the person sent.
async fn with_places(call: &Call) -> Result<Value, Halt> {
    let Plain(content) = or_python(call.get("content"))?;
    let parts = or_python(content.as_array())?;
    let images = addresses(parts)?;
    let files: Vec<String> = ask(call, READ, json!([Object::argument("media")])).await?;
    let mut files = files.into_iter();
    let mut lines = Vec::new();
    for address in images {
        lines.push(if bytes(address).is_some() {
            format!("[Image attached at: {}]", or_python(files.next())?)
        } else {
            format!("[Image attached: {address}]")
        });
    }
    if lines.is_empty() {
        return Ok(json!(Object::argument("content")));
    }
    let mut parts = parts.clone();
    if !parts.iter().all(Value::is_object) {
        return Err(Halt::ForPython);
    }
    let place = parts.iter().position(|part| is_kind(part, "text"));
    let place = place.unwrap_or_else(|| {
        let text = json!({"type": "text", "text": "What do you see in this image?"});
        parts.insert(0, text);
        0
    });
    let text = or_python(parts[place].get("text").and_then(Value::as_str))?;
    parts[place]["text"] = format!("{text}\n\n{}", lines.join("\n")).into();
    Ok(Plain(parts.into()).into())
}

/// Deletes what nobody needs from requests whose work is ready: the second copy of the images, and the sounds.
async fn compact(call: &Call) -> Result<Value, HermesError> {
    let list = Live::argument(call, "store").part("admissions").await?;
    let id: Value = call.get("admission_id").unwrap_or_default();
    let ids: Vec<Value> = if id.is_null() {
        list.call("api_compaction_candidates", ()).await?
    } else {
        vec![id]
    };
    if ids.is_empty() {
        return Ok(0.into());
    }
    let ids = json!({"admission_ids": ids});
    list.call_named("compact_api_payloads", (), ids).await
}

/// The message as it came, for a request whose work is ready. An image without its file becomes a text.
async fn with_bytes(call: &Call) -> Result<Value, Halt> {
    let Plain(content) = or_python(call.get("content"))?;
    let Value::Array(mut parts) = content else {
        return Ok(json!(Object::argument("content")));
    };
    let Plain(files) = or_python(call.get("media"))?;
    let files = files.as_array().map_or_default(Vec::as_slice);
    for part in &mut parts {
        let address = part.get("image_url").and_then(|image| image.get("url"));
        let address = address.filter(|_| is_kind(part, "image_url"));
        let sum = address
            .and_then(Value::as_str)
            .and_then(|address| address.strip_prefix(SAVED));
        let Some(sum) = sum else {
            continue;
        };
        let is_it = |file: &&Value| file.get("sha256").and_then(Value::as_str) == Some(sum);
        let place = match files.iter().rfind(is_it) {
            Some(file) => read(call, file).await?,
            None => None,
        };
        let Some(HermesPath { path }) = place else {
            *part = json!({"type": "text", "text": "[Image no longer retained]"});
            continue;
        };
        let ending = path.extension().unwrap_or_default();
        let kind = KINDS.iter().find(|(_, known)| *known == ending);
        let kind = kind.map_or("image/png", |(kind, _)| kind);
        let image = fs::read(&path).map_err(|error| HermesError::os(&error))?;
        let image = BASE64_STANDARD.encode(image);
        part["image_url"]["url"] = format!("data:{kind};base64,{image}").into();
    }
    Ok(Plain(parts.into()).into())
}

/// The place of the file after a check of its bytes.
async fn read(call: &Call, file: &Value) -> Result<Option<HermesPath>, HermesError> {
    let refused = Object::name("persistence.core.errors:AuthorityRefusal");
    match ask::<Vec<String>>(call, READ, json!([[file]])).await {
        Err(error) if is_a(call, &error, refused).await => Ok(None),
        files => Ok(files?
            .into_iter()
            .next()
            .map(|path| HermesPath { path: path.into() })),
    }
}

#[cfg(test)]
mod tests {
    use super::{bytes, ending};

    /// The results come from `data_url_bytes` of Hermes.
    #[test]
    fn only_an_image_in_its_address_has_bytes() {
        assert_eq!(bytes("DATA: Image/PNG ;base64,YQ=="), Some(b"a".to_vec()));
        assert_eq!(bytes("data:image/png;base64,YR=="), Some(b"a".to_vec()));
        for address in [
            "https://example.org/a.png",
            "data:image/png,YQ==",
            "data:text/plain;base64,YQ==",
            "data:image/png;base64,YQ",
            "data:image/png;base64,Y Q==",
            "",
        ] {
            assert_eq!(bytes(address), None, "{address}");
        }
    }

    #[test]
    fn the_first_bytes_show_the_kind() {
        assert_eq!(ending(b"\x89PNG\r\n\x1a\n..."), Some("png"));
        assert_eq!(ending(b"RIFF0000WEBP"), Some("webp"));
        assert_eq!(ending(b"GIF88a"), None);
        assert_eq!(ending(b""), None);
    }
}
