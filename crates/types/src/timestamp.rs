//! Points in time.

use std::{
    cmp::Ordering,
    time::{SystemTime, UNIX_EPOCH},
};

/// Seconds since the start of 1970.
///
/// It is a floating point number, because Hermes stores one: a date type would change its last digits. As in Hermes it
/// can be any number, for example the time of a wrong clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct Timestamp(f64);

impl Timestamp {
    /// The last second that Hermes trusts, in the year 2103.
    pub const MAX: Self = Self(4_200_000_000.0);

    #[must_use]
    pub fn from_secs_f64(seconds: f64) -> Self {
        // `-0.0 + 0.0` is `0.0`: SQLite has no negative zero.
        Self(seconds + 0.0)
    }

    /// The time of the system clock.
    #[must_use]
    pub fn now() -> Self {
        SystemTime::now().into()
    }

    #[must_use]
    pub fn as_secs_f64(self) -> f64 {
        self.0
    }

    /// The number can be the time of a chat. Hermes counts others as damage, for example milliseconds.
    #[must_use]
    pub fn is_trusted(self) -> bool {
        (0.0..=Self::MAX.0).contains(&self.0)
    }

    /// One microsecond later. Hermes puts this time between two messages of a group that come without a time.
    #[must_use]
    pub fn just_after(self) -> Self {
        Self(self.0 + 1e-6)
    }
}

impl From<SystemTime> for Timestamp {
    fn from(time: SystemTime) -> Self {
        Self::from_secs_f64(match time.duration_since(UNIX_EPOCH) {
            Ok(since_1970) => since_1970.as_secs_f64(),
            Err(before_1970) => -before_1970.duration().as_secs_f64(),
        })
    }
}

impl Ord for Timestamp {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.total_cmp(&other.0)
    }
}

impl PartialOrd for Timestamp {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Timestamp {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Timestamp {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_time_from_1970_to_2103_is_trusted() {
        let last = Timestamp::MAX.as_secs_f64();
        for seconds in [-0.0, 0.0, 1.5, 1_798_040_474.654_014, last] {
            assert!(Timestamp::from_secs_f64(seconds).is_trusted(), "{seconds}");
        }
        for seconds in [-1.0, last + 0.5, 8.4e252, f64::NAN, f64::INFINITY] {
            assert!(!Timestamp::from_secs_f64(seconds).is_trusted(), "{seconds}");
        }
    }

    #[test]
    fn a_time_keeps_each_digit() {
        for seconds in [0.0, 1_798_040_474.654_014, -8.4e252] {
            let time = Timestamp::from_secs_f64(seconds);
            assert_eq!(time.as_secs_f64().to_bits(), seconds.to_bits());
        }
        let zero = Timestamp::from_secs_f64(-0.0).as_secs_f64();
        assert_eq!(zero.to_bits(), 0.0_f64.to_bits());
    }

    #[test]
    fn the_time_goes_on_after_the_last_trusted_second() {
        let after = Timestamp::MAX.just_after();
        assert_eq!(after.as_secs_f64().to_string(), "4200000000.000001");
        assert!(after.just_after() > after);
    }
}
