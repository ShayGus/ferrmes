//! Points in time, as Hermes stores them: seconds since the start of 1970, as a floating point number.

use std::time::{SystemTime, UNIX_EPOCH};

/// The last second that Hermes trusts, in the year 2103. A larger number is damage, for example milliseconds.
const LAST: f64 = 4_200_000_000.0;

pub(crate) fn now() -> f64 {
    // A clock before 1970 is wrong anyway.
    let since_1970 = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    since_1970.as_secs_f64()
}

/// The number, if it can be the time of a chat.
pub(crate) fn trusted(seconds: f64) -> Option<f64> {
    (0.0..=LAST).contains(&seconds).then_some(seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_time_from_1970_to_2103_is_trusted() {
        for seconds in [0.0, 1.5, 1_798_040_474.654_014, LAST] {
            assert_eq!(trusted(seconds), Some(seconds));
        }
        for seconds in [
            -1.0,
            LAST + 1.0,
            8.4e252,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ] {
            assert_eq!(trusted(seconds), None, "{seconds}");
        }
        assert!(trusted(now()).is_some());
    }
}
