//! Pairwise receive health survives reconnects. An ordinary group message,
//! an outbound echo and a newsletter do not prove the session recovered.
use std::collections::VecDeque;

use serde_json::{Value, json};
use tracing::{error, info};

use super::LOG;
use crate::{Gateway, Platform};

const THRESHOLD: usize = 5;
const HINT: &str = "Re-pair from the dashboard or run `ferrmes whatsapp`.";
const HINT_LOG: &str = "Re-pair from the dashboard or run `hermes whatsapp`.";

#[derive(Default)]
pub(super) struct Health {
    recent: VecDeque<(String, String)>,
    failures: usize,
    last_error: Option<String>,
    last_failure: Option<i64>,
    last_success: Option<i64>,
    detail: Option<String>,
}

impl Health {
    pub(super) fn healthy(&self) -> bool {
        self.failures < THRESHOLD
    }

    pub(super) fn snapshot(&self) -> Value {
        json!({
            "state": if self.healthy() {"ok"} else {"failing"},
            "failedMessages":self.failures,"threshold":THRESHOLD,
            "lastError":self.last_error,"lastFailureAt":self.last_failure,"lastSuccessAt":self.last_success
        })
    }

    pub(super) fn event(&self) -> Value {
        let mut update = self.snapshot();
        update["event"] = json!("session_health");
        update["hint"] = json!(if self.healthy() { "" } else { HINT });
        update
    }

    pub(super) fn failed(&mut self, chat: &str, id: &str, reason: &str, now: i64) {
        let lower = reason.to_ascii_lowercase();
        if ![
            "bad mac",
            "no session record",
            "no matching sessions",
            "no open session",
        ]
        .iter()
        .any(|needle| lower.contains(needle))
        {
            return;
        }
        self.last_error = Some(reason.to_owned());
        self.last_failure = Some(now);
        if self.recent.iter().any(|(c, m)| c == chat && m == id) {
            return;
        }
        if self.recent.len() == THRESHOLD {
            self.recent.pop_front();
        }
        self.recent.push_back((chat.to_owned(), id.to_owned()));
        self.failures += 1;
    }

    pub(super) fn decrypted(&mut self, now: i64) {
        self.last_success = Some(now);
        self.recent.clear();
        self.failures = 0;
    }

    pub(super) fn update(&mut self, value: &Value) -> Option<Change> {
        self.failures = match value["state"].as_str() {
            Some("ok") => 0,
            Some("failing") => usize::try_from(value["failedMessages"].as_u64()?).ok()?,
            _ => return None,
        };
        self.last_error = value["lastError"].as_str().map(str::to_owned);
        self.change()
    }

    pub(super) fn change(&mut self) -> Option<Change> {
        if self.healthy() {
            if self.detail.take().is_some() {
                info!(target: LOG,"[Whatsapp] WhatsApp bridge decrypts incoming messages again.");
                return Some(Change::Recovered);
            }
            return None;
        }
        let last_err = self.last_error.as_deref().unwrap_or("unknown");
        let message = format!(
            "WhatsApp is connected but cannot decrypt incoming messages ({} failed, last: {last_err}); the paired session is out of sync. {HINT}",
            self.failures,
        );
        if self.detail.as_ref() == Some(&message) {
            return None;
        }
        if self.detail.is_none() {
            let log_message = format!(
                "WhatsApp is connected but cannot decrypt incoming messages ({} failed, last: {last_err}); the paired session is out of sync. {HINT_LOG}",
                self.failures,
            );
            error!(target: LOG,"[Whatsapp] {log_message}");
        }
        self.detail = Some(message.clone());
        Some(Change::Failing(message))
    }
}

/// Deliver gateway notifications only after releasing the HTTP state lock.
pub(super) enum Change {
    Failing(String),
    Recovered,
}

impl Change {
    pub(super) fn notify(&self, gateway: &dyn Gateway) {
        let reason = match self {
            Self::Recovered => None,
            Self::Failing(message) => Some(("whatsapp_session_desync", message.as_str())),
        };
        gateway.set_degraded(Platform::WhatsApp, reason);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Log;

    #[test]
    fn failing_health_logs_hermes_hint_and_returns_ferrmes_hint() {
        Log::start();
        let mut health = Health::default();
        for i in 0..THRESHOLD {
            health.failed(
                "chat-1",
                &format!("m{i}"),
                "Bad MAC",
                100 + i64::try_from(i).unwrap(),
            );
        }
        let Some(Change::Failing(shown)) = health.change() else {
            panic!("expected Change::Failing");
        };
        assert!(shown.contains("`ferrmes whatsapp`"), "{shown}");
        assert!(!shown.contains("`hermes whatsapp`"), "{shown}");
        let lines = Log::lines().join("\n");
        assert!(lines.contains("`hermes whatsapp`"), "{lines}");
        assert!(!lines.contains("`ferrmes whatsapp`"), "{lines}");
    }
}
