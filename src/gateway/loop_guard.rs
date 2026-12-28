//! What the gateway does for the watchdogs of the loop on which its hooks run. Without them, a hook that never returns
//! keeps the process alive for ever, because the end of the gateway waits for the hooks.

use std::{
    sync::{Arc, OnceLock, Weak},
    time::{Duration, Instant},
};

use ferrmes_plugins::{LoopLimits, Watched};
use serde_json::{Map, Value, json};

use super::{Gateway, RESTART_ME, plugins::Plugins};
use crate::startup_watchdog::write_ledger;

/// How much longer than its turns a stop can take. `DEFAULT_SHUTDOWN_WATCHDOG_GRACE_S` in Hermes.
const GRACE: Duration = Duration::from_mins(1);

pub(super) struct LoopGuard {
    /// Weak, because Python keeps this value until the process ends, and the lock of the home must end with the gateway.
    gateway: Weak<Gateway>,
    stop_began: OnceLock<Instant>,
    /// How long the whole stop can take.
    time_to_stop: Duration,
}

impl LoopGuard {
    pub(super) fn new(gateway: &Arc<Gateway>) -> Arc<Self> {
        Arc::new(Self {
            gateway: Arc::downgrade(gateway),
            stop_began: OnceLock::new(),
            time_to_stop: gateway.patience.drain.saturating_add(GRACE),
        })
    }

    /// The gateway serves its clients from now on. The caller can wait long, because a plugin can hold Python.
    pub(super) fn start(self: &Arc<Self>, plugins: &Plugins, limits: Option<LoopLimits>) {
        if let Some(limits) = limits {
            plugins.loader().watch_the_loop(self, limits, RESTART_ME);
        }
    }

    pub(super) fn begin_the_stop(self: &Arc<Self>, plugins: &Arc<Plugins>) {
        self.stop_began.get_or_init(Instant::now);
        let (guard, plugins) = (Arc::clone(self), Arc::clone(plugins));
        tokio::task::spawn_blocking(move || {
            plugins
                .loader()
                .begin_the_stop(&guard, guard.time_to_stop, 1);
        });
    }

    /// Only the hooks can still run.
    pub(super) fn end_the_stop(plugins: &Arc<Plugins>) {
        let plugins = Arc::clone(plugins);
        tokio::task::spawn_blocking(move || plugins.loader().end_the_stop());
    }
}

impl Watched for LoopGuard {
    fn mark_exited(&self, exit_code: u8, reason: &str, memory_pressure: Option<&str>) {
        let Some(gateway) = self.gateway.upgrade() else {
            return;
        };
        let written = write_ledger(gateway.home.path(), exit_code, reason, memory_pressure);
        if let Err(error) = written {
            tracing::debug!(target: "gateway.lifecycle_ledger", "Failed to write lifecycle sentinel: {error}");
        }
        // For another code, the state file keeps what the person asked for.
        if exit_code == RESTART_ME {
            gateway.ownership.request_restart();
        }
        gateway.ownership.give_up(reason);
        gateway.ownership.publish(&gateway.status());
    }

    fn remove_process_file(&self) {
        if let Some(gateway) = self.gateway.upgrade() {
            gateway.ownership.remove_process();
        }
    }

    fn drain_log(&self) {
        if let Some(gateway) = self.gateway.upgrade() {
            gateway.last_lines.write();
        }
    }

    fn snapshot(&self) -> Map<String, Value> {
        let Some(gateway) = self.gateway.upgrade() else {
            return Map::new();
        };
        let drain = gateway.patience.drain.as_secs_f64();
        let elapsed = self.stop_began.get().map(Instant::elapsed);
        // ferrmes has no scheduled jobs, no HTTP API and no agents that work after their turn.
        let snapshot = json!({
            "restart_requested": gateway.ownership.wants_restart(),
            "draining": gateway.ownership.is_draining(),
            "running": false,
            "active_agents": gateway.running_turns(),
            "active_cron_jobs": 0,
            "active_api_runs": 0,
            "active_deferred_agent_workers": 0,
            "restart_drain_timeout": drain,
            "effective_drain_timeout": drain,
            "launchd_exit_timeout_s": null,
            "watchdog_delay_s": self.time_to_stop.as_secs_f64(),
            "phase_elapsed_s": elapsed.map(|time| time.as_secs_f64()),
        });
        match snapshot {
            Value::Object(snapshot) => snapshot,
            _ => Map::new(),
        }
    }
}
