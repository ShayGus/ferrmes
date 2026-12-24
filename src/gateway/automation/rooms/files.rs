//! The files that people and bots send into a room. The bytes are in a folder next to the database, and the log has
//! only an id and a few words about each file.

use std::{collections::HashSet, path::Path, sync::LazyLock};

use base64::{
    Engine as _,
    alphabet::STANDARD as LETTERS,
    engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD},
};
use regex::Regex;
use serde_json::{Value, json};

use super::{
    checks::{Check, strange_fields},
    storage::Verb,
};
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    automation::bots::door::text_of,
    busy::made,
    python::{is_space, pattern, strip},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Bytes, HermesPath, Items, Object, Tuple},
    },
    turn::tools::{attributes, inside, set_all},
};

const CHECK: Check<'_> = Check("persistence.gateway.hosted_rooms:AttachmentError");
const MOST_IN_ID: usize = 128;
const MOST_IN_NAME: usize = 255;
const MOST_IN_MIME: usize = 127;
/// The bytes of one file.
pub(super) const FILE_BYTES: usize = 15_000_000;
/// How many files a message has, and their bytes together.
const OF_MESSAGE: (usize, i64) = (8, 25_000_000);
/// The same for the task of a member. It can have the files of a few messages.
pub(super) const OF_TASK: (usize, i64) = (16, 50_000_000);
const FIELDS: [&str; 5] = ["attachment_id", "kind", "name", "size", "mime"];
const TOO_LARGE: &str = "attachment exceeds the per-file size limit";
/// Python takes a text whose last bits are not zero.
pub(super) const LENIENT: GeneralPurpose = GeneralPurpose::new(
    &LETTERS,
    GeneralPurposeConfig::new().with_decode_allow_trailing_bits(true),
);
static MIME: LazyLock<Regex> = LazyLock::new(|| {
    pattern("^[A-Za-z0-9][A-Za-z0-9!#$&^_.+-]*/[A-Za-z0-9][A-Za-z0-9!#$&^_.+-]*$")
});

/// These arguments stay in Python.
const KEPT: &[&str] = &["self", "persistence", "data", "clock"];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    plain!(
        "gateway.hosted_room_attachments:default_attachment_root",
        &[],
        |_call, db_path: Value| {
            let file = text_of(&db_path);
            let folder = Path::new(&file).parent().unwrap_or(Path::new(""));
            HermesPath {
                path: folder.join("hosted-room-attachments"),
            }
        }
    ),
    flow!(
        "gateway.hosted_room_attachments:_identifier",
        |_call, value: Value, label: String| async { id(&value, &label) }
    ),
    plain!(
        "gateway.hosted_room_attachments:_sniff_known_mime",
        &[],
        |_call, data: Bytes| sniffed(&data.0)
    ),
    flow!(
        "gateway.hosted_room_attachments:_validate_mime_and_kind",
        |_call, data: Bytes, kind: String, mime: String| async {
            fits(sniffed(&data.0), &kind, &mime)
        }
    ),
    flow!(
        "gateway.hosted_room_attachments:decode_content_base64",
        |_call, value: Value| async { decoded(&value).map(Bytes) }
    ),
    plain!(
        "gateway.hosted_room_attachments:encode_content_base64",
        &[],
        |_call, data: Bytes| STANDARD.encode(&data.0)
    ),
    flow!(
        "gateway.hosted_room_attachments:HostedRoomAttachmentStore.__init__",
        |call, placement: Value| async {
            let (store, from) = (
                Live::argument(call, "self"),
                Live::argument(call, "persistence"),
            );
            let clock = call.get::<Value>("clock").unwrap_or_default();
            let rows = [
                ("_repository", inside(&from, "hosted_room_attachments")),
                ("placement", placement),
                ("clock", clock),
            ];
            set_all(&store, &rows).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_attachments:HostedRoomAttachmentStore._now",
        |call| async {
            let store = Live::argument(call, "self");
            let Some(clock) = store.child("clock").await? else {
                return Ok(None);
            };
            let now: Value = clock.call("", ()).await?;
            store.function::<Option<f64>>("builtins:float", [now]).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_attachments:HostedRoomAttachmentStore.prepare",
        |call| async {
            let verb = verb(call, "prepare").await?;
            timed(verb).await?.run().await.map(drop)
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_attachments:HostedRoomAttachmentStore.put",
        |call, room_id: Value, upload_id: Value, kind: Value, name: Value, mime: Value| async {
            let room = id(&room_id, "room_id")?;
            let upload = id(&upload_id, "upload_id")?;
            let kind = self::kind(&kind)?;
            let name = self::name(&name)?;
            let mime = self::mime(&mime)?;
            check_bytes(call, &kind, &mime).await?;
            let verb = verb(call, "put")
                .await?
                .with("room_id", room)
                .with("upload_id", upload)
                .with("kind", kind)
                .with("name", name)
                .with("mime", mime)
                .with("data", json!(Object::argument("data")));
            timed(verb).await?.run().await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_attachments:HostedRoomAttachmentStore.commit_message",
        |call| async {
            let names = [
                "room_id",
                "event_id",
                "manifest",
                "recipient_member_ids",
                "viewer_access",
                "retention_seconds",
                "hold_until_event",
            ];
            let mut named = Dictionary::default();
            for name in names {
                named.put(name, json!(Object::argument(name)));
            }
            let store = Live::argument(call, "self");
            let done = store
                .part_of_named("commit_message_with_receipt", (), named.into())
                .await?;
            done.item(0).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_attachments:HostedRoomAttachmentStore.commit_message_with_receipt",
        |call,
         room_id: Value,
         event_id: Value,
         manifest: Value,
         recipient_member_ids: Items<Value>,
         viewer_access: Value,
         retention_seconds: Value,
         hold_until_event: Value| async {
            let room = id(&room_id, "room_id")?;
            let event = id(&event_id, "event_id")?;
            let manifest = of_message(&manifest)?;
            let members = recipient_member_ids.0.iter();
            let members: Vec<_> = members
                .map(|member| id(member, "recipient_member_id"))
                .collect::<Done<_>>()?;
            if members.is_empty() {
                return Err(CHECK.fail("attachment commitment requires recipient ids"));
            }
            if has_twins(&members) {
                return Err(CHECK.fail("recipient ids must be unique"));
            }
            let verb = verb(call, "commit_message_with_receipt")
                .await?
                .with("room_id", room)
                .with("event_id", event)
                .with("manifest", manifest)
                .with("recipient_member_ids", json!(Tuple { items: members }))
                .with("viewer_access", viewer_access)
                .with("retention_seconds", retention_seconds)
                .with("hold_until_event", hold_until_event);
            timed(verb).await?.run().await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_attachments:HostedRoomAttachmentStore.abort_message_commit",
        |call, room_id: Value, event_id: Value, attachment_ids: Items<Value>| async {
            let room = id(&room_id, "room_id")?;
            let event = id(&event_id, "event_id")?;
            let files: Vec<_> = attachment_ids.0.iter().map(file_id).collect::<Done<_>>()?;
            let verb = verb(call, "abort_message_commit").await?;
            let verb = verb.with("room_id", room).with("event_id", event);
            timed(verb.with("attachment_ids", files)).await?.run().await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_attachments:HostedRoomAttachmentStore.read",
        |call,
         room_id: Value,
         attachment_id: Value,
         recipient_member_id: Value,
         event_id: Value,
         viewer: Value| async {
            let room = id(&room_id, "room_id")?;
            let file = file_id(&attachment_id)?;
            let member = some_id(&recipient_member_id, "recipient_member_id")?;
            let event = some_id(&event_id, "event_id")?;
            let verb = verb(call, "read")
                .await?
                .with("room_id", room)
                .with("attachment_id", file)
                .with("recipient_member_id", member.unwrap_or_default())
                .with("event_id", json!(event))
                .with("viewer", viewer);
            timed(verb).await?.run().await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_attachments:HostedRoomAttachmentStore.describe",
        |call,
         room_id: Value,
         attachment_id: Value,
         recipient_member_id: Value,
         event_id: Value| async {
            let place = Place::of(&room_id, &attachment_id, &recipient_member_id, &event_id)?;
            let verb = place.on(verb(call, "describe").await?);
            timed(verb).await?.run().await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_attachments:HostedRoomAttachmentStore.read_range",
        |call,
         room_id: Value,
         attachment_id: Value,
         recipient_member_id: Value,
         event_id: Value,
         offset: Value,
         length: Value| async {
            let place = Place::of(&room_id, &attachment_id, &recipient_member_id, &event_id)?;
            let (from, bytes) = (offset.as_i64(), length.as_i64());
            if from.is_none_or(|from| from < 0) || bytes.is_none_or(|bytes| bytes <= 0) {
                return Err(CHECK.fail("attachment range must be non-negative integers"));
            }
            let verb = place.on(verb(call, "read_range").await?);
            let verb = verb.with("offset", offset).with("length", length);
            timed(verb).await?.run().await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_attachments:HostedRoomAttachmentStore.read_viewer",
        |call,
         room_id: Value,
         attachment_id: Value,
         event_id: Value,
         recipient_member_id: Value,
         authority_gateway_id: Value,
         authority_epoch: Value| async {
            let room = id(&room_id, "room_id")?;
            let file = file_id(&attachment_id)?;
            let event = some_id(&event_id, "event_id")?;
            let member = some_id(&recipient_member_id, "recipient_member_id")?;
            let gateway = id(&authority_gateway_id, "authority_gateway_id")?;
            let message = "authority_epoch must be a positive integer";
            let epoch = CHECK.number(&authority_epoch, message, 1, None)?;
            let verb = verb(call, "read_viewer")
                .await?
                .with("room_id", room)
                .with("attachment_id", file)
                .with("event_id", json!(event))
                .with("recipient_member_id", member.unwrap_or_default())
                .with("authority_gateway_id", gateway)
                .with("authority_epoch", epoch);
            timed(verb).await?.run().await
        }
    )
    .keeps(KEPT),
];

/// A call of the storage of the files.
async fn verb<'a>(call: &'a Call, name: &str) -> Done<Verb<'a>> {
    let store = Live::argument(call, "self");
    let [placement] = attributes(&store, ["placement"]).await?;
    Ok(Verb::of(store, placement, format!("_repository.{name}")))
}

/// The call with the time of the clock. Without a clock the storage looks at its own.
async fn timed(verb: Verb<'_>) -> Done<Verb<'_>> {
    let now: Value = verb.store.call("_now", ()).await?;
    Ok(verb.with("now", now))
}

/// The place of a file that a member may read.
struct Place {
    room: String,
    file: String,
    member: String,
    event: String,
}

impl Place {
    fn of(room: &Value, file: &Value, member: &Value, event: &Value) -> Done<Self> {
        Ok(Self {
            room: id(room, "room_id")?,
            file: file_id(file)?,
            member: id(member, "recipient_member_id")?,
            event: id(event, "event_id")?,
        })
    }

    fn on(self, verb: Verb<'_>) -> Verb<'_> {
        verb.with("room_id", self.room)
            .with("attachment_id", self.file)
            .with("recipient_member_id", self.member)
            .with("event_id", self.event)
    }
}

fn id(value: &Value, label: &str) -> Done<String> {
    CHECK.name(value, label, MOST_IN_ID)
}

fn some_id(value: &Value, label: &str) -> Done<Option<String>> {
    let value = Some(value).filter(|value| !value.is_null());
    value.map(|value| id(value, label)).transpose()
}

fn file_id(value: &Value) -> Done<String> {
    let id = value.as_str().filter(|id| {
        let hex = id.strip_prefix("att_").unwrap_or_default();
        hex.len() == 32 && is_hex(hex)
    });
    let id = id.ok_or_else(|| CHECK.fail("invalid attachment_id"))?;
    Ok(id.to_owned())
}

/// Whether a text has only the signs of a hash.
pub(super) fn is_hex(text: &str) -> bool {
    text.bytes()
        .all(|sign| matches!(sign, b'0'..=b'9' | b'a'..=b'f'))
}

fn kind(value: &Value) -> Done<String> {
    let kind = value
        .as_str()
        .filter(|kind| matches!(*kind, "image" | "pdf" | "file"));
    let kind = kind.ok_or_else(|| CHECK.fail("attachment kind must be image, pdf, or file"))?;
    Ok(kind.to_owned())
}

fn name(value: &Value) -> Done<String> {
    let Some(name) = value.as_str() else {
        return Err(CHECK.fail("attachment name must be a string"));
    };
    let name = strip(name);
    let is_wrong = name.is_empty()
        || name.chars().count() > MOST_IN_NAME
        || matches!(name, "." | "..")
        || name.contains(['/', '\\', '\0', '\n', '\r']);
    if is_wrong {
        return Err(CHECK.fail("attachment name must be a bounded basename"));
    }
    Ok(name.to_owned())
}

fn mime(value: &Value) -> Done<String> {
    let Some(mime) = value.as_str() else {
        return Err(CHECK.fail("attachment mime must be a string"));
    };
    let mime = strip(mime).to_lowercase();
    if mime.chars().count() > MOST_IN_MIME || !MIME.is_match(&mime) {
        return Err(CHECK.fail("attachment mime is invalid"));
    }
    Ok(mime)
}

/// The kind of a file by its first bytes.
fn known_start(data: &[u8]) -> Option<&'static str> {
    let starts: [(&[u8], &str); 8] = [
        (b"\x89PNG\r\n\x1a\n", "image/png"),
        (b"\xff\xd8\xff", "image/jpeg"),
        (b"GIF87a", "image/gif"),
        (b"GIF89a", "image/gif"),
        (b"BM", "image/bmp"),
        (b"%PDF-", "application/pdf"),
        (b"PK\x03\x04", "application/zip"),
        (b"\x1f\x8b", "application/gzip"),
    ];
    if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP") {
        return Some("image/webp");
    }
    let known = starts.iter().find(|(start, _)| data.starts_with(start));
    known.map(|(_, mime)| *mime)
}

fn sniffed(data: &[u8]) -> &'static str {
    known_start(data).unwrap_or_else(|| {
        if !data.contains(&0) && str::from_utf8(data).is_ok() {
            "text/plain"
        } else {
            "application/octet-stream"
        }
    })
}

/// A picture, a PDF and a text must be what the sender says. Other files can have the start of an archive, as a DOCX
/// has.
fn fits(sniffed: &str, kind: &str, mime: &str) -> Done<()> {
    let wrong = match kind {
        "image" if !mime.starts_with("image/") || sniffed != mime => {
            "image bytes do not match the declared MIME type"
        }
        "pdf" if mime != "application/pdf" || sniffed != mime => {
            "PDF bytes do not match application/pdf"
        }
        "image" | "pdf" => return Ok(()),
        _ if mime.starts_with("image/") || mime == "application/pdf" => {
            "image and PDF MIME types require their matching kind"
        }
        _ if mime.starts_with("text/") && sniffed != "text/plain" => {
            "text bytes do not match the declared MIME type"
        }
        _ => return Ok(()),
    };
    Err(CHECK.fail(wrong))
}

/// Looks at the bytes of a new file. They stay in Python, except the first ones and those of a text.
async fn check_bytes(call: &Call, kind: &str, mime: &str) -> Done<()> {
    let empty = || CHECK.fail("attachment bytes must not be empty");
    let data = Live::optional(call, "data").ok_or_else(empty)?;
    let is_bytes = data.is_one_of(&["builtins:bytes"]).await?;
    let length = if is_bytes { data.length().await? } else { 0 };
    if length == 0 {
        return Err(empty());
    }
    if length > FILE_BYTES {
        return Err(CHECK.fail(TOO_LARGE));
    }
    let end = if mime.starts_with("text/") {
        length
    } else {
        12
    };
    let start = made("builtins:slice", &[end]);
    let data: Bytes = data.call("__getitem__", [start]).await?;
    fits(sniffed(&data.0), kind, mime)
}

fn decoded(value: &Value) -> Done<Vec<u8>> {
    let Some(text) = value.as_str().filter(|text| !text.is_empty()) else {
        return Err(CHECK.fail("content_base64 is required"));
    };
    let start = text.trim_start_matches(is_space).get(..5);
    if start.is_some_and(|start| start.eq_ignore_ascii_case("data:")) {
        return Err(CHECK.fail("data URLs are not accepted"));
    }
    if text.chars().count() > FILE_BYTES.div_ceil(3) * 4 + 4 {
        return Err(CHECK.fail(TOO_LARGE));
    }
    let data = LENIENT.decode(text).map_err(|error| {
        let cause = HermesError::new("binascii:Error", error.to_string());
        CHECK
            .fail("content_base64 is not valid base64")
            .because(&cause)
    })?;
    if data.is_empty() {
        return Err(CHECK.fail("attachment must not be empty"));
    }
    if data.len() > FILE_BYTES {
        return Err(CHECK.fail(TOO_LARGE));
    }
    Ok(data)
}

/// The words about one file, without anything else.
fn entry(value: &Value) -> Done<Dictionary> {
    let Some(given) = Dictionary::of(value) else {
        return Err(CHECK.fail("each attachment manifest entry must be an object"));
    };
    let unknown = strange_fields(&given, &FIELDS);
    if !unknown.is_empty() {
        let unknown = unknown.join(", ");
        return Err(CHECK.fail(format!("attachment manifest has unknown fields: {unknown}")));
    }
    let mut missing: Vec<_> = FIELDS
        .into_iter()
        .filter(|field| !given.has(field))
        .collect();
    if !missing.is_empty() {
        missing.sort_unstable();
        let missing = missing.join(", ");
        return Err(CHECK.fail(format!("attachment manifest is missing fields: {missing}")));
    }
    let message = "attachment size is outside the per-file limit";
    let most = i64::try_from(FILE_BYTES).ok();
    let size = CHECK.number(&given.value("size"), message, 1, most)?;
    let kind = kind(&given.value("kind"))?;
    let mime = mime(&given.value("mime"))?;
    if kind == "image" && !mime.starts_with("image/") {
        return Err(CHECK.fail("image attachments require an image MIME type"));
    }
    if kind == "pdf" && mime != "application/pdf" {
        return Err(CHECK.fail("PDF attachments require application/pdf"));
    }
    let mut entry = Dictionary::default();
    entry.put("attachment_id", file_id(&given.value("attachment_id"))?);
    entry.put("kind", kind);
    entry.put("name", name(&given.value("name"))?);
    entry.put("size", size);
    entry.put("mime", mime);
    Ok(entry)
}

/// The words of a manifest about its limits.
struct Words {
    list: &'static str,
    unique: &'static str,
    bytes: &'static str,
}

/// The files of one message. The error is an `AttachmentError`.
pub(super) fn of_message(value: &Value) -> Done<Vec<Dictionary>> {
    let words = Words {
        list: "attachments",
        unique: "attachment ids must be unique within one message",
        bytes: "attachments exceed the per-message total size limit",
    };
    manifest(value, OF_MESSAGE, &words)
}

/// The files of the task of a member.
pub(super) fn of_task(value: &Value) -> Done<Vec<Dictionary>> {
    let words = Words {
        list: "task attachments",
        unique: "task attachment ids must be unique",
        bytes: "task attachments exceed the aggregate byte limit",
    };
    manifest(value, OF_TASK, &words)
}

fn manifest(value: &Value, most: (usize, i64), words: &Words) -> Done<Vec<Dictionary>> {
    let (list, (most, bytes)) = (words.list, most);
    let Some(files) = value.as_array() else {
        return Err(CHECK.fail(format!("{list} must be a list")));
    };
    if files.len() > most {
        return Err(CHECK.fail(format!("{list} must contain at most {most} entries")));
    }
    let files: Vec<_> = files.iter().map(entry).collect::<Done<_>>()?;
    let ids: Vec<_> = files
        .iter()
        .map(|file| file.value("attachment_id"))
        .collect();
    if has_twins(&ids) {
        return Err(CHECK.fail(words.unique));
    }
    let sizes = files.iter().filter_map(|file| file.value("size").as_i64());
    if sizes.sum::<i64>() > bytes {
        return Err(CHECK.fail(words.bytes));
    }
    Ok(files)
}

/// Whether two of the values are the same.
pub(super) fn has_twins<T: Eq + std::hash::Hash>(values: &[T]) -> bool {
    values.iter().collect::<HashSet<_>>().len() != values.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(id: char, size: i64) -> Value {
        let id = format!("att_{}", id.to_string().repeat(32));
        json!({"attachment_id": id, "kind": "file", "name": " a.txt ", "size": size, "mime": "Text/Plain"})
    }

    #[test]
    fn a_manifest_has_clean_words() {
        let files = of_message(&json!([file('a', 5)])).unwrap();
        assert_eq!(files[0].value("name"), "a.txt");
        assert_eq!(files[0].value("mime"), "text/plain");
    }

    #[test]
    fn a_manifest_has_limits() {
        let text = |files: Value| of_message(&files).unwrap_err().text();
        let twins = json!([file('a', 5), file('a', 6)]);
        assert_eq!(
            text(twins),
            "attachment ids must be unique within one message"
        );
        let large = json!([file('a', 14_000_000), file('b', 14_000_000)]);
        assert_eq!(
            text(large.clone()),
            "attachments exceed the per-message total size limit"
        );
        assert_eq!(of_task(&large).unwrap().len(), 2);
        assert_eq!(
            text(json!([file('a', 0)])),
            "attachment size is outside the per-file limit"
        );
        assert_eq!(
            text(json!([{"size": 1}])),
            "attachment manifest is missing fields: attachment_id, kind, mime, name"
        );
        assert_eq!(
            text(json!([{"x": 1}])),
            "attachment manifest has unknown fields: x"
        );
    }

    #[test]
    fn the_first_bytes_say_the_kind() {
        assert_eq!(sniffed(b"RIFF0000WEBPxx"), "image/webp");
        assert_eq!(sniffed(b"hello"), "text/plain");
        assert_eq!(sniffed(b"a\0b"), "application/octet-stream");
        fits("application/zip", "file", "application/x").unwrap();
        fits("image/png", "image", "image/jpeg").unwrap_err();
        fits("image/png", "file", "image/png").unwrap_err();
        fits("application/zip", "file", "text/plain").unwrap_err();
    }

    #[test]
    fn a_body_is_strict_base64() {
        assert_eq!(decoded(&json!("aGk=")).unwrap(), b"hi");
        assert_eq!(decoded(&json!("aGl=")).unwrap(), b"hi");
        for wrong in ["", "aGk", "aG k=", "data:text/plain;base64,aGk=", "===="] {
            decoded(&json!(wrong)).unwrap_err();
        }
    }
}
