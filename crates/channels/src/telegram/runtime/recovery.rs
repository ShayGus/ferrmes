//! What a connection does after a failure, and what the log says about it.
//! Hermes Agent v1.0.8 diagnostic strings, copyright 2025 Nous Research, MIT
//! (test-kit/HERMES-LICENSE).

use tracing::{error, info, warn};

use super::{
    ConnectError, Duration, Error, Instant, Kind, LOG, Value, fatal, heartbeat::Failure, sleep,
};

const QUIET: Duration = Duration::from_secs(120);
const MOST_CONFLICTS: u32 = 5;
const MOST_LOSSES: u32 = 10;

const NETWORK: &str = "Telegram polling could not reconnect after 10 network error retries. Escalating to gateway recovery.";

/// The log keeps the words of Hermes, and a person reads the name of this program.
fn conflict(program: &str) -> String {
    format!(
        "Telegram polling could not recover after 5 retries (200s total wait). The previous gateway session is still held open on Telegram's servers, or another process is using the same bot token. Retrying in the background; it reconnects automatically once the competing getUpdates session expires. If it never recovers, check for another {program} or OpenClaw instance using this token."
    )
}

/// A failure that polling can come back from.
pub(super) struct Outage {
    pub is_conflict: bool,
    pub error: Error,
}

#[derive(Default)]
pub(super) struct Recovery {
    conflicts: u32,
    network: u32,
    /// The last outage of the network. An answer of Telegram before the restart resets only the count.
    attempt: u32,
    last_progress: Option<Instant>,
    quiet: Duration,
    generation: u64,
    is_confirmed: bool,
}

impl Recovery {
    /// Polling starts again. An answer of an earlier start says nothing about this one.
    pub fn begin_generation(&mut self) {
        self.generation += 1;
        self.is_confirmed = false;
        self.last_progress = None;
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Hermes counts a stop for a restart too (`stop_inbound`).
    pub fn pause(&mut self) {
        self.generation += 1;
    }

    /// The first start of a connection failed. An error that is no outage fails the connection.
    pub fn bootstrap(error: Error) -> Result<Outage, Error> {
        let outage = if error.kind == Kind::Conflict {
            warn!(target: LOG, "[Telegram] Telegram polling bootstrap conflict; gateway stays alive while conflict retry runs: {error}");
            Outage {
                is_conflict: true,
                error,
            }
        } else if error.is_network() {
            degraded("polling bootstrap", &error);
            Outage {
                is_conflict: false,
                error,
            }
        } else {
            return Err(error);
        };
        warn!(target: LOG, "[Telegram] Connected in degraded Telegram mode: gateway is alive, polling will be retried in the background");
        Ok(outage)
    }

    /// Decides whether polling can come back in this connection.
    pub fn begin(failure: Failure) -> Result<Outage, ConnectError> {
        let is_conflict = failure.is_conflict();
        let error = match failure {
            Failure::Poll(error) => {
                if !is_conflict {
                    warn!(target: LOG, "[Telegram] Telegram network error, scheduling reconnect: {error}");
                }
                error
            }
            Failure::Probe(check, error) => {
                degraded(check, &error);
                error
            }
            Failure::Wedged => {
                warn!(target: LOG, "[Telegram] getUpdates consumer appears wedged (queue not draining); triggering polling restart");
                let text = "getUpdates consumer wedged: pending updates not draining";
                Error::new(Kind::Uncertain, text)
            }
            Failure::Stall(check, reason) => {
                warn!(target: LOG, "[Telegram] Telegram polling stall confirmed ({check}); handing off to the supervisor for an adapter rebuild. Error: {reason}");
                let text = format!(
                    "Telegram polling stall confirmed ({reason}); rebuilding the adapter instead of reusing a wedged Updater/dispatcher in place."
                );
                error!(target: LOG, "[Telegram] {text} (rebuilding adapter via supervisor)");
                return Err(fatal("telegram_network_error", &text, true));
            }
        };
        Ok(Outage { is_conflict, error })
    }

    /// Counts the outage and gives the time before the restart.
    pub fn delay(&mut self, outage: &Outage) -> Result<Duration, ConnectError> {
        let error = &outage.error;
        if outage.is_conflict {
            self.last_progress = None;
            self.quiet = Duration::ZERO;
            self.conflicts += 1;
            if self.conflicts > MOST_CONFLICTS {
                return Err(conflicts_end(error));
            }
            let pause = 10 + 10 * u64::from(self.conflicts);
            warn!(target: LOG, "[Telegram] Telegram polling conflict ({}/{MOST_CONFLICTS}) — previous session still held open on Telegram's servers. Waiting {pause}s for it to expire. Error: {error}", self.conflicts);
            return Ok(Duration::from_secs(pause));
        }
        self.network += 1;
        if self.network > MOST_LOSSES {
            error!(target: LOG, "[Telegram] {NETWORK} Last error: {error}");
            return Err(fatal("telegram_network_error", NETWORK, true));
        }
        self.attempt = self.network;
        let pause = (5 << (self.network - 1)).min(60);
        warn!(target: LOG, "[Telegram] Telegram network error (attempt {}/{MOST_LOSSES}), reconnecting in {pause}s. Error: {error}", self.network);
        Ok(Duration::from_secs(pause))
    }

    pub fn restarted(&self, outage: &Outage) {
        if outage.is_conflict {
            info!(target: LOG, "[Telegram] Telegram polling restarted after conflict retry {}/{MOST_CONFLICTS}; health pending getUpdates progress", self.conflicts);
        } else {
            info!(target: LOG, "[Telegram] Telegram polling restarted after network error (attempt {}); health pending getUpdates progress", self.attempt);
        }
    }

    /// The restart failed. The next one follows the ladder of the outage, whatever the new error is.
    pub fn restart_failed(&self, outage: &Outage, error: Error) -> Result<Outage, ConnectError> {
        if outage.is_conflict {
            warn!(target: LOG, "[Telegram] Telegram polling retry {}/{MOST_CONFLICTS} failed: {error}. Scheduling next attempt.", self.conflicts);
            if self.conflicts == MOST_CONFLICTS {
                return Err(conflicts_end(&outage.error));
            }
        } else {
            warn!(target: LOG, "[Telegram] Telegram polling reconnect failed: {error}");
        }
        Ok(Outage {
            is_conflict: outage.is_conflict,
            error,
        })
    }

    /// Telegram answered a request for messages.
    pub fn progress(&mut self, now: Instant) {
        if !self.is_confirmed {
            self.is_confirmed = true;
            let state = if self.network > 0 {
                "recovered"
            } else {
                "confirmed healthy"
            };
            info!(target: LOG, "[Telegram] Telegram polling {state}: getUpdates progressing (generation {})", self.generation);
        }
        self.network = 0;
        if self.conflicts > 0
            && let Some(previous) = self.last_progress.replace(now)
        {
            self.quiet += now.saturating_duration_since(previous);
            if self.quiet >= QUIET {
                self.conflicts = 0;
                self.last_progress = None;
                self.quiet = Duration::ZERO;
            }
        }
    }
}

fn degraded(check: &str, error: &Error) {
    warn!(target: LOG, "[Telegram] Telegram polling degraded ({check}); gateway stays alive and will retry. Error: {error}");
}

fn conflicts_end(error: &Error) -> ConnectError {
    error!(target: LOG, "[Telegram] {} Original error: {error}", conflict("Hermes"));
    fatal("telegram_polling_conflict", &conflict("ferrmes"), true)
}

/// Asks for messages until they come or until the connection must act on a failure. In Hermes the library
/// python-telegram-bot (`network_retry_loop`) deals with the rest: it says nothing about a timeout or a flood, and it
/// stops for good after a refused token, which only the checks of the connection find out.
///
/// `pause` has the seconds before the next request. It outlives a failure, because Hermes lets the library go on.
pub(super) async fn fetch<F>(
    mut ask: impl FnMut() -> F,
    phase: Phase,
    pause: &mut f64,
) -> Result<Vec<Value>, Error>
where
    F: Future<Output = Result<Vec<Value>, Error>>,
{
    loop {
        if *pause > 0.0 {
            sleep(Duration::from_secs_f64(*pause)).await;
        }
        let error = match ask().await {
            Ok(updates) => {
                *pause = 0.0;
                return Ok(updates);
            }
            Err(error) => error,
        };
        if let Kind::Flood(wait) = error.kind {
            *pause = wait.as_secs_f64() + 0.5;
            continue;
        }
        if error.is_timeout() {
            *pause = 0.0;
            continue;
        }
        if error.kind == Kind::InvalidToken {
            error!(target: "telegram.ext", "Network Retry Loop (Polling Updates): Invalid token. Aborting retry loop.");
            return std::future::pending().await;
        }
        *pause = if *pause == 0.0 {
            1.0
        } else {
            (*pause * 1.5).min(30.0)
        };
        match phase {
            Phase::Outage => (),
            Phase::Start => return Err(error),
            Phase::Steady if error.kind == Kind::Conflict || error.is_network() => {
                return Err(error);
            }
            Phase::Steady => error!(target: LOG, "[Telegram] Telegram polling error: {error}"),
        }
    }
}

/// Who hears of a failed request for messages.
#[derive(Clone, Copy)]
pub(super) enum Phase {
    /// The start of a connection, which every failure ends.
    Start,
    Steady,
    /// A restart of polling is due, so nobody does.
    Outage,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{telegram::tests::cases, testing::Log};

    /// Restarts polling after `outage`. Before that, `failures` restarts fail.
    fn restart(
        recovery: &mut Recovery,
        mut outage: Outage,
        mut failures: usize,
        pauses: &mut Vec<u64>,
        now: &mut Instant,
    ) -> Result<(), ConnectError> {
        loop {
            let pause = recovery.delay(&outage)?;
            pauses.push(pause.as_secs());
            *now += pause;
            recovery.begin_generation();
            if failures == 0 {
                recovery.restarted(&outage);
                return Ok(());
            }
            failures -= 1;
            let error = Error::new(Kind::Server, "Bad Gateway");
            outage = recovery.restart_failed(&outage, error)?;
        }
    }

    /// The answers of Hermes hold the pauses, the end of the connection and the log. Healthy time counts against a
    /// conflict only while Telegram answers.
    #[test]
    fn conflict_quiet_time_excludes_network_recovery_and_both_budgets_are_bounded() {
        for (steps, expected) in cases::<Vec<Value>, Value>("recovery") {
            Log::start();
            let mut now = Instant::now();
            let mut recovery = Recovery::default();
            recovery.begin_generation();
            let mut pauses = Vec::new();
            let mut end = [Value::Null, Value::Null];
            for (index, step) in steps.iter().enumerate() {
                if let Some(seconds) = step.as_array() {
                    for dt in seconds {
                        now += Duration::from_secs(dt.as_u64().unwrap());
                        recovery.progress(now);
                    }
                    continue;
                }
                let error = |kind| Error::new(kind, step.as_str().unwrap());
                let failure = match step.as_str().unwrap() {
                    "restart" => continue,
                    "conflict" => Failure::Poll(error(Kind::Conflict)),
                    "network" => Failure::Poll(error(Kind::Server)),
                    "wedged" => Failure::Wedged,
                    check => Failure::Probe(
                        Box::leak(check.to_owned().into_boxed_str()),
                        Error::new(Kind::Server, "network"),
                    ),
                };
                let failures = steps[index + 1..].iter().take_while(|s| **s == "restart");
                let failures = failures.count();
                let outage = Recovery::begin(failure).unwrap();
                if let Err(ConnectError::Fatal {
                    code,
                    text,
                    is_retryable: true,
                }) = restart(&mut recovery, outage, failures, &mut pauses, &mut now)
                {
                    end = [json!(code), json!(text)];
                }
            }
            let actual = json!({"pauses": pauses, "end": end, "log": Log::lines()});
            assert_eq!(actual, expected, "{steps:?}");
        }
    }

    /// The failures that python-telegram-bot hides from Hermes, with its waits.
    #[tokio::test(start_paused = true)]
    async fn failed_requests_for_messages_are_tried_again_as_in_hermes() {
        for (failures, expected) in cases::<Vec<String>, Value>("polling") {
            Log::start();
            let count = failures.len();
            let mut failures = failures.into_iter();
            let mut pause = 0.0;
            let mut asked = Vec::new();
            let ask = || {
                asked.push(Instant::now());
                let failure = failures.next();
                async move {
                    let Some(failure) = failure else {
                        return std::future::pending().await;
                    };
                    Err(match failure.as_str() {
                        "network" => Error::new(Kind::Server, "Bad Gateway"),
                        "timeout" => Error::new(Kind::Uncertain, "Timed out"),
                        "flood" => Error::new(Kind::Flood(Duration::from_secs(3)), "Flood"),
                        "conflict" => Error::new(Kind::Conflict, "conflict"),
                        "invalid" => Error::local("Invalid server response"),
                        "bad request" => Error::new(Kind::BadRequest, "wrong"),
                        "forbidden" => Error::new(Kind::Forbidden, "no"),
                        "token" => Error::new(Kind::InvalidToken, "no"),
                        other => panic!("{other}"),
                    })
                }
            };
            let end = tokio::time::timeout(
                Duration::from_secs(3600),
                fetch(ask, Phase::Steady, &mut pause),
            )
            .await;
            let recovery = match end {
                Ok(Err(error)) => {
                    let outage = Recovery::begin(Failure::Poll(error)).unwrap();
                    json!([if outage.is_conflict {
                        "_handle_polling_conflict"
                    } else {
                        "_handle_polling_network_error"
                    }])
                }
                Ok(Ok(updates)) => panic!("{updates:?}"),
                Err(_) => json!([]),
            };
            let pauses = asked
                .windows(2)
                .map(|pair| (pair[1] - pair[0]).as_secs_f64());
            let mut pauses: Vec<f64> = pauses.filter(|pause| *pause > 0.0).collect();
            if recovery != json!([]) {
                // Hermes hands the failure over while the library still waits.
                pauses.push(pause);
            }
            let has_ended = recovery == json!([]) && asked.len() == count;
            let waits = expected["pauses"].as_array().unwrap();
            assert_eq!(pauses.len(), waits.len());
            for (pause, wait) in pauses.iter().zip(waits) {
                // The clock of tokio has whole milliseconds.
                assert!(
                    (pause - wait.as_f64().unwrap()).abs() < 0.002,
                    "{pause} {wait}"
                );
            }
            assert_eq!(recovery, expected["recovery"]);
            assert_eq!(has_ended, expected["has_ended"]);
            assert_eq!(json!(Log::lines()), expected["log"]);
        }
    }
}
