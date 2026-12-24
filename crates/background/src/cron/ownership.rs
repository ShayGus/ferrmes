//! Which profiles the clock of this program serves: `cron/scheduler_ownership.py`.

use std::collections::{BTreeMap, BTreeSet};

use ferrmes_access::access::ask::{Done, ask, except};
use ferrmes_base::{
    python,
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{AnyPath, HermesPath, Plain, Truth},
    },
};
use serde_json::{Value, json};

use super::{claims, health, running};

fn state<'a>(near: &Live<'a>, name: &str) -> Live<'a> {
    near.other(&format!("cron.scheduler_ownership:{name}"))
}

async fn key_of(near: &Live<'_>, home: &HermesPath) -> Done<String> {
    ask(near, "hermes_constants:hermes_home_key", json!([home])).await
}

/// `register_ticked_homes(homes)`.
pub async fn register(near: &Live<'_>, homes: &[HermesPath]) -> Done<()> {
    let mut stores = BTreeMap::new();
    let mut known = Vec::new();
    for home in homes {
        let key = key_of(near, home).await?;
        let store: String = ask(near, "cron.store_health:store_key", json!([home])).await?;
        stores.insert(key.clone(), store);
        known.push((key, home));
    }
    let (ticked, ticked_stores) = (state(near, "_ticked_homes"), state(near, "_ticked_stores"));
    let (departed, departed_stores) = state(near, "_ticked_lock")
        .hold("", async {
            let before: Vec<String> = ask(near, "builtins:list", json!([ticked])).await?;
            let departed: Vec<_> = before
                .into_iter()
                .filter(|key| !stores.contains_key(key))
                .collect();
            let mut departed_stores = BTreeSet::new();
            for key in &departed {
                departed_stores.extend(ticked_stores.call::<Option<String>>("get", [key]).await?);
            }
            departed_stores.retain(|store| !stores.values().any(|now| now == store));
            ticked.call::<Value>("clear", ()).await?;
            for (key, home) in known {
                ticked.put("", key, home).await?;
            }
            ticked_stores.call::<Value>("clear", ()).await?;
            ticked_stores.call::<Value>("update", [&stores]).await?;
            Ok((departed, departed_stores))
        })
        .await?;
    if !departed.is_empty() {
        running::discard_pools(near, &departed).await?;
        health::forget(near, departed_stores).await?;
    }
    Ok(())
}

/// `serves_profile(home)`.
async fn serves(near: &Live<'_>, home: Option<AnyPath>) -> Done<bool> {
    let AnyPath(path) = match home {
        Some(home) => home,
        None => ask(near, "cron.scheduler_ownership:get_hermes_home", json!([])).await?,
    };
    let key = key_of(near, &HermesPath { path }).await?;
    let ticked = state(near, "_ticked_homes");
    state(near, "_ticked_lock")
        .hold("", ticked.call("__contains__", [key]))
        .await
}

/// `owns_cron_tick_for(home)`.
async fn owns(near: &Live<'_>, home: Option<AnyPath>) -> Done<bool> {
    let locked = ask::<Truth>(near, "gateway.status:owns_gateway_runtime_lock", json!([])).await;
    match except(locked)? {
        Ok(Truth(true)) => serves(near, home).await,
        _ => Ok(false),
    }
}

/// `record_serves_profile(record, home)`.
async fn record_serves(near: &Live<'_>, record: &Value, home: Option<&Value>) -> Done<bool> {
    let Value::Object(fields) = record else {
        return Ok(false);
    };
    let judged = async {
        let target = match home {
            Some(home) => home.clone(),
            None => ask(near, "cron.scheduler_ownership:get_hermes_home", json!([])).await?,
        };
        let of_record = match fields.get("hermes_home") {
            Some(Value::String(home)) if !python::strip(home).is_empty() => json!(home),
            _ => ask(near, "gateway.status:_get_process_hermes_home", json!([])).await?,
        };
        let is_same = ask::<Truth>(
            near,
            "gateway.status:_same_hermes_home",
            json!([of_record, target]),
        );
        Ok((is_same.await?.0, target))
    };
    let target = match except(judged.await)? {
        Ok((true, _)) => return Ok(true),
        Ok((false, target)) => target,
        Err(_) => return Ok(false),
    };
    let Some(Value::Array(served)) = fields.get("served_profiles") else {
        return Ok(false);
    };
    let label: Value = ask(
        near,
        "gateway.status:_profile_label_for_home",
        json!([target]),
    )
    .await?;
    Ok(!label.is_null() && served.contains(&label))
}

/// `live_gateway_ticking(home)`: the state of another gateway that serves this profile now.
async fn live_gateway(near: &Live<'_>, home: Option<&Value>) -> Done<Option<Plain>> {
    let found = async {
        if ask::<Truth>(near, "gateway.status:owns_gateway_runtime_lock", json!([]))
            .await?
            .0
            || !ask::<Truth>(
                near,
                "gateway.status:is_gateway_runtime_lock_active",
                json!([]),
            )
            .await?
            .0
        {
            return Ok(None);
        }
        let holder = near.other("gateway.status:get_running_pid");
        let holder: Value = holder
            .call_named("", (), json!({"cleanup_stale": false}))
            .await?;
        let record: Option<Plain> =
            ask(near, "gateway.status:read_runtime_status", json!([])).await?;
        let Some(Plain(record)) = record else {
            return Ok(None);
        };
        if holder.is_null() || record.get("pid") != Some(&holder) {
            return Ok(None);
        }
        let is_stale = near.other("gateway.status:runtime_status_is_stale");
        let Truth(is_stale) = is_stale.call("", [Plain(record.clone())]).await?;
        Ok((!is_stale).then_some(record))
    };
    match except(found.await)? {
        Ok(Some(record)) if record_serves(near, &record, home).await? => Ok(Some(Plain(record))),
        _ => Ok(None),
    }
}

macro_rules! near {
    ($call:expr) => {
        Live::name($call, "cron.scheduler_ownership:_ticked_homes")
    };
}

pub static RULES: &[Rule] = &[
    flow!(
        "cron.scheduler_ownership:register_ticked_homes",
        |call| async {
            let near = near!(call);
            let homes: Vec<AnyPath> = ask(
                &near,
                "builtins:list",
                json!([Live::argument(call, "homes")]),
            )
            .await?;
            let homes: Vec<_> = homes
                .into_iter()
                .map(|AnyPath(path)| HermesPath { path })
                .collect();
            register(&near, &homes).await
        }
    ),
    flow!("cron.scheduler_ownership:ticked_homes", |call| async {
        let near = near!(call);
        let copy = near.part_of("copy", ());
        near.other("cron.scheduler_ownership:_ticked_lock")
            .hold("", copy)
            .await
    }),
    flow!("cron.scheduler_ownership:serves_profile", |call,
                                                      home: Option<
        AnyPath,
    >| async {
        serves(&near!(call), home).await
    }),
    flow!(
        "cron.scheduler_ownership:owns_cron_tick_for",
        |call, home: Option<AnyPath>| async { owns(&near!(call), home).await }
    ),
    flow!(
        "cron.scheduler_ownership:record_serves_profile",
        |call, record: Plain, home: Option<Value>| async {
            record_serves(&near!(call), &record.0, home.as_ref()).await
        }
    ),
    flow!(
        "cron.scheduler_ownership:live_gateway_ticking",
        |call, home: Option<Value>| async { live_gateway(&near!(call), home.as_ref()).await }
    ),
    flow!(
        "cron.scheduler_ownership:_claim_owner_is_dead",
        |call, claim: Plain| async { claims::is_owner_dead(&near!(call), &claim.0).await }
    ),
];
