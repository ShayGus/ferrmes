//! Sound for songbird, from something that gives 20 milliseconds at a time.

use super::audio::{CHANNELS, FRAME_SIZE, SAMPLE_RATE, bytes, samples};
use songbird::input::{Input, RawAdapter, core::io::MediaSource};
use std::{
    io::{self, Read, Seek, SeekFrom},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
};

/// What the bot plays.
pub trait Source: Send + Sync + 'static {
    /// The next 20 milliseconds. Less than a full frame is the end.
    fn read(&self) -> Vec<u8>;

    /// The sound is over.
    fn cleanup(&self) {}
}

/// The sound as songbird wants it: samples between -1 and 1. songbird asks for a frame every 20 milliseconds.
struct Samples {
    source: Arc<dyn Source>,
    frame: io::Cursor<Vec<u8>>,
}

pub(super) fn input(source: Arc<dyn Source>) -> Input {
    let frame = io::Cursor::default();
    RawAdapter::new(Samples { source, frame }, SAMPLE_RATE, CHANNELS).into()
}

impl Read for Samples {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        let count = self.frame.read(to)?;
        if count > 0 || to.is_empty() {
            return Ok(count);
        }
        let frame = self.source.read();
        if frame.len() < FRAME_SIZE {
            return Ok(0);
        }
        let frame = samples(&frame).flat_map(|sample| (f32::from(sample) / 32768.0).to_le_bytes());
        self.frame = io::Cursor::new(frame.collect());
        self.frame.read(to)
    }
}

impl Seek for Samples {
    fn seek(&mut self, _: SeekFrom) -> io::Result<u64> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

impl MediaSource for Samples {
    fn is_seekable(&self) -> bool {
        false
    }

    fn byte_len(&self) -> Option<u64> {
        None
    }
}

/// A file with sound, read by the program `ffmpeg`.
pub struct File(Mutex<Child>);

impl File {
    /// `options` go between the file and the output, for example `-af adelay=100:all=1`.
    pub fn open(program: &str, file: &str, options: &[&str]) -> io::Result<Self> {
        let child = Command::new(program)
            .args(["-i", file, "-f", "s16le", "-ar", "48000", "-ac", "2"])
            .args(["-loglevel", "warning", "-blocksize", "8192"])
            .args(options)
            .arg("pipe:1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()?;
        Ok(Self(Mutex::new(child)))
    }
}

impl Source for File {
    fn read(&self) -> Vec<u8> {
        let mut frame = Vec::with_capacity(FRAME_SIZE);
        if let Some(out) = &mut super::lock(&self.0).stdout
            && let Err(error) = out.take(FRAME_SIZE as u64).read_to_end(&mut frame)
        {
            tracing::warn!("Cannot read sound from ffmpeg: {error}");
        }
        frame
    }

    fn cleanup(&self) {
        let mut child = super::lock(&self.0);
        if let Err(error) = child.kill().and_then(|()| child.wait()) {
            tracing::debug!("ffmpeg did not end: {error}");
        }
    }
}

/// Another sound, louder or quieter. 1.0 changes nothing, and 2.0 is the most.
pub struct Volume {
    pub source: Arc<dyn Source>,
    pub volume: f64,
}

impl Source for Volume {
    #[expect(clippy::cast_possible_truncation, reason = "the value is in the range")]
    fn read(&self) -> Vec<u8> {
        let volume = self.volume.clamp(0.0, 2.0);
        let louder = |sample| {
            let sample = (f64::from(sample) * volume).floor();
            sample.clamp(i16::MIN.into(), i16::MAX.into()) as i16
        };
        bytes(samples(&self.source.read()).map(louder))
    }

    fn cleanup(&self) {
        self.source.cleanup();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use songbird::input::codecs::{get_codec_registry, get_probe};

    struct Quiet;

    impl Source for Quiet {
        fn read(&self) -> Vec<u8> {
            vec![0; FRAME_SIZE]
        }
    }

    #[tokio::test]
    async fn songbird_can_play_plain_samples() {
        let sound = input(Arc::new(Quiet));
        let sound = sound.make_playable_async(get_codec_registry(), get_probe());
        assert!(sound.await.unwrap().is_playable());
    }
}
