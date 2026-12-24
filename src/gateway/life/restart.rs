//! What a restart of the gateway needs to know: how long it can wait, and who starts the gateway again. It is
//! `gateway/restart.py` of Hermes.
//!
//! A service manager such as systemd gives a gateway some seconds for its end, and kills it after that. Each time here
//! must fit into these seconds.

use std::path::Path;

use serde_json::Value;

use super::records::Record;
use crate::gateway::{
    access::settings::{as_float, float},
    python::{is_true, pattern, str_of, strip},
    rules::{Call, Rule, macros::plain},
};

const FATAL: &str = "gateway.restart:GATEWAY_FATAL_CONFIG_EXIT_CODE";
const DRAIN: &str = "gateway.restart:DEFAULT_GATEWAY_RESTART_DRAIN_TIMEOUT";
const AFTER_TURN: &str = "gateway.restart:DEFAULT_GATEWAY_RESTART_AFTER_TURN_TIMEOUT";
const JOBS: &str = "gateway.restart:DEFAULT_GATEWAY_CRON_DRAIN_TIMEOUT";
const GRACE: &str = "gateway.restart:DEFAULT_GATEWAY_SIGNAL_INTERRUPT_GRACE_TIMEOUT";
/// The seconds that the end of the gateway needs after the last answer.
const CLEANUP: f64 = 10.0;
/// The seconds before a kill in which a watchdog writes down why the gateway hangs.
const DUMP: f64 = 2.0;
/// The seconds that systemd gives in addition, and the least that it gives at all.
const HEADROOM: f64 = 30.0;
const LEAST_STOP: f64 = 60.0;

const RUNNER_DRAIN: &str = ".runner._restart_drain_timeout";
const BY_SIGNAL: &str = ".runner._stop_requested_by_signal";
const LAUNCHD_LIMIT: &str = ".runner._launchd_exit_timeout_s";

const LAUNCHD: &str = "$env:XPC_SERVICE_NAME";
const LAUNCHD_LABEL: &str = "$env:HERMES_LAUNCHD_LABEL";
const SYSTEMD: &str = "$env:INVOCATION_ID";
const S6: &str = "$env:HERMES_S6_SUPERVISED_CHILD";
const EXTERNAL: &str = "$env:HERMES_GATEWAY_EXTERNAL_SUPERVISOR";
const CHILD: &str = "$env:HERMES_SUPERVISED_CHILD";
/// What [`Environment`] reads.
const ENVIRONMENT: &[&str] = &[LAUNCHD, LAUNCHD_LABEL, SYSTEMD, S6, EXTERNAL, CHILD];

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.restart:map_fatal_config_exit_for_launchd",
        &[FATAL],
        |call, returncode: i64| {
            if returncode == call.need::<i64>(FATAL)? {
                0
            } else {
                returncode
            }
        }
    ),
    plain!(
        "gateway.restart:parse_launchd_exit_timeout",
        &[],
        |call, print_output: Option<String>| {
            let line = pattern(r"(?m)^\s*exit timeout\s*=\s*([0-9]+)\s*$");
            let found = line.captures(print_output.as_deref().unwrap_or_default());
            found.and_then(|found| found[1].parse::<f64>().ok())
        }
    ),
    plain!("gateway.restart:launchd_job_label", ENVIRONMENT, |call| {
        Environment::of(call)?.launchd_label()
    }),
    plain!(
        "gateway.restart:launchd_service_label",
        ENVIRONMENT,
        |call, platform: String| {
            if platform == "darwin" {
                Environment::of(call)?.launchd_label()
            } else {
                None
            }
        }
    )
    .alone(),
    // Only macOS has launchd. There, Python asks it.
    plain!(
        "gateway.restart:read_launchd_exit_timeout_s",
        &[],
        |call, platform: String, label: Option<String>| {
            if platform == "darwin" || label.is_some_and(|label| !label.is_empty()) {
                return None;
            }
            Value::Null
        }
    ),
    plain!(
        "gateway.restart:resolve_launchd_capped_drain",
        &[],
        |call, drain_timeout: Value, launchd_exit_timeout_s: Value, cleanup_reserve_s: Value| {
            let reserve = seconds(&cleanup_reserve_s)?;
            float(below_launchd(
                seconds(&drain_timeout)?,
                &launchd_exit_timeout_s,
                reserve,
            )?)
        }
    )
    .alone(),
    plain!(
        "gateway.restart:effective_stop_drain_timeout",
        &[RUNNER_DRAIN, BY_SIGNAL, LAUNCHD_LIMIT, DRAIN],
        |call| {
            let drain = match call.maybe::<Value>(RUNNER_DRAIN).ok()? {
                Some(drain) => drain,
                None => call.need(DRAIN)?,
            };
            if is_stopped_by_signal(call)? {
                float(below_launchd(seconds(&drain)?, &limit(call)?, CLEANUP)?)
            } else {
                drain
            }
        }
    )
    .alone(),
    plain!(
        "gateway.restart:effective_stop_watchdog_delay",
        &[BY_SIGNAL, LAUNCHD_LIMIT],
        |call, watchdog_delay: Value| {
            let delay = seconds(&watchdog_delay)?;
            float(if is_stopped_by_signal(call)? {
                below_launchd(delay, &limit(call)?, DUMP)?
            } else {
                delay
            })
        }
    )
    .alone(),
    plain!(
        "gateway.restart:is_global_startup_conflict",
        &[],
        |call, error_code: Option<String>| { is_conflict(error_code.as_deref()) }
    ),
    plain!(
        "gateway.restart:is_foreign_startup_conflict",
        &[ERROR, OWN_ERROR],
        |call| {
            let code: Option<String> = call.maybe(ERROR).ok()?.flatten();
            let own: Option<String> = call.maybe(OWN_ERROR).ok()?.flatten();
            is_conflict(code.as_deref()) && code != own
        }
    )
    .alone(),
    plain!(
        "gateway.restart:is_gateway_supervisor_process",
        ENVIRONMENT,
        |call| { Environment::of(call)?.has_a_manager() }
    )
    .alone(),
    plain!(
        "gateway.restart:is_supervised_gateway_launch",
        ENVIRONMENT,
        |call| {
            let environment = Environment::of(call)?;
            environment.has(CHILD) || environment.has_a_manager()
        }
    )
    .alone(),
    // The path to a restart without a service manager ends with the container.
    plain!("gateway.restart:is_container_restart_context", &[], || {
        ["/.dockerenv", "/run/.containerenv"]
            .iter()
            .any(|file| Path::new(file).exists())
    })
    .alone(),
    plain!(
        "gateway.restart:_seconds",
        &[],
        |call, value: Value, fallback: Value| {
            match as_float(&value) {
                Some(_) => float(seconds(&value)?),
                None if value.get("$ref").is_some() => return None,
                None => fallback,
            }
        }
    ),
    plain!(
        "gateway.restart:_parse_timeout_keeping_zero",
        &[],
        |call, raw: Value, default: Value, finite: bool| parse(&raw, default, finite)?
    ),
    plain!(
        "gateway.restart:parse_restart_drain_timeout",
        &[DRAIN],
        |call, raw: Value| {
            parse(
                if is_true(&raw) { &raw } else { &Value::Null },
                call.need(DRAIN)?,
                false,
            )?
        }
    )
    .alone(),
    plain!(
        "gateway.restart:parse_restart_after_turn_timeout",
        &[AFTER_TURN],
        |call, raw: Value| { parse(&raw, call.need(AFTER_TURN)?, false)? }
    )
    .alone(),
    plain!(
        "gateway.restart:parse_cron_drain_timeout",
        &[JOBS],
        |call, raw: Value| { parse(&raw, call.need(JOBS)?, false)? }
    )
    .alone(),
    plain!(
        "gateway.restart:parse_signal_interrupt_grace_timeout",
        &[GRACE],
        |call, raw: Value| { parse(&raw, call.need(GRACE)?, true)? }
    )
    .alone(),
    plain!(
        "gateway.restart:resolve_cron_drain_budget",
        &[],
        |call,
         drain_timeout: Value,
         cron_drain_timeout: Value,
         watchdog_delay: Value,
         elapsed: Value| {
            let drain = seconds(&drain_timeout)?;
            let jobs = seconds(&cron_drain_timeout)?;
            let reserve: Value = call.get("cleanup_reserve_s")?;
            let reserve = if as_float(&reserve).is_some() {
                seconds(&reserve)?
            } else {
                CLEANUP
            };
            // The watchdog ends the gateway at `watchdog_delay`. A job that runs longer would never be marked as
            // stopped.
            let limit = seconds(&watchdog_delay)? - seconds(&elapsed)? - reserve;
            float(if jobs > 0.0 {
                drain.max(jobs.min(limit))
            } else {
                drain
            })
        }
    )
    .alone(),
    plain!(
        "gateway.restart:resolve_systemd_timeout_stop_sec",
        &[],
        |call, drain_timeout: Value, cron_drain_timeout: Value| {
            let number = |name| seconds(&call.get(name)?);
            let reserve = number("cleanup_reserve_s")?;
            let limit = stop_limit(
                &drain_timeout,
                &cron_drain_timeout,
                reserve,
                number("headroom_s")?,
            )?;
            whole(limit.max(number("floor_s")?))?
        }
    )
    .alone(),
    plain!(
        "gateway.restart:resolve_restart_exit_wait_budget",
        &[],
        |call,
         drain_timeout: Value,
         after_turn_timeout: Value,
         cron_drain_timeout: Value,
         headroom: Value| {
            let is_endless =
                !seconds(&drain_timeout)?.is_finite() || !seconds(&cron_drain_timeout)?.is_finite();
            float(if is_endless {
                f64::INFINITY
            } else {
                let stop = stop_limit(&drain_timeout, &cron_drain_timeout, CLEANUP, HEADROOM)?;
                seconds(&after_turn_timeout)? + stop.max(LEAST_STOP).trunc() + seconds(&headroom)?
            })
        }
    )
    .alone(),
];

const ERROR: &str = ".adapter.fatal_error_code";
const OWN_ERROR: &str = ".adapter._platform_lock_own_home_code";

/// A time that is not below zero. Anything that is no number is zero. `None` is an object that only Python can read.
fn seconds(value: &Value) -> Option<f64> {
    if value.get("$ref").is_some() {
        return None;
    }
    let number = as_float(value).unwrap_or_default();
    Some(if number < 0.0 { 0.0 } else { number })
}

/// A time of the settings. Zero is a wish of the user, but nothing and a wrong value are not.
fn parse(raw: &Value, default: Value, must_be_finite: bool) -> Option<Value> {
    if raw.get("$ref").is_some() {
        return None;
    }
    let number = as_float(raw).filter(|number| number.is_finite() || !must_be_finite);
    Some(number.map_or(default, |number| float(number.max(0.0))))
}

fn is_stopped_by_signal(call: &Call) -> Option<bool> {
    Some(
        call.maybe::<Value>(BY_SIGNAL)
            .ok()?
            .is_some_and(|by_signal| is_true(&by_signal)),
    )
}

fn limit(call: &Call) -> Option<Value> {
    Some(call.maybe(LAUNCHD_LIMIT).ok()?.unwrap_or_default())
}

/// The wait, but not longer than launchd allows. launchd of macOS kills the gateway after `limit`.
fn below_launchd(wait: f64, limit: &Value, reserve: f64) -> Option<f64> {
    let limit = seconds(limit)?;
    Some(if limit > 0.0 {
        wait.min((limit - reserve).max(0.0))
    } else {
        wait
    })
}

/// How long the end of a gateway can take, for `TimeoutStopSec` of systemd.
fn stop_limit(drain: &Value, jobs: &Value, reserve: f64, headroom: f64) -> Option<f64> {
    let jobs = seconds(jobs)?;
    let jobs = if jobs > 0.0 { jobs + reserve } else { 0.0 };
    Some(seconds(drain)?.max(jobs) + headroom)
}

/// `int(number)`.
fn whole(number: f64) -> Option<i64> {
    number
        .is_finite()
        .then(|| format!("{:.0}", number.trunc()).parse().ok())?
}

/// Whether an adapter stopped because another gateway uses the same login.
fn is_conflict(code: Option<&str>) -> bool {
    let code = strip(code.unwrap_or_default()).to_lowercase();
    code == "lock_conflict" || code.ends_with("_lock")
}

/// The environment of a gateway: the one that a function gets, or else its own.
struct Environment<'a> {
    given: Option<Record>,
    call: &'a Call,
}

impl<'a> Environment<'a> {
    fn of(call: &'a Call) -> Option<Self> {
        Some(Self {
            given: call.get("environ")?,
            call,
        })
    }

    fn get(&self, name: &str) -> String {
        let value = match &self.given {
            Some(given) => given
                .get(name.trim_start_matches("$env:"))
                .filter(|value| !value.is_null())
                .cloned(),
            None => self.call.need::<Value>(name),
        };
        value.as_ref().map_or_else(String::new, str_of)
    }

    fn has(&self, name: &str) -> bool {
        !self.get(name).is_empty()
    }

    /// The name of the job of launchd. It gives the first name only to the program that it starts, so that program
    /// writes the second one for the gateway.
    fn launchd_label(&self) -> Option<String> {
        let labels = [LAUNCHD, LAUNCHD_LABEL].map(|name| strip(&self.get(name)).to_owned());
        labels
            .into_iter()
            .find(|label| label.starts_with("ai.hermes"))
    }

    /// Whether a service manager starts the gateway again when it ends.
    fn has_a_manager(&self) -> bool {
        let external = strip(&self.get(EXTERNAL)).to_lowercase();
        self.has(SYSTEMD)
            || self.has(S6)
            || !matches!(self.get(LAUNCHD).as_str(), "" | "0")
            || self.launchd_label().is_some()
            || matches!(external.as_str(), "1" | "true" | "yes" | "on")
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn zero_is_a_wish_and_nothing_is_not() {
        let default = json!(180.0);
        for (raw, wanted) in [
            (json!(0), json!(0.0)),
            (json!(null), default.clone()),
            (json!(" "), default.clone()),
        ] {
            assert_eq!(parse(&raw, default.clone(), false), Some(wanted));
        }
        assert_eq!(parse(&json!("inf"), default.clone(), true), Some(default));
        assert_eq!(parse(&json!("-5"), json!(1.0), false), Some(json!(0.0)));
    }

    #[test]
    fn launchd_never_makes_a_wait_longer() {
        assert_eq!(below_launchd(5.0, &json!(60), 10.0), Some(5.0));
        assert_eq!(below_launchd(90.0, &json!(60), 10.0), Some(50.0));
        assert_eq!(below_launchd(90.0, &json!(null), 10.0), Some(90.0));
    }
}
