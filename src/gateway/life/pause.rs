//! A pause of the gateway for an update. It is part of `gateway/run_bootstrap.py` of Hermes.

use std::fs;

use serde_json::Value;

use super::process;
use crate::gateway::{
    python::equal,
    rules::{Answer, Call, HermesError, Rule, values::HermesPath},
};

/// The file that the update writes at its start and deletes when it takes the update back.
const MARKER: &str = "hermes_cli.update_lock:update_marker_path()";

pub(super) const RULES: &[Rule] = &[Rule::plain(
    "gateway.run_bootstrap:_current_store_pause",
    &[MARKER],
    |call| is_wanted(call).map(Answer::result),
)
.alone()];

/// Whether the wish for a pause is for this process, and the update still wants it.
fn is_wanted(call: &Call) -> Option<Result<bool, HermesError>> {
    let (params, pid): (Value, i64) = (call.get("params")?, call.get("$PID")?);
    let Some(birth) = process::birth(pid) else {
        return Some(Ok(false));
    };
    let value = |name| params.get(name).unwrap_or(&Value::Null);
    if !equal(value("pid"), &pid.into()) || !equal(value("started"), &birth.into()) {
        return Some(Ok(false));
    }
    let Some(wish) = params.get("store_pause") else {
        return Some(Err(HermesError::new("KeyError", "store_pause")));
    };
    let HermesPath { path } = call.need(MARKER)?;
    let marker = fs::read(path).map(|bytes| bytes.into_iter().map(char::from).collect::<String>());
    Some(Ok(marker.is_ok_and(|marker| *wish == marker)))
}
