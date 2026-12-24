//! What the gateway tells systemd. systemd listens only to the main process of a service, and that is this one.
//! It is `gateway/systemd_notify.py` of Hermes.

use std::{
    io,
    os::{
        linux::net::SocketAddrExt,
        unix::net::{SocketAddr, UnixDatagram},
    },
};

use serde_json::{Value, json};

use super::objects::wait_for;
use crate::{
    access::settings::as_float,
    python::{is_true, number, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
    },
};

/// The address of systemd, or an empty text.
const ADDRESS: &str = "gateway.systemd_notify:_notify_socket()";
const NOTIFY: &str = "gateway.systemd_notify:notify";
const INTERVAL: &str = "gateway.systemd_notify:watchdog_interval_seconds";
const LOOP: &str = "gateway.systemd_notify:asyncio.get_running_loop";
const EVERY: &str = "$env:WATCHDOG_USEC";

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.systemd_notify:_notify_socket",
        &["$env:NOTIFY_SOCKET"],
        |call| {
            let address: Option<String> = call.need("$env:NOTIFY_SOCKET");
            let address = address.unwrap_or_default();
            Some(strip(&address).into())
        },
    ),
    Rule::plain("gateway.systemd_notify:notify", &[ADDRESS], |call| {
        let address: String = call.need(ADDRESS)?;
        let message: String = call.get("message").unwrap_or_default();
        let has_both = !address.is_empty() && !message.is_empty();
        Some((has_both && send(&address, &message).is_ok()).into())
    })
    .alone(),
    flow!(
        "gateway.systemd_notify:extend_start_timeout",
        |call, seconds: Value| async {
            let seconds = as_float(&seconds).unwrap_or_default();
            if !seconds.is_finite() || seconds <= 0.0 {
                return Ok(Value::Bool(false));
            }
            let time = format!("EXTEND_TIMEOUT_USEC={:.0}", (seconds * 1e6).trunc());
            Live::name(call, NOTIFY).call("", [time]).await
        }
    ),
    plain!(INTERVAL, &[ADDRESS, EVERY], |call| {
        let has_systemd = !call.need::<String>(ADDRESS)?.is_empty();
        let time = call.need::<Option<String>>(EVERY)?.filter(|_| has_systemd);
        let seconds = time
            .and_then(|time| number(&time.into()))
            .map(|time| time / 1e6);
        seconds.filter(|seconds| seconds.is_finite() && *seconds > 0.0)
    }),
    flow!(
        "gateway.systemd_notify:SystemdWatchdog.__init__",
        |call, config_enabled: Value, lag_tolerance_seconds: Value| async {
            let own = Live::argument(call, "self");
            let interval: Value = own.function(INTERVAL, ()).await?;
            own.set("_config_enabled", is_true(&config_enabled)).await?;
            own.set("interval_seconds", interval).await?;
            own.set("_lag_tolerance_seconds", lag_tolerance_seconds)
                .await?;
            own.set("_task", ()).await?;
            for field in ["_unhealthy", "_stopping", "_stopping_notified"] {
                own.set(field, false).await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    plain!(
        "gateway.systemd_notify:SystemdWatchdog._lag_tolerance",
        &["interval_seconds", "_lag_tolerance_seconds"],
        |call| {
            let usual = call
                .need::<Option<f64>>("interval_seconds")?
                .unwrap_or_default();
            let own = as_float(&call.need::<Value>("_lag_tolerance_seconds")?);
            own.filter(|own| own.is_finite())
                .unwrap_or_else(|| (usual * 0.25).max(0.1))
                .max(0.0)
        }
    ),
    flow!(
        "gateway.systemd_notify:SystemdWatchdog.start",
        |call| async {
            let own = Live::argument(call, "self");
            if !own.part("enabled").await?.is_true().await? {
                return Ok(false);
            }
            if let Some(task) = own.child("_task").await?
                && !is_true(&task.call("done", ()).await?)
            {
                return Ok(true);
            }
            match own.other(LOOP).part_of("", ()).await {
                Err(error) if error.is("builtins:RuntimeError") => return Ok(false),
                done => done?,
            };
            for field in ["_stopping", "_unhealthy", "_stopping_notified"] {
                own.set(field, false).await?;
            }
            let work = own.later("_run", ()).await?;
            let task = own
                .other("gateway.systemd_notify:asyncio.create_task")
                .later_named("", [work], json!({"name": "hermes-systemd-watchdog"}))
                .await?;
            own.set("_task", task).await?;
            Ok::<_, HermesError>(true)
        }
    ),
    flow!(
        "gateway.systemd_notify:SystemdWatchdog.ready",
        |call, status: Value| async {
            let own = Live::argument(call, "self");
            let is_on: Value = own.field("enabled").await?;
            if !is_true(&is_on) {
                return Ok(is_on);
            }
            let status = status.as_str().filter(|status| !status.is_empty());
            let status = status.unwrap_or("Gateway running").replace('\n', " ");
            let text = format!("READY=1\nSTATUS={status}");
            own.function(NOTIFY, [text]).await
        }
    ),
    flow!(
        "gateway.systemd_notify:SystemdWatchdog.record_tick",
        |call, scheduled_at: Value, now: Value| async {
            let own = Live::argument(call, "self");
            let is = async |field: &str| -> Result<bool, HermesError> {
                Ok(is_true(&own.field(field).await?))
            };
            if !is("enabled").await? || is("_stopping").await? || is("_unhealthy").await? {
                return Ok(false);
            }
            let late = as_float(&now).zip(as_float(&scheduled_at));
            let late = late.map_or(f64::INFINITY, |(now, planned)| now - planned);
            let most: f64 = own.call("_lag_tolerance", ()).await?;
            // systemd starts a gateway again that does not answer for some time. So a slow gateway tells it nothing.
            if !late.is_finite() || late > most {
                own.set("_unhealthy", true).await?;
                let text = "STATUS=watchdog unhealthy: event loop progress is late";
                own.function::<Value>(NOTIFY, [text]).await?;
                return Ok(false);
            }
            own.function::<Value>(NOTIFY, ["WATCHDOG=1"]).await?;
            Ok::<_, HermesError>(true)
        }
    ),
    flow!(
        "gateway.systemd_notify:SystemdWatchdog._run",
        |call| async {
            let own = Live::argument(call, "self");
            let Some(interval): Option<f64> = own.field("interval_seconds").await? else {
                return Ok(());
            };
            match feed(&own, (interval / 2.0).max(0.01)).await {
                Err(error) if error.class_name() == "CancelledError" => Ok(()),
                done => done,
            }
        }
    ),
    flow!(
        "gateway.systemd_notify:SystemdWatchdog.stop",
        |call| async {
            let own = Live::argument(call, "self");
            own.set("_stopping", true).await?;
            if let Some(task) = own.child("_task").await? {
                let current = own.other("gateway.systemd_notify:asyncio.current_task");
                let is_own = match current.later("", ()).await? {
                    Some(current) => current.same(&task).await?,
                    None => false,
                };
                if !is_own {
                    task.call::<Value>("cancel", ()).await?;
                    // Its end is all that counts here, also when it ends with an error.
                    wait_for(&task).await.ok();
                }
            }
            own.set("_task", ()).await?;
            let is_told = is_true(&own.field("_stopping_notified").await?);
            if !is_told && is_true(&own.field("enabled").await?) {
                own.function::<Value>(NOTIFY, ["STOPPING=1"]).await?;
                own.set("_stopping_notified", true).await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
];

/// Tells systemd again and again that the gateway works, as long as it is on time.
async fn feed(own: &Live<'_>, every: f64) -> Result<(), HermesError> {
    let clock = own.other(LOOP).part_of("", ()).await?;
    let mut next = clock.call::<f64>("time", ()).await? + every;
    while !is_true(&own.field("_stopping").await?) && !is_true(&own.field("_unhealthy").await?) {
        let wait = (next - clock.call::<f64>("time", ()).await?).max(0.0);
        own.function::<Value>("gateway.systemd_notify:asyncio.sleep", [wait])
            .await?;
        let now: f64 = clock.call("time", ()).await?;
        let times = json!({"scheduled_at": next, "now": now});
        if !is_true(&own.call_named("record_tick", (), times).await?) {
            return Ok(());
        }
        next += every;
        if next < now {
            next = now + every;
        }
    }
    Ok(())
}

/// The crate `sd-notify` waits for systemd when the socket is full, and the gateway must not.
fn send(address: &str, message: &str) -> io::Result<()> {
    let address = match address.strip_prefix('@') {
        Some(name) => SocketAddr::from_abstract_name(name)?,
        None => SocketAddr::from_pathname(address)?,
    };
    let socket = UnixDatagram::unbound()?;
    socket.set_nonblocking(true)?;
    socket.send_to_addr(message.as_bytes(), &address)?;
    Ok(())
}
