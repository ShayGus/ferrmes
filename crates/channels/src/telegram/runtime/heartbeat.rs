//! Polling health is independent of the ordinary request pool. A working
//! getMe cannot clear a stalled getUpdates or a jammed dispatcher.
//! Hermes Agent v1.0.8 diagnostic strings, copyright 2025 Nous Research,
//! MIT (test-kit/HERMES-LICENSE).

use std::sync::{Mutex, PoisonError, atomic::AtomicU64};

use super::{
    Api, Bot, ConnectError, Duration, Error, Form, INITIAL, Instant, Kind, Ordering, STALE, Value,
    fatal, sleep, timeout,
};

const NORMAL: Duration = Duration::from_secs(90);
const CONFIRM: Duration = Duration::from_secs(30);
const PROBE: Duration = Duration::from_secs(15);

#[derive(Debug)]
pub(super) enum Failure {
    /// A request for messages failed (`_polling_error_callback`).
    Poll(Error),
    /// A check of the connection failed (`_schedule_polling_recovery`).
    Probe(Error),
    Stall(String),
}

impl Failure {
    pub fn reason(&self) -> &str {
        match self {
            Self::Poll(e) | Self::Probe(e) => &e.text,
            Self::Stall(reason) => reason,
        }
    }

    /// Whether the state of the gateway says it. As in Hermes, it stays "connected" when only a request for messages
    /// failed.
    pub fn is_published(&self) -> bool {
        !matches!(self, Self::Poll(_))
    }

    pub fn recovery(self) -> Result<Error, ConnectError> {
        match self {
            Self::Poll(error) | Self::Probe(error) => Ok(error),
            Self::Stall(reason) => Err(fatal(
                "telegram_network_error",
                &format!(
                    "Telegram polling stall confirmed ({reason}); rebuilding the adapter instead of reusing a wedged Updater/dispatcher in place."
                ),
                true,
            )),
        }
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

    fn check(
        &mut self,
        generation: u64,
        queued: Option<u64>,
        received: u64,
        dispatched: u64,
        age: Duration,
    ) -> Result<(), Failure> {
        let full = !self.confirm;
        self.confirm = false;
        if let Some(count) = queued.filter(|&n| n > 0) {
            tracing::warn!(target:super::LOG,"[Telegram] Telegram polling heartbeat: {count} update(s) queued but not consumed (stuck probe {}/2)",if self.pending{2}else{1});
        }
        match queued {
            None => (), // A failed probe is inconclusive. Keep the previous signal.
            Some(0) => self.pending = false,
            Some(_) if self.pending => {
                tracing::warn!(target:super::LOG,"[Telegram] getUpdates consumer appears wedged (queue not draining); triggering polling restart");
                return Err(Failure::Probe(Error::new(
                    Kind::Uncertain,
                    "getUpdates consumer wedged: pending updates not draining",
                )));
            }
            Some(_) => {
                self.pending = true;
                self.confirm = true;
            }
        }
        if age > STALE {
            return Err(Failure::Stall(format!(
                "getUpdates made no progress for {:.0}s (generation {generation}; polling stall watchdog)",
                age.as_secs_f64()
            )));
        }
        if full {
            if received <= dispatched || dispatched != self.last_seen {
                self.last_seen = dispatched;
                self.stalled = 0;
            } else {
                self.stalled += 1;
                if self.stalled == 4 {
                    return Err(Failure::Stall(format!(
                        "ingress healthy but deaf: PTB dispatcher made no progress for 4 heartbeats with {} update(s) fetched but not dispatched ({received} received, {dispatched} dispatched, generation {generation})",
                        received - dispatched
                    )));
                }
            }
        }
        Ok(())
    }
}

fn network(error: &Error) -> bool {
    matches!(error.kind, Kind::Uncertain | Kind::Unsent | Kind::Server)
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
            match timeout(PROBE, api.identify()).await {
                Ok(Ok(identity)) => *bot.lock().unwrap_or_else(PoisonError::into_inner) = identity,
                Ok(Err(error)) if !network(&error) => {
                    heart.confirm = false;
                    continue;
                }
                Ok(Err(error)) => return Failure::Probe(error),
                Err(_) => return timed_out(),
            }
            let queued = match timeout(PROBE, api.call("getWebhookInfo", &Form::new())).await {
                Ok(Ok(info)) => Some(info["pending_update_count"].as_u64().unwrap_or(0)),
                _ => None,
            };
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

fn timed_out() -> Failure {
    Failure::Probe(Error::new(Kind::Uncertain, "Timed out"))
}

/// Keep the original poll alive while checking the general path. An
/// intervening success wins and disarms the reconnect verifier.
pub(super) async fn updates(api: &Api, offset: i64, verify: bool) -> Result<Vec<Value>, Failure> {
    let mut poll = Box::pin(api.poll(offset, 10));
    if verify {
        if let Ok(result) = timeout(INITIAL, &mut poll).await {
            return result.map_err(Failure::Poll);
        }
        tokio::select! {
            answer=&mut poll=>return answer.map_err(Failure::Poll),
            check=timeout(Duration::from_secs(10),api.identify())=>match check{
                Err(_)=>return Err(timed_out()),
                Ok(Err(error)) if network(&error)=>return Err(Failure::Probe(error)),
                Ok(Err(_))=>(),
                Ok(Ok(_))=>return Err(Failure::Stall("getUpdates made no progress before verifier deadline".to_owned())),
            }
        }
    }
    poll.await.map_err(Failure::Poll)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::super::Recovery;
    use super::{ConnectError, Duration, Error, Heartbeat, Instant, Kind};
    use crate::telegram::tests::cases;

    fn outcome(delays: &[u64], failure: Option<ConnectError>) -> Value {
        if let Some(ConnectError::Fatal {
            code,
            text,
            is_retryable,
        }) = failure
        {
            assert!(is_retryable);
            json!([delays, code, text])
        } else {
            assert!(failure.is_none());
            json!([delays, null, null])
        }
    }

    #[test]
    fn pending_updates_need_confirmation_and_short_probes_never_age_the_dispatcher() {
        type Probe = (Option<u64>, u64, u64, u64);
        for (rounds, expected) in cases::<Vec<Probe>, Value>("heartbeat") {
            let mut beat = Heartbeat::default();
            let mut delays = Vec::new();
            let mut actual = Value::Null;
            for (pending, received, dispatched, age) in rounds {
                delays.push(beat.delay().as_secs());
                match beat.check(1, pending, received, dispatched, Duration::from_secs(age)) {
                    Ok(()) => actual = outcome(&delays, None),
                    Err(problem) => {
                        actual = match problem.recovery() {
                            Ok(error) => json!([delays, "retry", error.text]),
                            Err(error) => outcome(&delays, Some(error)),
                        };
                        break;
                    }
                }
            }
            assert_eq!(actual, expected);
        }
    }

    #[test]
    fn hermes_wedged_queue_logs_both_probes_before_restart() {
        use crate::testing::Log;
        Log::start();
        let mut beat = Heartbeat::default();
        beat.check(1, Some(3), 0, 0, Duration::ZERO).unwrap();
        let failure = beat.check(1, Some(4), 0, 0, Duration::ZERO).unwrap_err();
        assert!(
            failure.is_published(),
            "`_mark_degraded` in `telegram_reconnect.py`"
        );
        let lines = Log::lines();
        assert!(lines[0].ends_with("3 update(s) queued but not consumed (stuck probe 1/2)"));
        assert!(lines[1].ends_with("4 update(s) queued but not consumed (stuck probe 2/2)"));
        assert!(lines[2].ends_with(
            "getUpdates consumer appears wedged (queue not draining); triggering polling restart"
        ));
    }

    #[test]
    fn conflict_quiet_time_excludes_network_recovery_and_both_budgets_are_bounded() {
        for (steps, expected) in cases::<Vec<Value>, Value>("recovery") {
            let mut now = Instant::now();
            let mut recovery = Recovery::default();
            let mut delays = Vec::new();
            let mut fatal = None;
            for action in steps {
                if let Some(seconds) = action.as_array() {
                    for dt in seconds {
                        now += Duration::from_secs(dt.as_u64().unwrap());
                        recovery.progress(now);
                    }
                    continue;
                }
                let kind = if action == "conflict" {
                    Kind::Conflict
                } else {
                    Kind::Uncertain
                };
                match recovery.delay(&Error::new(kind, "test")) {
                    Ok(delay) => {
                        delays.push(delay.as_secs());
                        now += delay;
                    }
                    Err(error) => {
                        fatal = Some(error);
                        break;
                    }
                }
            }
            assert_eq!(outcome(&delays, fatal), expected);
        }
    }
}
