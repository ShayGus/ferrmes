//! Which profiles belong to this gateway, and which ones it cannot serve now.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::{super::tools::tell, MODULE, OWNERSHIP, own, start};
use crate::gateway::{
    access::ask::{Done, except, must},
    busy::{NONE, made},
    files::resolve,
    python::{first_letters, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{HermesPath, Object, Set, Tuple, is_true, members},
    },
};

const PARKED: &str = "parked_profiles";
const DESCRIPTOR: &str = "session_runtime_descriptor";
const RESERVED: &str = "config._runtime_profile_homes";
/// The longest reason that a client gets.
const MAX_REASON: usize = 500;

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!("gateway.run_runtime:reserved_profile_homes", |call| async {
        all_homes(&Live::argument(call, "runner")).await
    }),
    turn!(
        "gateway.run_runtime:_store_open_failure",
        |call, home: Value| async {
            let run = Live::argument(call, "runner");
            let path = folder(&home).join("state.db");
            let path = path.display();
            for cache in ["session_store._db_handle_cache", "_session_db_handle_cache"] {
                let Some(cache) = run.child(cache).await? else {
                    continue;
                };
                let error: Value = cache.call("last_error", [&home]).await?;
                if is_true(&error) {
                    return Ok(format!("{path} did not open: {}", str_of(&error)));
                }
            }
            Ok(format!(
                "{path} is unavailable (its last open failed; retry pending)"
            ))
        }
    ),
    turn!(
        "gateway.run_runtime:_park_reserved_profile",
        |call, name: Value, home: Value, exc: HermesError| async {
            let run = Live::argument(call, "runner");
            let error = exc.text();
            tracing::error!(
                "[MULTIPLEX] Profile '{}' not served: its session store is unusable ({}): {error}",
                str_of(&name),
                folder(&home).display()
            );
            own(&run, "release_profile_home")
                .call::<()>("", (&run, home))
                .await?;
            let reason = format!("session store unusable: {error}");
            own(&run, "park_profile")
                .call::<()>("", (&run, name, reason))
                .await
        }
    ),
    turn!(
        "gateway.run_runtime:park_profile",
        |call, name: Value, reason: Value| async {
            let run = Live::argument(call, "runner");
            let parked = own(&run, "parked_profile_map").part_of("", [&run]).await?;
            let reason = str_of(&reason);
            parked
                .put("", name, first_letters(&reason, MAX_REASON))
                .await?;
            own(&run, "_record_parked_profiles")
                .call::<()>("", [parked])
                .await
        }
    ),
    turn!(
        "gateway.run_runtime:unpark_profile",
        |call, name: Value| async {
            let run = Live::argument(call, "runner");
            let parked = own(&run, "parked_profile_map").part_of("", [&run]).await?;
            if parked
                .call::<Value>("pop", (name, Value::Null))
                .await?
                .is_null()
            {
                return Ok(());
            }
            own(&run, "_record_parked_profiles")
                .call::<()>("", [parked])
                .await
        }
    ),
    turn!(
        "gateway.run_runtime:profile_parked",
        |call, name: Value| async {
            let run = Live::argument(call, "runner");
            let Some(descriptor) = run.child(DESCRIPTOR).await? else {
                return Ok(false);
            };
            let Some(parked) = descriptor.make("get", [PARKED]).await? else {
                return Ok(false);
            };
            Ok(is_true(&name) && parked.says("__contains__", [name]).await?)
        }
    ),
    turn!("gateway.run_runtime:refuse_parked_scope", |call| async {
        let run = Live::argument(call, "runner");
        let home = made("hermes_constants:get_hermes_home", &NONE);
        let name = "gateway.session_authorities:served_profile_name";
        let name: Value = run.function(name, [home]).await?;
        if own(&run, "profile_parked").says("", (&run, &name)).await? {
            let refuse = run.other("gateway.parked_route_refusal:ParkedProfileRefusal");
            let error = refuse.part_of("", [name]).await?;
            return Err(error.field("").await?);
        }
        Ok(())
    }),
    turn!("gateway.run_runtime:parked_profile_map", |call| async {
        let run = Live::argument(call, "runner");
        if run.child(DESCRIPTOR).await?.is_none() {
            run.set(DESCRIPTOR, json!({})).await?;
        }
        let descriptor = run.part(DESCRIPTOR).await?;
        descriptor.make("setdefault", (PARKED, json!({}))).await
    }),
    turn!(
        "gateway.run_runtime:_record_parked_profiles",
        |call| async {
            let parked = Live::argument(call, "parked");
            let write = parked.other("gateway.status:write_runtime_status");
            let named = json!({"parked_profiles": made("builtins:dict", &[&parked])});
            if except(write.call_named::<Value>("", (), named).await)?.is_err() {
                tracing::debug!("could not record parked_profiles");
            }
            Ok(())
        }
    )
    .keeps(&["parked"]),
    turn!("gateway.run_runtime:_publish_served_set", |call| async {
        let run = Live::argument(call, "runner");
        let all = run.part("session_authorities").await?;
        let served: Value = all.call("served_profiles", ()).await?;
        run.put(DESCRIPTOR, "served_profiles", served).await?;
        let ids = all.make("profile_ids", ()).await?;
        run.part("session_ticket_store")
            .await?
            .set("profile_ids", ids)
            .await
    }),
    turn!(
        "gateway.run_runtime:reserve_profile_home",
        |call, name: Value, home: Value| async {
            let run = Live::argument(call, "runner");
            let home = resolve(&folder(&home));
            let wait: Value = run
                .function("gateway.run_bootstrap:_browse_reconcile_reserve_wait_s", ())
                .await?;
            let take = "gateway.runtime_ownership:reserve_waiting_out_transient_holders";
            let named = json!({"wait_s": wait, "cancel": Object::argument("cancel")});
            let ownership = Object::name(OWNERSHIP);
            run.other(take)
                .call_named::<Value>("", (ownership, [path(&home)]), named)
                .await?;
            let Some(mut all) = reserved(&run).await? else {
                return Ok(());
            };
            if all.iter().all(|row| resolve(&folder(&row.items.1)) != home) {
                all.push(Tuple {
                    items: (name, json!(path(&home))),
                });
                keep_reserved(&run, all).await?;
            }
            Ok(())
        }
    ),
    turn!(
        "gateway.run_runtime:reserve_profile_home_in_worker",
        |call, name: Value, home: Value| async {
            let run = Live::argument(call, "runner");
            Box::pin(reserve(&run, &name, &resolve(&folder(&home)))).await
        }
    ),
    turn!(
        "gateway.run_runtime:release_profile_home",
        |call, home: Value| async {
            let run = Live::argument(call, "runner");
            let home = path(&resolve(&folder(&home)));
            if let Some(all) = run.child("session_authorities").await?
                && all.make("for_home", [&home]).await?.is_some()
            {
                let error = "Profile authority must retire before ownership is released";
                return Err(HermesError::new("builtins:RuntimeError", error));
            }
            own(&run, "_withdraw_profile_home")
                .call::<()>("", (&run, &home))
                .await?;
            run.other(OWNERSHIP)
                .call::<Value>("release", [home])
                .await
                .map(drop)
        }
    ),
    turn!(
        "gateway.run_runtime:_withdraw_profile_home",
        |call, home: Value| async {
            let run = Live::argument(call, "runner");
            let Some(mut all) = reserved(&run).await? else {
                return Ok(());
            };
            let home = folder(&home);
            all.retain(|row| resolve(&folder(&row.items.1)) != home);
            keep_reserved(&run, all).await
        }
    ),
];

type Row = Tuple<(Value, Value)>;

/// The folder of a profile, as a `Path` or as a text.
pub(in crate::gateway::turn) fn folder(value: &Value) -> PathBuf {
    let text = value.get("$path").unwrap_or(value);
    text.as_str().unwrap_or_default().into()
}

pub(super) fn path(home: &Path) -> HermesPath {
    HermesPath {
        path: home.to_owned(),
    }
}

/// The profiles that this program reserved. `None` means that it serves only its own one.
async fn reserved(run: &Live<'_>) -> Done<Option<Vec<Row>>> {
    let all: Option<Value> = run.known_field(RESERVED).await?;
    let Some(all) = all.filter(|all| !all.is_null()) else {
        return Ok(None);
    };
    let rows = members(&all).into_iter().flatten();
    let row = |row: &Value| {
        let row = members(row)?;
        Some(Tuple {
            items: (row.first()?.clone(), row.get(1)?.clone()),
        })
    };
    Ok(Some(rows.filter_map(row).collect()))
}

async fn keep_reserved(run: &Live<'_>, all: Vec<Row>) -> Done<()> {
    let config = run.part("config").await?;
    config
        .set("_runtime_profile_homes", Tuple { items: all })
        .await
}

async fn all_homes(run: &Live<'_>) -> Done<Vec<Tuple<(Value, HermesPath)>>> {
    let home: HermesPath = run.function("hermes_constants:get_hermes_home", ()).await?;
    let home = resolve(&home.path);
    let name: Option<Value> = run.known_field("_primary_profile_name").await?;
    let name = name.filter(is_true).unwrap_or_else(|| "default".into());
    let mut homes = vec![(name, home)];
    if run.is_on("config.multiplex_profiles").await? {
        for row in reserved(run).await?.into_iter().flatten() {
            let (name, home) = row.items;
            let home = resolve(&folder(&home));
            if homes.iter().all(|(_, known)| *known != home) {
                homes.push((name, home));
            }
        }
    }
    let homes = homes.into_iter().map(|(name, home)| Tuple {
        items: (name, HermesPath { path: home }),
    });
    Ok(homes.collect())
}

/// Reserves a profile in another thread. When somebody cancels this task, the thread stops first, and a profile that it
/// already took becomes free again.
async fn reserve(run: &Live<'_>, name: &Value, home: &Path) -> Done<()> {
    let ownership = run.other(OWNERSHIP);
    let had_it = ownership.says("owns", [path(home)]).await?;
    let cancel = must(run.made_by("threading:Event", ()).await?)?;
    let work = Object::name(&format!("{MODULE}:reserve_profile_home"));
    let thread = run.other("asyncio:to_thread");
    let worker = thread.later("", (work, run, name, path(home), &cancel));
    let worker = start(worker.await?).await?;
    let shield = "asyncio:shield";
    let Err(error) = run.function::<Value>(shield, [&worker]).await else {
        return Ok(());
    };
    if !error.is_cancel() {
        return Err(error);
    }
    tell(&cancel, "set", ()).await?;
    while !worker.says("done", ()).await? {
        let items = Set {
            items: vec![&worker],
            is_frozen: false,
        };
        match run.function::<Value>("asyncio:wait", [items]).await {
            Err(error) if !error.is_cancel() => return Err(error),
            _ => {}
        }
    }
    let is_done =
        !worker.says("cancelled", ()).await? && worker.make("exception", ()).await?.is_none();
    if is_done && !had_it {
        let release = own(run, "release_profile_home");
        release.call::<()>("", (run, path(home))).await?;
    }
    Err(error)
}
