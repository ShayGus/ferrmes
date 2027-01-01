//! The signs of life of a turn while its model is quiet.
//!
//! Hermes: `agent/chat_completion_stream_monitor.py`, `agent/chat_completion_nonstream.py` and
//! `agent/chat_completion_wait_notice.py` (MIT, see test-kit/HERMES-LICENSE).

use std::future::Future;
use std::pin::pin;
use std::time::Duration;

use tokio::time::{Instant, interval_at};

use super::{SIGN_OF_LIFE, Session};
use crate::gateway::{config::Route, llm::longest_silence};

/// From then on, the text says what the turn waits for.
const LONG: Duration = Duration::from_mins(1);
/// With less time than this until the end of the request, the text says it once more.
const NEAR: Duration = Duration::from_secs(15);

/// A request whose answer the turn waits for.
#[derive(Clone, Copy)]
pub(super) struct Waits<'a> {
    model: &'a str,
    is_stream: bool,
    /// After this silence the request ends.
    limit: Duration,
}

/// What the last long text said.
#[derive(Clone, Copy)]
struct Told {
    has_begun: bool,
    is_near: bool,
}

impl Session {
    /// A model can need more time than a turn may be silent, so the turn says from time to time that it lives.
    pub(super) async fn wait<T>(&self, waits: Waits<'_>, request: impl Future<Output = T>) -> T {
        let mut request = pin!(request);
        let began = Instant::now();
        if let Some(running) = &mut self.state().running {
            running.last_part = None;
        }
        let mut signs = interval_at(began + SIGN_OF_LIFE, SIGN_OF_LIFE);
        let mut told = None;
        loop {
            tokio::select! {
                biased;
                answered = &mut request => return answered,
                _ = signs.tick() => {
                    let last_part = self.state().running.as_mut().and_then(|running| {
                        running.heard = Instant::now();
                        running.last_part
                    });
                    let silent = last_part.unwrap_or(began).elapsed();
                    self.does(|| waits.text(silent, last_part.is_some(), &mut told));
                }
            }
        }
    }
}

impl<'a> Waits<'a> {
    pub(super) fn of(route: &'a Route, is_stream: bool) -> Self {
        Self {
            model: &route.model,
            is_stream,
            limit: longest_silence(&route.url),
        }
    }

    fn text(self, silent: Duration, has_begun: bool, told: &mut Option<Told>) -> String {
        let seconds = silent.as_secs();
        if silent < LONG {
            *told = None;
            return if self.is_stream {
                format!("waiting for stream response ({seconds}s, no chunks yet)")
            } else {
                "waiting for provider response".to_owned()
            };
        }
        let left = self.limit.saturating_sub(silent);
        let is_near = left <= NEAR;
        let was_near = told.is_some_and(|told| told.is_near);
        let is_same = told.is_some_and(|told| told.has_begun == has_begun);
        let is_new = !is_same || is_near && !was_near;
        *told = Some(Told {
            has_begun,
            is_near: is_near || was_near,
        });
        let (phase, what, watchdog) = match (self.is_stream, has_begun) {
            (true, false) => (
                "first_chunk",
                format!("{seconds}s waiting for the first stream chunk"),
                "stream stale",
            ),
            (true, true) => (
                "post_chunk",
                format!("stream open; {seconds}s without stream output"),
                "stream stale",
            ),
            (false, _) => (
                "first_event",
                format!("{seconds}s waiting for the first provider event"),
                "wall-clock stale",
            ),
        };
        if !is_new {
            let whose = if self.is_stream { "stream" } else { "provider" };
            return format!("waiting for {whose} response ({seconds}s, {phase})");
        }
        let lead = if is_near {
            "still waiting on"
        } else {
            "waiting on"
        };
        let (model, left) = (self.model, left.as_secs());
        format!("⏳ {lead} {model} — {what} (auto-reconnect: {watchdog} watchdog in {left}s)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The texts are from `tests/agent/test_chat_completion_wait_notice.py` and from the code of Hermes.
    #[test]
    fn a_long_wait_says_once_what_it_waits_for() {
        let waits = Waits {
            model: "m",
            is_stream: true,
            limit: Duration::from_secs(180),
        };
        let mut told = None;
        let mut text =
            |seconds, has_begun| waits.text(Duration::from_secs(seconds), has_begun, &mut told);
        assert_eq!(
            text(30, false),
            "waiting for stream response (30s, no chunks yet)"
        );
        assert_eq!(
            text(60, false),
            "⏳ waiting on m — 60s waiting for the first stream chunk (auto-reconnect: stream stale watchdog in 120s)"
        );
        assert_eq!(
            text(90, false),
            "waiting for stream response (90s, first_chunk)"
        );
        assert_eq!(
            text(165, false),
            "⏳ still waiting on m — 165s waiting for the first stream chunk (auto-reconnect: stream stale watchdog in 15s)"
        );
        assert_eq!(
            text(170, false),
            "waiting for stream response (170s, first_chunk)"
        );
        assert_eq!(
            text(5, true),
            "waiting for stream response (5s, no chunks yet)"
        );
        assert_eq!(
            text(65, true),
            "⏳ waiting on m — stream open; 65s without stream output (auto-reconnect: stream stale watchdog in 115s)"
        );
        let whole = Waits {
            is_stream: false,
            ..waits
        };
        let mut told = None;
        let mut text = |seconds| whole.text(Duration::from_secs(seconds), false, &mut told);
        assert_eq!(text(30), "waiting for provider response");
        assert_eq!(
            text(60),
            "⏳ waiting on m — 60s waiting for the first provider event (auto-reconnect: wall-clock stale watchdog in 120s)"
        );
        assert_eq!(text(90), "waiting for provider response (90s, first_event)");
    }
}
