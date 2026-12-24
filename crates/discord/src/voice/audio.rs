//! Steps on sound. Discord has 48,000 samples of 16 bits in a second, for the left and the right ear.

use rand::{SeedableRng, rngs::StdRng};
use rand_distr::{Distribution, StandardNormal};
use std::f64::consts::TAU;

pub const SAMPLE_RATE: u32 = 48_000;
pub const CHANNELS: u32 = 2;
pub const SAMPLE_WIDTH: u32 = 2;
/// The length of one packet of sound.
pub const FRAME_LENGTH_MS: u32 = 20;
pub const SAMPLES_PER_FRAME: u32 = SAMPLE_RATE * FRAME_LENGTH_MS / 1000;
pub const BYTES_PER_MS: usize = 192;
pub const FRAME_SIZE: usize = BYTES_PER_MS * 20;

pub fn samples(pcm: &[u8]) -> impl Iterator<Item = i16> + '_ {
    let (pairs, _) = pcm.as_chunks::<2>();
    pairs.iter().map(|pair| i16::from_le_bytes(*pair))
}

pub fn bytes(samples: impl IntoIterator<Item = i16>) -> Vec<u8> {
    samples.into_iter().flat_map(i16::to_le_bytes).collect()
}

/// A sample without the part after the point. `as` keeps it in the range.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the part after the point goes away"
)]
pub const fn whole(sample: f32) -> i16 {
    sample as i16
}

/// A quiet sound while the agent works: two low tones that come and go, and soft noise. It has no click when it starts
/// again from the front.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "a few seconds of sound"
)]
pub fn ambient(seconds: f64) -> Vec<u8> {
    let count = (f64::from(SAMPLE_RATE) * seconds) as usize;
    let whole_cycles = |tone: f64| (tone * seconds).round_ties_even().max(1.0) / seconds;
    let (low, high) = (whole_cycles(110.0), whole_cycles(110.5));
    let slow = whole_cycles(0.5);
    let mut random = StdRng::seed_from_u64(7);
    let noise: Vec<f64> = (0..count)
        .map(|_| StandardNormal.sample(&mut random))
        .collect();
    let mut sound: Vec<f64> = (0..count)
        .map(|at| {
            let time = at as f64 / f64::from(SAMPLE_RATE);
            let tones = 0.55 * (TAU * low * time).sin() + 0.45 * (TAU * high * time).sin();
            let loudness = 0.6 + 0.4 * f64::midpoint(1.0, (TAU * slow * time).sin());
            let near = &noise[at.saturating_sub(32)..count.min(at + 32)];
            tones * loudness + 0.08 * (near.iter().sum::<f64>() / 64.0)
        })
        .collect();
    let peak = sound
        .iter()
        .fold(0.0_f64, |peak, sample| peak.max(sample.abs()));
    if peak > 0.0 {
        for sample in &mut sound {
            *sample = *sample / peak * 0.5;
        }
    }
    bytes(
        sound
            .into_iter()
            .flat_map(|sample| [(sample * 32767.0) as i16; 2]),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_quiet_sound_uses_half_of_the_range() {
        let sound: Vec<i16> = samples(&ambient(4.0)).collect();
        assert_eq!(sound.len(), 4 * 96_000);
        assert_eq!(
            sound.iter().map(|sample| sample.unsigned_abs()).max(),
            Some(16383)
        );
        assert!(
            sound
                .as_chunks::<2>()
                .0
                .iter()
                .all(|[left, right]| left == right)
        );
    }
}
