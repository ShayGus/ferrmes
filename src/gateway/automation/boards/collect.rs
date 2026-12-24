//! One look at all boards for news. It takes each piece of news one time for each subscription.

use std::collections::HashSet;

use serde_json::{Value, json};

use super::{KEPT, board_module, default_board, route::names_in};
use crate::gateway::{
    access::{
        ask::{Done, except},
        dictionary::Dictionary,
    },
    busy::values,
    delivery::objects::fields_of,
    python::{repr, str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{Object, Set, is_true, members},
    },
    turn::tools::{attributes, or_nothing, set_all, tell},
};

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.kanban_watchers_notifier:_Collector.__init__",
        |call, notifier_profile: Value, gc_due: bool, gc_retention_days: Value| async {
            let own = Live::argument(call, "self");
            let run = Live::argument(call, "runner");
            let has_lock: bool = run.call("_owns_kanban_dispatcher_lock", ()).await?;
            let (profiles, apps) = served(&run, &notifier_profile).await?;
            let others = match run.child("_profile_adapters").await? {
                Some(others) => json!(others),
                None => json!({}),
            };
            let rows = [
                ("runner", json!(run)),
                ("kb", json!(Object::argument("kb"))),
                ("notifier_profile", notifier_profile),
                ("gc_due", gc_due.into()),
                ("gc_retention_days", gc_retention_days),
                ("deliveries", json!([])),
                ("include_unowned", has_lock.into()),
                ("profile_adapters", others),
                ("notifier_profiles", json!(set(profiles))),
                ("active_platforms", json!(set(apps))),
            ];
            set_all(&own, &rows).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.kanban_watchers_notifier:_Collector.collect",
        |call| async { collect(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.kanban_watchers_notifier:_Collector._board_has_subs",
        |call, slug: Value| async {
            let own = Live::argument(call, "self");
            let count = own.other("hermes_cli.kanban_db_notify:count_notify_subs");
            let named = json!({
                "board": slug,
                "notifier_profiles": own.part("notifier_profiles").await?,
                "include_unowned": own.field::<Value>("include_unowned").await?,
            });
            let count = count.call_named::<Value>("", (), named).await;
            let label = str_of(&slug);
            match except(count)? {
                Err(error) => {
                    tracing::debug!(
                        "kanban notifier: read-only subscription probe failed for board {label} \
                         ({}); falling back to writable open",
                        error.text()
                    );
                    Ok(true)
                }
                Ok(count) if count == 0 => {
                    tracing::debug!(
                        "kanban notifier: board {label} has no subscriptions of this gateway; \
                         skipping open"
                    );
                    Ok(false)
                }
                Ok(_) => Ok(true),
            }
        }
    ),
    flow!(
        "gateway.kanban_watchers_notifier:_Collector._gc_stale_subs",
        |call, slug: Value| async {
            let own = Live::argument(call, "self");
            let days: Value = own.field("gc_retention_days").await?;
            let purge = own.other("hermes_cli.kanban_db_notify:purge_stale_done_notify_subs");
            let named = json!({"max_age_days": days});
            let purged = purge.call_named::<Value>("", [Object::argument("conn")], named);
            let (label, days) = (str_of(&slug), str_of(&days));
            match except(purged.await)? {
                Ok(count) if is_true(&count) => tracing::info!(
                    "kanban notifier: purged {} stale done/blocked-task subscription(s) on board \
                     {label} (retention {days}d)",
                    str_of(&count)
                ),
                Ok(_) => {}
                Err(error) => tracing::debug!(
                    "kanban notifier: stale-sub GC failed for board {label}: {}",
                    error.text()
                ),
            }
            Ok(())
        }
    )
    .keeps(&["conn", "self"]),
    flow!(
        "gateway.kanban_watchers_notifier:_Collector._claim_for_sub",
        |call, slug: Value| async {
            let own = Live::argument(call, "self");
            claim(
                &own,
                &Live::argument(call, "conn"),
                &slug,
                &Live::argument(call, "sub"),
            )
            .await
        }
    )
    .keeps(&["conn", "self", "sub"]),
    flow!(
        "gateway.kanban_watchers_notifier:_Collector.collect_board",
        |call, slug: Value| async { collect_board(&Live::argument(call, "self"), &slug).await }
    ),
    flow!(
        "gateway.kanban_watchers_notifier:_notifier_collect",
        |call, notifier_profile: Value, gc_due: Value, gc_retention_days: Value| async {
            let run = Live::argument(call, "runner");
            let named = json!({
                "notifier_profile": notifier_profile,
                "gc_due": gc_due,
                "gc_retention_days": gc_retention_days,
            });
            let new = run.other("gateway.kanban_watchers_notifier:_Collector");
            let args = (&run, Object::argument("kb"));
            let look = new.part_of_named("", args, named).await?;
            look.make("collect", ()).await
        }
    )
    .keeps(&["kb", "runner"]),
];

fn set(items: Vec<Value>) -> Set<Value> {
    Set {
        items,
        is_frozen: false,
    }
}

/// The profiles that this gateway serves, and its apps. The exact check comes later, before the news goes out.
async fn served(run: &Live<'_>, own: &Value) -> Done<(Vec<Value>, Vec<Value>)> {
    let mut profiles = vec![own.clone()];
    let mut add = |name: Value| {
        if !profiles.contains(&name) {
            profiles.push(name);
        }
    };
    let mut apps = names_in(&run.part("adapters").await?).await?;
    let first = apps.len();
    if let Some(others) = run.child("_profile_adapters").await? {
        let names: Vec<Value> = others.function("builtins:list", [&others]).await?;
        for name in names {
            let label = strip(&str_of(&name)).to_owned();
            if !label.is_empty() {
                add(label.into());
            }
            if let Some(others) = others.make("get", [name]).await? {
                apps.extend(names_in(&others).await?);
            }
        }
    }
    if let Some(config) = run.child("config").await?
        && is_true(&attributes(&config, ["multiplex_profiles"]).await?[0])
    {
        let routes = config.part("profile_routes").await?;
        let names = ["profile", "enabled", "platform"];
        let routes: Vec<(Value, Value, Value)> = fields_of(&routes, &names).await?;
        for (profile, is_enabled, app) in routes {
            let app = app.as_str().unwrap_or_default();
            if is_true(&is_enabled) && apps[..first].iter().any(|name| name == app) {
                add(profile);
            }
        }
    }
    let mut seen = HashSet::new();
    apps.retain(|name| seen.insert(name.clone()));
    Ok((profiles, apps.into_iter().map(Value::from).collect()))
}

async fn collect<'a>(own: &Live<'a>) -> Done<Live<'a>> {
    let found = own.part("deliveries").await?;
    if !own.is_on("active_platforms").await? {
        tracing::debug!("kanban notifier: no connected adapters; skipping tick");
        return Ok(found);
    }
    let boards = own.part("kb").await?;
    let look = async {
        let mut seen = HashSet::new();
        let list = "gateway.kanban_watchers_notifier:_list_boards";
        for board in own.function::<Vec<Dictionary>>(list, [&boards]).await? {
            let name = match board.some("slug") {
                Some(name) => name.clone(),
                None => default_board(&boards).await?,
            };
            let label = str_of(&name);
            let path = file_of(&boards, &board, &name).await;
            let path = except(path)?.unwrap_or_else(|_| format!("slug:{label}"));
            // The environment can give all boards the same file.
            if !seen.insert(path.clone()) {
                tracing::debug!(
                    "kanban notifier: skipping duplicate board slug {label} for DB {path}"
                );
                continue;
            }
            tell(own, "collect_board", [name]).await?;
        }
        Ok(())
    };
    let module = board_module(own).await?;
    // `gateway.kanban_watchers_notifier:_pin_first` of Hermes.
    module
        .within("pin_first_board_resolution", (), look)
        .await?;
    Ok(found)
}

async fn file_of(boards: &Live<'_>, board: &Dictionary, name: &Value) -> Done<String> {
    let path = match board.some("db_path") {
        Some(path) => {
            let path = boards.other("pathlib:Path").part_of("", [path]).await?;
            path.part_of("expanduser", ()).await?
        }
        None => boards.part_of("kanban_db_path", [name]).await?,
    };
    let path = path.part_of("resolve", ()).await?;
    path.function("builtins:str", [&path]).await
}

async fn collect_board(own: &Live<'_>, name: &Value) -> Done<()> {
    if !own.says("_board_has_subs", [name]).await? {
        return Ok(());
    }
    let label = str_of(name);
    let connect = own.other("hermes_cli.kanban_db_connect:connect");
    let open = connect.part_of_named("", (), json!({"board": name})).await;
    let open = match except(open)? {
        Ok(open) => open,
        Err(error) => {
            let text = error.text();
            tracing::debug!("kanban notifier: cannot open board {label}: {text}");
            return Ok(());
        }
    };
    let done = collect_from(own, &open, name).await;
    open.make("close", ()).await?;
    done
}

async fn collect_from(own: &Live<'_>, open: &Live<'_>, name: &Value) -> Done<()> {
    let label = str_of(name);
    if own.is_on("gc_due").await? {
        tell(own, "_gc_stale_subs", (open, name)).await?;
    }
    let list = own.other("hermes_cli.kanban_db_notify:list_notify_subs");
    let named = json!({
        "notifier_profiles": own.part("notifier_profiles").await?,
        "include_unowned": own.field::<Value>("include_unowned").await?,
    });
    let subs = match list.make_named("", [open], named).await? {
        Some(subs) => subs.items().await?,
        None => Vec::new(),
    };
    if subs.is_empty() {
        tracing::debug!("kanban notifier: board {label} has no subscriptions");
    }
    for sub in subs {
        let claim = async {
            if let Some(news) = own.make("_claim_for_sub", (open, name, &sub)).await? {
                tell(own, "deliveries.append", [news]).await?;
            }
            Ok(())
        };
        // One bad subscription must not stop the others.
        if let Err(error) = except(claim.await)? {
            let [task]: [Value; 1] = values(&sub, &["task_id"]).await?;
            tracing::warn!(
                "kanban notifier: subscription for {} on board {label} failed: {}",
                str_of(&task),
                error.text()
            );
        }
    }
    Ok(())
}

/// Takes the news for one subscription, so nobody else sends it.
async fn claim(own: &Live<'_>, open: &Live<'_>, name: &Value, sub: &Live<'_>) -> Done<Value> {
    let row: Dictionary = sub.field("").await?;
    let app = or_nothing(&row.value("platform")).to_lowercase();
    let task = str_of(&row.value("task_id"));
    let apps: Value = own.field("active_platforms").await?;
    let has_app = members(&apps).is_some_and(|apps| apps.contains(&app.as_str().into()));
    if !has_app {
        let app = if app.is_empty() { "<missing>" } else { &app };
        tracing::debug!(
            "kanban notifier: subscription for {task} on {app} skipped; adapter not connected"
        );
        return Ok(Value::Null);
    }
    let platform = own
        .other("gateway.config:Platform")
        .part_of("", [&app])
        .await?;
    let [profile] = attributes(own, ["notifier_profile"]).await?;
    let owner = row.some("notifier_profile").cloned().unwrap_or(profile);
    let run = own.part("runner").await?;
    let find = "gateway.kanban_watchers_notifier:_adapter_for_subscription";
    if run
        .made_by(find, (&run, platform, sub, owner))
        .await?
        .is_none()
    {
        let warn = "gateway.kanban_watchers_notifier:_warn_anchorless_thread_sub_once";
        run.function::<()>(warn, (sub, app)).await?;
        return Ok(Value::Null);
    }
    let claim = own.other("hermes_cli.kanban_db_notify:claim_unseen_events_for_sub");
    let kinds = Object::name("gateway.kanban_watchers_notifier:TERMINAL_KINDS");
    let named = json!({
        "task_id": row.value("task_id"),
        "platform": row.value("platform"),
        "chat_id": row.value("chat_id"),
        "thread_id": or_nothing(&row.value("thread_id")),
        "kinds": kinds,
    });
    let found = claim.part_of_named("", [open], named).await?;
    let events = found.item(2).await?;
    let has_news = match &events {
        Some(events) => events.is_true().await?,
        None => false,
    };
    if !has_news {
        return Ok(Value::Null);
    }
    let (old, now): (Value, Value) = (found.value(0).await?, found.value(1).await?);
    let boards = own.part("kb").await?;
    let row = boards
        .make("get_task", (open, row.value("task_id")))
        .await?;
    tracing::debug!(
        "kanban notifier: claimed event(s) for {task} on board {} cursor {}→{}",
        str_of(name),
        repr(&old),
        repr(&now)
    );
    Ok(json!({
        "sub": sub, "old_cursor": old, "cursor": now, "events": events, "task": row, "board": name,
    }))
}
