//! One pass over all boards: it starts workers for the tasks that are ready.

use serde_json::{Value, json};

use super::{KEPT, board_module};
use crate::gateway::{
    access::{
        ask::{Done, except, is_a},
        dictionary::Dictionary,
    },
    python::str_of,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Items, Tuple, is_true, members},
    },
    turn::tools::{attributes, quiet},
};

const CORRUPT: [&str; 2] = ["file is not a database", "database disk image is malformed"];
const SCOPE: &str = "gateway.kanban_watchers_dispatcher:_default_profile_secret_scope";
const CONNECT: &str = "hermes_cli.kanban_db_connect:connect";
const NAMES: &str = "gateway.kanban_watchers_dispatcher:_board_slugs";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.kanban_watchers_dispatcher:_KanbanDispatcher.__init__",
        |call| async {
            let own = Live::argument(call, "self");
            own.set("kb", Live::argument(call, "kb")).await?;
            own.set("settings", Live::argument(call, "settings"))
                .await?;
            own.set("disabled_corrupt_boards", json!({})).await?;
            own.set("_cap_read_warned", false).await
        }
    )
    .keeps(&["kb", "self", "settings"]),
    flow!(
        "gateway.kanban_watchers_dispatcher:_KanbanDispatcher._board_slugs",
        |call| async {
            let boards = Live::argument(call, "self").part("kb").await?;
            boards.function::<Vec<Value>>(NAMES, [&boards]).await
        }
    ),
    flow!(
        "gateway.kanban_watchers_dispatcher:_KanbanDispatcher.board_db_fingerprint",
        |call, slug: Value| async { fingerprint(&Live::argument(call, "self"), &slug).await }
    ),
    flow!(
        "gateway.kanban_watchers_dispatcher:_KanbanDispatcher.is_corrupt_board_db_error",
        |call| async {
            let error = Live::argument(call, "exc");
            let corrupt = "hermes_cli.kanban_db_connect:KanbanDbCorruptError";
            if error.is_one_of(&[corrupt]).await? {
                return Ok(true);
            }
            let text: String = error.function("builtins:str", [&error]).await?;
            Ok(error.is_one_of(&["sqlite3:DatabaseError"]).await? && is_corrupt(&text))
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.kanban_watchers_dispatcher:_KanbanDispatcher._quarantine_lifted",
        |call, slug: Value, fingerprint: Value| async {
            is_free(&Live::argument(call, "self"), &slug, &fingerprint).await
        }
    ),
    flow!(
        "gateway.kanban_watchers_dispatcher:_KanbanDispatcher.tick_once_for_board",
        |call, slug: Value| async { pass(&Live::argument(call, "self"), &slug).await }
    ),
    flow!(
        "gateway.kanban_watchers_dispatcher:_KanbanDispatcher.tick_once",
        |call| async {
            let own = Live::argument(call, "self");
            let mut results = Vec::new();
            for name in own.call::<Vec<Value>>("_board_slugs", ()).await? {
                let result = own.make("tick_once_for_board", [&name]).await?;
                results.push(Tuple {
                    items: (name, result),
                });
            }
            Ok(results)
        }
    ),
    flow!(
        "gateway.kanban_watchers_dispatcher:_KanbanDispatcher.ready_nonempty",
        |call| async { has_ready(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.kanban_watchers_dispatcher:_KanbanDispatcher.auto_decompose_tick",
        |call, auto_decompose_per_tick: i64| async {
            split_all(&Live::argument(call, "self"), auto_decompose_per_tick).await
        }
    ),
    flow!(
        "gateway.kanban_watchers_dispatcher:_KanbanDispatcher._decompose_one",
        |call, slug: Value, tid: Value| async {
            split(&Live::argument(call, "_decomp"), &str_of(&slug), &tid).await
        }
    )
    .keeps(&["_decomp"]),
    flow!(
        "gateway.kanban_watchers_dispatcher:_log_spawn_results",
        |call| async {
            let Some(results) = Live::optional(call, "results") else {
                return Ok(false);
            };
            let mut has_started = false;
            for row in results.items().await? {
                has_started |= log_result(&row).await?;
            }
            Ok(has_started)
        }
    )
    .keeps(&["results"]),
];

fn is_corrupt(text: &str) -> bool {
    let text = text.to_lowercase();
    CORRUPT.iter().any(|mark| text.contains(mark))
}

/// The file of a board, with its time and its size.
async fn fingerprint(own: &Live<'_>, name: &Value) -> Done<Value> {
    let boards = own.part("kb").await?;
    let find = boards.part_of("kanban_db_path", [name]);
    // The environment can name one file for all boards.
    let module = board_module(own).await?;
    let path = module
        .within("pin_first_board_resolution", (), find)
        .await?;
    let full = async {
        let path = path.part_of("expanduser", ()).await?;
        let path = path.part_of("resolve", ()).await?;
        path.function::<String>("builtins:str", [&path]).await
    };
    let name = match except(full.await)? {
        Ok(name) => name,
        Err(_) => own.function("builtins:str", [&path]).await?,
    };
    let state = async {
        let state = path.part_of("stat", ()).await?;
        attributes(&state, ["st_mtime_ns", "st_size"]).await
    };
    let [time, size] = match state.await {
        Err(error) if is_a(own, &error, &["builtins:OSError"]).await? => Default::default(),
        state => state?,
    };
    Ok(json!(Tuple {
        items: (name, time, size),
    }))
}

/// Whether the work on a broken board can start again: its file changed, or it waited long enough.
async fn is_free(own: &Live<'_>, name: &Value, now: &Value) -> Done<bool> {
    let disabled = own.part("disabled_corrupt_boards").await?;
    let entry: Option<Tuple<(Value, f64)>> = disabled.call("get", [name]).await?;
    let Some(Tuple {
        items: (old, since),
    }) = entry
    else {
        return Ok(true);
    };
    let clock: f64 = own.function("time:monotonic", ()).await?;
    let age = clock - since;
    let limit: f64 = own.field("CORRUPT_BOARD_RETRY_AFTER_SECONDS").await?;
    let name = str_of(name);
    if old != *now {
        tracing::info!("kanban dispatcher: board {name} database changed; retrying dispatch");
    } else if age < limit {
        return Ok(false);
    } else {
        tracing::info!(
            "kanban dispatcher: board {name} database fingerprint unchanged after {age:.0}s \
             quarantine; retrying dispatch"
        );
    }
    disabled.make("pop", (name, Value::Null)).await?;
    Ok(true)
}

/// Starts workers for one board. The board has a connection of its own.
async fn pass<'a>(own: &Live<'a>, name: &Value) -> Done<Option<Live<'a>>> {
    let now: Value = own.call("board_db_fingerprint", [name]).await?;
    if !own.says("_quarantine_lifted", (name, &now)).await? {
        return Ok(None);
    }
    let settings = own.part("settings").await?;
    let mut settings: Dictionary = own.function("dataclasses:asdict", [settings]).await?;
    settings.take("interval");
    settings.put("board", name.clone());
    let module = board_module(own).await?;
    let mut open = None;
    let work = async {
        let connect = own.other(CONNECT);
        let board = connect
            .part_of_named("", (), json!({"board": name}))
            .await?;
        open = Some(board.clone());
        let start = own.other("hermes_cli.kanban_db_dispatch:dispatch_once");
        start.make_named("", [board], json!(settings)).await
    };
    let work = module.within("pin_first_board_resolution", (), work);
    // A hook of a plugin can need the keys of the profile that the gateway started with.
    let scope = own.other(SCOPE);
    let result = scope.within("", (), work).await;
    if let Some(open) = open {
        quiet(open.make("close", ()).await)?;
    }
    match except(result)? {
        Ok(result) => Ok(result),
        Err(error) => {
            after_error(own, name, now, &error).await?;
            Ok(None)
        }
    }
}

async fn after_error(own: &Live<'_>, name: &Value, now: Value, error: &HermesError) -> Done<()> {
    let label = str_of(name);
    if !own.says("is_corrupt_board_db_error", [error]).await? {
        let text = error.text();
        tracing::error!("kanban dispatcher: tick failed on board {label}: {text}");
        return Ok(());
    }
    let path = members(&now).and_then(|parts| parts.first()).map(str_of);
    let since: f64 = own.function("time:monotonic", ()).await?;
    let entry = Tuple {
        items: (now, since),
    };
    own.put("disabled_corrupt_boards", name, entry).await?;
    tracing::error!(
        "kanban dispatcher: board {label} database {} is not a valid SQLite database; pausing \
         dispatch for this board until the file changes, the gateway restarts, or the quarantine \
         timer expires. Move or restore the file, then run `hermes kanban init` if you need a \
         fresh board.",
        path.unwrap_or_default()
    );
    Ok(())
}

/// Whether a task waits that the gateway can start a worker for. A task that waits for a person does not count.
async fn has_ready(own: &Live<'_>) -> Done<bool> {
    let start = |name: &str| own.other(&format!("hermes_cli.kanban_db_dispatch:{name}"));
    let with_review = start("review_dispatch_enabled").says("", ()).await?;
    let look = async {
        for name in own.call::<Vec<Value>>("_board_slugs", ()).await? {
            let connect = own.other(CONNECT);
            let named = json!({"board": name});
            let Some(board) = quiet(connect.part_of_named("", (), named).await)? else {
                continue;
            };
            let found = async {
                Ok(start("has_spawnable_ready").says("", [&board]).await?
                    || with_review && start("has_spawnable_review").says("", [&board]).await?)
            };
            let found = found.await;
            quiet(board.make("close", ()).await)?;
            if quiet(found)? == Some(true) {
                return Ok(true);
            }
        }
        Ok(false)
    };
    let module = board_module(own).await?;
    module.within("pin_first_board_resolution", (), look).await
}

/// Splits large tasks that wait into smaller ones. `limit` is the number of tasks in one pass, because each one asks a
/// model.
async fn split_all(own: &Live<'_>, limit: i64) -> Done<i64> {
    let import = own.other("importlib:import_module");
    let tool = import.part_of("", ["hermes_cli.kanban_decompose"]).await;
    let tool = match except(tool)? {
        Ok(tool) => tool,
        Err(error) => {
            let text = error.text();
            tracing::warn!("kanban auto-decompose: import failed ({text}); skipping");
            return Ok(0);
        }
    };
    let module = board_module(own).await?;
    let work = async {
        let (mut tried, mut done) = (0, 0);
        for name in own.call::<Vec<Value>>("_board_slugs", ()).await? {
            if tried >= limit {
                break;
            }
            let board = async {
                let label = str_of(&name);
                let tasks: Done<Vec<Value>> = tool.call("list_triage_ids", ()).await;
                let tasks = except(tasks)?.unwrap_or_else(|error| {
                    let text = error.text();
                    tracing::debug!(
                        "kanban auto-decompose: list_triage_ids failed on board {label} ({text})"
                    );
                    Vec::new()
                });
                for task in tasks {
                    if tried >= limit {
                        break;
                    }
                    tried += 1;
                    done += own
                        .call::<i64>("_decompose_one", (&tool, &name, task))
                        .await?;
                }
                Ok(())
            };
            // Only this work has this board as the current one. Other work of the gateway keeps its own.
            module
                .within("scoped_current_board", [&name], board)
                .await?;
        }
        Ok(done)
    };
    let work = module.within("pin_first_board_resolution", (), work);
    own.other(SCOPE).within("", (), work).await
}

/// Splits one task. The answer is 1 when it worked.
async fn split(tool: &Live<'_>, board: &str, task: &Value) -> Done<i64> {
    let label = str_of(task);
    let named = json!({"author": "auto-decomposer"});
    let result = tool.part_of_named("decompose_task", [task], named).await;
    let result = match except(result)? {
        Ok(result) => result,
        Err(error) => {
            let text = error.text();
            tracing::error!("kanban auto-decompose: decompose_task crashed on {label}: {text}");
            return Ok(0);
        }
    };
    if !result.is_on("ok").await? {
        // Without a small model each pass ends here, so this is only a small line.
        let reason: Value = result.field("reason").await?;
        let reason = str_of(&reason);
        tracing::debug!("kanban auto-decompose [{board}]: {label} skipped: {reason}");
        return Ok(0);
    }
    let children = if result.is_on("fanout").await? {
        result.field::<Option<Items<Value>>>("child_ids").await?
    } else {
        None
    };
    match children
        .map(|Items(all)| all.len())
        .filter(|count| *count > 0)
    {
        Some(count) => {
            tracing::info!("kanban auto-decompose [{board}]: {label} → {count} children");
        }
        None => {
            tracing::info!("kanban auto-decompose [{board}]: {label} → single task (no fanout)");
        }
    }
    Ok(1)
}

/// Says in the log what one board did. A quiet board gives no line.
async fn log_result(row: &Live<'_>) -> Done<bool> {
    let Some(result) = row.item(1).await? else {
        return Ok(false);
    };
    let names = [
        "spawned",
        "reclaimed",
        "crashed",
        "timed_out",
        "promoted",
        "auto_blocked",
    ];
    let [spawned, reclaimed, crashed, timed_out, promoted, blocked] =
        attributes(&result, names).await?;
    if !is_true(&spawned) {
        return Ok(false);
    }
    let count = |all: &Value| members(all).map_or(0, Vec::len);
    let name: Value = row.value(0).await?;
    tracing::info!(
        "kanban dispatcher [{}]: spawned={} reclaimed={} crashed={} timed_out={} promoted={} \
         auto_blocked={}",
        str_of(&name),
        count(&spawned),
        str_of(&reclaimed),
        count(&crashed),
        count(&timed_out),
        str_of(&promoted),
        count(&blocked)
    );
    Ok(true)
}
