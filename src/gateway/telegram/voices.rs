//! What the model reads about the voice clips of a message.
//!
//! Ported from `gateway/run_inbound_transcription.py` and `gateway/run.py` of Hermes Agent v1.0.8 (MIT, see
//! test-kit/HERMES-LICENSE).

use std::{
    collections::{HashMap, HashSet},
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use sha2::{Digest, Sha256};
use tokio::{process::Command, task::spawn_blocking, time::timeout};
use tracing::info;

use super::strip;

const RUN: &str = "gateway.run";
const LONGEST_LOOK: Duration = Duration::from_secs(5);

/// `None`: the message has no clip.
pub(super) async fn note(clips: Vec<PathBuf>, wants_text: bool) -> Option<String> {
    if clips.is_empty() {
        return None;
    }
    let known = clips.clone();
    let clips = spawn_blocking(|| without_copies(clips))
        .await
        .unwrap_or(known);
    let mut notes = Vec::new();
    for clip in clips {
        let path = clip.display();
        notes.push(if wants_text {
            // ferrmes cannot turn speech into text, so the model gets what Hermes says when that did not work.
            format!("[voice message could not be transcribed automatically; the audio is available at: {path}]")
        } else {
            let length = length_of(&clip).await;
            let length = length.map_or_default(|length| format!(" (duration: {})", clock(length)));
            format!("[The user sent a voice message: {path}{length}]")
        });
    }
    Some(notes.join("\n\n"))
}

/// `_dedupe_audio_paths`: one clip can come twice, as the message and as the message that it answers. Only clips of the
/// same size are read. A clip that nobody can read stays.
fn without_copies(mut clips: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut known = HashSet::new();
    clips.retain(|clip| known.insert(clip.clone()));
    let size = |clip: &PathBuf| fs::metadata(clip).ok().map(|about| about.len());
    let mut sizes: HashMap<u64, usize> = HashMap::new();
    for size in clips.iter().filter_map(size) {
        *sizes.entry(size).or_default() += 1;
    }
    let mut contents = HashSet::new();
    clips.retain(|clip| {
        if size(clip).is_none_or(|size| sizes.get(&size).is_none_or(|count| *count < 2)) {
            return true;
        }
        let Ok(content) = fs::read(clip) else {
            return true;
        };
        let is_new = contents.insert(Sha256::digest(content));
        if !is_new {
            info!(target: RUN, "Skipping duplicate audio attachment before STT: {}", clip.display());
        }
        is_new
    });
    clips
}

/// `_probe_audio_duration`: the length in seconds. Hermes reads an Ogg file itself only with a package that it does not
/// install, so `ffprobe` reads it here too.
async fn length_of(clip: &Path) -> Option<f64> {
    let ending = clip.extension().map(OsStr::to_ascii_lowercase);
    if ending.is_some_and(|ending| ending == "wav") {
        let clip = clip.to_owned();
        let sound = spawn_blocking(|| fs::read(clip)).await.ok()?.ok();
        if let Some((frames, rate)) = sound.and_then(|sound| ferrmes_channels::wav_frames(&sound)) {
            #[expect(clippy::cast_precision_loss, reason = "both have at most 32 bits")]
            return Some(frames as f64 / rate.max(1) as f64);
        }
    }
    let mut look = Command::new("ffprobe");
    look.args(["-v", "error", "-show_entries", "format=duration"])
        .args(["-of", "default=noprint_wrappers=1:nokey=1"])
        .arg(clip)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let answer = timeout(LONGEST_LOOK, look.output()).await.ok()?.ok()?;
    let answer = answer.status.success().then_some(answer.stdout)?;
    let seconds: f64 = strip(&String::from_utf8(answer).ok()?).parse().ok()?;
    seconds.is_finite().then_some(seconds)
}

/// `_format_duration`.
fn clock(seconds: f64) -> String {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a cast to a whole number stops at its smallest and its largest value"
    )]
    let seconds = seconds.round_ties_even() as u64;
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}
