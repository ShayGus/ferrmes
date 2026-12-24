//! All that a server hears from the bot at the same time: a quiet sound in a loop, and speech above it.

use super::{
    audio::{FRAME_LENGTH_MS, FRAME_SIZE, bytes, samples, whole},
    lock,
    play::Source,
};
use std::sync::{Arc, Mutex};

/// 20 milliseconds of sound.
type Frame = Vec<f32>;

/// Sound gets louder in steps at the start, so that there is no click.
#[derive(Debug, Clone, Copy)]
struct Fade {
    frames: u32,
    done: u32,
}

impl Fade {
    const fn new(milliseconds: u32) -> Self {
        Self {
            frames: milliseconds / FRAME_LENGTH_MS,
            done: 0,
        }
    }

    fn apply(&mut self, piece: &[u8], mut gain: f64) -> Frame {
        if self.done < self.frames {
            self.done += 1;
            gain *= f64::from(self.done) / f64::from(self.frames);
        }
        #[expect(
            clippy::cast_possible_truncation,
            reason = "numpy has 32 bits here too"
        )]
        let gain = gain as f32;
        let mut frame: Frame = samples(piece)
            .map(|sample| f32::from(sample) * gain)
            .collect();
        frame.resize(FRAME_SIZE / 2, 0.0);
        frame
    }
}

/// Sound that is known from its start to its end.
#[derive(Debug)]
struct Clip {
    pcm: Vec<u8>,
    at: usize,
    is_loop: bool,
    gain: f64,
    fade: Fade,
}

impl Clip {
    fn new(pcm: &[u8], is_loop: bool, gain: f64, fade_in_ms: u32) -> Self {
        let mut pcm = pcm.to_vec();
        pcm.resize(pcm.len().next_multiple_of(FRAME_SIZE), 0);
        Self {
            pcm,
            at: 0,
            is_loop,
            gain,
            fade: Fade::new(fade_in_ms),
        }
    }

    fn next(&mut self) -> Option<Frame> {
        if self.at >= self.pcm.len() && self.is_loop {
            self.at = 0;
        }
        let piece = self.pcm.get(self.at..self.at + FRAME_SIZE)?;
        self.at += FRAME_SIZE;
        Some(self.fade.apply(piece, self.gain))
    }
}

/// Speech that comes in pieces. When no piece is there, the speech goes on later.
#[derive(Debug)]
pub struct Stream {
    pub name: String,
    pub gain: f64,
    state: Mutex<Streamed>,
}

#[derive(Debug)]
struct Streamed {
    waiting: Vec<u8>,
    has_ended: bool,
    fade: Fade,
}

impl Stream {
    pub fn new(name: &str, gain: f64, fade_in_ms: u32) -> Self {
        Self {
            name: name.to_owned(),
            gain,
            state: Mutex::new(Streamed {
                waiting: Vec::new(),
                has_ended: false,
                fade: Fade::new(fade_in_ms),
            }),
        }
    }

    pub fn feed(&self, pcm: &[u8]) {
        let mut state = lock(&self.state);
        if !state.has_ended {
            state.waiting.extend_from_slice(pcm);
        }
    }

    /// Nothing more comes. What waits is still to hear.
    pub fn end(&self) {
        lock(&self.state).has_ended = true;
    }

    /// Drops what waits, because somebody speaks now.
    pub fn clear(&self) {
        lock(&self.state).waiting.clear();
    }

    pub fn waiting(&self) -> usize {
        lock(&self.state).waiting.len()
    }

    pub fn is_finished(&self) -> bool {
        let state = lock(&self.state);
        state.has_ended && state.waiting.is_empty()
    }

    fn next(&self) -> Option<Frame> {
        let mut state = lock(&self.state);
        let length = state.waiting.len();
        if length < FRAME_SIZE && !(state.has_ended && length > 0) {
            state.fade.done = 0;
            return None;
        }
        let piece: Vec<u8> = state.waiting.drain(..length.min(FRAME_SIZE)).collect();
        Some(state.fade.apply(&piece, self.gain))
    }
}

#[derive(Debug)]
enum Speech {
    Clip(Clip),
    Stream(Arc<Stream>),
}

/// How loud each sound is.
#[derive(Debug, Clone, Copy)]
pub struct Gains {
    pub ambient: f64,
    /// The quiet sound while the bot speaks.
    pub duck: f64,
    pub speech: f64,
}

impl Default for Gains {
    fn default() -> Self {
        Self {
            ambient: 0.18,
            duck: 0.06,
            speech: 1.0,
        }
    }
}

/// The sound of the bot for one server. It never ends, because Discord takes only one sound at a time.
#[derive(Debug)]
pub struct Mixer(Mutex<Mixed>);

#[derive(Debug)]
struct Mixed {
    ambient: Option<Clip>,
    speech: Vec<Speech>,
    gains: Gains,
    /// In how many steps the quiet sound comes back after speech, and how many are left.
    release: u32,
    release_left: u32,
    is_speaking: bool,
    is_closed: bool,
}

impl Mixed {
    fn begin_release(&mut self) {
        self.is_speaking = false;
        self.release_left = self.release;
    }

    fn begin_speech(&mut self) {
        self.is_speaking = true;
        self.release_left = 0;
        if let Some(ambient) = &mut self.ambient {
            ambient.gain = self.gains.duck;
        }
    }

    /// The next frame of all speech, without the speech that ended.
    fn next_speech(&mut self) -> Option<Frame> {
        let mut sum = None;
        self.speech.retain_mut(|speech| {
            let (frame, is_finished) = match speech {
                Speech::Clip(clip) => (clip.next(), true),
                Speech::Stream(stream) => (stream.next(), stream.is_finished()),
            };
            let is_there = frame.is_some();
            sum = add(sum.take(), frame);
            is_there || !is_finished
        });
        sum
    }

    fn next_ambient(&mut self) -> Option<Frame> {
        let ambient = self.ambient.as_mut()?;
        if !self.is_speaking {
            let Gains {
                ambient: full,
                duck,
                ..
            } = self.gains;
            ambient.gain = if self.release_left > 0 {
                self.release_left -= 1;
                let part = 1.0 - f64::from(self.release_left) / f64::from(self.release);
                duck + (full - duck) * part
            } else {
                full
            };
        }
        ambient.next()
    }
}

fn add(sum: Option<Frame>, frame: Option<Frame>) -> Option<Frame> {
    match (sum, frame) {
        (Some(mut sum), Some(frame)) => {
            for (total, sample) in sum.iter_mut().zip(frame) {
                *total += sample;
            }
            Some(sum)
        }
        (sum, frame) => sum.or(frame),
    }
}

impl Mixer {
    pub fn new(gains: Gains, release_ms: u32) -> Self {
        Self(Mutex::new(Mixed {
            ambient: None,
            speech: Vec::new(),
            gains,
            release: (release_ms / FRAME_LENGTH_MS).max(1),
            release_left: 0,
            is_speaking: false,
            is_closed: false,
        }))
    }

    /// Starts the quiet sound, or ends it.
    pub fn set_ambient(&self, pcm: Option<&[u8]>, gain: Option<f64>) {
        let mut mixed = lock(&self.0);
        if let Some(gain) = gain {
            mixed.gains.ambient = gain;
        }
        let gain = if mixed.is_speaking {
            mixed.gains.duck
        } else {
            mixed.gains.ambient
        };
        mixed.ambient = pcm
            .filter(|pcm| !pcm.is_empty())
            .map(|pcm| Clip::new(pcm, true, gain, 200));
    }

    pub fn play_speech(&self, pcm: &[u8], gain: Option<f64>, fade_in_ms: u32) {
        if pcm.is_empty() {
            return;
        }
        let mut mixed = lock(&self.0);
        let gain = gain.unwrap_or(mixed.gains.speech);
        let clip = Clip::new(pcm, false, gain, fade_in_ms);
        mixed.speech.push(Speech::Clip(clip));
        mixed.begin_speech();
    }

    /// Adds speech that comes in pieces, if it is not there yet.
    pub fn attach(&self, stream: &Arc<Stream>) {
        let mut mixed = lock(&self.0);
        let is_known = |speech: &Speech| match speech {
            Speech::Stream(known) => Arc::ptr_eq(known, stream),
            Speech::Clip(_) => false,
        };
        if !mixed.is_closed && !mixed.speech.iter().any(is_known) {
            mixed.speech.push(Speech::Stream(Arc::clone(stream)));
        }
    }

    pub fn is_speaking(&self) -> bool {
        lock(&self.0).is_speaking
    }

    /// Drops all speech at once.
    pub fn stop_speech(&self) {
        let mut mixed = lock(&self.0);
        mixed.speech.clear();
        mixed.begin_release();
    }
}

impl Source for Mixer {
    /// Always a frame, also a silent one: an empty frame would end the sound.
    fn read(&self) -> Vec<u8> {
        let silence = || vec![0; FRAME_SIZE];
        let mut mixed = lock(&self.0);
        if mixed.is_closed {
            return silence();
        }
        let speech = mixed.next_speech();
        if speech.is_some() && !mixed.is_speaking {
            mixed.begin_speech();
        } else if speech.is_none() && mixed.is_speaking {
            mixed.begin_release();
        }
        let ambient = mixed.next_ambient();
        let all = add(speech, ambient);
        // `whole` keeps each sample in the range.
        all.map_or_else(silence, |all| bytes(all.into_iter().map(whole)))
    }

    fn cleanup(&self) {
        let mut mixed = lock(&self.0);
        mixed.is_closed = true;
        mixed.ambient = None;
        mixed.speech.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(sample: i16, samples: usize) -> Vec<u8> {
        bytes(std::iter::repeat_n(sample, samples))
    }

    /// The numbers are from `voice_mixer.py` of Hermes, with the same steps.
    #[test]
    fn speech_is_above_a_quiet_sound() {
        const FRAME: usize = FRAME_SIZE / 2;
        let mixer = Mixer::new(Gains::default(), 80);
        let hear = |frames: usize| -> Vec<(i16, i16)> {
            let ends = |frame: Vec<u8>| {
                assert_eq!(frame.len(), FRAME_SIZE);
                let frame: Vec<i16> = samples(&frame).collect();
                (frame[0], frame[FRAME - 1])
            };
            (0..frames).map(|_| ends(mixer.read())).collect()
        };
        assert_eq!(hear(1), [(0, 0)]);

        // The quiet sound gets louder at its start. Its third frame is only half full.
        mixer.set_ambient(Some(&tone(10000, FRAME * 5 / 2)), None);
        let start = [
            (179, 179),
            (359, 359),
            (540, 0),
            (719, 719),
            (900, 900),
            (1080, 0),
        ];
        assert_eq!(hear(6), start);
        let full = [
            (1260, 1260),
            (1439, 1439),
            (1620, 0),
            (1800, 1800),
            (1800, 1800),
            (1800, 0),
        ];
        assert_eq!(hear(6), full);

        mixer.play_speech(&tone(-20000, FRAME * 2 + 10), None, 40);
        mixer.play_speech(&tone(-20000, FRAME * 2), Some(0.9), 0);
        assert!(mixer.is_speaking());
        let speech = [(-27400, -27400), (-32768, -32768), (-19400, 0)];
        assert_eq!(hear(3), speech);
        let release = [
            (900, 900),
            (1200, 1200),
            (1500, 0),
            (1800, 1800),
            (1800, 1800),
            (1800, 0),
        ];
        assert_eq!(hear(6), release);
        assert!(!mixer.is_speaking());

        // A stream without sound waits for more.
        let stream = Arc::new(Stream::new("speech", 0.5, 40));
        mixer.attach(&stream);
        mixer.attach(&stream);
        stream.feed(&tone(8000, FRAME + 100));
        assert_eq!(hear(3), [(2600, 2600), (900, 900), (1200, 0)]);
        stream.feed(&tone(8000, FRAME));
        stream.end();
        assert_eq!(hear(4), [(2600, 2600), (4600, 600), (900, 0), (1200, 1200)]);
        assert!(stream.is_finished());

        mixer.stop_speech();
        assert_eq!(hear(1), [(900, 900)]);
        mixer.cleanup();
        assert_eq!(hear(1), [(0, 0)]);
    }
}
