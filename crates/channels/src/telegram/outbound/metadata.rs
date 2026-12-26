//! Best-effort metadata for Telegram's native players. Large uploads need
//! explicit geometry. Missing local media tools must never prevent a send.

use std::{process::Stdio, time::Duration};

use serde_json::Value;
use tokio::{process::Command, time::timeout};
use uuid::Uuid;

use super::files::Media;
use crate::{
    python::{json_str, strip},
    telegram::api::{Form, Upload},
    text::first_characters,
};

fn seconds(data: &Value) -> Option<u64> {
    let value = &data["format"]["duration"];
    let number = value
        .as_f64()
        .or_else(|| strip(value.as_str()?).parse::<f64>().ok())?;
    let rounded = number.round_ties_even();
    if !rounded.is_finite() || rounded < 1. {
        return None;
    }
    format!("{rounded:.0}").parse().ok()
}

fn geometry(data: &Value) -> Option<(u64, u64)> {
    let stream = data["streams"].as_array()?.first()?;
    let number = |key: &str| {
        let value = &stream[key];
        value
            .as_u64()
            .or_else(|| strip(value.as_str()?).parse().ok())
    };
    Some((number("width")?, number("height")?))
}

fn player(data: &Value) -> Vec<(&'static str, String)> {
    let mut fields = Vec::new();
    if let Some(tags) = data["format"]["tags"].as_object() {
        for (key, name) in [("artist", "performer"), ("title", "title")] {
            if let Some((_, value)) = tags.iter().rev().find(|(k, _)| k.eq_ignore_ascii_case(key)) {
                let value = json_str(value);
                let value = strip(&value);
                if !value.is_empty() {
                    fields.push((name, first_characters(value, 256).to_owned()));
                }
            }
        }
    }
    fields
}

fn has_cover(data: &Value) -> bool {
    data["streams"]
        .as_array()
        .is_some_and(|tracks| tracks.iter().any(|track| track["codec_type"] == "video"))
}

async fn output(mut process: Command, seconds: u64) -> Option<Vec<u8>> {
    let future = process
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    let result = timeout(Duration::from_secs(seconds), future)
        .await
        .ok()?
        .ok()?;
    (result.status.success() && !result.stdout.is_empty()).then_some(result.stdout)
}

async fn probe(path: &str, video: bool) -> Option<Value> {
    let mut process = Command::new("ffprobe");
    process.args([
        "-v",
        "error",
        "-threads",
        "1",
        "-protocol_whitelist",
        "file,pipe",
    ]);
    if video {
        process.args(["-select_streams", "v:0"]);
    }
    process.args([
        "-show_entries",
        "format=duration:format_tags=artist,title:stream=codec_type,width,height",
        "-of",
        "json",
        "-i",
        path,
    ]);
    let result = output(process, if video { 20 } else { 10 }).await?;
    serde_json::from_slice(&result).ok()
}

async fn thumbnail(form: &mut Form, path: &str, seek: Option<u64>) {
    let mut process = Command::new("ffmpeg");
    process.args([
        "-v",
        "error",
        "-threads",
        "1",
        "-protocol_whitelist",
        "file,pipe",
    ]);
    process.args(["-filter_threads", "1"]);
    if let Some(offset) = seek {
        process.arg("-ss").arg(offset.to_string());
    }
    process.args([
        "-i",
        path,
        "-an",
        "-frames:v",
        "1",
        "-vf",
        "scale=320:320:force_original_aspect_ratio=decrease",
        "-q:v",
        "6",
        "-c:v",
        "mjpeg",
        "-threads",
        "1",
        "-f",
        "image2pipe",
        "pipe:1",
    ]);
    let Some(bytes) = output(process, if seek.is_some() { 30 } else { 20 }).await else {
        return;
    };
    let name = format!("attached{}", Uuid::new_v4().simple());
    let label = if seek.is_some() { "thumb" } else { "cover" };
    form.set("thumbnail", format!("attach://{name}"));
    form.files.push(Upload {
        disk: true,
        name,
        filename: format!("hermes-tg-{label}-{:08x}.jpg", rand::random::<u32>()),
        bytes,
    });
}

pub(super) async fn attach(form: &mut Form, kind: Media, path: &str, connected: bool) {
    if !matches!(kind, Media::Voice | Media::Audio | Media::Video) {
        return;
    }
    let video = kind == Media::Video;
    let Some(data) = probe(path, video).await else {
        return;
    };
    if video {
        let Some((width, height)) = geometry(&data) else {
            return;
        };
        form.set("width", width.to_string());
        form.set("height", height.to_string());
    }
    let duration = seconds(&data);
    if let Some(seconds) = duration {
        form.set("duration", seconds.to_string());
    }
    if video {
        thumbnail(form, path, Some((duration.unwrap_or(3) / 4).max(1))).await;
    } else if connected && kind == Media::Audio {
        for (name, value) in player(&data) {
            form.set(name, value);
        }
        if has_cover(&data) {
            thumbnail(form, path, None).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{geometry, has_cover, player, seconds};
    use crate::telegram::tests::cases;
    use serde_json::{Value, json};

    #[test]
    fn telegram_audio_duration_video_geometry_and_player_tags_follow_hermes() {
        for (data, expected) in cases::<Value, Value>("metadata") {
            let duration = seconds(&data);
            let mut dimensions = json!({});
            if let Some((width, height)) = geometry(&data) {
                dimensions = json!({"width":width,"height":height});
                if let Some(seconds) = duration {
                    dimensions["duration"] = json!(seconds);
                }
            }
            let mut tags = json!({});
            for (key, value) in player(&data) {
                tags[key] = json!(value);
            }
            if has_cover(&data) {
                tags["thumbnail_path"] = json!("cover.jpg");
            }
            let actual = json!({"duration":duration,"geometry":dimensions,"player":tags});
            assert_eq!(actual, expected, "{data}");
        }
    }
}
