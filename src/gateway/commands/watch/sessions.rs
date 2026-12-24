//! Which chats and projects changed, for the messages `sessions.changed` and `projects.changed`.

use std::{collections::BTreeSet, path::Path};

use serde_json::{Map, Value, json};

use super::{
    files::{identity, profiles},
    hermes, list_of, number_of_message, server, text,
};
use crate::gateway::{
    commands::step::{Step, except, new},
    rules::{
        Rule,
        live::Live,
        values::{HermesPath, Tuple},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.change_watcher:_db_content_sig", |call| {
        let path: HermesPath = call.get("db_path")?;
        let store = Store {
            cache: Live::argument(&call, "cache"),
            read: Live::argument(&call, "read"),
            other: Other::Function(Live::argument(&call, "fallback")),
        };
        store.state(&path.path).await
    }),
    function!("tui_gateway.change_watcher:_session_rows_sig", |call| {
        let path: HermesPath = call.get("db_path")?;
        let any = Live::name(&call, "persistence_assembly:open_persistence_reader");
        rows(&any, &path.path, &call.get("mtime")?).await
    }),
    function!(
        "tui_gateway.change_watcher:_session_db_content_sig",
        |call| {
            let path: HermesPath = call.get("db_path")?;
            let any = Live::name(&call, "tui_gateway.server:_sessions_db_sig_cache");
            chats(&any, &path.path).await
        }
    ),
    function!("tui_gateway.change_watcher:_settled_mtime", |call| {
        let time: Option<i64> = call.get("mtime")?;
        settled(&Live::name(&call, "tui_gateway.server:_RACY_MTIME"), time).await
    }),
    function!("tui_gateway.change_watcher:_sessions_sig", |call| {
        let any = Live::name(&call, "persistence_assembly:store_location");
        all_chats(&any).await
    }),
    function!(
        "tui_gateway.change_watcher:_seed_sessions_fingerprints",
        |call| { seed(&Live::argument(&call, "sigs")).await }
    ),
    function!(
        "tui_gateway.change_watcher:_sessions_changed_payload",
        |call| {
            let [before, after] = ["before", "after"].map(|name| Live::argument(&call, name));
            tell_chats(&before, &after).await
        }
    ),
    function!(
        "tui_gateway.change_watcher:_projects_changed_payload",
        |call| {
            let any = Live::name(&call, "tui_gateway.server:_change_notice_log");
            tell_projects(&any, &call.get("before")?, &call.get("after")?).await
        }
    ),
];

/// A signature from the time of a file and not from its content.
const OF_TIME: &str = "mtime-fallback";

/// The state of a database, which is read again only after a change of its files.
pub(super) struct Store<'a> {
    pub(super) cache: Live<'a>,
    /// `(path, time)` gives the state, and whether it is only a replacement.
    pub(super) read: Live<'a>,
    pub(super) other: Other<'a>,
}

/// What counts as the state of a database that nobody can read.
pub(super) enum Other<'a> {
    Function(Live<'a>),
    Nothing,
    /// The time of the last change.
    Time,
}

impl Store<'_> {
    pub(super) async fn state(&self, path: &Path) -> Step<Value> {
        let (cache, key) = (&self.cache, text(path));
        let file = identity(path);
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let log = path.with_file_name(format!("{name}-wal"));
        let items = (hermes(path), hermes(log));
        let time: Option<i64> = server(cache, "_newest_mtime_ns")
            .call("", [Tuple { items }])
            .await?;
        let stamp = json!(Tuple {
            items: (&file, time)
        });
        let known = cache.make("get", [&key]).await?;
        if let Some(known) = &known
            && cache
                .function("operator:eq", (known.item(0).await?, &stamp))
                .await?
        {
            return Ok(json!(known.item(1).await?));
        }
        if file.is_none() {
            let items = (stamp, Value::Null, true);
            cache.put("", key, Tuple { items }).await?;
            return Ok(Value::Null);
        }
        // A change in the same moment can be missing in what comes now, so the time is judged before.
        let settled: Value = json!(server(cache, "_settled_mtime").make("", [time]).await?);
        let read = async {
            let found = self.read.part_of("", (hermes(path), time)).await?;
            Ok((json!(found.item(0).await?), found.value(1).await?))
        };
        let read: Option<(Value, Value)> = except(read.await)?.ok();
        let (state, is_other) = if let Some(found) = read {
            found
        } else {
            if let Some(known) = &known
                && !known.value::<bool>(2).await?
            {
                return Ok(json!(known.item(1).await?));
            }
            let other = match &self.other {
                Other::Function(other) => json!(other.make("", [time]).await?),
                Other::Nothing => Value::Null,
                Other::Time => of_time(&time.into()),
            };
            (other, true.into())
        };
        let stamp = Tuple {
            items: (file, settled),
        };
        let items = (stamp, &state, is_other);
        cache.put("", key, Tuple { items }).await?;
        Ok(state)
    }
}

fn of_time(time: &Value) -> Value {
    json!({"$tuple": [OF_TIME, time]})
}

async fn chats(any: &Live<'_>, path: &Path) -> Step<Value> {
    let store = Store {
        cache: any.clone(),
        read: server(any, "_session_rows_sig"),
        other: Other::Time,
    };
    store.state(path).await
}

/// The state of the list of the chats in a database.
async fn rows(open: &Live<'_>, path: &Path, time: &Value) -> Step<Value> {
    let store = open.open("", [hermes(path)], json!({})).await?;
    let found = async {
        let store = store.object()?;
        let quick = json!({"busy_timeout_s": 0.05});
        let count = "maintenance.session_projection_revision";
        let count: Value = store.call_named(count, (), quick.clone()).await?;
        if !count.is_null() {
            // Another file can have the same count, so the file is a part of the state.
            let state = json!({"$tuple": ["revision", identity(path), count]});
            return Ok((state, false));
        }
        let all = "maintenance.session_projection_digest";
        let all = store.make_named(all, (), quick).await?;
        // A database without a list of chats that anybody can read: each change of the file counts.
        Ok(all.map_or_else(|| (of_time(time), true), |all| (json!(all), false)))
    };
    let found = found.await;
    let items = store.leave(found).await?;
    Ok(json!(Tuple { items }))
}

/// The time, if it is old enough that the next change cannot have the same one.
async fn settled(fresh: &Live<'_>, time: Option<i64>) -> Step<Value> {
    if let Some(time) = time
        && !fresh.function("utils:mtime_is_racy", [time]).await?
    {
        return Ok(time.into());
    }
    Ok(json!(fresh))
}

async fn all_chats(locate: &Live<'_>) -> Step<Value> {
    let mut states = Map::new();
    for (name, home) in profiles(locate).await? {
        let named = json!({"home": hermes(home)});
        let scope = new("persistence_assembly:profile_scope", (), named);
        let store: Option<HermesPath> = locate.call("", [scope]).await?;
        let state: Value = match &store {
            Some(store) => {
                let state = server(locate, "_session_db_content_sig");
                json!(state.make("", [store]).await?)
            }
            None => Value::Null,
        };
        let file = store.as_ref().and_then(|store| identity(&store.path));
        let named = json!({"db_path": store, "db_identity": file, "sig": state});
        let class = "tui_gateway.change_notice_log:ProfileSessionSig";
        states.insert(name, new(class, (), named));
    }
    Ok(Value::Object(states))
}

/// Reads the rows one time at the start, so that the first change has a comparison.
async fn seed(states: &Live<'_>) -> Step<Value> {
    let states = list_of(states, states.part_of("values", ()).await?).await?;
    for index in 0..states.length().await? {
        let seed = "tui_gateway.change_notice_log:seed_session_baseline";
        states
            .function::<Value>(seed, [states.item(index).await?])
            .await?;
    }
    Ok(Value::Null)
}

/// The names in one of the dictionaries or in both, in the order of the alphabet.
async fn names(before: &Live<'_>, after: &Live<'_>) -> Step<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    for states in [before, after] {
        let own: Vec<String> = states.function("builtins:list", [states]).await?;
        names.extend(own);
    }
    Ok(names)
}

async fn tell_chats(before: &Live<'_>, after: &Live<'_>) -> Step<Value> {
    let mut changes: Vec<Map<String, Value>> = Vec::new();
    for name in names(before, after).await? {
        let old = before.make("get", [&name]).await?;
        let state = after.make("get", [&name]).await?;
        if before.function("operator:eq", (&old, &state)).await? {
            if let (Some(old), Some(state)) = (&old, &state) {
                state.call::<Value>("inherit_baseline", [old]).await?;
            }
            continue;
        }
        if let (None, Some(state)) = (&old, &state)
            && state.child("sig").await?.is_none()
        {
            state.set("fingerprints", json!({})).await?;
            continue;
        }
        let log = server(before, "_change_notice_log");
        let compare = "tui_gateway.change_notice_log:diff_profile_sessions";
        let change = before.function(compare, (name, old, state, log)).await?;
        changes.extend::<Option<_>>(change);
    }
    if changes.is_empty() {
        return Ok(Value::Null);
    }
    let needs_all = changes.iter().all(|change| change["full_refresh"] == true);
    let names: Vec<_> = changes.iter().map(|change| &change["profile"]).collect();
    let mut told = json!({
        "profiles": names,
        "changes": changes,
        "broadcast_id": number_of_message(before, "_sessions_broadcast_count").await?,
    });
    if needs_all {
        told["full_refresh"] = true.into();
    }
    Ok(told)
}

async fn tell_projects(
    log: &Live<'_>,
    before: &Map<String, Value>,
    after: &Map<String, Value>,
) -> Step<Value> {
    let names: BTreeSet<_> = before.keys().chain(after.keys()).collect();
    let moved = names
        .into_iter()
        .filter(|name| before.get(*name) != after.get(*name));
    let moved: Vec<_> = moved.collect();
    if moved.is_empty() {
        return Ok(Value::Null);
    }
    let mut numbers = Map::new();
    for name in &moved {
        let number = log.call("next_projects_seq", [name]).await?;
        numbers.insert((*name).clone(), number);
    }
    Ok(json!({
        "profiles": moved, "profile_seqs": numbers, "full_refresh": true,
        "broadcast_id": number_of_message(log, "_projects_broadcast_count").await?,
    }))
}
