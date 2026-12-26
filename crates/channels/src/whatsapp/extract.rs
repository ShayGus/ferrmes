//! Project a `WhatsApp` Web message into the public bridge JSON record. The
//! original protobuf, including media keys, never goes to the HTTP queue.
use std::{io, path::Path};

use indexmap::IndexSet;
use serde_json::{Value, json};
use tokio::task::spawn_blocking;
use tracing::warn;

use super::{LOG, bridge::Bridge, identity::device_free, on, s, strings, transport::Input};
use crate::{FileCache, FileKind};

fn unwrap_envelopes(mut item: &Value) -> &Value {
    for _ in 0..8 {
        let next = [
            "ephemeralMessage",
            "viewOnceMessage",
            "viewOnceMessageV2",
            "documentWithCaptionMessage",
        ]
        .iter()
        .find_map(|key| item[*key].get("message"));
        let Some(next) = next else { break };
        item = next;
    }
    item
}

pub(super) fn content(raw: &Value) -> &Value {
    let value = unwrap_envelopes(raw);
    if !std::ptr::eq(value, raw) {
        return value;
    }
    value["templateMessage"]
        .get("hydratedTemplate")
        .or_else(|| value.get("buttonsMessage"))
        .or_else(|| value.get("listMessage"))
        .unwrap_or(value)
}

fn context(content: &Value) -> &Value {
    content
        .as_object()
        .and_then(|m| m.values().find_map(|v| v.get("contextInfo")))
        .unwrap_or(&Value::Null)
}

fn value_or<'a>(value: &'a Value, fallback: &'a str) -> &'a str {
    value.as_str().filter(|s| !s.is_empty()).unwrap_or(fallback)
}

fn jid(value: &Value) -> Option<String> {
    let id = device_free(s(value));
    (!id.is_empty()).then_some(id)
}

fn location(item: &Value, live: bool) -> (String, Value) {
    let name = s(&item["name"]);
    let address = s(&item["address"]);
    let kind = if live { "Live location" } else { "Location" };
    let lat = item.get("degreesLatitude").unwrap_or(&item["latitude"]);
    let lon = item.get("degreesLongitude").unwrap_or(&item["longitude"]);
    let mut label = value_or(&item["name"], address).to_owned();
    if !lat.is_null() && !lon.is_null() {
        if !label.is_empty() {
            label.push(' ');
        }
        let coordinate = |v: &Value| {
            v.as_f64()
                .map_or_else(|| s(v).to_owned(), |f| f.to_string())
        };
        label.push_str(&coordinate(lat));
        label.push(',');
        label.push_str(&coordinate(lon));
    }
    (
        format!("[{kind}: {label}]"),
        json!({"location":{
            "name":name,"address":address,"latitude":lat,"longitude":lon,"isLive":live,
        }}),
    )
}

fn contact(item: &Value) -> Value {
    json!({"displayName":s(&item["displayName"]),"vcard":s(&item["vcard"])})
}

fn contact_label(item: &Value) -> String {
    let card = s(&item["vcard"]);
    let field = |prefix: &str| {
        card.match_indices(prefix).find_map(|(start, _)| {
            let tail = &card[start + prefix.len()..];
            let text = if prefix == "TEL" {
                tail.split_once(':')?.1
            } else {
                tail
            };
            text.split(['\r', '\n', '\u{2028}', '\u{2029}'])
                .next()
                .filter(|s| !s.is_empty())
        })
    };
    let name = value_or(&item["displayName"], field("FN:").unwrap_or("unknown"));
    let phone = field("TEL").map_or_else(String::new, |n| format!(" {n}"));
    format!("[Contact: {name}{phone}]")
}

fn poll(item: &Value) -> (String, Value) {
    let question = value_or(&item["name"], s(&item["title"]));
    let options: Vec<_> = item["options"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|o| value_or(&o["optionName"], s(&o["name"])))
        .filter(|name| !name.is_empty())
        .collect();
    let title = if question.is_empty() {
        "poll"
    } else {
        question
    };
    let description = if options.is_empty() {
        String::new()
    } else {
        format!(" Options: {}", options.join(", "))
    };
    let count = item["selectableOptionsCount"]
        .as_u64()
        .filter(|v| *v > 0)
        .or_else(|| item["selectableCount"].as_u64())
        .unwrap_or(1);
    (
        format!("[Poll: {title}{description}]"),
        json!({"poll":{"question":question,"options":options,"selectableCount":count}}),
    )
}

fn quoted_body(item: &Value) -> String {
    let q = unwrap_envelopes(item);
    for value in [
        &q["conversation"],
        &q["extendedTextMessage"]["text"],
        &q["imageMessage"]["caption"],
        &q["videoMessage"]["caption"],
        &q["documentMessage"]["caption"],
    ] {
        if !s(value).is_empty() {
            return s(value).to_owned();
        }
    }
    if let Some(name) = q["documentMessage"]["fileName"].as_str() {
        format!("[Document: {name}]")
    } else if q["locationMessage"].is_object() {
        location(&q["locationMessage"], false).0
    } else if q["contactMessage"].is_object() {
        contact_label(&q["contactMessage"])
    } else if q["pollCreationMessage"].is_object() {
        poll(&q["pollCreationMessage"]).0
    } else {
        String::new()
    }
}

fn media_label(kind: &str) -> &'static str {
    match kind {
        "image" => "sent an image",
        "video" => "sent a video",
        "gif" => "sent a GIF",
        "audio" => "sent an audio message",
        "ptt" => "sent a voice message",
        "document" => "sent a document",
        "sticker" => "sent a sticker",
        _ => "sent media",
    }
}

#[derive(Default)]
struct Quote {
    media: Vec<String>,
    kind: String,
    text: String,
    remote: Option<String>,
    id: Option<String>,
}

impl Quote {
    fn resolve(bridge: &Bridge, chat: &str, ctx: &Value) -> Self {
        let mut quote = Self {
            remote: jid(&ctx["remoteJid"]),
            id: ctx["stanzaId"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            text: quoted_body(&ctx["quotedMessage"]),
            ..Default::default()
        };
        if let Some(id) = &quote.id
            && let Some(old) = bridge
                .state()
                .quoted_media(quote.remote.as_deref().unwrap_or(chat), id)
        {
            let urls: Vec<_> = strings(&old["mediaUrls"]).map(str::to_owned).collect();
            if on(&old["hasMedia"]) && !urls.is_empty() {
                quote.media = urls;
                quote.kind = s(&old["mediaType"]).to_owned();
                if quote.text.is_empty() {
                    quote.text = media_label(&quote.kind).to_owned();
                }
            } else if quote.text.is_empty() {
                quote.text = s(&old["body"]).to_owned();
            }
        }
        quote
    }
}

fn extension(mime: &str, fallback: &'static str) -> &'static str {
    match mime
        .split(';')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "image/jpeg" => ".jpg",
        "image/png" => ".png",
        "image/webp" => ".webp",
        "image/gif" => ".gif",
        "video/mp4" => ".mp4",
        "video/quicktime" => ".mov",
        "video/x-matroska" => ".mkv",
        "audio/ogg" => ".ogg",
        "audio/mp4" => ".m4a",
        "audio/mpeg" => ".mp3",
        "application/pdf" => ".pdf",
        _ => fallback,
    }
}

struct Upload {
    kind: FileKind,
    prefix: &'static str,
    fallback: &'static str,
    failure: &'static str,
}

impl Upload {
    fn save(
        &self,
        cache: &FileCache,
        private: bool,
        bytes: &[u8],
        mime: &str,
        file: &str,
    ) -> io::Result<String> {
        let ext = extension(mime, self.fallback);
        let mut ending = ext.to_owned();
        if !file.is_empty() {
            let base = file.rsplit('/').next().unwrap_or_default();
            ending = "_".into();
            for unit in base.encode_utf16() {
                let c = char::from_u32(u32::from(unit)).unwrap_or('_');
                ending.push(if c.is_ascii_alphanumeric() || "._-".contains(c) {
                    c
                } else {
                    '_'
                });
            }
            if Path::new(&ending).extension().is_none() {
                ending.push_str(ext);
            }
        }
        let nonce = base16ct::lower::encode_string(&rand::random::<[u8; 6]>());
        let path = cache
            .folder_for_store(self.kind, private)?
            .join(format!("{}_{nonce}{ending}", self.prefix));
        use std::{io::Write as _, os::unix::fs::OpenOptionsExt as _};
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(if private { 0o600 } else { 0o666 })
            .open(&path)?
            .write_all(bytes)?;
        Ok(path.to_string_lossy().into_owned())
    }
}

#[derive(Default)]
struct Body {
    text: String,
    kind: &'static str,
    native: &'static str,
    metadata: Value,
    upload: Option<Upload>,
    mime: String,
    file: String,
    urls: Vec<String>,
}

impl Body {
    fn parse(data: &Value) -> Self {
        let mut body = Self {
            metadata: json!({}),
            ..Default::default()
        };
        if !s(&data["conversation"]).is_empty() {
            body.native = "conversation";
            s(&data["conversation"]).clone_into(&mut body.text);
        } else if !s(&data["extendedTextMessage"]["text"]).is_empty() {
            body.native = "extendedTextMessage";
            s(&data["extendedTextMessage"]["text"]).clone_into(&mut body.text);
        } else if let Some(native) = [
            "imageMessage",
            "videoMessage",
            "pttMessage",
            "audioMessage",
            "documentMessage",
            "stickerMessage",
        ]
        .into_iter()
        .find(|k| data[*k].is_object())
        {
            body.file_message(native, &data[native]);
        } else if let Some(native) = [
            "liveLocationMessage",
            "locationMessage",
            "contactMessage",
            "contactsArrayMessage",
            "reactionMessage",
            "pollCreationMessage",
            "pollCreationMessageV2",
            "pollCreationMessageV3",
        ]
        .into_iter()
        .find(|k| data[*k].is_object())
        {
            body.native_message(native, &data[native]);
        }
        body
    }

    fn file_message(&mut self, native: &'static str, item: &Value) {
        self.native = native;
        let (kind, folder, prefix, ext, mime) = match native {
            "imageMessage" => ("image", FileKind::Image, "img", ".jpg", "image/jpeg"),
            "videoMessage" => {
                let animated = on(&item["gifPlayback"]);
                self.metadata = json!({"video":{"gifPlayback":animated}});
                (
                    if animated { "gif" } else { "video" },
                    FileKind::Document,
                    "vid",
                    ".mp4",
                    "video/mp4",
                )
            }
            "pttMessage" | "audioMessage" => {
                let ptt = native == "pttMessage" || on(&item["ptt"]);
                self.metadata = json!({"audio":{"ptt":ptt}});
                (
                    if ptt { "ptt" } else { "audio" },
                    FileKind::Audio,
                    "aud",
                    ".ogg",
                    "audio/ogg",
                )
            }
            "documentMessage" => {
                value_or(&item["fileName"], "document").clone_into(&mut self.file);
                (
                    "document",
                    FileKind::Document,
                    "doc",
                    ".bin",
                    "application/octet-stream",
                )
            }
            _ => {
                self.text = "[Sticker]".into();
                self.metadata = json!({"sticker":{"animated":on(&item["isAnimated"]),"mimetype":value_or(&item["mimetype"],"image/webp")}});
                ("sticker", FileKind::Image, "sticker", ".webp", "image/webp")
            }
        };
        if matches!(kind, "image" | "video" | "gif" | "document") {
            s(&item["caption"]).clone_into(&mut self.text);
        }
        self.kind = kind;
        value_or(&item["mimetype"], mime).clone_into(&mut self.mime);
        self.upload = Some(Upload {
            kind: folder,
            prefix,
            fallback: ext,
            failure: if kind == "ptt" { "audio" } else { kind },
        });
    }

    fn native_message(&mut self, native: &'static str, item: &Value) {
        self.native = native;
        match native {
            "liveLocationMessage" | "locationMessage" => {
                let live = native == "liveLocationMessage";
                self.kind = if live { "live_location" } else { "location" };
                (self.text, self.metadata) = location(item, live);
            }
            "contactMessage" => {
                self.kind = "contact";
                self.text = contact_label(item);
                self.metadata = json!({"contact":contact(item)});
            }
            "contactsArrayMessage" => {
                self.kind = "contacts";
                let cards: Vec<_> = item["contacts"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(contact)
                    .collect();
                let labels: Vec<_> = cards
                    .iter()
                    .map(|c| s(&c["displayName"]))
                    .filter(|s| !s.is_empty())
                    .collect();
                self.text = format!(
                    "[Contacts: {}]",
                    if labels.is_empty() {
                        cards.len().to_string()
                    } else {
                        labels.join(", ")
                    }
                );
                self.metadata = json!({"contacts":cards});
            }
            "reactionMessage" => {
                self.kind = "reaction";
                let text = s(&item["text"]);
                let key = &item["key"];
                let id = s(&key["id"]);
                self.text = if id.is_empty() {
                    format!("[Reaction: {text}]")
                } else {
                    format!("[Reaction: {text} to {id}]")
                };
                self.metadata = json!({"reaction":{"text":text,"messageId":id,
                    "remoteJid":device_free(s(&key["remoteJid"])),"participant":device_free(s(&key["participant"]))}});
            }
            _ => {
                self.kind = "poll";
                (self.text, self.metadata) = poll(item);
            }
        }
    }

    async fn download(&mut self, bridge: &Bridge, input: &Input) {
        let Some(upload) = self.upload.take() else {
            return;
        };
        let failure = upload.failure;
        let result = async {
            let bytes = bridge.transport.download(input).await?;
            let cache = FileCache::new(bridge.settings.home.clone(), None, None);
            let file = self.file.clone();
            let mime = self.mime.clone();
            let settings = bridge.settings.clone();
            spawn_blocking(move || {
                upload.save(
                    &cache,
                    super::session::private(&settings),
                    &bytes,
                    &mime,
                    &file,
                )
            })
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())
        }
        .await;
        match result {
            Ok(url) => self.urls.push(url),
            Err(error) => {
                warn!(target: LOG,"[bridge] failed to download inbound {failure}: {error}");
                if !self.text.is_empty() {
                    self.text.push('\n');
                }
                self.text.push('[');
                self.text.push_str(failure);
                self.text.push_str(" could not be downloaded]");
            }
        }
        if self.text.is_empty() {
            self.text = format!("[{} received]", self.kind);
        }
    }
}

pub(super) async fn record(bridge: &Bridge, input: &Input, sender: &str, owner: bool) -> Value {
    let key = &input.key;
    let chat = s(&key["remoteJid"]);
    let group = chat.ends_with("@g.us");
    let name = if input.name.is_empty() {
        sender.split('@').next().unwrap_or_default()
    } else {
        &input.name
    };
    let data = content(&input.content);
    let ctx = context(data);
    let quote = Quote::resolve(bridge, chat, ctx);
    let mentions: IndexSet<_> = strings(&ctx["mentionedJid"])
        .map(device_free)
        .filter(|s| !s.is_empty())
        .collect();
    let mut body = Body::parse(data);
    let media = body.upload.is_some();
    body.download(bridge, input).await;
    json!({
        "messageId":key["id"],"chatId":chat,"senderId":sender,"senderName":name,
        "chatName":if group{chat.split('@').next().unwrap_or_default()}else{name},"isGroup":group,
        "body":body.text,"hasMedia":media,"mediaType":body.kind,"mime":body.mime,"fileName":body.file,
        "nativeType":body.native,"nativeMetadata":body.metadata,"mediaUrls":body.urls,
        "mentionedIds":mentions.into_iter().collect::<Vec<_>>(),
        "quotedMessageId":quote.id,"quotedParticipant":jid(&ctx["participant"]),
        "quotedRemoteJid":quote.remote,"quotedText":quote.text,
        "quotedMediaUrls":quote.media,"quotedMediaType":quote.kind,"hasQuotedMessage":ctx["quotedMessage"].is_object(),
        "botIds":input.bot_ids,"readReceiptKey":{"remoteJid":chat,"id":key["id"],
            "participant":value_or(&key["participant"],sender),"fromMe":on(&key["fromMe"])},
        "timestamp":input.timestamp,"fromOwner":owner,
    })
}

#[test]
fn hermes_vcard_parameters_are_only_accepted_on_tel() {
    assert_eq!(
        contact_label(&serde_json::json!({"vcard":"FN;CHARSET=UTF-8:Ada\r\nTEL;CELL:123"})),
        "[Contact: unknown 123]"
    );
}

#[test]
fn hermes_private_bridge_downloads_are_owner_only() {
    use std::os::unix::fs::PermissionsExt as _;
    let home = tempfile::tempdir().unwrap();
    let cache = FileCache::new(home.path().to_owned(), None, None);
    for kind in [
        "imageMessage",
        "stickerMessage",
        "audioMessage",
        "pttMessage",
        "videoMessage",
        "documentMessage",
    ] {
        let mut body = Body::default();
        body.file_message(kind, &json!({}));
        let file = body
            .upload
            .unwrap()
            .save(&cache, true, b"synthetic", &body.mime, &body.file)
            .unwrap();
        let path = Path::new(&file);
        for (target, mode) in [(path, 0o600), (path.parent().unwrap(), 0o700)] {
            assert_eq!(
                target.metadata().unwrap().permissions().mode() & 0o777,
                mode
            );
        }
    }
}
