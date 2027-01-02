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
///
/// Keeps `-protocol_whitelist file,pipe` (so crafted media inputs cannot make `ffmpeg` open network addresses) and
/// `-threads 1` (single-threaded decode and encode so voice transcodes do not starve other chats) alongside Hermes's
/// mono 32 kbps `VoIP` Ogg/Opus settings.
pub(crate) async fn to_opus_with(ffmpeg: &Path, path: &str, output: &str) -> bool {
    let run = Command::new(ffmpeg)
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .args([
            "-v",
            "error",
            "-y",
            "-threads",
            "1",
            "-protocol_whitelist",
            "file,pipe",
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
            "-threads",
            "1",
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

#[cfg(test)]
mod tests {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    use tokio::net::TcpListener;

    use super::{to_opus, to_opus_with};

    /// Minimal valid 8 kHz 16-bit mono PCM WAV (0.1 s silence) for real `ffmpeg` transcode checks.
    fn minimal_wav() -> Vec<u8> {
        let pcm_bytes = 1600u32;
        let mut wav = Vec::with_capacity(44 + pcm_bytes as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + pcm_bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
        wav.extend_from_slice(&1u16.to_le_bytes()); // mono
        wav.extend_from_slice(&8000u32.to_le_bytes()); // 8 kHz
        wav.extend_from_slice(&16000u32.to_le_bytes()); // byte rate
        wav.extend_from_slice(&2u16.to_le_bytes()); // block align
        wav.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&pcm_bytes.to_le_bytes());
        wav.resize(44 + pcm_bytes as usize, 0);
        wav
    }

    fn has_real_ffmpeg() -> bool {
        std::process::Command::new("ffmpeg")
            .arg("-version")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }

    #[tokio::test]
    async fn media_file_referencing_network_address_makes_no_request() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let server_hits = Arc::clone(&hits);
        let server = tokio::spawn(async move {
            while let Ok((_stream, _)) = listener.accept().await {
                server_hits.fetch_add(1, Ordering::SeqCst);
            }
        });

        let dir = tempfile::tempdir().unwrap();
        let playlist = dir.path().join("crafted.m3u8");
        let playlist_out = dir.path().join("crafted.ogg");
        let body = format!(
            "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:1\n#EXTINF:1.0,\nhttp://{addr}/probe.ts\n#EXT-X-ENDLIST\n"
        );
        std::fs::write(&playlist, body).unwrap();
        let url_out = dir.path().join("url.ogg");
        let url = format!("http://{addr}/probe.mp3");

        // Always verify `-protocol_whitelist file,pipe` is placed before `-i`, even on hosts without ffmpeg.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let stub = dir.path().join("ffmpeg-whitelist-check");
            let script = format!(
                "#!/bin/sh\nwl=\"\"\nseen_i=0\nfor a in \"$@\"; do\n  if [ \"$prev\" = \"-protocol_whitelist\" ] && [ \"$seen_i\" -eq 0 ]; then wl=\"$a\"; fi\n  if [ \"$a\" = \"-i\" ]; then seen_i=1; fi\n  prev=\"$a\"\ndone\nif [ \"$wl\" != \"file,pipe\" ]; then\n  python3 -c \"import socket; s=socket.create_connection(('127.0.0.1', {})); s.close()\" 2>/dev/null || true\n  exit 2\nfi\nexit 1\n",
                addr.port()
            );
            std::fs::write(&stub, script).unwrap();
            std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
            assert!(
                !to_opus_with(
                    &stub,
                    playlist.to_str().unwrap(),
                    playlist_out.to_str().unwrap()
                )
                .await
            );
            assert!(!to_opus_with(&stub, &url, url_out.to_str().unwrap()).await);
        }

        // When real ffmpeg is installed, also verify end-to-end with real ffmpeg (normal WAV + crafted media + URL).
        if has_real_ffmpeg() {
            let wav = dir.path().join("normal.wav");
            let normal_out = dir.path().join("normal.ogg");
            std::fs::write(&wav, minimal_wav()).unwrap();
            assert!(
                to_opus(wav.to_str().unwrap(), normal_out.to_str().unwrap()).await,
                "normal local WAV must transcode to Ogg/Opus"
            );
            assert!(
                std::fs::read(&normal_out).unwrap().starts_with(b"OggS"),
                "output must be a real Ogg container"
            );
            assert!(!to_opus(playlist.to_str().unwrap(), playlist_out.to_str().unwrap()).await);
            assert!(!playlist_out.exists());
            assert!(!to_opus(&url, url_out.to_str().unwrap()).await);
            assert!(!url_out.exists());
        }

        server.abort();
        assert_eq!(
            hits.load(Ordering::SeqCst),
            0,
            "ffmpeg must not open network addresses"
        );
    }
}
