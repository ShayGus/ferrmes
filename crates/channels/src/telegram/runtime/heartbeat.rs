//! Polling health is independent of the ordinary request pool. A working
//! getMe cannot clear a stalled getUpdates or a jammed dispatcher.
//! Hermes Agent v1.0.8 diagnostic strings, copyright 2025 Nous Research,
//! MIT (test-kit/HERMES-LICENSE).

use std::sync::{Mutex, PoisonError, atomic::AtomicU64};

use super::{
    Api, Bot, Duration, Error, Form, INITIAL, Instant, Kind, LOG, Ordering, Phase, STALE, Value,
    fetch, sleep, timeout, warn,
};

const NORMAL: Duration = Duration::from_secs(90);
const CONFIRM: Duration = Duration::from_secs(30);
const PROBE: Duration = Duration::from_secs(15);

#[derive(Debug)]
pub(super) enum Failure {
    /// A request for messages failed (`_polling_error_callback`).
    Poll(Error),
    /// A check of the connection failed (`_schedule_polling_recovery`). The log names the check.
    Probe(&'static str, Error),
    /// Messages wait at Telegram and nobody takes them (`_escalate_stuck_consumer`).
    Wedged,
    /// Polling stands still, so only a new connection helps. The log names the check.
    Stall(&'static str, String),
}

impl Failure {
    pub fn reason(&self) -> &str {
        match self {
            Self::Poll(e) | Self::Probe(_, e) => &e.text,
            Self::Wedged => "",
            Self::Stall(_, reason) => reason,
        }
    }

    pub fn is_conflict(&self) -> bool {
        matches!(self, Self::Poll(error) if error.kind == Kind::Conflict)
    }

    /// Whether the state of the gateway says it. As in Hermes, it stays "connected" when only a request for messages
    /// failed, and when messages wait at Telegram.
    pub fn is_published(&self) -> bool {
        matches!(self, Self::Probe(..) | Self::Stall(..))
    }
}

#[derive(Default)]
struct Heartbeat {
    pending: bool,
    confirm: bool,
    last_seen: u64,
    stalled: u8,
}

impl Heartbeat {
    fn delay(&self) -> Duration {
        if self.confirm { CONFIRM } else { NORMAL }
    }

    /// `answer` has the number of messages that wait at Telegram. An error that is no outage ends the check.
    fn check(
        &mut self,
        generation: u64,
        answer: Result<Option<u64>, Error>,
        received: u64,
        dispatched: u64,
        age: Duration,
    ) -> Result<(), Failure> {
        let queued = match answer {
            Ok(queued) => queued,
            Err(error) if error.is_network() => {
                return Err(Failure::Probe("heartbeat probe", error));
            }
            Err(_) => {
                self.confirm = false;
                return Ok(());
            }
        };
        let full = !self.confirm;
        self.confirm = false;
        if let Some(count) = queued.filter(|&n| n > 0) {
            warn!(target:LOG,"[Telegram] Telegram polling heartbeat: {count} update(s) queued but not consumed (stuck probe {}/2)",if self.pending{2}else{1});
        }
        match queued {
            None => (), // A failed probe is inconclusive. Keep the previous signal.
            Some(0) => self.pending = false,
            Some(_) if self.pending => {
                return Err(Failure::Wedged);
            }
            Some(_) => {
                self.pending = true;
                self.confirm = true;
            }
        }
        if age > STALE {
            return Err(Failure::Stall(
                "polling stall watchdog",
                format!(
                    "getUpdates made no progress for {:.0}s (generation {generation}; polling stall watchdog)",
                    age.as_secs_f64()
                ),
            ));
        }
        if full {
            if received <= dispatched || dispatched != self.last_seen {
                self.last_seen = dispatched;
                self.stalled = 0;
            } else {
                self.stalled += 1;
                if self.stalled == 4 {
                    return Err(Failure::Stall(
                        "ingress dispatch stall watchdog",
                        format!(
                            "ingress healthy but deaf: PTB dispatcher made no progress for 4 heartbeats with {} update(s) fetched but not dispatched ({received} received, {dispatched} dispatched, generation {generation})",
                            received - dispatched
                        ),
                    ));
                }
            }
        }
        Ok(())
    }
}

pub(super) struct Progress {
    received: AtomicU64,
    last: Mutex<Instant>,
}

impl Progress {
    pub fn new(received: u64) -> Self {
        Self {
            received: AtomicU64::new(received),
            last: Mutex::new(Instant::now()),
        }
    }

    pub fn record(&self, count: usize, now: Instant) {
        self.received.fetch_add(count as u64, Ordering::Release);
        *self.last.lock().unwrap_or_else(PoisonError::into_inner) = now;
    }

    pub async fn watch(
        &self,
        api: &Api,
        bot: &Mutex<Bot>,
        dispatched: &AtomicU64,
        generation: u64,
    ) -> Failure {
        let mut heart = Heartbeat::default();
        loop {
            sleep(heart.delay()).await;
            let queued = probe(api, bot).await;
            let age = self
                .last
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .elapsed();
            if let Err(failure) = heart.check(
                generation,
                queued,
                self.received.load(Ordering::Acquire),
                dispatched.load(Ordering::Acquire),
                age,
            ) {
                return failure;
            }
        }
    }
}

/// Asks for the bot, and for the number of messages that wait at Telegram. Without an answer in time to the second
/// question, nobody knows that number.
async fn probe(api: &Api, bot: &Mutex<Bot>) -> Result<Option<u64>, Error> {
    let identity = timeout(PROBE, api.identify()).await;
    *bot.lock().unwrap_or_else(PoisonError::into_inner) =
        identity.unwrap_or_else(|_| Err(timed_out()))?;
    let Ok(info) = timeout(PROBE, api.call("getWebhookInfo", &Form::new())).await else {
        return Ok(None);
    };
    Ok(Some(info?["pending_update_count"].as_u64().unwrap_or(0)))
}

/// The deadline of a check has no text of its own, so the log of Hermes has the name of the class.
fn timed_out() -> Error {
    Error::new(Kind::Uncertain, "<TimeoutError>")
}

/// Keep the original poll alive while checking the general path. An
/// intervening success wins and disarms the reconnect verifier.
pub(super) async fn updates(
    api: &Api,
    offset: i64,
    verify: bool,
    pause: &mut f64,
) -> Result<Vec<Value>, Failure> {
    let ask = || api.poll(offset, 10);
    let mut poll = Box::pin(fetch(ask, Phase::Steady, pause));
    if verify {
        if let Ok(result) = timeout(INITIAL, &mut poll).await {
            return result.map_err(Failure::Poll);
        }
        let check = tokio::select! {
            answer = &mut poll => return answer.map_err(Failure::Poll),
            check = timeout(Duration::from_secs(10), api.identify()) => check,
        };
        match check.unwrap_or_else(|_| Err(timed_out())) {
            Ok(_) => {
                return Err(Failure::Stall(
                    "polling progress verifier: general path healthy but getUpdates stalled",
                    "getUpdates made no progress before verifier deadline".to_owned(),
                ));
            }
            Err(error) if error.is_network() => {
                warn!(target: LOG, "[Telegram] Polling progress verifier connectivity probe failed: {error}");
                return Err(Failure::Probe(
                    "polling progress verifier connectivity failure",
                    error,
                ));
            }
            Err(error) => {
                warn!(target: LOG, "[Telegram] Polling progress verifier hit a non-connectivity error (not retrying): {error}");
            }
        }
    }
    poll.await.map_err(Failure::Poll)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{super::Recovery, Duration, Error, Heartbeat, Kind};
    use crate::{ConnectError, telegram::tests::cases, testing::Log};

    /// The answers of Hermes hold the pauses between the checks, what follows a failure, whether the state of the
    /// gateway tells of it, and the log. A short pause never counts against the dispatcher.
    #[test]
    fn pending_updates_need_confirmation_and_short_probes_never_age_the_dispatcher() {
        type Probe = (Value, u64, u64, u64);
        for (rounds, expected) in cases::<Vec<Probe>, Value>("heartbeat") {
            Log::start();
            let mut beat = Heartbeat::default();
            let mut delays = Vec::new();
            let mut end = [Value::Null, Value::Null];
            let mut is_published = false;
            for (pending, received, dispatched, age) in rounds {
                delays.push(beat.delay().as_secs());
                let age = Duration::from_secs(age);
                let pending = match pending.as_str() {
                    None => Ok(pending.as_u64()),
                    Some("network") => Err(Error::new(Kind::Server, "Bad Gateway")),
                    Some("refused") => Err(Error::new(Kind::Forbidden, "no")),
                    Some(other) => panic!("{other}"),
                };
                if let Err(failure) = beat.check(1, pending, received, dispatched, age) {
                    is_published = failure.is_published();
                    end = match Recovery::begin(failure) {
                        Ok(outage) => [json!("retry"), json!(outage.error.text)],
                        Err(ConnectError::Fatal {
                            code,
                            text,
                            is_retryable: true,
                        }) => [json!(code), json!(text)],
                        Err(other) => panic!("{other}"),
                    };
                    break;
                }
            }
            let actual = json!({
                "pauses": delays, "end": end, "is_published": is_published, "log": Log::lines(),
            });
            assert_eq!(actual, expected);
        }
    }

    #[test]
    fn hermes_wedged_queue_logs_both_probes_before_restart() {
        Log::start();
        let mut beat = Heartbeat::default();
        beat.check(1, Ok(Some(3)), 0, 0, Duration::ZERO).unwrap();
        let failure = beat
            .check(1, Ok(Some(4)), 0, 0, Duration::ZERO)
            .unwrap_err();
        assert!(
            !failure.is_published(),
            "`_escalate_stuck_consumer` in `telegram_polling_probe.py` does not call `_mark_degraded`"
        );
        Recovery::begin(failure).unwrap();
        let lines = Log::lines();
        assert!(lines[0].ends_with("3 update(s) queued but not consumed (stuck probe 1/2)"));
        assert!(lines[1].ends_with("4 update(s) queued but not consumed (stuck probe 2/2)"));
        assert!(lines[2].ends_with(
            "getUpdates consumer appears wedged (queue not draining); triggering polling restart"
        ));
    }
}
