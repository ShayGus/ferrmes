//! A worker for a task of the board, in its own program: it takes the task, runs its rounds, and writes how it ended.

use serde_json::{Value, json};

use crate::{
    access::{
        ask::{Done, is_a, things},
        dictionary::Dictionary,
    },
    automation::tools::refusal,
    busy::made,
    python::{is_true, str_of, strip},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, Tuple, is_word},
    },
    turn::tools::{give_this, given, inside, is_dict, named_of, tell, with_all},
};

macro_rules! kanban {
    ($name:literal) => {
        concat!("gateway.session_kanban:", $name)
    };
}

const WATCH: &str = kanban!("_watch_submitter.<locals>.watch");
const RECOVER: &str = kanban!("_run_task_turns.<locals>.recover");
const RESULT: &str = kanban!("_run_task_turns.<locals>.result_now");
const CLAIM: &str = kanban!("_run_task_turns.<locals>.claim_now");
const STATUS: &str = kanban!("_run_task_turns.<locals>.status");
const BLOCK: &str = kanban!("_run_task_turns.<locals>.block");
const TURN: &str = kanban!("_run_task_turns.<locals>.turn");
const BOUND: &str = "SELECT payload FROM task_events WHERE task_id=? AND run_id=? AND kind='worker_bound' ORDER BY id \
                     DESC LIMIT 1";
const CLAIMED: &str = "SELECT payload, created_at FROM task_events WHERE task_id=? AND run_id=? AND kind='claimed' \
                       ORDER BY id DESC LIMIT 1";
const WORKER_ROW: &str = "SELECT worker_pid, worker_started_at FROM task_runs WHERE id=?";
const RECORD: &str = kanban!("_record_worker_result");
const EXIT: &str = "hermes_cli.turn_exit:turn_exit_code";
const LIVE: &str = kanban!("_bound_claim_is_live");
const HOLDS: &str = kanban!("_holds_steer");
const CARD: &str = kanban!("_run_card_turn");
const STORED: &str = kanban!("_stored_conversation");
/// These arguments stay in Python.
const KEPT: &[&str] = &[
    "agent", "author", "conn", "db", "exc", "frame", "held", "history", "result",
];

pub(in crate::automation) const RULES: &[Rule] = &[
    flow!(kanban!("bind_worker_context"), |call| async {
        let frame = Live::argument(call, "frame");
        match task_of(&frame).await? {
            Some(task) => bind(&frame, &task).await,
            None => Ok(()),
        }
    })
    .keeps(KEPT),
    flow!(kanban!("_watch_submitter"), |call| async {
        let near = Live::name(call, WATCH);
        let known = json!({"db": given("db"), "run_id": given("run_id")});
        let watch = near.callback(WATCH, known, &[]).await?;
        let thread = json!({"target": watch, "name": "kanban-submitter-watch", "daemon": true});
        let thread = near
            .other("threading:Thread")
            .part_of_named("", (), thread)
            .await?;
        tell(&thread, "start", ()).await
    })
    .keeps(KEPT),
    inner!(WATCH, |call, run_id: Value| watch(call, run_id)).keeps(KEPT),
    flow!(kanban!("run_worker_turns"), |call| async {
        let agent = Live::argument(call, "agent");
        let scope = agent.other("gateway.session_managed_worker:worker_turn_scope");
        let run = async {
            agent
                .function::<()>("gateway.session_surface:arm_surface_turn", [&agent])
                .await?;
            let args = (&agent, given("frame"), given("history"));
            agent
                .other(kanban!("_run_worker_turns"))
                .make("", args)
                .await
        };
        scope.within("", [given("frame")], run).await
    })
    .keeps(KEPT),
    flow!(kanban!("_worker_workspace"), |call| workspace(call)).keeps(KEPT),
    flow!(kanban!("_run_worker_turns"), |call| async {
        let frame = Live::argument(call, "frame");
        match task_of(&frame).await? {
            Some(task) => run_task(&frame, &task).await,
            None => run_chat(&frame).await,
        }
    })
    .keeps(KEPT),
    flow!(kanban!("record_start_failure"), |call| async {
        let frame = Live::argument(call, "frame");
        let Some(task) = task_of(&frame).await? else {
            return Ok(());
        };
        let code = failure_code(&frame, given("exc")).await?;
        frame.function::<()>(RECORD, (task, code, "")).await
    })
    .keeps(KEPT),
    flow!(RECORD, |call,
                   context: Dictionary,
                   code: Value,
                   last_output: Value,
                   pending_steer: Value| async {
        let near = Live::name(call, kanban!("_TURNS_DONE"));
        tell(&near, "set", ()).await?;
        let mut result = json!({
            "pid": pid(&near).await?, "claim_lock": context.value("claim_lock"), "exit_code": code,
            "last_output": last_output,
        });
        if is_true(&pending_steer) {
            result["pending_steer"] = pending_steer;
        }
        let write = async |board: &Live<'_>| {
            let is_own = near.function::<bool>(kanban!("_bound_worker_matches"), (board, &context));
            if !is_own.await? {
                return Ok(());
            }
            // The end of a run clears its row. The event stays.
            let event = (board, context.value("task_id"), "worker_result", &result);
            let run = json!({"run_id": context.value("run_id")});
            let add = near.other("hermes_cli.kanban_db:_append_event");
            add.make_named("", event, run).await.map(drop)
        };
        in_board(&near, Some(&context.value("db")), true, write).await
    }),
    flow!(
        kanban!("_bound_worker_matches"),
        |call, context: Dictionary| async {
            let board = Live::argument(call, "conn");
            let args = Tuple {
                items: (context.value("task_id"), context.value("run_id")),
            };
            let row = board.part_of("execute", (BOUND, args)).await?;
            // It can be a `sqlite3.Row`, so it stays in Python.
            let text: Option<String> = match row.make("fetchone", ()).await? {
                Some(row) => row.value(0).await?,
                None => None,
            };
            let bound = text.and_then(|text| serde_json::from_str::<Dictionary>(&text).ok());
            let bound = bound.unwrap_or_default();
            let is_own = bound.value("pid") == pid(&board).await?;
            Ok(is_own && bound.value("claim_lock") == context.value("claim_lock"))
        }
    )
    .keeps(&["conn"]),
    flow!(LIVE, |call, context: Dictionary| async {
        is_claim_live(&Live::name(call, LIVE), &context).await
    }),
    flow!(STORED, |call| async {
        let agent = Live::argument(call, "agent");
        let chat: Value = agent.field("session_id").await?;
        let find = agent.other("agent.agent_init_session:agent_interface");
        let Some(store) = find.make("", [&agent]).await? else {
            let read = "_session_db.get_messages_as_conversation";
            return Ok(json!(agent.part_of(read, [chat]).await?));
        };
        let rows = store.part_of("messages.read_conversation", [chat]).await?;
        let mut messages = Vec::new();
        for row in things(&store, json!(rows)).await? {
            messages.push(row.part_of("as_openai_message", ()).await?);
        }
        Ok(json!(messages))
    })
    .keeps(KEPT),
    flow!(HOLDS, |call| async {
        let result = Live::argument(call, "result");
        if !is_dict(&result).await? {
            return Ok(false);
        }
        let steer: Value = result.call("get", ["pending_steer"]).await?;
        Ok(is_true(&steer) && !strip(&str_of(&steer)).is_empty())
    })
    .keeps(KEPT),
    flow!(CARD, |call, context: Dictionary| async {
        let agent = Live::argument(call, "agent");
        let author = named_of(&agent.given("author")).await?;
        let named = with_all(
            json!({"conversation_history": given("history")}),
            author.into(),
        );
        let mut result = agent
            .part_of_named("run_conversation", [given("prompt")], named)
            .await?;
        while agent.function(HOLDS, [&result]).await? {
            if !agent.function::<bool>(LIVE, [&context]).await? {
                break; // the words of the person stay in the result, and nothing runs them
            }
            let steer: Value = result.call("pop", ["pending_steer"]).await?;
            let steer = strip(&str_of(&steer)).to_owned();
            let history = json!({"conversation_history": messages_of(&agent, &result).await?});
            result = agent
                .part_of_named("run_conversation", [steer], history)
                .await?;
        }
        Ok(result)
    })
    .keeps(KEPT),
    flow!(kanban!("_run_task_turns"), |call, context: Dictionary| {
        task_turns(call, context)
    })
    .keeps(KEPT),
    inner!(RECOVER, |call, context: Dictionary| async {
        let held = Live::argument(call, "held");
        let result = held.part_of("__getitem__", ["result"]).await?;
        let agent = Live::argument(call, "agent");
        let history = messages_of(&agent, &result).await?;
        let result = card_turn(&agent, &context, given("nudge"), history).await?;
        held.put("", "result", result).await
    })
    .keeps(KEPT),
    inner!(RESULT, |call| async {
        let result = Live::argument(call, "held")
            .part_of("__getitem__", ["result"])
            .await?;
        let holds: bool = result.function(HOLDS, [&result]).await?;
        Ok::<_, HermesError>((!holds).then_some(result))
    })
    .keeps(KEPT),
    inner!(CLAIM, |call, context: Dictionary| async {
        Live::name(call, LIVE).call::<bool>("", [context]).await
    }),
    inner!(STATUS, |call, context: Dictionary| async {
        let result = Live::argument(call, "held")
            .part_of("__getitem__", ["result"])
            .await?;
        if result.function(HOLDS, [&result]).await? {
            return Ok("claim_closed".into());
        }
        let status = async |board: &Live<'_>| {
            let args = (board, context.value("task_id"), context.value("run_id"));
            board
                .function::<Value>("hermes_cli.kanban_db:goal_run_status", args)
                .await
        };
        in_board(&result, None, false, status).await
    })
    .keeps(KEPT),
    inner!(BLOCK, |call, context: Dictionary| async {
        let near = Live::name(call, "hermes_cli.kanban_db:block_task");
        let block = async |board: &Live<'_>| {
            let args = (board, context.value("task_id"));
            let named =
                json!({"reason": given("reason"), "expected_run_id": context.value("run_id")});
            near.make_named("", args, named).await.map(drop)
        };
        in_board(&near, None, false, block).await
    }),
    inner!(TURN, |call, context: Dictionary| async {
        let agent = Live::argument(call, "agent");
        let history: Value = agent.function(STORED, [&agent]).await?;
        let result = card_turn(&agent, &context, given("prompt"), history).await?;
        Live::argument(call, "held")
            .put("", "result", &result)
            .await?;
        result.make("get", ("final_response", "")).await
    })
    .keeps(KEPT),
];

/// The task of the board in the first message to a worker.
async fn task_of(frame: &Live<'_>) -> Done<Option<Dictionary>> {
    let policy = frame.part_of("__getitem__", ["policy"]).await?;
    let task: Option<String> = policy.call("get", ["kanban_json"]).await?;
    let task = task
        .filter(|text| !text.is_empty())
        .unwrap_or("null".into());
    let wrong =
        |error: serde_json::Error| HermesError::new("builtins:ValueError", error.to_string());
    serde_json::from_str(&task).map_err(wrong)
}

async fn pid(near: &Live<'_>) -> Done<Value> {
    near.function("os:getpid", ()).await
}

/// Works with the database of the board. Without a path it is the board of the settings. With `writes` the work is one
/// step for all others.
async fn in_board<'a, T>(
    near: &Live<'a>,
    path: Option<&Value>,
    writes: bool,
    work: impl AsyncFnOnce(&Live<'a>) -> Done<T>,
) -> Done<T> {
    let path = path.map(|path| made("pathlib:Path", &[path]));
    let open = near.other("hermes_cli.kanban_db_connect:connect_closing");
    let open = open.open("", Vec::from_iter(path), json!({})).await?;
    let board = open.object()?;
    let done = if writes {
        let step = near.other("hermes_cli.kanban_db:write_txn");
        let step = step.open("", [&board], json!({})).await?;
        let done = work(&board).await;
        step.leave(done).await
    } else {
        work(&board).await
    };
    open.leave(done).await
}

/// `sqlite3.connect(path, mode=ro)`.
async fn read_only<'a>(near: &Live<'a>, path: Value) -> Done<Live<'a>> {
    let path = near.other("pathlib:Path").part_of("", [path]).await?;
    let path: String = path
        .part_of("resolve", ())
        .await?
        .call("as_uri", ())
        .await?;
    let open = near.other("sqlite3:connect");
    open.part_of_named("", [path + "?mode=ro"], json!({"uri": true}))
        .await
}

/// Takes the task. The program that started this one stays its handle: who stops it, stops the task.
async fn bind(frame: &Live<'_>, task: &Dictionary) -> Done<()> {
    let policy = frame.part_of("__getitem__", ["policy"]).await?;
    if policy.call::<Value>("__getitem__", ["source"]).await? != "kanban" {
        return Err(HermesError::new(
            "builtins:ValueError",
            "invalid_kanban_policy",
        ));
    }
    let of = |key: &str| task.value(key);
    let mut names = json!({
        "HERMES_KANBAN_TASK": of("task_id"), "HERMES_KANBAN_BOARD": of("board"), "HERMES_KANBAN_DB": of("db"),
        "HERMES_KANBAN_RUN_ID": str_of(&of("run_id")), "HERMES_KANBAN_CLAIM_LOCK": of("claim_lock"),
        "HERMES_KANBAN_WORKSPACE": of("workspace"), "HERMES_KANBAN_WORKSPACES_ROOT": of("workspaces_root"),
        "HERMES_PROFILE": of("profile"), "HERMES_SESSION_SOURCE": "kanban",
    });
    for (key, value) in [
        ("HERMES_KANBAN_BRANCH", of("branch")),
        ("HERMES_TENANT", of("tenant")),
    ] {
        if is_true(&value) {
            names[key] = value;
        }
    }
    if is_true(&of("goal_mode")) {
        names["HERMES_KANBAN_GOAL_MODE"] = "1".into();
    }
    for key in ["TERMINAL_TIMEOUT", "TERMINAL_MAX_FOREGROUND_TIMEOUT"] {
        let limit = "hermes_cli.kanban_db_dispatch:_worker_terminal_timeout_env";
        let args = (of("max_runtime_seconds"), made("os:environ.get", &[key]));
        let value: Value = frame.function(limit, args).await?;
        if is_true(&value) {
            names[key] = value;
        }
    }
    let take = async |board: &Live<'_>| claim(board, task).await;
    let claimed = in_board(frame, Some(&of("db")), true, take).await?;
    if let Some((payload, time)) = claimed {
        // Signs of life make the claim longer by the time that its owner gave it, and not by the time of this program.
        let end = serde_json::from_str::<Dictionary>(&payload).ok();
        let end = end.and_then(|payload| payload.value("expires").as_i64());
        if let Some(end) = end
            && time != 0
        {
            names["HERMES_KANBAN_CLAIM_TTL_SECONDS"] = (end - time).max(1).to_string().into();
        }
    }
    let watch = (made("pathlib:Path", &[of("db")]), of("run_id"));
    frame
        .function::<()>(kanban!("_watch_submitter"), watch)
        .await?;
    frame.function::<()>("os:environ.update", [names]).await?;
    frame.function::<()>("os:chdir", [of("workspace")]).await
}

/// Writes that this program has the task now, and gives the event of the claim.
async fn claim(board: &Live<'_>, task: &Dictionary) -> Done<Option<(String, i64)>> {
    let of = |key: &str| task.value(key);
    let row = board
        .made_by("hermes_cli.kanban_db:get_task", (board, of("task_id")))
        .await?;
    let stale = || refusal("stale_kanban_claim");
    let row = row.ok_or_else(stale)?;
    let is_own = is_word(&row.field("status").await?, "running")
        && row.field::<Value>("current_run_id").await? == of("run_id")
        && row.field::<Value>("claim_lock").await? == of("claim_lock");
    if !is_own {
        return Err(stale());
    }
    let pid = pid(board).await?;
    let mark = "hermes_cli.kanban_db_dispatch:_process_fingerprint";
    let mut mark: Value = board.function(mark, [&pid]).await?;
    if !is_true(&mark) {
        let unknown = "hermes_cli.kanban_db_dispatch:UNVERIFIED_WORKER_FINGERPRINT";
        mark = json!(Object::name(unknown));
    }
    let event = json!({"pid": pid, "claim_lock": of("claim_lock"), "started_at": mark});
    let id: Value = row.field("id").await?;
    let run = json!({"run_id": of("run_id")});
    let add = board.other("hermes_cli.kanban_db:_append_event");
    add.make_named("", (board, &id, "worker_bound", event), run)
        .await?;
    let args = Tuple {
        items: (id, of("run_id")),
    };
    let found = board.part_of("execute", (CLAIMED, args)).await?;
    let Some(found) = found.make("fetchone", ()).await? else {
        return Ok(None);
    };
    let payload: Option<String> = found.value(0).await?;
    let time: Option<f64> = found.value(1).await?;
    #[expect(clippy::cast_possible_truncation, reason = "a time in seconds")]
    let time = time.unwrap_or_default() as i64;
    Ok(Some((payload.unwrap_or("{}".into()), time)))
}

/// Ends this program when the one that started it is gone. Then the gateway sees that the worker died.
async fn watch(call: &Call, run: Value) -> Done<()> {
    let near = Live::name(call, kanban!("_TURNS_DONE"));
    let board = read_only(&near, given("db")).await?;
    let look = async {
        while !near.call::<bool>("wait", [1.0]).await? {
            let row = async {
                let args = Tuple { items: (&run,) };
                board
                    .part_of("execute", (WORKER_ROW, args))
                    .await?
                    .make("fetchone", ())
                    .await
            };
            let row = match row.await {
                Err(error) if is_a(&near, &error, &["sqlite3:Error"]).await? => continue,
                row => row?,
            };
            let Some(row) = row else { continue };
            let [worker, start]: [Value; 2] = [row.value(0).await?, row.value(1).await?];
            let is_alive = "hermes_cli.kanban_db_dispatch:_worker_alive";
            if is_true(&worker)
                && worker != pid(&near).await?
                && !near.function::<bool>(is_alive, (worker, start)).await?
            {
                near.function::<()>("os:_exit", [1]).await?;
            }
        }
        Ok(())
    };
    let done = look.await;
    tell(&board, "close", ()).await?;
    done
}

/// The turn of a chat in the folder of the chat, as in the program of the gateway: the same names for the terminal and
/// for its container.
async fn workspace(call: &Call) -> Done<()> {
    let frame = Live::argument(call, "frame");
    let mut chat = Value::Null;
    if let Some(scope) = frame.make("get", ["scope"]).await?
        && scope.is_true().await?
    {
        chat = scope.call("get", ["session_id"]).await?;
    }
    if !is_true(&chat) {
        return give_this(call, Value::Null).await;
    }
    let policy = made("operator:getitem", &(&frame, "policy"));
    let policy = frame
        .other("gateway.session_policy:restore_policy")
        .part_of("", [policy])
        .await?;
    let route: Value = frame.call("get", ["route"]).await?;
    let route = if is_true(&route) { route } else { chat.clone() };
    let home = [made("operator:call", &(inside(&frame, "get"), "home"))];
    let profile: Value = frame
        .function("gateway.session_authorities:served_profile_name", home)
        .await?;
    let own: Value = frame
        .function("session_keys:profile_from_session_key", [&route])
        .await?;
    let profile = if own == profile { profile } else { "".into() };
    let names = json!({"session_key": route, "session_id": chat, "profile": profile});
    let set = frame
        .other("gateway.session_context:set_session_vars")
        .part_of_named("", (), names)
        .await?;
    let bind = async {
        frame
            .function::<Value>(
                "gateway.session_policy:bind_turn_workspace",
                (&policy, &chat),
            )
            .await?;
        give_this(call, &chat).await
    };
    let done = bind.await;
    frame
        .function::<()>("gateway.session_context:clear_session_vars", [set])
        .await?;
    done
}

/// A turn of a chat.
async fn run_chat<'a>(frame: &Live<'a>) -> Done<Option<Live<'a>>> {
    let shown = frame
        .other("gateway.session_display:worker_display_kwargs")
        .part_of("", ())
        .await?;
    let reply = frame
        .other("gateway.reply_delivery:managed_reply_kwargs")
        .part_of("", [frame])
        .await?;
    let author = frame.make("get", ["turn_author"]).await?;
    let text: Value = frame.call("__getitem__", ["text"]).await?;
    let mut quoted = Value::Null;
    for values in [&reply, &shown] {
        if values
            .call("__contains__", ["persist_user_display_metadata"])
            .await?
        {
            let about = values
                .make("get", ["persist_user_display_metadata"])
                .await?;
            if let Some(about) = about {
                quoted = about.call("get", ["reply_to"]).await?;
            }
            break;
        }
    }
    let quote = "agent.reply_quote:with_reply_context";
    let framed: Value = frame.function(quote, (&text, quoted)).await?;
    let mut named = json!({"conversation_history": given("history")});
    if framed != text {
        // The model sees the quote. The chat keeps the words of the person.
        named["persist_user_message"] = text;
    }
    for values in [shown, reply] {
        named = with_all(named, named_of(&values).await?.into());
    }
    let scope = frame.other(kanban!("_worker_workspace"));
    let scope = scope.open("", [frame], json!({})).await?;
    if let Ok(chat) = scope.object() {
        named["task_id"] = json!(chat);
    }
    if let Some(author) = author {
        named["turn_author"] = json!(author);
    }
    let done = frame
        .given("agent")
        .make_named("run_conversation", [framed], named)
        .await;
    scope.leave(done).await
}

/// The number that a worker ends with after an error, as the `hermes` command does.
async fn failure_code(near: &Live<'_>, error: impl serde::Serialize) -> Done<Value> {
    let flags = near.other("hermes_cli.turn_exit:credential_failure_flags");
    let flags = named_of(&flags.part_of("", [error]).await?).await?;
    let named = with_all(json!({"kanban_worker": true}), flags.into());
    near.other(EXIT).call_named("", [Value::Null], named).await
}

async fn exit_code(near: &Live<'_>, result: Option<&Live<'_>>) -> Done<Value> {
    let named = json!({"kanban_worker": true});
    near.other(EXIT).call_named("", [result], named).await
}

/// All rounds of a task, and the event with the end of the worker.
async fn run_task<'a>(frame: &Live<'a>, task: &Dictionary) -> Done<Option<Live<'a>>> {
    let (mut code, mut last, mut steer) = (json!(1), String::new(), Value::Null);
    let run = async {
        let args = (given("agent"), frame, given("history"), task);
        let result = frame
            .other(kanban!("_run_task_turns"))
            .make("", args)
            .await?;
        code = exit_code(frame, result.as_ref()).await?;
        if let Some(result) = &result
            && is_dict(result).await?
        {
            // The secrets go out before the cut. A cut through a key leaves a part that nobody knows as a key.
            let words = async |key: &str| {
                let text: Value = result.call("get", [key]).await?;
                let text = if is_true(&text) {
                    str_of(&text)
                } else {
                    String::new()
                };
                let text = if key == "pending_steer" {
                    strip(&text).to_owned()
                } else {
                    text
                };
                result
                    .function::<String>("hermes_cli.kanban_db:redact_review_value", [text])
                    .await
            };
            let text = words("final_response").await?;
            let start = text.chars().count().saturating_sub(500);
            last = text.chars().skip(start).collect();
            steer = Some(words("pending_steer").await?)
                .filter(|text| !text.is_empty())
                .into();
        }
        Ok(result)
    };
    let done: Done<Option<Live<'a>>> = run.await;
    if let Err(error) = &done
        && !error.is_cancel()
    {
        code = failure_code(frame, error).await?;
    }
    frame
        .function::<()>(RECORD, (task, code, last, steer))
        .await?;
    done
}

/// Whether this program still has the claim of its task, by the database and not by the variables of the gateway.
async fn is_claim_live(near: &Live<'_>, task: &Dictionary) -> Done<bool> {
    let named = json!({
        "task_id": task.value("task_id"), "db_path": task.value("db"), "run_id": str_of(&task.value("run_id")),
        "claim_lock": task.value("claim_lock"), "verify_pid": false,
    });
    let is_live = near.other("agent.kanban_turn_recovery:worker_claim_is_live");
    if !is_live.call_named::<bool>("", (), named).await? {
        return Ok(false);
    }
    let look = async {
        let board = read_only(near, task.value("db")).await?;
        let is_own = near
            .function::<bool>(kanban!("_bound_worker_matches"), (&board, task))
            .await;
        tell(&board, "close", ()).await?;
        is_own
    };
    match look.await {
        Err(error) if is_a(near, &error, &["sqlite3:Error"]).await? => Ok(false),
        is_own => is_own,
    }
}

/// `result.get("messages") or _stored_conversation(agent)`.
async fn messages_of(agent: &Live<'_>, result: &Live<'_>) -> Done<Value> {
    if is_dict(result).await?
        && let Some(messages) = result.make("get", ["messages"]).await?
        && messages.is_true().await?
    {
        return Ok(json!(messages));
    }
    Ok(json!(agent.other(STORED).part_of("", [agent]).await?))
}

async fn card_turn<'a>(
    agent: &Live<'a>,
    task: &Dictionary,
    text: Value,
    history: Value,
) -> Done<Live<'a>> {
    let author = json!({"turn_author": Object::name(kanban!("KANBAN_TURN_AUTHOR"))});
    let args = (agent, task, text, history);
    agent.other(CARD).part_of_named("", args, author).await
}

/// The first round of a task, the rounds after a fault, and the rounds of a goal.
async fn task_turns<'a>(call: &'a Call, task: Dictionary) -> Done<Live<'a>> {
    let agent = Live::argument(call, "agent");
    let skills = agent.other("agent.skill_commands:build_preloaded_skills_prompt");
    let id = json!({"task_id": inside(&agent, "session_id")});
    let skills: Tuple<(Value, Value, Value)> =
        skills.call_named("", [task.value("skills")], id).await?;
    let (skills, loaded, missing) = skills.items;
    if is_true(&missing) && !is_true(&loaded) {
        return Err(HermesError::new(
            "builtins:ValueError",
            "kanban_skills_unavailable",
        ));
    }
    let text = Live::argument(call, "frame")
        .call::<Value>("__getitem__", ["text"])
        .await?;
    let parts = [skills, task.value("context"), text];
    let parts: Vec<_> = parts
        .iter()
        .filter(|part| is_true(part))
        .map(str_of)
        .collect();
    let result = card_turn(&agent, &task, parts.join("\n\n").into(), given("history")).await?;
    let held = agent
        .other("builtins:dict")
        .part_of("", [json!({"result": result})])
        .await?;
    let known = json!({"agent": agent, "context": task, "held": held});
    let step = async |name: &str, parameters: &[&str]| {
        agent.callback(name, known.clone(), parameters).await
    };
    let again = (step(RECOVER, &["nudge"]).await?, step(RESULT, &[]).await?);
    let named = json!({"task_id": task.value("task_id"), "claim_check": step(CLAIM, &[]).await?});
    let recover = agent.other("agent.kanban_turn_recovery:recover_failed_kanban_turns");
    recover.make_named("", again, named).await?;
    let result = held.part_of("__getitem__", ["result"]).await?;
    // Only a turn that ended well may go on to the rounds of the goal.
    if agent.function(HOLDS, [&result]).await?
        || !is_true(&task.value("goal_mode"))
        || exit_code(&result, Some(&result)).await? != 0
    {
        return Ok(result);
    }
    let most = match task.value("goal_max_turns") {
        most if is_true(&most) => most,
        _ => json!(Object::name("hermes_cli.goals:DEFAULT_MAX_TURNS")),
    };
    let named = json!({
        "task_id": task.value("task_id"), "goal_text": task.value("goal_text"),
        "run_turn": step(TURN, &["prompt"]).await?, "task_status_fn": step(STATUS, &[]).await?,
        "block_fn": step(BLOCK, &["reason"]).await?, "max_turns": most,
        "first_response": result.call::<Value>("get", ("final_response", "")).await?,
    });
    agent
        .other("hermes_cli.goals:run_kanban_goal_loop")
        .make_named("", (), named)
        .await?;
    held.part_of("__getitem__", ["result"]).await
}
