//! What people say in a voice channel, for each of them until they are silent.

use super::{
    audio::{SAMPLE_RATE, bytes},
    lock,
};
use crate::model::Id;
use opus2::{Channels, Decoder};
use std::{
    collections::{BTreeMap, HashMap},
    sync::Mutex,
    time::{Duration, Instant},
};

/// So long somebody is silent at the end of what they say.
pub const SILENCE_THRESHOLD: Duration = Duration::from_millis(1500);
/// Shorter sound is noise.
pub const MIN_SPEECH_DURATION: f64 = 0.5;

const BYTES_PER_SECOND: usize = 192_000;
/// The most sound that waits for the name of its speaker.
const MOST_WITHOUT_NAME: usize = 2 * BYTES_PER_SECOND;
/// The longest packet of sound that Opus has: 120 milliseconds for both ears.
const LONGEST_PACKET: usize = 5760 * 2;

/// Somebody, and what they said.
pub type Speech = (Id, Vec<u8>);

/// The people whom the bot may hear. An empty list means everybody.
pub type Allowed = Box<dyn Fn(Id) -> bool + Send + Sync>;

pub struct Receiver {
    pub allowed: Allowed,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    is_running: bool,
    /// How many sounds of the bot play now. The bot does not listen to anybody then.
    pauses: u32,
    /// Discord named these speakers. The key is the number of their stream (SSRC).
    speakers: HashMap<u32, Id>,
    streams: BTreeMap<u32, Stream>,
    decoders: HashMap<u32, Decoder>,
    decoded: u64,
    failed: u64,
    unnamed: u64,
}

/// The sound of one speaker that nobody has taken yet.
#[derive(Default)]
struct Stream {
    sound: Vec<u8>,
    /// When the last packet came. `None` after somebody took the sound because of the silence.
    last: Option<Instant>,
    /// Who spoke, if Discord did not say it and each packet leads to the same person.
    guess: Option<Id>,
}

impl State {
    /// Who spoke in this stream: from Discord, or else the guess.
    fn speaker(&self, stream: u32) -> Option<Id> {
        let guess = || self.streams.get(&stream)?.guess;
        self.speakers.get(&stream).copied().or_else(guess)
    }
}

impl Receiver {
    pub fn new(allowed: Allowed) -> Self {
        Self {
            allowed,
            state: Mutex::default(),
        }
    }

    /// Begins to listen. `speakers` are those whom Discord named before.
    pub fn start(&self, speakers: HashMap<u32, Id>) {
        let mut state = lock(&self.state);
        state.speakers.extend(speakers);
        state.is_running = true;
    }

    pub fn stop(&self) {
        let state = std::mem::take(&mut *lock(&self.state));
        tracing::info!(
            "VoiceReceiver stopped (frames ok={}, decrypt_failed={}, dave_unmapped_dropped={})",
            state.decoded,
            state.failed,
            state.unnamed
        );
    }

    pub fn is_running(&self) -> bool {
        lock(&self.state).is_running
    }

    pub fn pause(&self) {
        lock(&self.state).pauses += 1;
    }

    pub fn resume(&self) {
        let mut state = lock(&self.state);
        state.pauses = state.pauses.saturating_sub(1);
    }

    pub fn is_paused(&self) -> bool {
        lock(&self.state).pauses > 0
    }

    /// Discord said who speaks in this stream.
    pub fn name_speaker(&self, stream: u32, speaker: Id) {
        lock(&self.state).speakers.insert(stream, speaker);
    }

    /// Takes in one packet. `sound` is `None` for a packet that is still encrypted, because its speaker has no name.
    /// `only` finds the only person who can speak now. The answer is that person, if Discord did not name the speaker.
    pub fn hear(
        &self,
        stream: u32,
        sound: Option<&[u8]>,
        only: impl FnOnce() -> Option<Id>,
        now: Instant,
    ) -> Option<Id> {
        let mut state = lock(&self.state);
        if !state.is_running || state.pauses > 0 {
            return None;
        }
        let guess = (!state.speakers.contains_key(&stream)).then(only);
        let Some(sound) = sound else {
            state.unnamed += 1;
            return guess.flatten();
        };
        match state.decode(stream, sound) {
            Ok(sound) => {
                state.decoded += 1;
                let known = state.streams.entry(stream).or_default();
                if let Some(guess) = guess
                    && (known.sound.is_empty() || known.guess != guess)
                {
                    known.guess = if known.sound.is_empty() { guess } else { None };
                }
                known.sound.extend(sound);
                known.last = Some(now);
            }
            Err(error) => {
                state.failed += 1;
                state.decoders.remove(&stream);
                tracing::debug!("Opus decode error for SSRC {stream}; reset decoder: {error}");
            }
        }
        guess.flatten()
    }

    /// What people said, and then they were silent.
    pub fn after_silence(&self, now: Instant) -> Vec<Speech> {
        let mut state = lock(&self.state);
        let silent = |stream: &Stream| {
            let silence = now.saturating_duration_since(stream.last?);
            (silence >= SILENCE_THRESHOLD).then_some(silence)
        };
        let silent: Vec<_> = state
            .streams
            .iter()
            .filter_map(|(number, stream)| Some((*number, silent(stream)?)))
            .collect();
        let mut done = Vec::new();
        for (number, silence) in silent {
            let speaker = state.speaker(number);
            let Some(stream) = state.streams.get_mut(&number) else {
                continue;
            };
            if is_long(&stream.sound) {
                let stream = std::mem::take(stream);
                done.extend(speaker.map(|speaker| (speaker, stream.sound)));
            } else if silence >= SILENCE_THRESHOLD * 2 {
                state.streams.remove(&number);
            }
        }
        done
    }

    /// All sound that is there, also while people speak.
    pub fn take_all(&self) -> Vec<Speech> {
        let mut state = lock(&self.state);
        let numbers: Vec<u32> = state.streams.keys().copied().collect();
        let mut all = Vec::new();
        for number in numbers {
            let speaker = state.speaker(number);
            let Some(stream) = state.streams.get_mut(&number) else {
                continue;
            };
            if stream.sound.is_empty() {
                continue;
            }
            if let Some(speaker) = speaker {
                stream.guess = None;
                all.push((speaker, std::mem::take(&mut stream.sound)));
            } else {
                let too_much = stream.sound.len().saturating_sub(MOST_WITHOUT_NAME);
                stream.sound.drain(..too_much);
            }
        }
        all
    }

    /// What people said until now, for the end of the call.
    pub fn flush(&self) -> Vec<Speech> {
        let mut state = lock(&self.state);
        let speakers = std::mem::take(&mut state.streams).into_iter();
        speakers
            .filter(|(_, stream)| is_long(&stream.sound))
            .filter_map(|(number, stream)| {
                let speaker = state.speakers.get(&number).copied().or(stream.guess)?;
                Some((speaker, stream.sound))
            })
            .collect()
    }

    pub fn discard(&self) {
        lock(&self.state).streams.clear();
    }

    /// When the last packet of each stream came.
    pub fn last_packets(&self) -> Vec<(u32, Instant)> {
        let state = lock(&self.state);
        let last = |(number, stream): (&u32, &Stream)| Some((*number, stream.last?));
        state.streams.iter().filter_map(last).collect()
    }

    pub fn speakers(&self) -> Vec<(u32, Id)> {
        let state = lock(&self.state);
        state
            .speakers
            .iter()
            .map(|(number, id)| (*number, *id))
            .collect()
    }
}

fn is_long(sound: &[u8]) -> bool {
    #[expect(clippy::cast_precision_loss, reason = "a few minutes of sound")]
    let seconds = sound.len() as f64 / BYTES_PER_SECOND as f64;
    seconds >= MIN_SPEECH_DURATION
}

impl State {
    /// Each speaker needs an own decoder, because it remembers the sound before.
    fn decode(&mut self, stream: u32, sound: &[u8]) -> opus2::Result<Vec<u8>> {
        let decoder = match self.decoders.entry(stream) {
            std::collections::hash_map::Entry::Occupied(known) => known.into_mut(),
            std::collections::hash_map::Entry::Vacant(new) => {
                new.insert(Decoder::new(SAMPLE_RATE, Channels::Stereo)?)
            }
        };
        let mut samples = vec![0; LONGEST_PACKET];
        let count = decoder.decode(sound, &mut samples, false)?;
        samples.truncate(count * 2);
        Ok(bytes(samples))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opus2::{Application, Encoder};

    const ANN: Id = Id(7);
    const BOB: Id = Id(8);

    /// Speaks for so many packets of 20 milliseconds. Returns the moment after them.
    fn speak(
        receiver: &Receiver,
        stream: u32,
        packets: u32,
        only: Option<Id>,
        mut now: Instant,
    ) -> Instant {
        let mut encoder = Encoder::new(SAMPLE_RATE, Channels::Stereo, Application::Audio).unwrap();
        let packet = encoder.encode_vec(&[1000; 1920], 4000).unwrap();
        for _ in 0..packets {
            receiver.hear(stream, Some(&packet), || only, now);
            now += Duration::from_millis(20);
        }
        now
    }

    /// Who spoke, and for how many seconds.
    fn lengths(speech: Vec<Speech>) -> Vec<(Id, usize)> {
        let length = |(speaker, sound): Speech| (speaker, sound.len() / BYTES_PER_SECOND);
        speech.into_iter().map(length).collect()
    }

    #[test]
    fn speech_ends_with_silence() {
        let receiver = Receiver::new(Box::new(|_| true));
        let start = Instant::now();
        // Nothing before the start.
        speak(&receiver, 1, 100, None, start);
        assert!(receiver.last_packets().is_empty());

        receiver.start(HashMap::from([(1, ANN)]));
        let end = speak(&receiver, 1, 100, None, start);
        assert!(receiver.after_silence(end).is_empty());
        let later = end + SILENCE_THRESHOLD;
        assert_eq!(lengths(receiver.after_silence(later)), [(ANN, 2)]);
        assert!(receiver.after_silence(later).is_empty());

        // A short sound is noise, and goes away later.
        let end = speak(&receiver, 1, 5, None, later);
        assert!(receiver.after_silence(end + SILENCE_THRESHOLD).is_empty());
        assert_eq!(receiver.last_packets().len(), 1);
        assert!(
            receiver
                .after_silence(end + SILENCE_THRESHOLD * 2)
                .is_empty()
        );
        assert!(receiver.last_packets().is_empty());
    }

    #[test]
    fn the_bot_does_not_hear_itself() {
        let receiver = Receiver::new(Box::new(|_| true));
        receiver.start(HashMap::from([(1, ANN)]));
        receiver.pause();
        receiver.pause();
        receiver.resume();
        assert!(receiver.is_paused());
        let now = speak(&receiver, 1, 100, None, Instant::now());
        assert!(receiver.flush().is_empty());
        receiver.resume();
        speak(&receiver, 1, 100, None, now);
        assert_eq!(lengths(receiver.flush()), [(ANN, 2)]);
    }

    #[test]
    fn a_speaker_without_a_name_is_the_only_person_there() {
        let receiver = Receiver::new(Box::new(|_| true));
        receiver.start(HashMap::new());
        let now = Instant::now();
        // Two people could be the first speaker, and only Bob the second one.
        speak(&receiver, 1, 200, None, now);
        speak(&receiver, 2, 50, Some(BOB), now);
        assert_eq!(lengths(receiver.take_all()), [(BOB, 1)]);
        // Two seconds of the first one still wait for a name.
        receiver.name_speaker(1, ANN);
        assert_eq!(lengths(receiver.take_all()), [(ANN, 2)]);
        assert!(receiver.take_all().is_empty());
    }
}
