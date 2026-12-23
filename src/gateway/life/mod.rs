//! The life of the gateway: how it starts and ends, and what other programs can read about it.

mod ledger;
mod lock;
mod memory;
mod pause;
mod process;

use chrono::{DateTime, Utc};

use super::rules::Rule;

pub(super) const RULES: &[&[Rule]] = &[ledger::RULES, memory::RULES, pause::RULES, process::RULES];

/// `datetime.now(UTC).isoformat()`.
fn now() -> String {
    iso(Utc::now())
}

fn iso(time: DateTime<Utc>) -> String {
    let format = if time.timestamp_subsec_micros() == 0 {
        "%Y-%m-%dT%H:%M:%S+00:00"
    } else {
        "%Y-%m-%dT%H:%M:%S%.6f+00:00"
    };
    time.format(format).to_string()
}

/// `time.time()`.
fn seconds() -> f64 {
    seconds_of(Utc::now())
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a time of today in microseconds fits into 53 bits"
)]
fn seconds_of(time: DateTime<Utc>) -> f64 {
    time.timestamp_micros() as f64 / 1e6
}
