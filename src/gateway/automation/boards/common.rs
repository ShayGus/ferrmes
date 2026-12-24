//! Small steps that the news and the start of workers share.

use serde_json::{Value, json};

use super::{KEPT, default_board};
use crate::gateway::{
    access::{
        ask::{Done, except, is_a},
        dictionary::Dictionary,
    },
    busy::made,
    python::{repr, whole_number},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{Object, Tuple, is_true},
    },
    turn::tools::{each_of, is_dict, quiet, tell},
};

const FRESH: &str = "gateway.kanban_watchers_common:_run_in_fresh_context";
const LIST: &str = "gateway.kanban_watchers_common:_list_boards";
const LOAD: &str = "hermes_cli.config:load_config";
/// How many tasks one pass splits into smaller ones.
const PER_PASS: i64 = 3;
/// How many days a subscription lives after its task is done.
const KEEP_DAYS: i64 = 30;

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(FRESH, |call| async {
        // Without the settings of a request, the guard of the database takes this work for its own.
        let work = Live::argument(call, "func");
        let context = work.other("contextvars:Context").part_of("", ()).await?;
        let args = each_of(&Live::argument(call, "args")).await?;
        let args: Vec<_> = [json!(work)].into_iter().chain(args).collect();
        context.make("run", args).await
    })
    .keeps(KEPT),
    flow!(
        "gateway.kanban_watchers_common:_to_thread_process_service",
        |call| async {
            let work = Live::argument(call, "func");
            let args = each_of(&Live::argument(call, "args")).await?;
            let work = [json!(Object::name(FRESH)), json!(work)];
            let args: Vec<_> = work.into_iter().chain(args).collect();
            Live::name(call, "asyncio:to_thread").make("", args).await
        }
    )
    .keeps(KEPT),
    flow!(LIST, |call| async {
        let boards = Live::argument(call, "kb");
        let named = json!({"include_archived": false});
        let all = boards.make_named("list_boards", (), named).await;
        if let Ok(all) = except(all)? {
            return Ok(json!(all));
        }
        let first = default_board(&boards).await?;
        let first = boards.make("read_board_metadata", [first]).await?;
        Ok(json!([first]))
    })
    .keeps(KEPT),
    flow!(
        "gateway.kanban_watchers_common:_board_slugs",
        |call| async {
            let boards = Live::argument(call, "kb");
            let all: Vec<Dictionary> = boards.function(LIST, [&boards]).await?;
            let mut names = Vec::new();
            for board in all {
                names.push(match board.some("slug") {
                    Some(name) => name.clone(),
                    None => default_board(&boards).await?,
                });
            }
            Ok(names)
        }
    )
    .keeps(KEPT),
    plain!(
        "gateway.kanban_watchers_common:_cap_int",
        &[],
        |call, raw: Value| cap(&raw)
    ),
    plain!(
        "gateway.kanban_watchers_common:_positive_int_setting",
        &[],
        |call, kanban_cfg: Dictionary, key: String| cap_at_start(&kanban_cfg, &key)
    ),
    flow!(
        "gateway.kanban_watchers_common:_resolve_auto_decompose_settings",
        |call| async {
            let load = Live::argument(call, "load_config");
            let Ok(all) = except(load.make("", ()).await)? else {
                return Ok(Tuple {
                    items: (false, PER_PASS),
                });
            };
            let settings = match all {
                Some(all) => section(&all).await?,
                None => Dictionary::default(),
            };
            let count = settings.some("auto_decompose_per_tick");
            let count = count.map_or(Some(PER_PASS), whole_number);
            let is_wanted = settings.named("auto_decompose").is_none_or(is_true);
            Ok(Tuple {
                items: (is_wanted, count.unwrap_or(PER_PASS).max(1)),
            })
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.kanban_watchers_common:_gc_retention_days",
        |call| async {
            let days = keep_days(&Live::name(call, LOAD)).await;
            Ok(except(days)?.ok().flatten().unwrap_or(KEEP_DAYS))
        }
    ),
    flow!(
        "gateway.kanban_watchers_common:_kanban_dispatch_allowed",
        |call| async {
            let check = Live::name(call, "agent.estop:check_paused");
            let logger = Object::name("gateway.kanban_watchers_common:logger");
            match check.says("", ("kanban", logger)).await {
                Err(error) if is_a(&check, &error, &["builtins:ImportError"]).await? => Ok(true),
                is_paused => Ok(!is_paused?),
            }
        }
    ),
    flow!(
        "gateway.kanban_watchers_common:_acquire_singleton_lock",
        |call, lock_path: Value| async {
            let near = Live::name(call, "gateway.status:_try_acquire_file_lock");
            lock(&near, &lock_path).await
        }
    ),
    flow!(
        "gateway.kanban_watchers_common:_release_singleton_lock",
        |call| async {
            let Some(handle) = Live::optional(call, "handle") else {
                return Ok(());
            };
            let release = handle.other("gateway.status:_release_file_lock");
            quiet(release.make("", [&handle]).await)?;
            quiet(handle.make("close", ()).await)?;
            Ok(())
        }
    )
    .keeps(KEPT),
];

/// A limit of the settings. It is a whole number of 1 or more.
pub(super) fn cap(raw: &Value) -> Option<i64> {
    whole_number(raw).filter(|value| *value >= 1)
}

/// The same with a line in the log, for the start of the gateway.
pub(super) fn cap_at_start(settings: &Dictionary, key: &str) -> Option<i64> {
    let raw = settings.value(key);
    let value = cap(&raw);
    match value {
        Some(value) => tracing::info!("kanban dispatcher: {key}={value}"),
        None if raw.is_null() => {}
        None => tracing::warn!(
            "kanban dispatcher: invalid kanban.{key}={} (must be an integer >= 1); ignoring",
            repr(&raw)
        ),
    }
    value
}

/// The settings of the board in all settings.
pub(super) async fn section(all: &Live<'_>) -> Done<Dictionary> {
    if !is_dict(all).await? {
        return Ok(Dictionary::default());
    }
    all.call("get", ("kanban", json!({}))).await
}

async fn keep_days(load: &Live<'_>) -> Done<Option<i64>> {
    let settings = match load.make("", ()).await? {
        Some(all) => all.call::<Value>("get", ["kanban"]).await?,
        None => Value::Null,
    };
    let settings = Dictionary::or_empty(Some(&settings));
    let days = settings.named("done_sub_retention_days");
    Ok(days.map_or(Some(KEEP_DAYS), whole_number))
}

type Lock<'a> = Tuple<(Option<Live<'a>>, &'static str)>;

/// Only one gateway of the computer starts workers. The lock ends with the program that has it.
async fn lock<'a>(near: &Live<'a>, path: &Value) -> Done<Lock<'a>> {
    let without = |state| Tuple {
        items: (None, state),
    };
    let path: String = near.function("builtins:str", [path]).await?;
    let open = async {
        let folder = made("os.path:dirname", &[&path]);
        let make = near.other("os:makedirs");
        let named = json!({"exist_ok": true});
        make.make_named("", [folder], named).await?;
        let named = json!({"encoding": "utf-8"});
        let open = near.other("builtins:open");
        open.part_of_named("", (&path, "a+"), named).await
    };
    let handle = match open.await {
        Err(error) if is_a(near, &error, &["builtins:OSError"]).await? => {
            return Ok(without("unavailable"));
        }
        handle => handle?,
    };
    if !near.says("", [&handle]).await? {
        tell(&handle, "close", ()).await?;
        return Ok(without("contended"));
    }
    Ok(Tuple {
        items: (Some(handle), "held"),
    })
}
