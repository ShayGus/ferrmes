//! The local HTTP interface uses a deliberately small extension table.
//! Media already uploaded by a profile is recorded separately in the sent index.
use std::{io, path::Path, process::Stdio, time::Duration};

use serde_json::Value;
use tokio::{fs, process::Command, task::spawn_blocking, time::timeout};
use tracing::warn;

use super::{
    LOG, s,
    transport::{Media, MediaKind},
};

fn infer(ext: &str) -> &'static str {
    match ext {
        "jpg" | "jpeg" | "png" | "webp" | "gif" => "image",
        "mp4" | "mov" | "avi" | "mkv" | "3gp" => "video",
        "ogg" | "opus" | "mp3" | "wav" | "m4a" => "audio",
        _ => "document",
    }
}

fn mime(ext: &str, fallback: &'static str) -> &'static str {
    match ext {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "mp4" => "video/mp4",
        "mov" => "video/quicktime",
        "avi" => "video/x-msvideo",
        "mkv" => "video/x-matroska",
        "3gp" => "video/3gpp",
        "pdf" => "application/pdf",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        _ => fallback,
    }
}

async fn convert(input: &Path, ext: &'static str, args: &[&str]) -> io::Result<Vec<u8>> {
    let output = spawn_blocking(move || tempfile::Builder::new().suffix(ext).tempfile()).await??;
    let status = timeout(
        Duration::from_secs(30),
        Command::new("ffmpeg")
            .arg("-y")
            .arg("-i")
            .arg(input)
            .args(args)
            .arg(output.path())
            .kill_on_drop(true)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status(),
    )
    .await??;
    if !status.success() {
        return Err(io::Error::other(format!("ffmpeg exited with {status}")));
    }
    fs::read(output.path()).await
}

async fn gif(input: &Path) -> io::Result<Vec<u8>> {
    convert(
        input,
        ".mp4",
        &[
            "-movflags",
            "faststart",
            "-pix_fmt",
            "yuv420p",
            "-vf",
            "scale=trunc(iw/2)*2:trunc(ih/2)*2",
        ],
    )
    .await
}

async fn audio(input: &Path) -> io::Result<Vec<u8>> {
    convert(
        input,
        ".ogg",
        &["-ar", "48000", "-ac", "1", "-c:a", "libopus"],
    )
    .await
}

pub(super) async fn upload(request: &Value) -> io::Result<Media> {
    let path = Path::new(s(&request["filePath"]));
    let mut bytes = fs::read(path).await?;
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let kind = request["mediaType"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| infer(&ext));
    let mut caption = request["caption"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let (kind, mime) = match kind {
        "image" if ext == "gif" => match gif(path).await {
            Ok(data) => {
                bytes = data;
                (MediaKind::Video { animated: true }, "video/mp4")
            }
            Err(error) => {
                warn!(target: LOG, "[bridge] gif conversion failed, sending as image/gif: {error}");
                (MediaKind::Image, "image/gif")
            }
        },
        "image" => (MediaKind::Image, mime(&ext, "image/jpeg")),
        "video" => (
            MediaKind::Video { animated: false },
            mime(&ext, "video/mp4"),
        ),
        "audio" => {
            caption = None;
            let mut voice = matches!(ext.as_str(), "ogg" | "opus");
            if !voice {
                match audio(path).await {
                    Ok(data) => {
                        bytes = data;
                        voice = true;
                    }
                    Err(error) => {
                        warn!(target: LOG, "[bridge] ffmpeg conversion failed, sending as file attachment: {error}");
                    }
                }
            }
            (
                MediaKind::Audio { voice },
                if voice {
                    "audio/ogg; codecs=opus"
                } else {
                    "audio/mpeg"
                },
            )
        }
        _ => {
            let name = request["fileName"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map_or_else(
                    || {
                        path.file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned()
                    },
                    str::to_owned,
                );
            (
                MediaKind::Document { name },
                mime(&ext, "application/octet-stream"),
            )
        }
    };
    Ok(Media {
        kind,
        bytes,
        mime,
        caption,
    })
}
