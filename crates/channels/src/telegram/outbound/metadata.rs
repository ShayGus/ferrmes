//! Best-effort metadata for Telegram's native players. Large uploads need
//! explicit geometry. Missing local media tools must never prevent a send.

mod audio;

pub use audio::wav_frames;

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
    rounded_seconds(number)
}

fn rounded_seconds(number: f64) -> Option<u64> {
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

fn ffprobe() -> Command {
    let mut process = Command::new("ffprobe");
    process.args([
        "-v",
        "error",
        "-threads",
        "1",
        "-protocol_whitelist",
        "file,pipe",
    ]);
    process
}

async fn voice_duration(path: &str, bytes: &[u8]) -> Option<u64> {
    if let Some(seconds) = audio::seconds(bytes) {
        return Some(seconds);
    }
    let mut process = ffprobe();
    process.args([
        "-show_entries",
        "format=duration",
        "-of",
        "default=noprint_wrappers=1:nokey=1",
        "-i",
        path,
    ]);
    let reply = output(process, 5).await?;
    rounded_seconds(strip(std::str::from_utf8(&reply).ok()?).parse().ok()?)
}

async fn probe(path: &str, video: bool) -> Option<Value> {
    let mut process = ffprobe();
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
    let video = kind == Media::Video;
    if matches!(kind, Media::Voice | Media::Audio) {
        if let Some(file) = form.files.first()
            && let Some(seconds) = voice_duration(path, &file.bytes).await
        {
            form.set("duration", seconds.to_string());
        }
        if kind == Media::Voice || !connected {
            return;
        }
    } else if !video {
        return;
    }
    let Some(data) = probe(path, video).await else {
        return;
    };
    if video {
        let Some((width, height)) = geometry(&data) else {
            return;
        };
        form.set("width", width.to_string());
        form.set("height", height.to_string());
        let duration = seconds(&data);
        if let Some(seconds) = duration {
            form.set("duration", seconds.to_string());
        }
        thumbnail(form, path, Some((duration.unwrap_or(3) / 4).max(1))).await;
    } else {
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
    use super::{Form, Media, Upload, attach, audio, geometry, has_cover, player, seconds};
    use crate::telegram::tests::cases;
    use base64::prelude::{BASE64_STANDARD, Engine as _};
    use serde_json::{Value, json};

    fn silent_wav(rate: u32, frames: u32) -> Vec<u8> {
        let mut data = b"RIFF".to_vec();
        data.extend((36 + frames).to_le_bytes());
        data.extend(b"WAVEfmt ");
        data.extend(16u32.to_le_bytes());
        data.extend([1, 0, 1, 0]); // PCM, one channel
        data.extend(rate.to_le_bytes());
        data.extend(rate.to_le_bytes());
        data.extend([1, 0, 8, 0]); // one byte per frame
        data.extend(b"data");
        data.extend(frames.to_le_bytes());
        data.resize(44 + frames as usize, 0);
        data
    }

    #[test]
    fn audio_file_durations_without_ffprobe() {
        for (input, expected) in cases::<Value, Value>("media_upload") {
            match input["test"].as_str() {
                Some("wave") => {
                    let rate = u32::try_from(input["rate"].as_u64().unwrap()).unwrap();
                    let frames = u32::try_from(input["frames"].as_u64().unwrap()).unwrap();
                    assert_eq!(
                        json!(audio::seconds(&silent_wav(rate, frames))),
                        expected,
                        "{input}"
                    );
                }
                Some("audio") => {
                    let data = BASE64_STANDARD
                        .decode(input["bytes"].as_str().unwrap())
                        .unwrap();
                    assert_eq!(
                        json!(audio::seconds(&data)),
                        expected[0][1],
                        "{}",
                        input["name"]
                    );
                }
                _ => (),
            }
        }
    }

    #[tokio::test]
    async fn connected_voice_uses_the_uploaded_track_instead_of_the_source_length() {
        let (input, expected) = cases::<Value, Value>("media_upload")
            .into_iter()
            .find(|(input, _)| input["name"] == "clip.ogg" && input["standalone"] == false)
            .unwrap();
        let home = tempfile::tempdir().unwrap();
        let source = home.path().join("source.wav");
        std::fs::write(&source, silent_wav(10, 2900)).unwrap();
        let mut form = Form::new();
        form.files.push(Upload {
            disk: true,
            name: "voice".into(),
            filename: "voice_transcode_example.ogg".into(),
            bytes: BASE64_STANDARD
                .decode(input["bytes"].as_str().unwrap())
                .unwrap(),
        });
        attach(&mut form, Media::Voice, source.to_str().unwrap(), true).await;
        let duration = expected[0][1].to_string();
        assert_eq!(form.fields, [("duration".to_owned(), duration)]);
    }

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
