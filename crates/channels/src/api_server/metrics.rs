//! The UTC day rolls over independently of the last completed request time.

use std::{collections::VecDeque, time::Duration};

use chrono::{DateTime, NaiveDate, SecondsFormat, TimeZone, Utc};
use serde_json::{Value, json};

use super::{ApiServerSettings, ApiWork};

const SAMPLE_LIMIT: usize = 512;

pub(super) fn timestamp<T: TimeZone>(now: &DateTime<T>) -> String {
    let precision = if now.timestamp_subsec_micros() == 0 {
        SecondsFormat::Secs
    } else {
        SecondsFormat::Micros
    };
    now.to_rfc3339_opts(precision, false)
}

#[derive(Default)]
pub(super) struct Metrics {
    day: Option<NaiveDate>,
    requests: u64,
    tokens: u64,
    latency_ms: VecDeque<f64>,
    last: Option<DateTime<Utc>>,
}

impl Metrics {
    fn reset_day(&mut self, now: DateTime<Utc>) {
        let day = now.date_naive();
        if self.day != Some(day) {
            self.day = Some(day);
            self.requests = 0;
            self.tokens = 0;
            self.latency_ms.clear();
        }
    }

    pub(super) fn record(&mut self, now: DateTime<Utc>, tokens: u64, latency: Duration) {
        self.reset_day(now);
        self.requests += 1;
        self.tokens = self.tokens.saturating_add(tokens);
        self.last = Some(now);
        if self.latency_ms.len() == SAMPLE_LIMIT {
            self.latency_ms.pop_front();
        }
        self.latency_ms.push_back(latency.as_secs_f64() * 1000.0);
    }

    fn p95(&self) -> Option<f64> {
        let mut samples: Vec<_> = self.latency_ms.iter().copied().collect();
        let rank = (samples.len() * 95).div_ceil(100).checked_sub(1)?;
        let (_, value, _) = samples.select_nth_unstable_by(rank, f64::total_cmp);
        format!("{value:.2}").parse().ok()
    }

    pub(super) fn status(
        &mut self,
        settings: &ApiServerSettings,
        work: ApiWork,
        now: DateTime<Utc>,
    ) -> Value {
        self.reset_day(now);
        json!({
            "host":settings.host, "port":settings.port,
            "active_runs":work.structured_runs + work.inflight_runs, "stored_runs":work.stored_runs,
            "last_request_at":self.last.as_ref().map(timestamp),
            "last_heartbeat":timestamp(&now),
            "metrics_today":{
                "day":now.date_naive().to_string(), "requests":self.requests, "messages":self.requests,
                "tokens":self.tokens, "latency_p95_ms":self.p95(),
            }
        })
    }
}
