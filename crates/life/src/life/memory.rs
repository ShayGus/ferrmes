//! How much memory the gateway and the computer have, and what that says about an end of the gateway.
//! It is `gateway/memory_status.py` of Hermes and a part of `gateway/lifecycle_ledger.py`.

use std::{
    fs,
    io::ErrorKind,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

use chrono::{DateTime, Utc};
use procfs::{Current, Meminfo};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::{ledger, process};
use crate::{
    files::read_object,
    python::strip,
    rules::{
        Call, Rule,
        values::{HermesPath, is_true},
    },
    time::{Moment, iso, seconds, seconds_of},
};

pub(super) const RULES: &[Rule] = &[
    Rule::plain("gateway.lifecycle_ledger:sample_memory", &[], |call| {
        Some(sample(call.get("$PID")?, call.get("$HERE")?).into())
    })
    .alone(),
    Rule::plain(
        "gateway.lifecycle_ledger:sample_pressure_stall",
        &[STALLS],
        |call| {
            let HermesPath { path } = match call.get("root")? {
                Some(root) => root,
                None => call.need(STALLS)?,
            };
            Some(stalls(&path).into())
        },
    )
    .alone(),
    Rule::plain("gateway.lifecycle_ledger:sample_oom_kills", KILLS, |call| {
        serde_json::to_value(Kills::now(call)?).ok().map(Into::into)
    })
    .alone(),
    Rule::plain("gateway.cgroup_cleanup:_own_cgroup_path", &[], |_| {
        // The path of a group can have bytes that are no text. Python has its own way to keep them.
        let groups = match fs::read_to_string("/proc/self/cgroup") {
            Err(error) if error.kind() == ErrorKind::InvalidData => return None,
            groups => groups.unwrap_or_default(),
        };
        let own = groups.lines().find_map(|line| line.strip_prefix("0::"));
        Some(own.filter(|own| !own.is_empty()).map(strip).into())
    })
    .alone(),
    Rule::plain("gateway.memory_status:classify_pressure", &[], |call| {
        let (free, all): (Value, Value) = (call.get("available_kib")?, call.get("total_kib")?);
        Some(pressure(&free, &all).into())
    })
    .alone(),
    Rule::plain(
        "gateway.memory_status:collect_memory_status",
        &[ledger::HOME],
        |call| {
            let home = ledger::home(call)?;
            let None::<Value> = call.get("now")? else {
                return None;
            };
            Some(status(&home).into())
        },
    )
    .alone(),
];

const STALLS: &str = ":_PSI_ROOT";
const NUMBERS: &str = "gateway.lifecycle_ledger:_VMSTAT_PATH";
const GROUPS: &str = "gateway.lifecycle_ledger:_CGROUP_ROOT";
/// The files with the numbers of [`Kills`].
pub(super) const KILLS: &[&str] = &[NUMBERS, GROUPS, ledger::HOME];

/// The memory in KiB. The gateway is two processes, so it needs the memory of both.
fn sample(gateway: i64, python: i64) -> Map<String, Value> {
    let own = match process::memory(python) {
        Some(size) if gateway != python => {
            Some(size + process::memory(gateway).unwrap_or_default())
        }
        size => size,
    };
    let computer = Meminfo::current().ok();
    let [all, free, swap] = [
        computer.as_ref().map(|computer| computer.mem_total),
        computer
            .as_ref()
            .and_then(|computer| computer.mem_available),
        computer
            .as_ref()
            .map(|computer| computer.swap_total.saturating_sub(computer.swap_free)),
    ]
    .map(|bytes| bytes.map(|bytes| bytes / 1024));
    [
        ("rss_kib", own),
        ("mem_total_kib", all),
        ("mem_available_kib", free),
        ("swap_used_kib", swap),
    ]
    .into_iter()
    .filter_map(|(name, size)| Some((name.to_owned(), size?.into())))
    .collect()
}

/// How long programs waited for memory or for the disk, in percent. The crate `procfs` cuts these numbers to 32 bits, and
/// Hermes writes all of their digits, so this reads the files itself. It is `gateway.lifecycle_ledger:_psi_fields` of Hermes for each file.
fn stalls(folder: &Path) -> Map<String, Value> {
    let read = |name: &str| {
        let text = fs::read_to_string(folder.join(name)).ok()?;
        let mut found = Map::new();
        for line in text.lines() {
            let mut words = line.split_whitespace();
            let Some(kind @ ("some" | "full")) = words.next() else {
                continue;
            };
            for (name, value) in words.filter_map(|word| word.split_once('=')) {
                if let "avg10" | "avg60" = name {
                    found.insert(format!("{kind}_{name}"), value.parse::<f64>().ok()?.into());
                }
            }
        }
        (!found.is_empty()).then_some(found)
    };
    ["memory", "io"]
        .into_iter()
        .filter_map(|name| Some((name.to_owned(), read(name)?.into())))
        .collect()
}

/// How often Linux killed a program because no memory was left. Two samples show whether that happened between them,
/// but not to which program.
#[derive(Debug, Deserialize, Serialize)]
#[expect(clippy::struct_field_names, reason = "the names are those of Hermes")]
pub(super) struct Kills {
    #[serde(skip_serializing_if = "Option::is_none")]
    boot_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    host_oom_kills: Option<u64>,
    /// The same for the group of programs that this one is in, for example a container.
    #[serde(skip_serializing_if = "Option::is_none")]
    cgroup_oom_kills: Option<u64>,
    /// A new group counts from zero again.
    #[serde(skip_serializing_if = "Option::is_none")]
    cgroup_id: Option<u64>,
}

impl Kills {
    /// `call` needs [`KILLS`]. The file of the group is `gateway.lifecycle_ledger:_cgroup_v2_events_path` of Hermes.
    fn now(call: &Call) -> Option<Self> {
        let of = |path: &Path| {
            let [kills] = process::numbers(path, ["oom_kill"]);
            kills
        };
        let numbers: PathBuf = call.need(NUMBERS)?;
        let HermesPath { path: groups } = call.need(GROUPS)?;
        let own = fs::read_to_string("/proc/self/cgroup").unwrap_or_default();
        let own = own.lines().find_map(|line| line.strip_prefix("0::/"));
        let in_group = own.and_then(|own| {
            let group = groups.join(own.trim());
            let kills = of(&group.join("memory.events"))?;
            Some((kills, fs::metadata(&group).ok()?.ino()))
        });
        Some(Self {
            boot_id: process::boot_id(),
            host_oom_kills: of(&numbers),
            cgroup_oom_kills: in_group.map(|(kills, _)| kills),
            cgroup_id: in_group.map(|(_, id)| id),
        })
    }

    /// The sample from the last heartbeat of a gateway. `life` is its note about itself.
    ///
    /// An old sample, or one of another gateway, says nothing about its end. It is
    /// `gateway.lifecycle_ledger:_heartbeat_oom_baseline` of Hermes.
    fn before(life: &Map<String, Value>, beat: &Map<String, Value>) -> Option<Self> {
        const NEWEST: f64 = 900.0;
        let pid = beat.get("pid").filter(|pid| pid.is_i64())?;
        let written = seconds_of(time(beat.get("updated_at")?)?);
        let began = life.get("start_time")?.as_f64()?;
        let age = seconds() - written;
        if life.get("pid") != Some(pid) || written < began || !(0.0..=NEWEST).contains(&age) {
            return None;
        }
        let sample = beat.get("oom")?.as_object()?;
        let number = |name| sample.get(name).and_then(Value::as_u64);
        Some(Self {
            boot_id: Some(sample.get("boot_id")?.as_str()?.to_owned()),
            host_oom_kills: number("host_oom_kills"),
            cgroup_oom_kills: number("cgroup_oom_kills"),
            cgroup_id: number("cgroup_id"),
        })
    }

    /// Where Linux killed a program since the last heartbeat of a gateway, or `None` if it did not. It is
    /// `gateway.lifecycle_ledger:_oom_kill_scope` of Hermes.
    pub(super) fn since(
        call: &Call,
        life: &Map<String, Value>,
        beat: &Map<String, Value>,
    ) -> Option<&'static str> {
        let (before, now) = (Self::before(life, beat)?, Self::now(call)?);
        if before.boot_id != now.boot_id {
            return None;
        }
        let is_same_group = before.cgroup_id.is_some() && before.cgroup_id == now.cgroup_id;
        let (old, new, scope) = if is_same_group {
            (before.cgroup_oom_kills, now.cgroup_oom_kills, "cgroup")
        } else {
            (before.host_oom_kills, now.host_oom_kills, "host")
        };
        (new? > old?).then_some(scope)
    }
}

/// How much of the memory is in use: `ok`, `elevated`, `critical`, or `unknown`.
pub(super) fn pressure(free: &Value, all: &Value) -> &'static str {
    const TIERS: [(&str, u64, f64); 2] = [
        ("critical", 64 * 1024, 0.05),
        ("elevated", 128 * 1024, 0.15),
    ];
    let Some(free) = free.as_u64() else {
        return "unknown";
    };
    #[expect(clippy::cast_precision_loss, reason = "the sizes are far below 2^53")]
    let part = all
        .as_u64()
        .filter(|all| *all > 0)
        .map(|all| free as f64 / all as f64);
    let is_low = |(_, least, least_part): &(&str, u64, f64)| {
        free < *least || part.is_some_and(|part| part < *least_part)
    };
    TIERS
        .iter()
        .find(|tier| is_low(tier))
        .map_or("ok", |(name, ..)| name)
}

/// The time of a text in a file of Hermes. It is `gateway.memory_status:_parse_iso` of Hermes.
pub(super) fn time(text: &Value) -> Option<DateTime<Utc>> {
    Moment::from_iso(text.as_str()?).map(Moment::utc)
}

/// The part `memory` of `/api/status`. It has in it `gateway.memory_status:_read_state_files` of Hermes,
/// `gateway.memory_status:_prior_watchdog_flags` of Hermes, `gateway.memory_status:_mb` of Hermes
/// and `gateway.memory_status:_nonneg_int` of Hermes.
fn status(home: &Path) -> Value {
    const NEWEST: f64 = 150.0;
    let beat = read_object(&ledger::beat_path(home)).unwrap_or_default();
    let life = read_object(&ledger::path(home)).unwrap_or_default();
    let nothing = Map::new();
    let memory = beat.get("mem").and_then(Value::as_object);
    let sampled = memory.and_then(|_| time(beat.get("updated_at")?));
    let size = |name| {
        memory
            .unwrap_or(&nothing)
            .get(name)
            .cloned()
            .unwrap_or_default()
    };
    let megabytes = |name| size(name).as_u64().map(|size| size / 1024);
    let is_new =
        sampled.is_some_and(|time| (0.0..=NEWEST).contains(&(seconds() - seconds_of(time))));
    let known = |name: &str| life.get(name).unwrap_or(&Value::Null);
    let scope = known("prior_oom_kill_scope")
        .as_str()
        .filter(|scope| ["cgroup", "host"].contains(scope));
    let has_hung = ledger::is_watchdog(known("prior_exit_reason"));
    let boot = known("started_at").as_str().filter(|boot| !boot.is_empty());
    json!({
        "pressure": if is_new {
            pressure(&size("mem_available_kib"), &size("mem_total_kib"))
        } else {
            "unknown"
        },
        "gateway_rss_mb": megabytes("rss_kib"),
        "system_total_mb": megabytes("mem_total_kib"),
        "system_available_mb": megabytes("mem_available_kib"),
        "swap_used_mb": megabytes("swap_used_kib"),
        "sampled_at": sampled.map(iso),
        "last_boot_unclean": is_true(known("prior_unclean_exit")),
        "last_boot_suspected_oom": is_true(known("prior_suspected_oom")),
        "last_boot_watchdog_exit": has_hung,
        "last_boot_memory_starved": has_hung && known("prior_host_memory_pressure") == "critical",
        "last_boot_oom_kill": scope.filter(|_| known("prior_oom_kill_seen") == true),
        "boot_id": boot,
    })
}
