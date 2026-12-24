//! Points in time.

use std::{
    cmp::Ordering,
    time::{SystemTime, UNIX_EPOCH},
};

/// Seconds since the start of 1970.
///
/// It is a floating point number, because Hermes stores one: a date type would change its last digits. The number is
/// between 0 and [`Timestamp::MAX`]. Hermes counts others as damage, for example milliseconds.
#[derive(Clone, Copy, Debug)]
pub struct Timestamp(f64);

/// The number cannot be the time of a chat.
#[derive(Clone, Copy, Debug, PartialEq, thiserror::Error)]
#[error("{0} is not a time between 1970 and 2103 in seconds")]
pub struct InvalidTimestampError(f64);

impl Timestamp {
    /// The last second that Hermes trusts, in the year 2103.
    pub const MAX: Self = Self(4_200_000_000.0);

    /// The time of the system clock. A clock outside the years 1970 to 2103 gives the nearest valid time.
    #[must_use]
    pub fn now() -> Self {
        let since_1970 = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        Self(since_1970.as_secs_f64()).min(Self::MAX)
    }

    #[must_use]
    pub fn as_secs_f64(self) -> f64 {
        self.0
    }
}

impl TryFrom<f64> for Timestamp {
    type Error = InvalidTimestampError;

    fn try_from(seconds: f64) -> Result<Self, Self::Error> {
        if !(0.0..=Self::MAX.0).contains(&seconds) {
            return Err(InvalidTimestampError(seconds));
        }
        // `-0.0 + 0.0` is `0.0`: SQLite has no negative zero.
        Ok(Self(seconds + 0.0))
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
    fn only_a_time_from_1970_to_2103_is_valid() {
        let last = Timestamp::MAX.as_secs_f64();
        for seconds in [0.0, 1.5, 1_798_040_474.654_014, last] {
            let time = Timestamp::try_from(seconds).unwrap();
            assert_eq!(time.as_secs_f64().to_bits(), seconds.to_bits());
        }
        for seconds in [
            -1.0,
            last + 1.0,
            8.4e252,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ] {
            assert!(Timestamp::try_from(seconds).is_err(), "{seconds}");
        }
    }

    #[test]
    fn negative_zero_becomes_zero() {
        let zero = Timestamp::try_from(-0.0).unwrap();
        assert_eq!(zero.as_secs_f64().to_bits(), 0.0_f64.to_bits());
    }
}
