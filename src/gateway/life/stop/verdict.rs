//! The exit code of the gateway. The service manager reads it and decides if it starts the gateway again.

use serde_json::Value;

use crate::gateway::{
    python::is_true,
    rules::{Answer, Call, HermesError, Rule, macros::plain, values::to_text},
};

const HAS_FAILED: &str = ".runner.should_exit_with_failure";
const REASON: &str = ".runner.exit_reason";
const CODE: &str = ".runner.exit_code";
const IS_RESTART: &str = ".runner._restart_requested";
const BY_SERVICE: &str = ".runner._restart_via_service";
/// The code that asks systemd and launchd for a new gateway.
const RESTART_CODE: &str = ":GATEWAY_SERVICE_RESTART_EXIT_CODE";

pub(in crate::gateway::life) const RULES: &[Rule] = &[
    plain!(
        "gateway.run_shutdown:_exit_with_failure_verdict",
        &[HAS_FAILED, REASON],
        |call| has_failed(call)?
    ),
    Rule::plain(
        "gateway.run_shutdown:_resolve_gateway_exit_verdict",
        &[HAS_FAILED, REASON, CODE, IS_RESTART, BY_SERVICE, RESTART_CODE],
        |call| {
            if has_failed(call)? {
                return Some(false.into());
            }
            let code: Value = call.need(CODE)?;
            if !code.is_null() {
                return Some(Answer::raises(leaves(code)));
            }
            let by_signal: Value = call.get("signal_initiated_shutdown")?;
            if is_true(&by_signal) && !is_true(&call.need::<Value>(IS_RESTART)?) {
                tracing::info!(
                    "Exiting with code 1 (signal-initiated shutdown without restart request) so the service manager \
                     can revive the gateway."
                );
                return Some(false.into());
            }
            if is_true(&call.need::<Value>(BY_SERVICE)?) {
                let code: i64 = call.need(RESTART_CODE)?;
                tracing::info!(
                    "Exiting with code {code} (service-restart requested) so the service manager relaunches the \
                     gateway."
                );
                return Some(Answer::raises(leaves(code.into())));
            }
            Some(true.into())
        },
    )
    .alone(),
];

/// Whether the gateway asked for an exit with a failure. The log gets the reason.
fn has_failed(call: &Call) -> Option<bool> {
    if !is_true(&call.need::<Value>(HAS_FAILED)?) {
        return Some(false);
    }
    let reason: Value = call.need(REASON)?;
    if is_true(&reason) {
        tracing::error!("Gateway exiting with failure: {}", to_text(&reason)?);
    }
    Some(true)
}

/// The error that ends the program with this number.
pub(in crate::gateway::life) fn leaves(code: Value) -> HermesError {
    HermesError::new("builtins:SystemExit", code.clone()).with("code", code)
}
