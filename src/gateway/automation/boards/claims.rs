//! A worker that the board started asks this gateway for a turn. The claim in the database of the board says that the
//! task is really its own.

use serde_json::{Value, json};

use super::board_module;
use crate::gateway::{
    access::{
        ask::{Done, except, is_a, must},
        dictionary::Dictionary,
    },
    automation::tools::{REFUSAL, has_only, refusal, storage, tracked_write},
    busy::made,
    python::{first_letters, json_dumps, json_dumps_compact, sorted, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, Tuple, is_true, is_word, members},
    },
    turn::tools::{attributes, inside, some, tell},
};

const POLICY: &str = "gateway.session_kanban:build_kanban_policy";
const LAUNCH: &str = "gateway.session_kanban:kanban_launch_policy";
const OPEN: &str = "gateway.session_kanban:run_task.<locals>.open";
const ADMIT: &str = "gateway.session_kanban:run_task.<locals>.admit_claim";
const RESULT: &str = "gateway.session_kanban:worker_result";
const CONNECT: &str = "hermes_cli.kanban_db_connect:connect_closing";
const REPLACE: &str = "dataclasses:replace";
const KEYS: [&str; 5] = ["board", "task_id", "run_id", "claim_lock", "db"];
/// The latest event of one kind, for one run of a task.
const EVENT: &str = "SELECT payload FROM task_events WHERE task_id=? AND run_id=? AND kind=? \
                     ORDER BY id DESC LIMIT 1";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(POLICY, |call, params: Dictionary| async {
        let link = Live::argument(call, "connection");
        let items = policy_of(&link, &params, &Live::argument(call, "config")).await?;
        Ok(Tuple { items })
    })
    .keeps(&["config", "connection"]),
    flow!(LAUNCH, |call, cwd: Value| async {
        let secrets = match Live::optional(call, "private") {
            Some(secrets) => json!(secrets),
            None => json!({}),
        };
        launch(
            &Live::argument(call, "task"),
            &cwd,
            &Live::argument(call, "config"),
            secrets,
        )
        .await
    })
    .keeps(&["config", "private", "task"]),
    flow!(
        "gateway.session_kanban:run_task",
        |call, params: Dictionary| async {
            run(&Live::argument(call, "connection"), &params).await
        }
    )
    .keeps(&["connection"]),
    inner!(OPEN, |call,
                  params: Dictionary,
                  sid: Value,
                  request_id: Value| async {
        open(
            &Live::argument(call, "connection"),
            &params,
            &sid,
            &request_id,
        )
        .await
    })
    .keeps(&["connection", "store"]),
    inner!(ADMIT, |call,
                   params: Dictionary,
                   path: String,
                   chat: Value,
                   event: Value| async {
        let near = Live::name(call, CONNECT);
        admit(&near, &params, &path, &chat, event).await
    }),
    flow!(RESULT, |call, path: Value, params: Dictionary| async {
        let near = Live::name(call, "sqlite3:connect");
        let path = made("pathlib:Path", &[path]);
        let path = near
            .other("pathlib:Path.resolve")
            .part_of("", [path])
            .await?;
        let open = reader(&near, &path).await?;
        let keys = (params.value("task_id"), params.value("run_id"));
        let found = event(&open, &keys, "worker_result").await;
        tell(&open, "close", ()).await?;
        let found = Dictionary::or_empty(found?.as_ref());
        let is_own = found.value("claim_lock") == params.value("claim_lock");
        Ok(if is_own { found } else { Dictionary::default() })
    }),
    flow!(
        "gateway.session_kanban:worker_exit_code",
        |call, path: Value, params: Value| async {
            let result = Live::name(call, RESULT);
            let result: Dictionary = result.call("", (path, params)).await?;
            let code = result.named("exit_code").cloned();
            Ok(code.unwrap_or_else(|| 1.into()))
        }
    ),
    flow!(
        "gateway.session_kanban:record_worker_loss",
        |call, reason: Value, pid: Value, bound: Value| async {
            let policy = Live::argument(call, "policy");
            let event = json!({
                "reason": first_letters(&str_of(&reason), 200),
                "claim_lock": null,
                "run_id": null,
                "pid": pid,
                "bound": is_true(&bound),
            });
            if let Err(error) = except(lost(&policy, event).await)? {
                let text = error.text();
                tracing::error!("kanban worker_lost record failed: {text}");
            }
            Ok(())
        }
    )
    .keeps(&["policy"]),
];

/// The words for the database of one attempt. An attempt keeps this name also when its task is closed.
fn request_of(params: &Dictionary) -> Done<String> {
    let parts = ["board", "task_id", "run_id"].map(|key| params.value(key));
    Ok(format!("kanban:{}", compact(&parts)?))
}

fn compact(value: &impl serde::Serialize) -> Done<String> {
    json_dumps_compact(value).map_err(|error| wrong(&error.to_string()))
}

fn wrong(line: &str) -> HermesError {
    HermesError::new("builtins:ValueError", line)
}

fn has_keys(params: &Dictionary) -> bool {
    has_only(params, &KEYS[..4]) || has_only(params, &KEYS)
}

/// Whether the caller may start a conversation in this gateway.
async fn may_create(link: &Live<'_>) -> Done<bool> {
    if !link.is_on("native_owner").await? {
        return Ok(false);
    }
    let may = "actor.capabilities.__contains__";
    link.says(may, ["session:create"]).await
}

/// A connection that can only read.
async fn reader<'a>(near: &Live<'a>, path: &Live<'_>) -> Done<Live<'a>> {
    let uri: String = path.call("as_uri", ()).await?;
    let connect = near.other("sqlite3:connect");
    let args = [format!("{uri}?mode=ro")];
    connect.part_of_named("", args, json!({"uri": true})).await
}

/// What the latest event of this kind says.
async fn event(open: &Live<'_>, keys: &(Value, Value), kind: &str) -> Done<Option<Value>> {
    let args = Tuple {
        items: (&keys.0, &keys.1, kind),
    };
    let rows = open.part_of("execute", (EVENT, args)).await?;
    let Some(row) = rows.make("fetchone", ()).await? else {
        return Ok(None);
    };
    let text: String = row.value(0).await?;
    let content = serde_json::from_str(&text).map_err(|error| wrong(&error.to_string()))?;
    Ok(Some(content))
}

/// Something is wrong with the claim or with the database of the board.
async fn or_invalid<T>(near: &Live<'_>, result: Done<T>) -> Done<T> {
    let errors = ["builtins:ValueError", "builtins:OSError", "sqlite3:Error"];
    match result {
        Err(error) if is_a(near, &error, &errors).await? => {
            Err(refusal("invalid_kanban_claim").because(&error))
        }
        result => result,
    }
}

/// Checks who asks, and the form of the claim. The answer is the profile.
async fn may_claim(link: &Live<'_>, params: &Dictionary) -> Done<Value> {
    if !may_create(link).await? {
        return Err(refusal("permission_denied"));
    }
    let own: Value = link.field("authority.profile_id").await?;
    if link.field::<Value>("actor.profile_id").await? != own {
        return Err(refusal("profile_mismatch"));
    }
    let is_text = |key: &str| {
        let value = params.value(key);
        value.as_str().is_some_and(|text| !text.is_empty())
    };
    let run = params.value("run_id");
    if !has_keys(params)
        || !["board", "task_id", "claim_lock"].into_iter().all(is_text)
        || !(run.is_i64() || run.is_u64())
    {
        return Err(refusal("invalid_params"));
    }
    Ok(own)
}

/// The policy of a conversation that works on a task, and the secrets that belong to it.
async fn policy_of<'a>(
    link: &Live<'a>,
    params: &Dictionary,
    config: &Live<'_>,
) -> Done<(Live<'a>, Live<'a>)> {
    let own = may_claim(link, params).await?;
    let claim = or_invalid(link, Claim::read(link, params, &own).await).await?;
    let task = &claim.task;
    let parts = [
        "workspace_path",
        "branch_name",
        "tenant",
        "assignee",
        "goal_mode",
        "goal_max_turns",
        "title",
        "body",
        "max_runtime_seconds",
        "id",
        "current_run_id",
    ];
    let [
        cwd,
        branch,
        tenant,
        worker,
        goal,
        turns,
        title,
        body,
        time,
        id,
        run,
    ] = attributes(task, parts).await?;
    let secrets = link.other("builtins:dict").part_of("", ()).await?;
    let launch = link.other(LAUNCH);
    let policy = launch.part_of("", (task, &cwd, config, &secrets)).await?;
    let boards = board_module(link).await?;
    let named = json!({"board": claim.board});
    let root = boards.part_of_named("workspaces_root", (), named).await?;
    let root = root.part_of("resolve", ()).await?;
    let root: String = link.function("builtins:str", [root]).await?;
    let texts: Vec<_> = [title, body].iter().filter_map(some).map(str_of).collect();
    let mut context = params.clone();
    let rows = [
        ("workspace", cwd),
        ("branch", branch),
        ("tenant", tenant),
        ("profile", worker),
        ("workspaces_root", root.into()),
        ("skills", claim.skills.into()),
        ("goal_mode", goal),
        ("goal_max_turns", turns),
        ("goal_text", texts.join("\n\n").into()),
        ("context", claim.context),
        ("max_runtime_seconds", time),
        ("accept_hooks", true.into()),
        ("db", claim.path.into()),
    ];
    for (key, value) in rows {
        context.put(key, value);
    }
    let [request, tools] = attributes(&policy, ["request_json", "toolsets"]).await?;
    let request: Value = serde_json::from_str(request.as_str().unwrap_or_default())
        .map_err(|error| wrong(&error.to_string()))?;
    let mut request = Dictionary::or_empty(Some(&request));
    let rows = [
        ("source", "kanban".into()),
        ("board", claim.board),
        ("task_id", id),
        ("run_id", run),
    ];
    for (key, value) in rows {
        request.put(key, value);
    }
    let text = |value: Value| json_dumps(&value).map_err(|error| wrong(&error.to_string()));
    let mut tools: Vec<String> = members(&tools).into_iter().flatten().map(str_of).collect();
    tools.push("kanban".to_owned());
    tools.sort();
    tools.dedup();
    let named = json!({
        "source": "kanban",
        "platform": "cli",
        "toolsets": Tuple { items: tools },
        "request_json": text(sorted(request.into()))?,
        "kanban_json": text(context.into())?,
    });
    let policy = link
        .other(REPLACE)
        .part_of_named("", [policy], named)
        .await?;
    Ok((policy, secrets))
}

/// What the database of the board says about a claim that is good.
struct Claim<'a> {
    task: Live<'a>,
    board: Value,
    path: String,
    context: Value,
    skills: Vec<Value>,
}

impl<'a> Claim<'a> {
    async fn read(link: &Live<'a>, params: &Dictionary, own: &Value) -> Done<Self> {
        let boards = board_module(link).await?;
        let board: Value = boards
            .call("_require_slug", [params.value("board")])
            .await?;
        let path = if let Some(path) = params.named("db") {
            let path = link.other("pathlib:Path").part_of("", [path]).await?;
            path.part_of_named("resolve", (), json!({"strict": true}))
                .await?
        } else {
            let named = json!({"board": board});
            let path = boards.part_of_named("kanban_db_path", (), named).await?;
            path.part_of("resolve", ()).await?
        };
        let open = reader(link, &path).await?;
        let read = async {
            open.set("row_factory", Object::name("sqlite3:Row")).await?;
            let task = check(&boards, &open, params, own, &board).await?;
            let [id, run, skills] = attributes(&task, ["id", "current_run_id", "skills"]).await?;
            let context = boards.call("build_worker_context", (&open, &id)).await?;
            let mut skills = members(&skills).cloned().unwrap_or_default();
            let state: Value = boards
                .call("_retry_status_for_run", (&open, &id, &run))
                .await?;
            // A reviewer always gets this skill, as from the program that starts workers.
            if is_word(&state, "review") {
                skills.push("sdlc-review".into());
                let mut seen = Vec::new();
                skills.retain(|name| {
                    let is_new = !seen.contains(name);
                    seen.push(name.clone());
                    is_new
                });
            }
            Ok((task, context, skills))
        };
        let read: Done<_> = read.await;
        tell(&open, "close", ()).await?;
        let (task, context, skills) = read?;
        Ok(Self {
            task,
            board,
            path: link.function("builtins:str", [path]).await?,
            context,
            skills,
        })
    }
}

/// The task of a claim. Another worker can have the task now, and then this claim is old.
async fn check<'a>(
    boards: &Live<'a>,
    open: &Live<'_>,
    params: &Dictionary,
    own: &Value,
    board: &Value,
) -> Done<Live<'a>> {
    let stale = || refusal("stale_kanban_claim");
    let task = boards
        .make("get_task", (open, params.value("task_id")))
        .await?;
    let args = Tuple {
        items: (params.value("run_id"),),
    };
    let rows = open
        .part_of("execute", ("SELECT * FROM task_runs WHERE id=?", args))
        .await?;
    let row = rows.make("fetchone", ()).await?;
    let (Some(task), Some(row)) = (task, row) else {
        return Err(stale());
    };
    let row: Dictionary = boards.function("builtins:dict", [row]).await?;
    let parts = ["status", "current_run_id", "id", "claim_lock", "assignee"];
    let [status, run, id, lock, worker] = attributes(&task, parts).await?;
    if !is_word(&status, "running")
        || row.value("status") != "running"
        || run != params.value("run_id")
        || row.value("task_id") != id
        || lock != params.value("claim_lock")
        || row.value("claim_lock") != lock
    {
        return Err(stale());
    }
    let home = "hermes_cli.profiles:resolve_profile_env";
    let home: Value = boards.function(home, [worker]).await?;
    let full = |path: &Value| {
        let path = made("pathlib:Path", &[path]);
        made("pathlib:Path.resolve", &[path])
    };
    let is_same = "operator:eq";
    if !boards.function(is_same, (full(&home), full(own))).await? {
        return Err(refusal("profile_mismatch"));
    }
    let keys = (id, run);
    if let Some(event) = event(open, &keys, "owner_admitted").await? {
        let name = format!("kanban:{}", compact(&(board, &keys.0, &keys.1))?);
        if event["request_id"] != name.as_str() {
            return Err(stale());
        }
    }
    Ok(task)
}

/// The policy with the model of the task. Without any model nothing starts.
async fn launch<'a>(
    task: &Live<'a>,
    cwd: &Value,
    config: &Live<'_>,
    secrets: Value,
) -> Done<Live<'a>> {
    let parts = ["model_override", "provider_override", "reasoning_effort"];
    let wishes = attributes(task, parts).await?;
    let mut params = Dictionary::default();
    params.put("source", "cli");
    params.put("cwd", cwd.clone());
    for (key, value) in ["model", "provider", "reasoning"].into_iter().zip(wishes) {
        if is_true(&value) {
            params.put(key, value);
        }
    }
    let build = task.other("gateway.session_policy:build_policy");
    let named = json!({"private_secrets": secrets});
    let policy = build.part_of_named("", (params, config), named).await?;
    if !policy.field::<Value>("model").await?.is_null() {
        return Ok(policy);
    }
    let find = "hermes_cli.kanban_worker_preflight:task_model";
    let found: Tuple<(Value, Value)> = task.function(find, (task, config)).await?;
    let (model, is_missing) = found.items;
    if is_true(&is_missing) {
        let home = made(
            "hermes_constants:get_hermes_home",
            &crate::gateway::busy::NONE,
        );
        let say = "hermes_cli.kanban_worker_preflight:missing_model_detail";
        let line: Value = task.function(say, (inside(task, "assignee"), home)).await?;
        let error = HermesError::new(REFUSAL, "invalid_params")
            .with("reason", "invalid_params")
            .with("field", "model")
            .with("detail", line);
        return Err(error);
    }
    let named = json!({"model": model});
    task.other(REPLACE).part_of_named("", [policy], named).await
}

/// Takes a task from the worker of the board, and starts its turn.
async fn run(link: &Live<'_>, params: &Dictionary) -> Done<Value> {
    if !may_create(link).await? {
        return Err(refusal("permission_denied"));
    }
    let owner = link.part("authority").await?;
    let store = storage(&owner).await?;
    let place = "persistence_assembly:store_location";
    let place = match owner.made_by(place, [inside(&store, "scope")]).await? {
        Some(place) => place,
        None => store.part("scope.profile_dir").await?,
    };
    let place = owner
        .other("asyncio:to_thread")
        .part_of("", [inside(&place, "resolve")])
        .await?;
    let place: String = owner.function("builtins:str", [place]).await?;
    let request = request_of(params)?;
    let args = (
        inside(&owner, "profile_id"),
        inside(link, "actor.subject"),
        &request,
    );
    let sid = "persistence.authority.bindings:local_session_id";
    let sid: Value = owner.function(sid, args).await?;
    // Python runs this in one step, so a second request for the same attempt cannot come between.
    let known = json!({
        "connection": link, "store": store, "params": params, "sid": sid, "request_id": request,
    });
    let open = must(owner.callback(OPEN, known, &[]).await?)?;
    let open = open.part_of("", ()).await?;
    let chat = open.part_of("__getitem__", [0]).await?;
    let context: String = open.value(1).await?;
    let is_old: bool = open.value(2).await?;
    let context: Value =
        serde_json::from_str(&context).map_err(|error| wrong(&error.to_string()))?;
    let id: Value = chat.field("session_id").await?;
    let event = json!({"db": place, "session_id": id, "request_id": request});
    let known = json!({"params": params, "path": context["db"], "chat": id, "event": event});
    let admit = must(owner.callback(ADMIT, known, &[]).await?)?;
    tracked_write(&owner, json!(admit), json!({})).await?;
    link.make("resume", (&chat, json!({}))).await?;
    // Nobody can answer a question of this turn, so it ends by itself. A request that comes again keeps what the first
    // one said.
    let mut old = None;
    if is_old {
        let find = store.part("admissions.find").await?;
        let named = json!({
            "principal_id": inside(link, "actor.subject"),
            "session_id": id,
            "request_id": request,
        });
        let thread = owner.other("asyncio:to_thread");
        if let Some(row) = thread.make_named("", [find], named).await? {
            old = Some(row.field::<Dictionary>("payload").await?);
        }
    }
    let task = params.value("task_id");
    let mut payload = Dictionary::default();
    payload.put("text", format!("work kanban task {}", str_of(&task)));
    if old.as_ref().is_none_or(|old| old.has("finite")) {
        payload.put("finite", true);
    }
    let mut card = Value::Null;
    if old.is_none_or(|old| old.has("kanban_card_v1")) {
        let run = params.value("run_id");
        card = json!({"board": context.get("board"), "task_id": task, "run_id": run});
    }
    let message = made(
        "gateway.session_contract:Submission",
        &(request, &chat, payload, "queue"),
    );
    let args = (inside(link, "actor"), message);
    let named = json!({"_kanban_card": card});
    let receipt = owner.part_of_named("submit", args, named).await?;
    let receipt: Value = owner
        .function("gateway.session_kanban:asdict", [receipt])
        .await?;
    Ok(json!({"session_id": id, "receipt": receipt}))
}

/// The conversation of an attempt: the saved one, or a new one.
async fn open(link: &Live<'_>, params: &Dictionary, sid: &Value, request: &Value) -> Done<Value> {
    let store = link.given("store");
    let owner = link.part("authority").await?;
    let mut saved = None;
    if store.make("sessions.get", [sid]).await?.is_some() {
        saved = store.make("bindings.receipt", [sid]).await?;
    }
    let Some(saved) = saved else {
        let config = made(
            "gateway.run:_load_gateway_config",
            &crate::gateway::busy::NONE,
        );
        let found = link
            .other(POLICY)
            .part_of("", (link, params, config))
            .await?;
        let part = |place: usize| made("operator:getitem", &(&found, place));
        let named = json!({"trusted_policy": part(0), "trusted_secrets": part(1)});
        let args = (
            &owner,
            inside(link, "actor"),
            json!({"request_id": request}),
        );
        let new = link.other("gateway.session_local:create_local_session");
        let chat = new.part_of_named("", args, named).await?;
        let context = inside(&found.part_of("__getitem__", [0]).await?, "kanban_json");
        let items = (chat, context, false);
        return Ok(json!(Tuple { items }));
    };
    let policy = link.other("gateway.session_policy:restore_policy");
    let policy = policy.part_of("", [inside(&saved, "policy")]).await?;
    let [context] = attributes(&policy, ["kanban_json"]).await?;
    let known: Value = some(&context)
        .and_then(Value::as_str)
        .map_or(Ok(json!({})), serde_json::from_str)
        .map_err(|error| wrong(&error.to_string()))?;
    let is_same = params.0.iter().all(|(key, value)| {
        key.as_str()
            .is_some_and(|key| known.get(key) == Some(value))
    });
    if !link.is_on("native_owner").await? || !has_keys(params) || !is_same {
        return Err(refusal("permission_denied"));
    }
    let restore = link.other("gateway.session_local_recovery:restore_local_session");
    let chat = restore.part_of("", (&owner, sid)).await?;
    let items = (chat, context, true);
    Ok(json!(Tuple { items }))
}

/// Checks the claim and saves that this gateway took it, both in one write. Without this an old worker could go on.
async fn admit(
    near: &Live<'_>,
    params: &Dictionary,
    path: &str,
    chat: &Value,
    mut content: Value,
) -> Done<()> {
    let stale = || refusal("stale_kanban_claim");
    let boards = board_module(near).await?;
    let path = made("pathlib:Path", &[path]);
    let open = near.open("", [path], json!({})).await?;
    let board = open.object()?;
    let keys = (params.value("task_id"), params.value("run_id"));
    let write = async {
        if let Some(found) = event(&board, &keys, "owner_admitted").await? {
            let is_same = found["session_id"] == *chat;
            return if is_same { Ok(()) } else { Err(stale()) };
        }
        let task = boards.make("get_task", (&board, &keys.0)).await?;
        let task = task.ok_or_else(stale)?;
        let parts = ["status", "current_run_id", "claim_lock", "id"];
        let [status, run, lock, id] = attributes(&task, parts).await?;
        if !is_word(&status, "running") || run != keys.1 || lock != params.value("claim_lock") {
            return Err(stale());
        }
        let own = made("psutil:Process", &crate::gateway::busy::NONE);
        content["pid"] = near.function("os:getpid", ()).await?;
        content["birth"] = near
            .function("hermes_cli.process_identity:worker_birth", [own])
            .await?;
        let named = json!({"run_id": run});
        let args = (&board, id, "owner_admitted", content);
        boards
            .make_named("_append_event", args, named)
            .await
            .map(drop)
    };
    let done = boards.within("write_txn", [&board], write).await;
    open.leave(done).await
}

/// Saves that a worker went away without a result.
async fn lost(policy: &Live<'_>, mut loss: Value) -> Done<()> {
    let [context] = attributes(policy, ["kanban_json"]).await?;
    let Some(context) = some(&context).and_then(Value::as_str) else {
        return Ok(());
    };
    let context: Value =
        serde_json::from_str(context).map_err(|error| wrong(&error.to_string()))?;
    if !is_true(&context) {
        return Ok(());
    }
    let (task, run) = (&context["task_id"], &context["run_id"]);
    let Some(run) = crate::gateway::python::whole_number(run) else {
        return Err(wrong("the run of the task has no number"));
    };
    loss["claim_lock"] = context["claim_lock"].clone();
    loss["run_id"] = run.into();
    let boards = board_module(policy).await?;
    let path = made("pathlib:Path", &[&context["db"]]);
    let connect = policy.other(CONNECT);
    let open = connect.open("", [path], json!({})).await?;
    let board = open.object()?;
    let write = async {
        let find = "SELECT status, current_run_id FROM tasks WHERE id=?";
        let rows = board
            .part_of("execute", (find, Tuple { items: (task,) }))
            .await?;
        let row = rows.make("fetchone", ()).await?;
        let Some(row) = row else {
            return Ok(());
        };
        let state: (Value, Value) = (row.value(0).await?, row.value(1).await?);
        // Another worker has the task now, so this loss says nothing about it.
        if state != ("running".into(), run.into()) {
            return Ok(());
        }
        let named = json!({"run_id": run});
        let args = (&board, task, "worker_lost", loss);
        boards
            .make_named("_append_event", args, named)
            .await
            .map(drop)
    };
    let done = boards.within("write_txn", [&board], write).await;
    open.leave(done).await
}
