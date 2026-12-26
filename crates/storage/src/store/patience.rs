//! How long to try again while another program writes.

use std::{
    ops::RangeInclusive,
    thread,
    time::{Duration, Instant},
};

const SHORT_PAUSE: RangeInclusive<u64> = 20..=150;
const LONG_PAUSE: RangeInclusive<u64> = 250..=1000;
const SHORT_PAUSES_FOR: Duration = Duration::from_secs(2);

/// Many programs can wait for the same file. If they all tried at the same moments, they would stop each other again and
/// again. So each pause has a random length.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Patience {
    start: Instant,
    total: Duration,
}

impl Patience {
    pub(crate) fn new(total: Duration) -> Self {
        Self {
            start: Instant::now(),
            total,
        }
    }

    pub(crate) fn total(self) -> Duration {
        self.total
    }

    pub(crate) fn left(self) -> Duration {
        self.total.saturating_sub(self.start.elapsed())
    }

    /// Waits for a moment. Returns `false` if the time is over.
    pub(crate) fn pause(self) -> bool {
        let is_long = self.start.elapsed() >= SHORT_PAUSES_FOR;
        self.pause_for(if is_long { LONG_PAUSE } else { SHORT_PAUSE })
    }

    /// The same, but each pause is long. An open does more work than a write, so it tries less often.
    pub(crate) fn long_pause(self) -> bool {
        self.pause_for(LONG_PAUSE)
    }

    fn pause_for(self, milliseconds: RangeInclusive<u64>) -> bool {
        let left = self.left();
        if left.is_zero() {
            return false;
        }
        let pause = Duration::from_millis(fastrand::u64(milliseconds));
        thread::sleep(pause.min(left.max(Duration::from_millis(1))));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pause_is_long_after_some_time() {
        let patience = Patience {
            start: Instant::now().checked_sub(SHORT_PAUSES_FOR).unwrap(),
            total: Duration::from_mins(1),
        };
        let start = Instant::now();
        assert!(patience.pause());
        assert!(start.elapsed() >= Duration::from_millis(*LONG_PAUSE.start()));
    }
}
