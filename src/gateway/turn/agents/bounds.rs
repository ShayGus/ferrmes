//! How many agents may wait in the memory.

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde_json::{Value, json};

use super::super::tools::quiet;
use crate::gateway::{
    access::{
        ask::{Done, except},
        dictionary::Dictionary,
    },
    busy::NONE,
    python::{number, strip, whole_number},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{HermesPath, is_true},
    },
};

const MOST_IN_ONE_LOOK: i64 = 16;
/// The newest chats stay in the memory.
const KEPT_CHATS: i64 = 8;
const MEGABYTE: i64 = 1024 * 1024;
/// A smaller limit would remove agents all the time.
const LEAST_MEGABYTES: i64 = 512;
const LINUX: &str = "/sys/fs/cgroup";
const OWN_GROUP: &str = "gateway.cgroup_cleanup:_own_cgroup_path";
const KNOWN: &str = "_agent_cache_bounds_cache";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.agent_cache_pressure:_is_int",
        |call, value: Value| async {
            let _ = call;
            Ok(is_whole(&value))
        }
    ),
    turn!(
        "gateway.agent_cache_pressure:_finite_limit",
        |call, path: HermesPath| async {
            let _ = call;
            Ok(limit_in(&path.path))
        }
    )
    .alone(),
    turn!(
        "gateway.agent_cache_pressure:_cgroup_limit_bytes",
        |call| async {
            let near = Live::name(call, OWN_GROUP);
            limit_of_group(&near).await
        }
    ),
    turn!(
        "gateway.agent_cache_pressure:_total_memory_bytes",
        |call| async { all_memory(&Live::name(call, "os:sysconf")).await }
    ),
    turn!(
        "gateway.agent_cache_pressure:resolve_memory_high_mb",
        |call, setting: Value| async { most_memory(&Live::name(call, OWN_GROUP), &setting).await }
    ),
    turn!(
        "gateway.agent_cache_pressure:resolve_agent_cache_bounds",
        |call, config: Value| async {
            let near = Live::name(call, "gateway.agent_cache_pressure:AgentCacheBounds");
            let all = Dictionary::or_empty(Some(&config)).value("agent");
            let all = if is_true(&all) { all } else { json!({}) };
            let Some(all) = Dictionary::of(&all) else {
                let error = "the section agent has no attribute 'get'";
                return Err(HermesError::new("builtins:AttributeError", error));
            };
            let all = all.part("agent_cache");
            let count = |name| all.named(name).and_then(above_zero);
            let seconds = all
                .named("idle_ttl_secs")
                .filter(|value| !value.is_boolean());
            let seconds = seconds.and_then(number).filter(|seconds| *seconds > 0.0);
            let kept = all.value("protect_recent");
            // Zero says that each chat can go. It is not the same as no setting.
            let is_zero = is_whole(&kept) && kept.as_i64() == Some(0);
            let kept = if is_zero { Some(0) } else { above_zero(&kept) };
            let most = all.named("memory_high_mb").cloned();
            let most = most.unwrap_or_else(|| "auto".into());
            let find = "gateway.agent_cache_pressure:resolve_memory_high_mb";
            let most: Value = near.function(find, [most]).await?;
            let named = json!({
                "max_size": count("max_size"),
                "idle_ttl_secs": seconds,
                "memory_high_mb": most,
                "max_evictions_per_pass": count("max_evictions_per_pass").unwrap_or(MOST_IN_ONE_LOOK),
                "protect_recent": kept.unwrap_or(KEPT_CHATS),
            });
            near.make_named("", (), named).await
        }
    ),
    turn!(
        "gateway.agent_cache_pressure:_cgroup_anon_bytes",
        |call| async { memory_of_group(&Live::name(call, OWN_GROUP)).await }
    )
    .alone(),
    turn!(
        "gateway.agent_cache_pressure:read_anon_rss_mb",
        |call| async {
            let near = Live::name(call, OWN_GROUP);
            let group = "gateway.agent_cache_pressure:_cgroup_anon_bytes";
            let group: Option<i64> = near.function(group, NONE).await?;
            if let Some(bytes) = group.filter(|bytes| *bytes != 0) {
                return Ok(Some(bytes.div_euclid(MEGABYTE)));
            }
            let look = "hermes_cli.mem_trim:collect_memory_snapshot";
            let memory = quiet(near.function::<Value>(look, NONE).await)?;
            let memory = Dictionary::or_empty(memory.as_ref());
            let own = ["rss_anon_kib", "rss_kib"].into_iter().find_map(|name| {
                let size = memory.named(name)?;
                size.as_i64().filter(|size| *size > 0)
            });
            if let Some(size) = own {
                return Ok(Some(size / 1024));
            }
            let own = async {
                let own = near.other("psutil:Process").part_of("", NONE).await?;
                let own = own.part_of("memory_info", ()).await?;
                own.field::<i64>("rss").await
            };
            Ok(quiet(own.await)?.map(|bytes| bytes / MEGABYTE))
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._agent_cache_bounds",
        |call| async {
            let run = Live::argument(call, "self");
            if let Some(known) = run.child(KNOWN).await? {
                return Ok(known);
            }
            let find = run.other("gateway.agent_cache_pressure:resolve_agent_cache_bounds");
            let read = async {
                let file = "gateway.run:_load_gateway_config";
                let file = run.made_by(file, NONE).await?;
                find.part_of("", [file]).await
            };
            let bounds = match except(read.await)? {
                Ok(bounds) => bounds,
                Err(error) => {
                    let error = error.text();
                    tracing::debug!("Agent cache bounds config read failed: {error}");
                    find.part_of("", [json!({})]).await?
                }
            };
            run.set(KNOWN, &bounds).await?;
            Ok(bounds)
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._agent_cache_cap",
        |call| async {
            let run = Live::argument(call, "self");
            limit(&run, "max_size", "gateway.run:_AGENT_CACHE_MAX_SIZE").await
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._agent_cache_idle_ttl",
        |call| async {
            let run = Live::argument(call, "self");
            let usual = "gateway.run:_AGENT_CACHE_IDLE_TTL_SECS";
            limit(&run, "idle_ttl_secs", usual).await
        }
    ),
];

/// The limit from the settings, or the usual one.
async fn limit(run: &Live<'_>, name: &str, usual: &str) -> Done<Value> {
    let bounds = run.part_of("_agent_cache_bounds", ()).await?;
    let own: Value = bounds.field(name).await?;
    if is_true(&own) {
        return Ok(own);
    }
    run.other(usual).field("").await
}

fn is_whole(value: &Value) -> bool {
    value.is_i64() || value.is_u64()
}

fn above_zero(value: &Value) -> Option<i64> {
    let value = Some(value).filter(|value| !value.is_boolean());
    value.and_then(whole_number).filter(|value| *value > 0)
}

/// The number in a file of Linux. A very large one means that there is no limit.
fn limit_in(path: &Path) -> Option<i64> {
    let text = fs::read_to_string(path).ok()?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let limit = whole_number(&text.into())?;
    (0 < limit && limit < 1 << 62).then_some(limit)
}

/// The group of programs that Linux counts together, such as a service.
async fn own_group(near: &Live<'_>) -> Done<Option<String>> {
    let own: Option<String> = near.function(OWN_GROUP, NONE).await?;
    Ok(own.filter(|own| !own.is_empty() && own != "/"))
}

async fn limit_of_group(near: &Live<'_>) -> Done<Option<i64>> {
    if !cfg!(target_os = "linux") {
        return Ok(None);
    }
    let own = quiet(own_group(near).await)?.flatten();
    let groups = own.map(|own| format!("{LINUX}{own}"));
    let groups = groups.into_iter().chain([LINUX.to_owned()]);
    let files =
        groups.flat_map(|group| ["high", "max"].map(|name| format!("{group}/memory.{name}")));
    let old = format!("{LINUX}/memory/memory.limit_in_bytes");
    // Tests of Hermes replace the function that reads a file.
    let read = near.other("gateway.agent_cache_pressure:_finite_limit");
    for file in files.chain([old]) {
        let file = HermesPath { path: file.into() };
        let limit: Option<i64> = read.call("", [file]).await?;
        if limit.is_some() {
            return Ok(limit);
        }
    }
    Ok(None)
}

async fn all_memory(near: &Live<'_>) -> Done<Option<i64>> {
    let size = async {
        let page: i64 = near.function("os:sysconf", ["SC_PAGE_SIZE"]).await?;
        let pages: i64 = near.function("os:sysconf", ["SC_PHYS_PAGES"]).await?;
        Ok(page * pages)
    };
    if let Some(size) = quiet(size.await)? {
        return Ok(Some(size));
    }
    let size = async {
        let memory = near
            .other("psutil:virtual_memory")
            .part_of("", NONE)
            .await?;
        memory.field("total").await
    };
    quiet(size.await)
}

/// The megabytes that the gateway may use before agents go.
async fn most_memory(near: &Live<'_>, setting: &Value) -> Done<Option<i64>> {
    match setting {
        Value::Bool(true) => {}
        Value::Bool(false) => return Ok(None),
        Value::String(text) => {
            let text = strip(text).to_lowercase();
            if text != "auto" {
                let is_off = ["", "off", "none", "false", "disabled"].contains(&text.as_str());
                return Ok(above_zero(&text.into()).filter(|_| !is_off));
            }
        }
        setting => return Ok(above_zero(setting)),
    }
    let mut limit: Option<i64> = None;
    for find in ["_cgroup_limit_bytes", "_total_memory_bytes"] {
        let find = format!("gateway.agent_cache_pressure:{find}");
        limit = near.function(&find, NONE).await?;
        if limit.is_some_and(|limit| limit != 0) {
            break;
        }
    }
    // The rest is for the end of the gateway, which must write all chats to the disk.
    let most = limit.and_then(|limit| number(&limit.into()));
    let most = most.and_then(|limit| whole_number(&(limit * 0.65 / 1_048_576.0).into()));
    Ok(most.filter(|most| *most >= LEAST_MEGABYTES))
}

/// The memory of all programs in the group of the gateway, without files that Linux can read again.
async fn memory_of_group(near: &Live<'_>) -> Done<Option<i64>> {
    if !cfg!(target_os = "linux") {
        return Ok(None);
    }
    let Some(own) = quiet(own_group(near).await)?.flatten() else {
        return Ok(None);
    };
    let group = PathBuf::from(format!("{LINUX}{own}"));
    Ok(anonymous(&group))
}

/// The memory that the programs of a group have for their own data. A group without a limit does not count.
fn anonymous(group: &Path) -> Option<i64> {
    let limits = ["high", "max"].map(|name| limit_in(&group.join(format!("memory.{name}"))));
    limits.into_iter().flatten().next()?;
    let text = fs::read_to_string(group.join("memory.stat")).ok()?;
    let mut sizes = text.lines().filter_map(|line| line.split_once(' '));
    sizes.find_map(|(name, size)| (name == "anon").then(|| size.trim().parse().ok())?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_programs_of_the_same_service_count_together() {
        let group = tempfile::tempdir().unwrap();
        let write = |name: &str, text: &str| fs::write(group.path().join(name), text).unwrap();
        let stat = "anon 4928307200\nfile 5426061312\nkernel 3629735936\n";
        write("memory.stat", stat);
        assert_eq!(anonymous(group.path()), None);
        write("memory.high", "max\n");
        assert_eq!(anonymous(group.path()), None);
        write("memory.high", "6979321856\n");
        assert_eq!(anonymous(group.path()), Some(4_928_307_200));
        fs::remove_file(group.path().join("memory.stat")).unwrap();
        assert_eq!(anonymous(group.path()), None);
    }
}
