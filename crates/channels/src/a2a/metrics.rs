//! As in the plugin, all served agents share a process-wide metrics snapshot.
use super::protocol::{State, Wire};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, OnceLock},
};

#[derive(Default)]
pub(super) struct Metrics {
    started: f64,
    pub inbound_total: u64,
    outbound_total: u64,
    pub streams_started: u64,
    pub push_sent: u64,
    pub push_failed: u64,
    tasks_completed: u64,
    pub tasks_failed: u64,
    pub anti_loop_triggers: u64,
    pub rate_limit_triggers: u64,
    latencies: VecDeque<f64>,
}

impl Metrics {
    pub(super) fn shared(wire: &Wire) -> Arc<Mutex<Self>> {
        static PROCESS: OnceLock<Arc<Mutex<Metrics>>> = OnceLock::new();
        let new = || {
            Arc::new(Mutex::new(Self {
                started: wire.time(),
                ..Self::default()
            }))
        };
        #[cfg(test)]
        if matches!(wire, Wire::Recorded(_)) {
            return new();
        }
        Arc::clone(PROCESS.get_or_init(new))
    }
    pub(super) fn finish(&mut self, state: State, latency: Option<f64>) {
        if matches!(state, State::Completed | State::InputRequired) {
            self.outbound_total += 1;
            self.tasks_completed += 1;
            if let Some(seconds) = latency {
                if self.latencies.len() == 100 {
                    self.latencies.pop_front();
                }
                self.latencies.push_back(seconds);
            }
        } else {
            self.tasks_failed += 1;
        }
    }
    pub(super) fn snapshot(&self, now: f64) -> Value {
        let round = |n: f64| (n * 10.0).round_ties_even() / 10.0;
        let n = u32::try_from(self.latencies.len()).unwrap_or(100).max(1);
        let average = if self.latencies.is_empty() {
            0.0
        } else {
            self.latencies.iter().sum::<f64>() / f64::from(n)
        };
        json!({"uptime_seconds":round(now-self.started),"inbound_total":self.inbound_total,
        "outbound_total":self.outbound_total,"streams_started":self.streams_started,
        "push_sent":self.push_sent,"push_failed":self.push_failed,"tasks_completed":self.tasks_completed,
        "tasks_failed":self.tasks_failed,"anti_loop_triggers":self.anti_loop_triggers,
        "rate_limit_triggers":self.rate_limit_triggers,"avg_latency_ms":round(average*1000.0)})
    }
}
