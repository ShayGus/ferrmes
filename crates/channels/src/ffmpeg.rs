//! Turns a sound into a voice message. Ported from `transcode_to_ogg_opus` in `gateway/platforms/base.py` of Hermes Agent
//! v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{io, path::Path, process::Stdio, time::Duration};

use tokio::{fs, process::Command, time::timeout};
use tracing::warn;

use crate::{channel::LOG, text::first_characters};

/// Writes the sound as Opus to `output`. Without `ffmpeg`, or if it fails, there is no such file afterwards.
pub(crate) async fn to_opus(path: &str, output: &str) -> bool {
    to_opus_with(Path::new("ffmpeg"), path, output).await
}

/// Writes the sound as Opus using the resolved `ffmpeg` executable.
pub(crate) async fn to_opus_with(ffmpeg: &Path, path: &str, output: &str) -> bool {
    let run = Command::new(ffmpeg)
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .args([
            "-v",
            "error",
            "-y",
            "-i",
            path,
            "-acodec",
            "libopus",
            "-ac",
            "1",
            "-b:a",
            "32k",
            "-vbr",
            "on",
            "-application",
            "voip",
            "-compression_level",
            "10",
            "-f",
            "ogg",
            output,
        ])
        .output();
    match timeout(Duration::from_mins(1), run).await {
        Ok(Ok(result)) => {
            let has_sound =
                || async { fs::metadata(output).await.is_ok_and(|file| file.len() > 0) };
            if result.status.success() && has_sound().await {
                return true;
            }
            let reason = String::from_utf8_lossy(&result.stderr);
            warn!(
                target: LOG,
                "ffmpeg Ogg/Opus transcode of {path} failed (returncode={}): {}",
                returncode(result.status),
                first_characters(&reason, 500),
            );
        }
        Ok(Err(error)) if error.kind() == io::ErrorKind::NotFound => return false,
        _ => warn!(target: LOG, "voice transcode to Ogg/Opus failed for {path}"),
    }
    // Nobody waits for the file, and it can be missing.
    drop(fs::remove_file(output).await);
    false
}

/// Matches Python `subprocess.CompletedProcess.returncode` (`-signal` when killed by a signal on Unix).
fn returncode(status: std::process::ExitStatus) -> i32 {
    if let Some(code) = status.code() {
        return code;
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt as _;
        if let Some(signal) = status.signal() {
            return -signal;
        }
    }
    -1
}
