//! What a sound or a video says about itself: its length, its size, its name, its cover and a small picture
//! (`telegram_audio_meta.py` of Hermes).
//!
//! The programs `ffprobe` and `ffmpeg` read the files. Without them, or with a broken file, the send goes out with
//! less.

use serde_json::{Map, Value, json};

use super::Done;
use crate::gateway::{
    delivery::{caught, ending},
    python::{first_letters, str_of, strip},
    rules::{Call, HermesError, Rule, live::Live, macros::flow, values::Tuple},
    turn::wave_length,
};

const READER: &str = "ffprobe";
const PAINTER: &str = "ffmpeg";
/// The most letters in the name of a song or of its artist.
const MOST_NAME: usize = 256;

/// The end of a program.
struct End {
    is_good: bool,
    text: String,
}

async fn has(near: &Live<'_>, program: &str) -> Done<bool> {
    let path: Option<String> = near.function("shutil:which", [program]).await?;
    Ok(path.is_some_and(|path| !path.is_empty()))
}

/// Runs a program. It is an error when it does not start or takes too long.
async fn run(near: &Live<'_>, command: &[&str], seconds: u32) -> Done<End> {
    let named = json!({
        "stdin": near.other("subprocess:DEVNULL"), "capture_output": true, "text": true, "encoding": "utf-8",
        "errors": "replace", "timeout": seconds, "check": false,
    });
    let run = near.other("subprocess:run");
    let done = run.part_of_named("", [command], named).await?;
    Ok(End {
        is_good: done.field::<Value>("returncode").await? == 0,
        text: done.field("stdout").await?,
    })
}

/// Whole seconds, but not zero.
fn whole(seconds: f64) -> Option<i64> {
    let seconds = seconds.round_ties_even();
    // More than this is no length of a sound.
    #[expect(clippy::cast_possible_truncation, reason = "the check comes first")]
    let whole = (1.0..1e15).contains(&seconds).then_some(seconds as i64);
    whole
}

fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| strip(value.as_str()?).parse().ok())
}

/// The seconds of a sound: from the file itself, from the library `mutagen`, or from `ffprobe`.
async fn sound_length(near: &Live<'_>, path: &str) -> Done<Option<i64>> {
    const SHOW: [&str; 6] = [
        "-v",
        "error",
        "-show_entries",
        "format=duration",
        "-of",
        "default=noprint_wrappers=1:nokey=1",
    ];
    if ending(path) == ".wav"
        && let Some(seconds) = wave_length(path).and_then(whole)
    {
        return Ok(Some(seconds));
    }
    let file = async {
        let file = near.other("mutagen:File").part_of("", [path]).await?;
        file.field::<Value>("info.length").await
    };
    if let Ok(length) = caught(file.await)?
        && let Some(seconds) = number(&length).and_then(whole)
    {
        return Ok(Some(seconds));
    }
    let program = async {
        if !has(near, READER).await? {
            return Ok(None);
        }
        let command = [&[READER], &SHOW[..], &[path]].concat();
        run(near, &command, 5).await.map(Some)
    };
    let end = caught(program.await)?.ok().flatten();
    let text = end.filter(|end| end.is_good).map(|end| end.text);
    Ok(text.and_then(|text| number(&text.into())).and_then(whole))
}

/// The answer of `ffprobe` about a file.
async fn asked(near: &Live<'_>, what: &[&str], path: &str, seconds: u32) -> Done<Value> {
    let command = [&[READER, "-v", "error"], what, &["-of", "json", path]].concat();
    let end = run(near, &command, seconds).await?;
    if !end.is_good || end.text.is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_str(&end.text)
        .map_err(|error| HermesError::new("builtins:ValueError", error.to_string()))
}

/// The artist, the title and the cover of a song, for the player of Telegram.
async fn song(near: &Live<'_>, path: &str) -> Done<Map<String, Value>> {
    const SHOW: [&str; 2] = [
        "-show_entries",
        "format_tags=artist,title:stream=codec_type",
    ];
    let mut fields = Map::new();
    if !has(near, READER).await? {
        return Ok(fields);
    }
    let Ok(answer) = caught(asked(near, &SHOW, path, 10).await)? else {
        tracing::debug!("[Telegram] audio tag probe failed for {path}");
        return Ok(fields);
    };
    let tags = answer["format"]["tags"].as_object().into_iter().flatten();
    let tags: Vec<_> = tags
        .map(|(name, value)| (name.to_lowercase(), str_of(value)))
        .collect();
    for (tag, field) in [("artist", "performer"), ("title", "title")] {
        let text = tags
            .iter()
            .rfind(|(name, _)| name == tag)
            .map(|(_, text)| strip(text));
        if let Some(text) = text.filter(|text| !text.is_empty()) {
            fields.insert(field.to_owned(), first_letters(text, MOST_NAME).into());
        }
    }
    let mut parts = answer["streams"].as_array().into_iter().flatten();
    if parts.any(|part| part["codec_type"] == "video") {
        let cover = Picture {
            prefix: "hermes-tg-cover-",
            ..Picture::default()
        };
        let cover = cover.paint(near, path).await?;
        fields.extend(cover.map(|cover| ("thumbnail_path".to_owned(), cover.into())));
    }
    Ok(fields)
}

/// The width, the height and the length of a video. It is empty when `ffprobe` cannot read the file.
async fn shape(near: &Live<'_>, path: &str) -> Done<Map<String, Value>> {
    const SHOW: [&str; 6] = [
        "-select_streams",
        "v:0",
        "-show_entries",
        "stream=width,height",
        "-show_entries",
        "format=duration",
    ];
    let mut shape = Map::new();
    let answer = async {
        if has(near, READER).await? {
            asked(near, &SHOW, path, 20).await
        } else {
            Ok(json!({}))
        }
    };
    let Ok(answer) = caught(answer.await)? else {
        tracing::debug!("[Telegram] video geometry probe failed for {path}");
        return Ok(shape);
    };
    let size = |name: &str| answer["streams"][0][name].as_i64();
    if let (Some(width), Some(height)) = (size("width"), size("height")) {
        shape.insert("width".to_owned(), width.into());
        shape.insert("height".to_owned(), height.into());
        let length = number(&answer["format"]["duration"]).and_then(whole);
        shape.extend(length.map(|length| ("duration".to_owned(), length.into())));
    }
    Ok(shape)
}

/// One picture of a video, or the cover of a song. Telegram takes at most 320 points for each side.
struct Picture {
    /// The second of the video.
    at: Option<i64>,
    prefix: &'static str,
    seconds: u32,
}

impl Default for Picture {
    fn default() -> Self {
        Self {
            at: None,
            prefix: "hermes-tg-thumb-",
            seconds: 20,
        }
    }
}

impl Picture {
    /// Writes the picture to a new file. The caller removes it.
    async fn paint(&self, near: &Live<'_>, path: &str) -> Done<Option<String>> {
        if !has(near, PAINTER).await? {
            return Ok(None);
        }
        let about = json!({"suffix": ".jpg", "prefix": self.prefix});
        let made = near
            .other("tempfile:mkstemp")
            .call_named::<Tuple<(i64, String)>>("", (), about);
        let Ok(Tuple { items: (file, out) }) = caught(made.await)? else {
            tracing::debug!("[Telegram] thumbnail extraction failed for {path}");
            return Ok(None);
        };
        near.function::<()>("os:close", [file]).await?;
        let at = self.at.map(|at| at.to_string());
        let mut command = vec![PAINTER, "-y"];
        if let Some(at) = &at {
            command.extend(["-ss", at]);
        }
        command.extend(["-i", path, "-an", "-frames:v", "1", "-vf"]);
        command.extend([
            "scale=320:320:force_original_aspect_ratio=decrease",
            "-q:v",
            "6",
            &out,
        ]);
        let is_good = if let Ok(end) = caught(run(near, &command, self.seconds).await)? {
            end.is_good
        } else {
            tracing::debug!("[Telegram] thumbnail extraction failed for {path}");
            false
        };
        if is_good && std::fs::metadata(&out).is_ok_and(|file| file.len() > 0) {
            return Ok(Some(out));
        }
        std::fs::remove_file(&out).ok();
        Ok(None)
    }
}

fn near(call: &Call) -> Live<'_> {
    Live::argument(call, "path")
}

/// These are parts of the others: `plugins.platforms.telegram.telegram_audio_meta:_coerce_duration_seconds` and
/// `plugins.platforms.telegram.telegram_audio_meta:_extract_cover_jpeg` of Hermes.
pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.telegram_audio_meta:_probe_voice_duration_seconds",
        |call, path: String| async { sound_length(&near(call), &path).await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_audio_meta:audio_player_fields",
        |call, path: String| async { song(&near(call), &path).await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_audio_meta:_probe_video_geometry",
        |call, path: String| async { shape(&near(call), &path).await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_audio_meta:_video_thumbnail_jpeg",
        |call, path: String, duration: Option<i64>| async {
            // A quarter of the video, because the start is often black.
            let length = duration.filter(|length| *length != 0).unwrap_or(3);
            let at = Some((length / 4).max(1));
            Picture {
                at,
                seconds: 30,
                ..Picture::default()
            }
            .paint(&near(call), &path)
            .await
        }
    ),
];
