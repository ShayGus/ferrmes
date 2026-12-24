//! The next gateway takes over a program that lived longer than its gateway. The gateway finds the program with a row
//! in the database, and talks to it through a socket in a folder that only this user can open.

use serde_json::{Value, json};

use super::{KEPT, chat_of, found_in, kept, value_at};
use crate::gateway::{
    access::{
        ask::{Done, is_a},
        dictionary::Dictionary,
    },
    automation::{
        bots::door::text_of,
        tools::{refusal, storage},
    },
    busy::{fields, made},
    python::str_of,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner, plain},
        values::{HermesPath, Object, Tuple, is_true, is_word},
    },
    turn::tools::{CANCELLED, spawn},
};

const MODULE: &str = "gateway.session_detached_workers";
const FITS: &str = "gateway.session_detached_workers:_fits";
const RESUME: &str = "gateway.session_detached_workers:_resume";
const START: &str = "gateway.session_detached_workers:start_reserved_resume_slots";
const RETRY: &str = "gateway.session_detached_workers:_retry_resume_slots";
const AGAIN: &str = "gateway.session_detached_workers:start_reserved_resume_slots.<locals>.again";
const ENDED: &str = "gateway.session_detached_workers:start_reserved_resume_slots.<locals>.ended";
const CLOSE: &str = "gateway.session_detached_workers:_close_unclaimed_handshake";
const SLOTS: &str = "detached_resume_slots";
const PSUTIL: &str = "psutil:Error";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_detached_workers:detach_enabled",
        |call| async {
            let policy = Live::argument(call, "policy");
            let system: String = policy
                .function(
                    "builtins:str",
                    [Object::name(&format!("{MODULE}:sys.platform"))],
                )
                .await?;
            // The gateway and the program check each other with a function that only Linux has.
            let socket = Object::name(&format!("{MODULE}:socket"));
            if system != "linux"
                || !policy
                    .function::<bool>("builtins:hasattr", (socket, "SO_PEERCRED"))
                    .await?
            {
                return Ok(false);
            }
            let config: Dictionary = policy.call("config", ()).await?;
            Ok(config.part("gateway").value("detached_workers") == true)
        }
    )
    .keeps(KEPT),
    plain!(FITS, &[":_MAX_UNIX_PATH"], |call, path: Value| {
        let most: usize = call.need(":_MAX_UNIX_PATH")?;
        text_of(&path).len() <= most
    }),
    flow!(
        "gateway.session_detached_workers:_listener_roots",
        |call| async {
            let near = Live::name(call, "gateway.control_socket:_private_runtime_dir");
            let own: Value = near.call("", ()).await?;
            let shared = match near.function("tempfile:gettempdir", ()).await {
                Err(error) if is_a(&near, &error, &["builtins:OSError"]).await? => Value::Null,
                shared => shared?,
            };
            let last = Object::name(&format!("{MODULE}:_LAST_RESORT_ROOT"));
            let last: Value = near.function("builtins:str", [last]).await?;
            let roots = [own, shared, last].into_iter();
            let roots = roots.filter(|root| !root.is_null());
            Ok(roots.map(|root| text_of(&root)).collect::<Vec<_>>())
        }
    ),
    flow!(
        "gateway.session_detached_workers:socket_path",
        |call, home: Value, execution_id: Value| async {
            socket_path(&Live::name(call, FITS), &home, &execution_id).await
        }
    ),
    flow!(
        "gateway.session_detached_workers:_worker_alive",
        |call, numeric_uid: bool| async {
            is_alive(&Live::argument(call, "record"), numeric_uid).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_detached_workers:_resume_row",
        |call| async {
            resume_row(
                &Live::argument(call, "persistence"),
                &Live::argument(call, "admission"),
            )
            .await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_detached_workers:read_resume_slots",
        |call| async { slots(&Live::argument(call, "authority")).await }
    )
    .keeps(KEPT),
    flow!(START, |call| async {
        start(&Live::argument(call, "authority")).await
    })
    .keeps(KEPT),
    inner!(AGAIN, |call| async {
        let owner = Live::argument(call, "authority");
        owner.other(RETRY).make("", [&owner]).await.map(drop)
    })
    .keeps(KEPT),
    inner!(ENDED, |call| async {
        let count = "gateway.session_runtime_workers:persist_work_count";
        let args = (
            Live::argument(call, "authority"),
            Live::argument(call, "task"),
        );
        let near = Live::name(call, count);
        near.make("", args).await.map(drop)
    })
    .keeps(KEPT),
    flow!(RETRY, |call| async {
        let owner = Live::argument(call, "authority");
        let start = owner.other("gateway.run_runtime:_start_detached_resumes");
        let run = owner.child("runner").await?;
        start.make("", (run, &owner)).await.map(drop)
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_detached_workers:kill_recorded",
        |call| async {
            let record = Live::argument(call, "record");
            let alive = format!("{MODULE}:_worker_alive");
            if !record.function::<bool>(&alive, [&record]).await? {
                return Ok(());
            }
            let pid: Value = value_at(&record, "pid").await?;
            let signal = Object::name("signal:SIGKILL");
            let gone = ["builtins:ProcessLookupError", "builtins:PermissionError"];
            match record.function::<()>("os:killpg", (pid, signal)).await {
                Err(error) if is_a(&record, &error, &gone).await? => Ok(()),
                done => done,
            }
        }
    )
    .keeps(KEPT),
    flow!(RESUME, |call| async {
        let owner = Live::argument(call, "authority");
        let (chat, live) = (Live::argument(call, "ref"), Live::argument(call, "live"));
        let row = Live::argument(call, "row");
        let generation: Value = value_at(&row, "generation").await?;
        let stopped: Value = row.call("pop", ("stop_generation", Value::Null)).await?;
        if stopped == generation {
            // Somebody stopped the turn before. The program gets this stop as soon as the gateway has it.
            owner
                .put("pending_stops", chat_of(&chat).await?, generation)
                .await?;
        }
        owner.make("_stamp_claim", (&chat, &live, &row)).await?;
        let named = json!({"resume": Live::argument(call, "record")});
        let goes_on: Value = owner
            .call_named("_run_claimed", (&chat, live, row), named)
            .await?;
        if is_true(&goes_on) {
            owner.make("_drain", [chat]).await?;
        }
        Ok(())
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_detached_workers:resume_scope",
        |call| async {
            let record = Live::argument(call, "record");
            let mut scope = Dictionary::default();
            for key in ["session_id", "execution_id", "generation", "pid", "birth"] {
                scope.put(key, value_at::<Value>(&record, key).await?);
            }
            let owner = Live::argument(call, "authority");
            scope.put("epoch", owner.field::<Value>("epoch").await?);
            Ok(scope)
        }
    )
    .keeps(KEPT),
    flow!(CLOSE, |call| async {
        close_unclaimed(&Live::argument(call, "task")).await
    })
    .keeps(KEPT),
    flow!("gateway.session_detached_workers:reattach", |call| async {
        let taken = Taken {
            owner: Live::argument(call, "authority"),
            sid: chat_of(&Live::argument(call, "ref")).await?,
            generation: value_at(&Live::argument(call, "row"), "generation").await?,
            record: Live::argument(call, "record"),
        };
        taken.connect(&Live::argument(call, "worker_class")).await
    })
    .keeps(KEPT),
];

/// The place of the socket. It is in the folder of the program, when the path is short enough for the system, or else
/// in a new folder with a name that nobody can guess. There is none when each path is too long.
async fn socket_path(fits: &Live<'_>, home: &Value, id: &Value) -> Done<Option<String>> {
    let folder = format!("{MODULE}:outbox_dir");
    let folder: HermesPath = fits.function(&folder, (home, id)).await?;
    let own = HermesPath {
        path: folder.path.join("control.sock"),
    };
    if fits.says("", [&own]).await? {
        let named = json!({"mode": 0o700, "parents": true, "exist_ok": true});
        let make = fits.other("pathlib:Path.mkdir");
        make.make_named("", [folder], named).await?;
        return Ok(Some(own.path.to_string_lossy().into_owned()));
    }
    let name: String = fits.function("secrets:token_hex", [8]).await?;
    let roots = format!("{MODULE}:_listener_roots");
    let roots: Vec<String> = fits.function(&roots, ()).await?;
    let rights: Value = fits
        .function(
            "operator:or_",
            (Object::name("os:W_OK"), Object::name("os:X_OK")),
        )
        .await?;
    for root in roots {
        let path = std::path::Path::new(&root)
            .join(format!("hmw-{name}"))
            .join("w.sock");
        let path = HermesPath { path };
        if fits.says("", [&path]).await? && fits.function("os:access", (root, &rights)).await? {
            return Ok(Some(path.path.to_string_lossy().into_owned()));
        }
    }
    tracing::warn!(
        "No directory is short enough for a detached worker listener; the turn runs undetached."
    );
    Ok(None)
}

/// Whether the program of the row still runs. Another program can have the same number later, so its start time counts
/// too.
async fn is_alive(record: &Live<'_>, is_number: bool) -> Done<bool> {
    let look = async {
        let pid: Value = value_at(record, "pid").await?;
        let process = record.other("psutil:Process").part_of("", [pid]).await?;
        let birth = "hermes_cli.process_identity:worker_birth";
        let birth: Value = record.function(birth, [&process]).await?;
        if birth != value_at::<Value>(record, "birth").await? {
            return Ok(false);
        }
        let status: Value = process.call("status", ()).await?;
        let dead = json!(Object::name("psutil:STATUS_ZOMBIE"));
        if record.function("operator:eq", (status, dead)).await? {
            return Ok(false);
        }
        if is_number {
            // The name of a user can come from another computer, and that can take long.
            let own: Value = record.function("os:getuid", ()).await?;
            let user = process.part_of("uids", ()).await?;
            return Ok(user.field::<Value>("real").await? == own);
        }
        let own = record.other("psutil:Process").part_of("", ()).await?;
        let own: Value = own.call("username", ()).await?;
        Ok(process.call::<Value>("username", ()).await? == own)
    };
    match look.await {
        Err(error) if is_a(record, &error, &[PSUTIL]).await? => Ok(false),
        found => found,
    }
}

/// The message of a turn as the queue had it. Messages that went together into one turn stay together.
async fn resume_row<'a>(store: &Live<'a>, admission: &Live<'_>) -> Done<Live<'a>> {
    let to_row = store.other("gateway.session_authority:admission_row");
    let row = to_row.part_of("", [admission]).await?;
    let wanted = [
        "target_session_id",
        "admission_id",
        "owner_epoch",
        "generation",
    ];
    let known: [Value; 4] = fields(admission, &wanted).await?;
    let [chat, id, epoch, generation] = known;
    let named = json!({"session_id": chat});
    let all = store.part_of_named("admissions.list", (), named).await?;
    let mut others = Vec::new();
    for other in all.items().await? {
        let wanted = ["admission_id", "status", "owner_epoch", "generation"];
        let [own, status, first, second]: [Value; 4] = fields(&other, &wanted).await?;
        if own != id && is_word(&status, "started") && first == epoch && second == generation {
            others.push(to_row.part_of("", [other]).await?);
        }
    }
    if others.is_empty() {
        return Ok(row);
    }
    let compile = store.other("gateway.session_queue_batch:compile_claim");
    let all: Vec<_> = [&row].into_iter().chain(&others).collect();
    let whole = compile.part_of("", (&row, all)).await?;
    let new = store.other("builtins:dict");
    let named = json!({"batch_rows": others});
    new.part_of_named("", [whole], named).await
}

/// The turns that can go on. This only reads.
async fn slots(owner: &Live<'_>) -> Done<Dictionary> {
    let store = storage(owner).await?;
    let epoch: Value = owner.field("epoch").await?;
    let named = json!({"epoch": epoch});
    let find = "worker_executions.detached_reservations";
    let records = store.part_of_named(find, (), named).await?;
    let mut slots = Dictionary::default();
    for record in records.items().await? {
        let named = json!({"admission_id": value_at::<Value>(&record, "admission_id").await?});
        let Some(admission) = store.make_named("admissions.get", (), named).await? else {
            continue;
        };
        let wanted = ["status", "owner_epoch", "generation"];
        let [status, own, generation]: [Value; 3] = fields(&admission, &wanted).await?;
        if !is_word(&status, "started")
            || own != epoch
            || generation != value_at::<Value>(&record, "generation").await?
        {
            continue;
        }
        let row = owner.other("gateway.session_detached_workers:_resume_row");
        let row = row.part_of("", (&store, admission)).await?;
        let generation: Value = value_at(&row, "generation").await?;
        let stopped: Value = record.call("get", ["stop_generation"]).await?;
        if stopped == generation {
            row.put("", "stop_generation", generation).await?;
        }
        let sid: Value = value_at(&row, "target_session_id").await?;
        let slot = Tuple {
            items: (row, record),
        };
        slots.set(sid, json!(slot));
    }
    Ok(slots)
}

/// Gives each turn to the queue of its chat. When the chat still has a turn, the gateway tries again after its end.
async fn start(owner: &Live<'_>) -> Done<()> {
    let slots = owner.part(SLOTS).await?;
    let chats: Vec<Value> = owner.function("builtins:list", [&slots]).await?;
    for sid in chats {
        let slot = slots.part_of("__getitem__", [&sid]).await?;
        let Some(live) = owner.make("sessions.get", [&sid]).await? else {
            continue;
        };
        let known = json!({"authority": owner});
        if let Some(task) = live.child("task").await?
            && !task.says("done", ()).await?
        {
            let again = owner.callback(AGAIN, known, &["_task"]).await?;
            task.make("add_done_callback", [again]).await?;
            continue;
        }
        let profile: Value = owner.field("profile_id").await?;
        let of = made(&format!("{MODULE}:SessionRef"), &(profile, &sid));
        let row = slot.part_of("__getitem__", [0]).await?;
        let record = slot.part_of("__getitem__", [1]).await?;
        let args = (owner, of, &live, row, record);
        let task = spawn(&owner.other(RESUME), "", args).await?;
        live.set("task", &task).await?;
        slots.make("pop", (&sid, Value::Null)).await?;
        let failed = Object::name("gateway.session_authority:_log_drain_failure");
        task.make("add_done_callback", [failed]).await?;
        let ended = owner.callback(ENDED, known, &["task"]).await?;
        task.make("add_done_callback", [ended]).await?;
    }
    Ok(())
}

/// Nobody waits for the connection any more. A thread still makes it, so this waits for the thread and then closes
/// the connection.
async fn close_unclaimed(task: &Live<'_>) -> Done<()> {
    while !task.says("done", ()).await? {
        match task.made_by("asyncio:shield", [task]).await {
            Err(error) if is_a(task, &error, &[CANCELLED]).await? => {}
            Err(error) if error.is_cancel() => return Err(error),
            Err(_) => break,
            Ok(_) => {}
        }
    }
    if !task.says("cancelled", ()).await? && task.make("exception", ()).await?.is_none() {
        let found = task.part_of("result", ()).await?;
        let socket = found.part_of("__getitem__", [0]).await?;
        socket.make("close", ()).await?;
    }
    Ok(())
}

/// A program that this gateway takes over.
struct Taken<'a> {
    owner: Live<'a>,
    sid: Value,
    generation: Value,
    record: Live<'a>,
}

impl<'a> Taken<'a> {
    /// Connects to the program. There is nothing when this gateway began to stop, so that the next one gets it.
    async fn connect(&self, class: &Live<'a>) -> Done<Option<Live<'a>>> {
        let owner = &self.owner;
        let shake = Object::name(&format!("{MODULE}:_handshake"));
        let thread = owner.other("asyncio:to_thread");
        let task = spawn(&thread, "", (shake, &self.record)).await?;
        let socket = match self.socket(&task).await {
            Err(error) => {
                let classes = [
                    "builtins:OSError",
                    "builtins:ValueError",
                    "builtins:EOFError",
                ];
                return Err(if is_a(owner, &error, &classes).await? {
                    refusal("managed_worker_lost").because(&error)
                } else {
                    error
                });
            }
            Ok(None) => return Ok(None),
            Ok(Some(socket)) => socket,
        };
        let process = owner.other(&format!("{MODULE}:AdoptedProcess"));
        let process = process.part_of("", (socket, &self.record)).await?;
        let worker = class.part_of("", [process]).await?;
        let [pid, birth, id] = [
            value_at::<Value>(&self.record, "pid").await?,
            value_at(&self.record, "birth").await?,
            value_at(&self.record, "execution_id").await?,
        ];
        let who = Tuple {
            items: (&pid, birth),
        };
        worker.set("worker", who).await?;
        worker.set("detachable", true).await?;
        let workers = kept(owner, "_managed_workers").await?;
        workers.put("", &self.sid, &worker).await?;
        let epoch: Value = owner.field("epoch").await?;
        tracing::info!(
            "Re-adopted managed worker {} pid {} (epoch {})",
            str_of(&id),
            str_of(&pid),
            str_of(&epoch)
        );
        Ok(Some(worker))
    }

    async fn socket(&self, task: &Live<'a>) -> Done<Option<Live<'a>>> {
        let owner = &self.owner;
        let found = match owner.other("asyncio:shield").part_of("", [task]).await {
            Err(error) if is_a(owner, &error, &[CANCELLED]).await? => {
                owner.other(CLOSE).make("", [task]).await?;
                return Err(error);
            }
            found => found?,
        };
        let socket = found.part_of("__getitem__", [0]).await?;
        let done = self.confirm(&socket, &found).await;
        if !matches!(done, Ok(true)) {
            socket.make("close", ()).await?;
        }
        Ok(done?.then_some(socket))
    }

    /// Tells the program that this gateway has it now. The gateway does nothing else between its last look and this.
    async fn confirm(&self, socket: &Live<'_>, found: &Live<'_>) -> Done<bool> {
        let owner = &self.owner;
        let waits = owner.part("_managed_reattaching").await?;
        let stops: Value = waits.call("__getitem__", [&self.sid]).await?;
        if is_true(&stops) && found_in(owner, "pending_stops", &self.sid).await? != self.generation
        {
            return Ok(false);
        }
        let end: f64 = found.value(1).await?;
        if owner.function::<f64>("time:monotonic", ()).await? >= end {
            let text = "detached_worker_handshake_timeout";
            return Err(HermesError::new("builtins:TimeoutError", text));
        }
        let epoch: Value = owner.field("epoch").await?;
        let frame = json!({"type": "reattached", "epoch": epoch});
        let frame = made(&format!("{MODULE}:encode_frame"), &[frame]);
        socket.make("setblocking", [false]).await?;
        socket.make("sendall", [frame]).await?;
        socket.make("setblocking", [true]).await?;
        Ok(true)
    }
}
