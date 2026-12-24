//! The reports of the gateway to the program that hosts it. The host gives an address in `GATEWAY_STATUS_REPORT_URL`.
//! Then the gateway tells it each two minutes how it is, and also before its computer sleeps and before it stops.
//! Without the address, nothing here works. It is `gateway/status_report/` of Hermes.

mod confirm;
mod goodbye;
mod payload;
mod reporter;
mod target;
mod transport;

use serde::de::DeserializeOwned;

use crate::{
    commands::step::Step,
    rules::{Rule, live::Live},
};

pub(super) const RULES: [&[Rule]; 6] = [
    confirm::RULES,
    goodbye::RULES,
    payload::RULES,
    reporter::RULES,
    target::RULES,
    transport::RULES,
];

/// A name of the module of the reporter.
fn own<'a>(near: &Live<'a>, name: &str) -> Live<'a> {
    near.other(&format!("gateway.status_report.reporter:{name}"))
}

/// The time of the clock on the wall. It goes on while the computer sleeps, and the clock of the event loop does not.
async fn now(near: &Live<'_>) -> Step<f64> {
    own(near, "time.time").call("", ()).await
}

/// A number of the module, such as `_RESUMED_GAP_S`.
async fn constant<T: DeserializeOwned + 'static>(near: &Live<'_>, name: &str) -> Step<T> {
    own(near, name).field("").await
}

/// `outcome.status or "no reply"`.
async fn answer_of(outcome: &Live<'_>) -> Step<String> {
    let status: Option<i64> = outcome.field("status").await?;
    let status = status.filter(|status| *status != 0);
    Ok(status.map_or_else(|| "no reply".to_owned(), |status| status.to_string()))
}
