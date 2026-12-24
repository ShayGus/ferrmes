//! How this program says that it lives, and the end of the chats that a dead program left open.

use std::collections::BTreeSet;

use serde_json::{Value, json};
use tracing::{debug, info};

use super::{server, sessions_of_program};
use crate::gateway::{
    commands::step::{Step, except},
    rules::{
        Rule,
        live::Live,
        values::{Plain, Tuple, is_true, to_text},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.session_reaper:_reaper_hostname", |call| {
        computer(&Live::name(&call, "os:uname")).await
    }),
    function!(
        "tui_gateway.session_reaper:_backend_id_for_this_process",
        |call| {
            let any = Live::name(&call, "tui_gateway.server:_current_profile_name");
            own_name(&any).await
        }
    ),
    function!("tui_gateway.session_reaper:_gateway_started_at", |call| {
        start(&Live::name(&call, "tui_gateway.server:_gateway_started_at")).await
    }),
    function!(
        "tui_gateway.session_reaper:_refresh_backend_heartbeat",
        |call| {
            let any = Live::name(&call, "tui_gateway.server:_persistence_for");
            beat(&any).await.map(|()| Value::Null)
        }
    ),
    function!(
        "tui_gateway.session_reaper:_session_orphan_reaper_enabled",
        |call| {
            let any = Live::name(&call, "tui_gateway.server:_load_cfg");
            except(may_sweep(&any).await).map(|may| may.unwrap_or(true))
        }
    ),
    function!(
        "tui_gateway.session_reaper:_sweep_orphaned_session_rows",
        |call| {
            let any = Live::name(&call, "tui_gateway.server:_persistence_for");
            sweep(&any).await.map(|ended| json!(ended))
        }
    ),
];

async fn computer(uname: &Live<'_>) -> Step<Value> {
    uname.part_of("", ()).await?.field("nodename").await
}

/// The name of this program in the database. A later program with the same number has another name.
async fn own_name(any: &Live<'_>) -> Step<String> {
    let profile: String = server(any, "_current_profile_name").call("", ()).await?;
    let computer: String = server(any, "_reaper_hostname").call("", ()).await?;
    let number: u32 = server(any, "os.getpid").call("", ()).await?;
    let start: String = server(any, "_BACKEND_NONCE").field("").await?;
    Ok(format!("{profile}@{computer}:{number}:{start}"))
}

async fn start(own: &Live<'_>) -> Step<Value> {
    if let Some(start) = own.known_field::<Value>("_t").await?
        && !start.is_null()
    {
        return Ok(start);
    }
    let now: Value = own.function("time:time", ()).await?;
    own.set("_t", &now).await?;
    Ok(now)
}

/// Writes that this program lives.
async fn beat(open: &Live<'_>) -> Step<()> {
    let Some(db) = server(open, "_get_db").make("", ()).await? else {
        return Ok(());
    };
    let work = async {
        let store = open.open("", [db], json!({})).await?;
        let wrote = async {
            let own = server(open, "_backend_id_for_this_process");
            let named = json!({
                "backend_id": own.call::<Value>("", ()).await?,
                "pid": server(open, "os.getpid").call::<Value>("", ()).await?,
                "started_at": server(open, "_gateway_started_at").call::<Value>("", ()).await?,
                "profile": server(open, "_current_profile_name").call::<Value>("", ()).await?,
                "host": server(open, "_reaper_hostname").call::<Value>("", ()).await?,
            });
            let write = "maintenance.register_backend_heartbeat";
            store.object()?.call_named::<Value>(write, (), named).await
        };
        let wrote = wrote.await;
        store.leave(wrote).await
    };
    if let Err(error) = except(work.await)? {
        debug!("backend heartbeat refresh failed: {error}");
    }
    Ok(())
}

/// The setting `dashboard.startup_orphan_sweep`. Without it, the answer is yes.
async fn may_sweep(load: &Live<'_>) -> Step<bool> {
    let Plain(config) = load.call("", ()).await?;
    let Some(setting) = config["dashboard"].get("startup_orphan_sweep") else {
        return Ok(true);
    };
    let named = json!({"default": true});
    server(load, "is_truthy_value")
        .call_named("", [setting], named)
        .await
}

/// Ends the chats of a program that is dead. Only an old chat that no living program can have counts.
async fn sweep(open: &Live<'_>) -> Step<Vec<String>> {
    let age: f64 = server(open, "_SESSION_TTL_S").field("").await?;
    let db = server(open, "_get_db").make("", ()).await?;
    let Some(db) = db.filter(|_| age > 0.0) else {
        return Ok(Vec::new());
    };
    let mut living = BTreeSet::new();
    for (id, session) in sessions_of_program(open).await? {
        living.insert(id);
        if let Some(agent) = session.make("get", ["agent"]).await?
            && let Some(id) = agent.known_field::<Value>("session_id").await?
        {
            living.extend(to_text(&id).filter(|_| is_true(&id)));
        }
        let key: Value = session.call("get", ["session_key"]).await?;
        living.extend(to_text(&key).filter(|_| is_true(&key)));
    }
    let living: Vec<_> = living.into_iter().filter(|id| !id.is_empty()).collect();
    let store = open.open("", [db], json!({})).await?;
    let ended = async {
        let named = json!({
            "max_idle_seconds": server(open, "_SESSION_TTL_S"),
            "sources": server(open, "_ORPHAN_SWEEP_SOURCES"),
            "exclude_ids": Tuple { items: living }, "exclude_pinned": true,
        });
        let sweep = "maintenance.sweep_orphaned_sessions";
        let ended = store.object()?.part_of_named(sweep, (), named).await?;
        open.function::<Vec<String>>("builtins:list", [ended]).await
    };
    let ended = ended.await;
    let ended = store.leave(ended).await?;
    if !ended.is_empty() {
        info!(
            "Closed {} orphaned session row(s) from a previous gateway process (startup_orphan_reap): {}",
            ended.len(),
            ended.join(", ")
        );
    }
    Ok(ended)
}
