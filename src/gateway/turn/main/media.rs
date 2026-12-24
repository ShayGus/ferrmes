//! Files that come with a message: their kind, how long a sound is, and the words about them for the agent.

use std::{
    fs::File,
    io::{BufReader, Read, Seek, SeekFrom},
    path::Path,
};

use serde_json::{Value, json};

use super::super::tools::quiet;
use crate::gateway::{
    access::ask::Done,
    python::{number, str_of, strip},
    rules::{
        Call, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Bytes, Object, Set, Truth, Tuple, is_true, is_word, members, to_text},
    },
};

const TYPES: &str = ".event.media_types";
const KIND: &str = ".event.message_type";
const FILE: &[&str] = &[TYPES, KIND];

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    plain!(
        "gateway.run:_event_media_type_at",
        &[TYPES],
        |call, index: usize| Files::types(call)?.kind(index)
    )
    .keeps(&["event"]),
    plain!(
        "gateway.run:_event_media_kind_is",
        FILE,
        |call, index: usize, mime_prefix: String, fallback_types: Set<Value>| {
            let files = Files::of(call)?;
            match files.kind(index) {
                kind if kind.is_empty() => fallback_types.items.contains(&files.message),
                kind => kind.starts_with(&mime_prefix),
            }
        }
    )
    .keeps(&["event"]),
    plain!(
        "gateway.run:_event_media_is_image",
        FILE,
        |call, index: usize| Files::of(call)?.is_image(index)
    )
    .keeps(&["event"]),
    plain!(
        "gateway.run:_event_media_is_audio",
        FILE,
        |call, index: usize| Files::of(call)?.is_sound(index)
    )
    .keeps(&["event"]),
    plain!(
        "gateway.run:_event_media_is_stt_input",
        FILE,
        |call, index: usize| Files::of(call)?.is_speech(index)
    )
    .keeps(&["event"]),
    plain!(
        "gateway.run:_event_media_is_video",
        FILE,
        |call, index: usize| Files::of(call)?.is_video(index)
    )
    .keeps(&["event"]),
    flow!(
        "gateway.run:_build_media_placeholder",
        &[TYPES, KIND, ".event.media_urls"],
        |call| async {
            let show = Live::name(
                call,
                "terminal_backends.credential_files:to_agent_visible_cache_path",
            );
            let files = Files::of(call).unwrap_or_default();
            let places: Option<Value> = call.maybe(".event.media_urls").ok().flatten();
            let places = places.as_ref().and_then(members).cloned();
            let mut lines = Vec::new();
            for (index, place) in places.unwrap_or_default().iter().enumerate() {
                let is_file = Path::new(&str_of(place)).is_absolute();
                let named = json!({"host_spill": is_file});
                let is_there: Value = show.call_named("", [place], named).await?;
                let place = if is_true(&is_there) {
                    str_of(place)
                } else {
                    "unavailable in this sandbox".into()
                };
                lines.push(format!("[User sent {}: {place}]", files.name(index)));
            }
            Ok(lines.join("\n"))
        }
    )
    .keeps(&["event"]),
    plain!(
        "gateway.run:_build_document_context_note",
        &[],
        |_call,
         display_name: Value,
         agent_path: Option<Value>,
         mtype: String,
         content_inlined: Truth| {
            let path = match agent_path {
                Some(path) => Some(to_text(&path)?),
                None => None,
            };
            about_document(&str_of(&display_name), path, &mtype, content_inlined.0)
        }
    ),
    plain!(
        "gateway.run:_format_duration",
        &[],
        |_call, seconds: Value| { length(number(&seconds).filter(|seconds| seconds.is_finite())?) }
    ),
    flow!(
        "gateway.run:_probe_audio_duration",
        |call, path: String| async {
            sound_length(
                &Live::name(call, "gateway.run:asyncio.create_subprocess_exec"),
                &path,
            )
            .await
        }
    ),
    flow!(
        "gateway.run:_dequeue_pending_event",
        |call, session_key: Value| async {
            let adapter = Live::argument(call, "adapter");
            adapter.later("get_pending_message", [session_key]).await
        }
    )
    .keeps(&["adapter"]),
    flow!(
        "gateway.run:_strip_response_attachments_for_direct_send",
        |call, response: Value| async {
            // The files go out after the text. The path of a file stays, because no other step sends that file.
            let adapter = Live::argument(call, "adapter");
            let Tuple { items: (_, text) }: Tuple<(Value, Value)> =
                adapter.call("extract_media", [response]).await?;
            let images = "gateway.run:BasePlatformAdapter.extract_images";
            let Tuple { items: (_, text) }: Tuple<(Value, String)> =
                adapter.function(images, [text]).await?;
            let text = text
                .replace("[[audio_as_voice]]", "")
                .replace("[[as_document]]", "");
            Ok(strip(&text).to_owned())
        }
    )
    .keeps(&["adapter"]),
];

/// What an app says about the files of a message.
#[derive(Default)]
struct Files {
    types: Vec<Value>,
    message: Value,
}

impl Files {
    fn types(call: &Call) -> Option<Self> {
        let types: Option<Value> = call.maybe(TYPES).ok()?;
        let types = types.filter(is_true);
        let types = match &types {
            Some(types) => members(types)?.clone(),
            None => Vec::new(),
        };
        Some(Self {
            types,
            message: Value::Null,
        })
    }

    fn of(call: &Call) -> Option<Self> {
        let message: Option<Value> = call.maybe(KIND).ok()?;
        Some(Self {
            message: message.unwrap_or_default(),
            ..Self::types(call)?
        })
    }

    /// The kind of a file, such as `image/png`. It is empty when the app only gave a kind for the whole message.
    fn kind(&self, index: usize) -> String {
        let kind = self.types.get(index).filter(|kind| is_true(kind));
        kind.map_or_default(str_of)
    }

    fn is(&self, index: usize, start: &str, kinds: &[&str]) -> bool {
        match self.kind(index) {
            kind if kind.is_empty() => kinds.iter().any(|kind| is_word(&self.message, kind)),
            kind => kind.starts_with(start),
        }
    }

    fn is_image(&self, index: usize) -> bool {
        self.is(index, "image/", &["photo"])
    }

    fn is_sound(&self, index: usize) -> bool {
        self.is(index, "audio/", &["voice", "audio"])
    }

    fn is_video(&self, index: usize) -> bool {
        self.is(index, "video/", &["video"])
    }

    /// Whether the gateway turns the file into text. A picture in a voice message is never speech.
    fn is_speech(&self, index: usize) -> bool {
        if ["audio", "document"]
            .iter()
            .any(|kind| is_word(&self.message, kind))
        {
            return false;
        }
        let kind = self.kind(index).to_lowercase();
        kind.starts_with("audio/")
            || (is_word(&self.message, "voice")
                && ["", "application/octet-stream"].contains(&kind.as_str()))
    }

    fn name(&self, index: usize) -> &'static str {
        if self.is_image(index) {
            "an image"
        } else if self.is_sound(index) {
            "audio"
        } else if self.is_video(index) {
            "a video"
        } else {
            "a file"
        }
    }
}

/// The words for the agent about a document that came with the message.
fn about_document(name: &str, path: Option<String>, kind: &str, is_in_text: bool) -> String {
    let is_text = kind.starts_with("text/");
    let Some(path) = path else {
        let inline = if is_in_text {
            " Its content has been included below."
        } else {
            ""
        };
        return format!(
            "[The user sent a document: '{name}'. File unavailable in this sandbox.{inline}]"
        );
    };
    if is_text && is_in_text {
        format!(
            "[The user sent a text document: '{name}'. Its content has been included below. The file is also saved at: \
             {path}]"
        )
    } else if is_text {
        format!(
            "[The user sent a text document: '{name}'. It is saved at: {path}. Its content is not inlined here. Read \
             the cached file yourself before answering when the user's request involves its contents.]"
        )
    } else {
        format!(
            "[The user sent a document: '{name}'. It is saved at: {path}. Its text is not inlined here (it's a binary \
             format such as PDF or DOCX). To read it, extract the document's text yourself — for example with the \
             terminal tool or the ocr-and-documents skill — before answering, instead of asking the user to paste the \
             contents.]"
        )
    }
}

/// The length of a sound for a person, such as `1:05`.
fn length(seconds: f64) -> String {
    let total = seconds.round_ties_even().max(0.0);
    let part = |size: f64, of: f64| (total / size).floor() % of;
    let (minutes, seconds) = (part(60.0, 60.0), total % 60.0);
    let hours = (total / 3600.0).floor();
    if hours > 0.0 {
        format!("{hours:.0}:{minutes:02.0}:{seconds:02.0}")
    } else {
        format!("{minutes:.0}:{seconds:02.0}")
    }
}

/// How long a sound is, if the file or the program `ffprobe` says so.
async fn sound_length(near: &Live<'_>, path: &str) -> Done<Option<String>> {
    let kind = Path::new(path).extension().unwrap_or_default();
    let kind = kind.to_string_lossy().to_lowercase();
    if kind == "wav"
        && let Some(seconds) = wave_length(path)
    {
        return Ok(Some(length(seconds)));
    }
    if ["ogg", "opus", "oga"].contains(&kind.as_str())
        && let Some(seconds) = quiet(sound_of_opus(near, path).await)?.flatten()
    {
        return Ok(Some(length(seconds)));
    }
    let seconds = quiet(measured(near, path).await)?.flatten();
    Ok(seconds.map(length))
}

/// The seconds of a voice message.
async fn sound_of_opus(near: &Live<'_>, path: &str) -> Done<Option<f64>> {
    let work = (Object::name("mutagen.oggopus:OggOpus"), path);
    let file = near.other("asyncio:to_thread").part_of("", work).await?;
    let seconds: Value = file.field("info.length").await?;
    Ok(number(&seconds))
}

/// The seconds of a sound, as the program `ffprobe` finds them.
async fn measured(near: &Live<'_>, path: &str) -> Done<Option<f64>> {
    const SECONDS: f64 = 5.0;
    let args = [
        "ffprobe",
        "-v",
        "error",
        "-show_entries",
        "format=duration",
        "-of",
        "default=noprint_wrappers=1:nokey=1",
        path,
    ];
    let pipe = Object::name("asyncio.subprocess:PIPE");
    let named = json!({"stdout": pipe, "stderr": pipe});
    let program = near.part_of_named("", args, named).await?;
    let read = program.later("communicate", ()).await?;
    let wait = "asyncio:wait_for";
    let Tuple { items: (text, _) }: Tuple<(Bytes, Value)> =
        near.function(wait, (read, SECONDS)).await?;
    let code: Option<i64> = program.field("returncode").await?;
    let seconds = String::from_utf8(text.0).ok().filter(|_| code == Some(0));
    let seconds = seconds.and_then(|text| number(&strip(&text).into()));
    Ok(seconds.filter(|seconds| seconds.is_finite()))
}

/// The seconds of a file with waves, as the module `wave` of Python reads it. `None` is a file of another kind.
pub(in crate::gateway) fn wave_length(path: &str) -> Option<f64> {
    let mut file = BufReader::new(File::open(path).ok()?);
    let mut start = [0; 12];
    file.read_exact(&mut start).ok()?;
    if !start.starts_with(b"RIFF") || !start.ends_with(b"WAVE") {
        return None;
    }
    let mut format = None;
    loop {
        let mut head = [0; 8];
        file.read_exact(&mut head).ok()?;
        let [name @ .., a, b, c, d] = head;
        let size = u32::from_le_bytes([a, b, c, d]);
        match &name {
            b"fmt " => {
                let mut content = vec![0; usize::try_from(size).ok()?.min(64)];
                file.read_exact(&mut content).ok()?;
                format = Some(Waves::read(&content)?);
                let rest = i64::from(size) - i64::try_from(content.len()).ok()?;
                file.seek(SeekFrom::Current(rest)).ok()?;
            }
            b"data" => {
                let Waves { rate, frame } = format?;
                return Some(f64::from(size / frame) / f64::from(rate.max(1)));
            }
            _ => {
                file.seek(SeekFrom::Current(size.into())).ok()?;
            }
        }
        if size % 2 == 1 {
            file.seek(SeekFrom::Current(1)).ok()?;
        }
    }
}

/// How the waves are in the file.
struct Waves {
    rate: u32,
    /// The bytes for one moment, for all channels.
    frame: u32,
}

impl Waves {
    fn read(content: &[u8]) -> Option<Self> {
        const NORMAL: u16 = 1;
        const EXTENDED: u16 = 0xFFFE;
        let two = |at: usize| {
            Some(u16::from_le_bytes(
                content.get(at..at + 2)?.try_into().ok()?,
            ))
        };
        let kind = two(0)?;
        let is_normal = kind == NORMAL || (kind == EXTENDED && two(24)? == NORMAL);
        // An extended kind has the name of the real kind inside.
        let rate = u32::from_le_bytes(content.get(4..8)?.try_into().ok()?);
        let frame = u32::from(two(2)?) * u32::from(two(14)?).div_ceil(8);
        (is_normal && frame > 0).then_some(Self { rate, frame })
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    #[test]
    fn writes_the_length_as_python() {
        let texts = [0.5, 1.5, 65.4, 3_600.0, 36_065.0, -3.0].map(length);
        assert_eq!(
            texts,
            ["0:00", "0:02", "1:05", "1:00:00", "10:01:05", "0:00"]
        );
    }

    #[test]
    fn reads_the_length_of_waves() {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        let mut content = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x02\0".to_vec();
        content.extend(8_000_u32.to_le_bytes());
        content.extend(32_000_u32.to_le_bytes());
        content.extend(b"\x04\0\x10\0LIST\x03\0\0\0abc\0data");
        content.extend(48_000_u32.to_le_bytes());
        file.write_all(&content).unwrap();
        let seconds = wave_length(file.path().to_str().unwrap());
        assert_eq!(seconds, Some(1.5));
    }
}
