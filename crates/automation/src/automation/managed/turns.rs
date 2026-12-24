//! One turn in a program of its own, from its start to its end.

use serde_json::{Value, json};

use super::{KEPT, chat_of, found_in, launch::policy_of, open_chat, value_at};
use crate::{
    access::{
        ask::{Done, except, is_a, must},
        dictionary::Dictionary,
    },
    automation::tools::{REFUSAL, kept, off_loop, refusal, tracked_write},
    busy::{made, partial, values},
    python::str_of,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Object, Tuple, is_true, members},
    },
    turn::tools::{CANCELLED, attributes, in_worker, tell},
};

const SPAWNING: &str = "_managed_spawning";
const WORKERS: &str = "_managed_workers";
const HANDED_OFF: &str = "gateway.session_managed_worker:ManagedWorkerHandedOff";
const UNKNOWN: &str = "gateway.session_managed_worker:ManagedExecutionUnknown";
const LOST: &str = "gateway.session_managed_worker:_turn_lost";
const PUMP: &str = "gateway.session_managed_worker:_pump";
const NOTE: &str = "gateway.session_managed_worker:_record_lost_attempt";
const UNKNOWN_LINE: &str = "Worker execution is unknown.";

pub(in crate::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_managed_worker:interrupt_managed",
        |call, generation: Value| async {
            let (owner, chat) = (
                Live::argument(call, "authority"),
                Live::argument(call, "ref"),
            );
            let sid = chat_of(&chat).await?;
            let Some(workers) = owner.child(WORKERS).await? else {
                return Ok(false);
            };
            let Some(worker) = workers.make("get", [&sid]).await? else {
                return Ok(false);
            };
            let args = (Live::argument(call, "actor"), chat, "session:control");
            owner.make("authorize", args).await?;
            owner
                .make("check_approval_generation", (sid, generation))
                .await?;
            if worker.is_on("handed_off").await? {
                return Err(refusal("runtime_draining"));
            }
            worker.make("control", [json!({"type": "stop"})]).await?;
            Ok(true)
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_managed_worker:_interrupted_before_bootstrap",
        |call, cause: Value| async {
            let turn = Turn::of(call).await?;
            turn.interrupted(&cause).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_managed_worker:_latched_stop_cause",
        |call, session_id: Value, generation: Value| async {
            stop_cause(&Live::argument(call, "authority"), &session_id, &generation).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_managed_worker:_mark_spawning",
        |call| async { Turn::of(call).await?.mark().await }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_managed_worker:_stopped_before_spawn",
        |call| async { Turn::of(call).await?.is_stopped().await }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_managed_worker:_spawn_registered_worker",
        |call| async {
            let policy = Live::optional(call, "policy");
            Turn::of(call).await?.spawn(policy).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_managed_worker:admit_managed",
        |call| async {
            let policy = Live::argument(call, "policy");
            Turn::of(call).await?.admit(&policy).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_managed_worker:_finalize_managed_refusal",
        |call, session_id: Value| async {
            let accepted = Live::argument(call, "accepted");
            let wanted = ["failure_reason", "refused_turn_boundary_row_id"];
            let [reason, row]: [Value; 2] = values(&accepted, &wanted).await?;
            if reason != "content_policy_blocked" {
                return Ok(());
            }
            let owner = Live::argument(call, "authority");
            let drop_turn = owner.make(
                "runner._hmwa_retain_content_policy_refused_turn",
                (session_id, Value::Null, row),
            );
            except(drop_turn.await).map(drop)
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_managed_worker:execute_managed",
        |call| async {
            let policy = Live::optional(call, "policy");
            Turn::of(call).await?.execute(policy.as_ref()).await
        }
    )
    .keeps(KEPT),
    flow!("gateway.session_managed_worker:_closer", |call| async {
        let worker = Live::argument(call, "worker");
        let [goes_on] = attributes(&worker, ["handed_off"]).await?;
        let end = if is_true(&goes_on) {
            "release"
        } else {
            "close"
        };
        worker.part(end).await
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_managed_worker:resume_managed",
        |call| async {
            Turn::of(call)
                .await?
                .resume(&Live::argument(call, "record"))
                .await
        }
    )
    .keeps(KEPT),
    flow!(LOST, |call, exc: HermesError| async {
        let turn = Turn::of(call).await?;
        let policy = Live::optional(call, "policy");
        let scope = Live::optional(call, "scope");
        turn.lost(policy, Live::optional(call, "worker"), scope, exc)
            .await
    })
    .keeps(KEPT),
];

/// The gateway stops, and the next one takes the program over. So this turn does not end here.
fn handed_off(error: Option<&HermesError>) -> HermesError {
    let end = HermesError::new(HANDED_OFF, "");
    match error {
        Some(error) => end.because(error),
        None => end,
    }
}

/// Why the gateway stopped a turn before its program was there. Only the first look finds it.
async fn stop_cause(owner: &Live<'_>, chat: &Value, generation: &Value) -> Done<Value> {
    let Some(all) = owner.child("pending_stop_causes").await? else {
        return Ok(Value::Null);
    };
    let found: Option<Tuple<(Value, Value)>> = all.call("pop", (chat, Value::Null)).await?;
    let found = found.map(|found| found.items);
    let cause = found.filter(|(of, _)| of == generation);
    Ok(cause.map_or(Value::Null, |(_, cause)| cause))
}

/// Takes the errors that end a turn: each `Exception`, and a cancel.
async fn loss<T>(near: &Live<'_>, done: Done<T>) -> Done<Done<T>> {
    match done {
        Err(error) if error.is_cancel() && !is_a(near, &error, &[CANCELLED]).await? => Err(error),
        done => Ok(done),
    }
}

/// One turn of a chat.
struct Turn<'a> {
    owner: Live<'a>,
    /// The `SessionRef`. The first helpers of a turn do not get it.
    chat: Option<Live<'a>>,
    sid: Value,
    row: Live<'a>,
}

impl<'a> Turn<'a> {
    async fn of(call: &'a Call) -> Done<Self> {
        let chat = Live::optional(call, "ref");
        let sid = match &chat {
            Some(chat) => chat_of(chat).await?,
            None => Value::Null,
        };
        Ok(Self {
            owner: Live::argument(call, "authority"),
            chat,
            sid,
            row: Live::argument(call, "row"),
        })
    }

    async fn generation(&self) -> Done<Value> {
        value_at(&self.row, "generation").await
    }

    /// The result of the turn. The queue of the chat takes it.
    async fn keep(&self, result: Value) -> Done<()> {
        let id: Value = value_at(&self.row, "admission_id").await?;
        self.owner.put("pending_results", id, result).await
    }

    /// Keeps a result that is ready, and gives its text.
    async fn answer(&self, result: &Live<'_>) -> Done<Value> {
        self.keep(json!({"result": result, "usage": {}})).await?;
        value_at(result, "final_response").await
    }

    /// The program did nothing before the stop.
    async fn interrupted(&self, cause: &Value) -> Done<Value> {
        let mut result = json!({"final_response": "", "interrupted": true});
        if is_true(cause) {
            result["interrupt_message"] = cause.clone();
        }
        self.keep(json!({"result": result, "usage": {}})).await?;
        Ok("".into())
    }

    /// Marks that the program of this turn is not there yet. A stop waits for it then.
    async fn mark(&self) -> Done<Live<'a>> {
        let all = kept(&self.owner, SPAWNING, json!({})).await?;
        let generation: Value = self.row.call("get", ["generation"]).await?;
        all.put("", &self.sid, generation).await?;
        Ok(all)
    }

    async fn unmark(&self) -> Done<()> {
        let forget = format!("{SPAWNING}.pop");
        let args = (&self.sid, Value::Null);
        self.owner.call::<Value>(&forget, args).await.map(drop)
    }

    /// Whether somebody stopped the turn before its program was there.
    async fn is_stopped(&self) -> Done<bool> {
        let owner = &self.owner;
        let generation: Value = self.row.call("get", ["generation"]).await?;
        if generation.is_null() || found_in(owner, "pending_stops", &self.sid).await? != generation
        {
            return Ok(false);
        }
        tell(owner, "pending_stops.__delitem__", [&self.sid]).await?;
        self.unmark().await?;
        let cause = stop_cause(owner, &self.sid, &generation).await?;
        self.interrupted(&cause).await?;
        Ok(true)
    }

    /// Starts the program, and makes it known for a stop. There is none when somebody cancelled the start.
    async fn spawn(
        &self,
        policy: Option<Live<'_>>,
    ) -> Done<Option<Tuple<(Live<'a>, Live<'a>, Value)>>> {
        let owner = &self.owner;
        self.mark().await?;
        let generation: Value = self.row.call("get", ["generation"]).await?;
        let started = match self.start(policy).await {
            Err(error) => {
                self.unmark().await?;
                if !is_a(owner, &error, &[CANCELLED]).await? {
                    return Err(error);
                }
                // The start itself ends a program that comes too late. It got nothing yet.
                let cause = stop_cause(owner, &self.sid, &generation).await?;
                self.interrupted(&cause).await?;
                return Ok(None);
            }
            started => started?,
        };
        let (process, log, lives_on) = started;
        let worker = owner.other("gateway.session_managed_worker:ManagedWorker");
        let worker = worker.part_of("", [&process]).await?;
        if let Some(log) = log {
            worker.make("drain_stderr", [log]).await?;
        }
        kept(owner, WORKERS, json!({}))
            .await?
            .put("", &self.sid, &worker)
            .await?;
        self.unmark().await?;
        let cause = stop_cause(owner, &self.sid, &generation).await?;
        worker.set("stop_cause", cause).await?;
        Ok(Some(Tuple {
            items: (worker, process, lives_on),
        }))
    }

    async fn start(&self, policy: Option<Live<'_>>) -> Done<(Live<'a>, Option<Live<'a>>, Value)> {
        let owner = &self.owner;
        let launch = "gateway.session_managed_worker:_worker_launch";
        let args = vec![json!(owner), json!(self.row), json!(policy)];
        let launch = must(off_loop(owner, launch, args).await?)?;
        let command = launch.part_of("__getitem__", [0]).await?;
        let env = launch.make("__getitem__", [1]).await?;
        let lives_on: Value = launch.value(2).await?;
        let file = made(
            "pathlib:Path",
            &[Object::name("gateway.session_managed_worker:__file__")],
        );
        let folder = owner.other("pathlib:Path.resolve");
        let folder = off_loop(owner, "operator:call", vec![json!(folder), file]).await?;
        let folder = must(folder)?.part_of("parents.__getitem__", [1]).await?;
        let log = owner.other("gateway.session_managed_worker_log:worker_log_path");
        let home: Value = owner.field("profile_id").await?;
        let log = log.make("", [home]).await?;
        let name = |name: &str| Object::name(&format!("gateway.session_managed_worker:{name}"));
        let pipe = json!(name("subprocess.PIPE"));
        let quiet = json!(name("subprocess.DEVNULL"));
        let mut named: Dictionary = owner
            .function("builtins:dict", [name("WORKER_POPEN")])
            .await?;
        let errors = if log.is_some() { &pipe } else { &quiet };
        named.put("cwd", json!(folder));
        named.put("env", json!(env));
        named.put("stdin", pipe.clone());
        named.put("stdout", pipe.clone());
        named.put("stderr", errors.clone());
        let start = owner.other("gateway.session_worker_spawn:acquire_process");
        let args = (name("subprocess.Popen"), command);
        let process = start.make_named("", args, named.into()).await?;
        Ok((must(process)?, log, lives_on))
    }

    /// A chat whose folder is gone, or a command that such a program cannot do, gets its answer without a program.
    async fn admit(&self, policy: &Live<'_>) -> Done<Value> {
        let owner = &self.owner;
        let is_ready = "gateway.session_policy:workspace_ready";
        if !owner.function::<bool>(is_ready, [policy]).await? {
            let find = "gateway.session_policy:recover_workspace";
            let args = vec![json!(owner), self.sid.clone(), json!(policy)];
            if off_loop(owner, find, args).await?.is_none() {
                let result = owner.other("gateway.session_policy:workspace_unavailable_result");
                let result = result.part_of("", [policy]).await?;
                return self.answer(&result).await;
            }
        }
        let check = "gateway.session_managed_worker:_unsupported_command_result";
        if let Some(result) = owner.made_by(check, [&self.row]).await? {
            return self.answer(&result).await;
        }
        let run = "gateway.session_managed_worker:execute_managed";
        owner
            .function(run, (owner, &self.chat, &self.row, policy))
            .await
    }

    async fn execute(&self, policy: Option<&Live<'_>>) -> Done<Value> {
        let owner = &self.owner;
        self.mark().await?;
        // The program reads the `@` words of a message as plain text, so the gateway puts the files in now.
        let read = owner.other("gateway.session_context_refs:managed_turn_text");
        let text = match read.part_of("", (owner, &self.row, policy)).await {
            Err(error) => {
                self.unmark().await?;
                return Err(error);
            }
            text => text?,
        };
        let refused: Value = text.value(1).await?;
        if !refused.is_null() {
            self.unmark().await?;
            let result = "gateway.session_context_refs:refused_turn_result";
            let result = made(result, &(&self.row, &refused));
            self.keep(json!({"result": result, "usage": {}})).await?;
            return Ok(refused);
        }
        if self.is_stopped().await? {
            return Ok("".into());
        }
        let spawn = owner.other("gateway.session_managed_worker:_spawn_registered_worker");
        let args = (owner, &self.chat, &self.row, policy);
        let Some(spawned) = spawn.make("", args).await? else {
            return Ok("".into());
        };
        let worker = spawned.part_of("__getitem__", [0]).await?;
        let process = spawned.part_of("__getitem__", [1]).await?;
        let lives_on: Value = spawned.value(2).await?;
        let workers = owner.part(WORKERS).await?;
        // A stop that came before the program was there goes to it now.
        self.adopt(&worker).await?;
        let mut scope = None;
        let run = self.run(policy, &worker, &process, &lives_on, &mut scope, text);
        let done = match loss(owner, run.await).await {
            Ok(Err(error)) => {
                let scope = scope.as_ref();
                self.end_lost(policy, Some(&worker), scope, &error).await
            }
            Ok(done) => done,
            Err(error) => Err(error),
        };
        self.close(&workers, &worker).await?;
        done
    }

    async fn adopt(&self, worker: &Live<'_>) -> Done<()> {
        let args = (&self.sid, self.generation().await?, worker);
        self.owner.make("adopt_agent", args).await.map(drop)
    }

    /// The turn lets go of its program. A program that goes on for the next gateway keeps running.
    async fn close(&self, workers: &Live<'_>, worker: &Live<'_>) -> Done<()> {
        let args = (&self.sid, Value::Null);
        workers.make("pop", args).await?;
        let end = made("gateway.session_managed_worker:_closer", &[worker]);
        let thread = self.owner.other("asyncio:to_thread");
        thread.make("", [end]).await.map(drop)
    }

    async fn end_lost(
        &self,
        policy: Option<&Live<'_>>,
        worker: Option<&Live<'_>>,
        scope: Option<&Live<'_>>,
        error: &HermesError,
    ) -> Done<Value> {
        let args = json!([
            self.owner, self.chat, self.row, policy, worker, scope, error
        ]);
        self.owner.other(LOST).call("", args).await
    }

    async fn run(
        &self,
        policy: Option<&Live<'_>>,
        worker: &Live<'a>,
        process: &Live<'_>,
        lives_on: &Value,
        scope: &mut Option<Live<'a>>,
        text: Live<'_>,
    ) -> Done<Value> {
        let owner = &self.owner;
        // First the program says who it is. The gateway checks that before the program gets anything.
        let limit = Object::name("gateway.session_managed_worker:HELLO_SECONDS");
        let named = json!({"ack": 0});
        let hello: Value = worker.call_named("next_frame", [limit], named).await?;
        if worker.says("stop.is_set", ()).await? {
            return Err(refusal("managed_worker_stopped"));
        }
        let id: String = value_at(&self.row, "admission_id").await?;
        let mut socket = Value::Null;
        if is_true(lives_on) {
            let home: Value = owner.field("profile_id").await?;
            let args = [
                json!(Object::name("gateway.session_detached_workers:socket_path")),
                home,
                format!("admission-worker:{id}").into(),
            ];
            socket = owner.function("asyncio:to_thread", args).await?;
        }
        let reserve = Object::name("gateway.session_managed_worker:reserve_admission_worker");
        let subject = "gateway.session_managed_worker:owner_worker_subject";
        let named = json!({
            "admission_id": id,
            "process": process,
            "principal_id": value_at::<Value>(&self.row, "principal_id").await?,
            "hello": hello,
            "worker_subject": owner.function::<Value>(subject, ()).await?,
            "detach_socket": socket,
        });
        let reserve = partial(owner, (reserve, owner), named).await?;
        let own = must(tracked_write(owner, json!(reserve), json!({})).await?)?;
        *scope = Some(own.clone());
        let [pid, birth, secret]: [Value; 3] = values(&own, &["pid", "birth", "secret"]).await?;
        let who = Tuple {
            items: (pid, birth),
        };
        worker.set("worker", who).await?;
        let start = "gateway.session_managed_worker:_bootstrap";
        let text = made("operator:getitem", &(text, 0));
        let args = json!([owner, self.chat, self.row, policy, own, text]);
        let args = args.as_array().cloned().unwrap_or_default();
        let frame = must(off_loop(owner, start, args).await?)?;
        if !socket.is_null() {
            let socket = json!({"socket": socket});
            frame.put("", "detach_v1", socket).await?;
        }
        let key: Value = value_at(&frame, "api_key").await?;
        let secrets = [key, secret].into_iter();
        let secrets: Vec<_> = secrets
            .filter(|value| value.as_str().is_some_and(|text| !text.is_empty()))
            .collect();
        worker.make("secrets.extend", [secrets]).await?;
        in_worker::<Value>(worker, "send", [frame]).await?;
        worker.set("detachable", !socket.is_null()).await?;
        worker.make("writer.start", ()).await?;
        self.pump(worker, process, &own).await
    }

    async fn pump(&self, worker: &Live<'_>, process: &Live<'_>, scope: &Live<'_>) -> Done<Value> {
        let args = (&self.owner, &self.chat, &self.row, worker, process, scope);
        self.owner.other(PUMP).call("", args).await
    }

    /// Goes on with a program that the gateway before this one started.
    async fn resume(&self, record: &Live<'_>) -> Done<Value> {
        let owner = &self.owner;
        let scope = owner.other("gateway.session_detached_workers:resume_scope");
        let scope = scope.part_of("", (owner, record)).await?;
        let waits = owner.part("_managed_reattaching").await?;
        waits.put("", &self.sid, false).await?;
        let mut worker = None;
        let done = self.follow(record, &scope, &waits, &mut worker).await;
        let done = match loss(owner, done).await {
            Ok(Err(error)) if is_a(owner, &error, &[HANDED_OFF]).await? => Err(error),
            Ok(Err(error)) => self.lose(record, scope, worker.as_ref(), &error).await,
            Ok(done) => done,
            Err(error) => Err(error),
        };
        if let Some(worker) = worker {
            let workers = owner.part(WORKERS).await?;
            self.close(&workers, &worker).await?;
        }
        done
    }

    async fn follow(
        &self,
        record: &Live<'_>,
        scope: &Live<'_>,
        waits: &Live<'_>,
        worker: &mut Option<Live<'a>>,
    ) -> Done<Value> {
        let owner = &self.owner;
        let generation = self.generation().await?;
        let take = owner.other("gateway.session_detached_workers:reattach");
        let class = Object::name("gateway.session_managed_worker:ManagedWorker");
        let args = (owner, &self.chat, &self.row, record, class);
        let found = take.make("", args).await;
        // The gateway can begin its own stop during this time. Then the next gateway gets the program.
        let stops: Value = waits.call("pop", [&self.sid]).await?;
        let is_stopped = async || -> Done<bool> {
            Ok(found_in(owner, "pending_stops", &self.sid).await? == generation)
        };
        let next = async || {
            open_chat(owner, &self.sid)
                .await?
                .set("handed_off_generation", &generation)
                .await
        };
        *worker = match found {
            Err(error) => {
                let is_gone = is_a(owner, &error, &[CANCELLED]).await?
                    || is_a(owner, &error, &[REFUSAL]).await?
                        && error.field("reason") == "managed_worker_lost";
                if is_gone && is_true(&stops) && !is_stopped().await? {
                    next().await?;
                    return Err(handed_off(Some(&error)));
                }
                return Err(error);
            }
            found => found?,
        };
        if is_true(&stops) && !is_stopped().await? {
            next().await?;
            if let Some(worker) = worker {
                worker.make("hand_off", ()).await?;
            }
            return Err(handed_off(None));
        }
        let worker = must(worker.clone())?;
        self.adopt(&worker).await?;
        worker.make("writer.start", ()).await?;
        self.pump(&worker, &worker.part("process").await?, scope)
            .await
    }

    async fn lose(
        &self,
        record: &Live<'_>,
        scope: Live<'_>,
        worker: Option<&Live<'_>>,
        error: &HermesError,
    ) -> Done<Value> {
        let owner = &self.owner;
        if worker.is_none() {
            let kill = "gateway.session_detached_workers:kill_recorded";
            off_loop(owner, kill, vec![json!(record)]).await?;
            // A signal does not prove that the program ended.
            scope.put("", "require_exit", true).await?;
        }
        let policy = match policy_of(owner, &self.sid).await {
            Err(error) if is_a(owner, &error, &[REFUSAL]).await? => None,
            policy => policy?,
        };
        self.end_lost(policy.as_ref(), worker, Some(&scope), error)
            .await
    }

    /// The end of a turn whose program is gone, or that goes on with the next gateway.
    async fn lost(
        &self,
        policy: Option<Live<'_>>,
        worker: Option<Live<'_>>,
        scope: Option<Live<'_>>,
        error: HermesError,
    ) -> Done<Value> {
        let owner = &self.owner;
        let wanted = ["handed_off", "worker", "stop_cause"];
        let [goes_on, who, cause] = match &worker {
            Some(worker) => attributes(worker, wanted).await?,
            None => [const { Value::Null }; 3],
        };
        if is_true(&goes_on) {
            let who = members(&who).and_then(|who| who.first());
            let pid = who.map_or_else(|| "None".into(), str_of);
            tracing::info!("Managed worker handed off for re-adoption: pid {pid}");
            return Err(handed_off(Some(&error)));
        }
        let is_refusal = is_a(owner, &error, &[REFUSAL]).await?;
        let reason: Value = if is_refusal {
            error.field("reason").clone()
        } else {
            let name = "storage_user_copy:error_type_name";
            owner.function(name, [&error]).await?
        };
        tracing::warn!("Managed worker lost: {}", str_of(&reason));
        let args = (owner, policy, &error, &reason, &scope);
        let Some(scope) = scope.clone() else {
            let is_stop = is_a(owner, &error, &[CANCELLED]).await?;
            if is_stop || is_refusal && reason == "managed_worker_stopped" {
                return self.interrupted(&cause).await;
            }
            owner.other(NOTE).later("", args).await?;
            return Err(error);
        };
        let note = owner.other(NOTE).later("", args).await?;
        let settle = owner.other("gateway.session_managed_worker:_settle_lost");
        settle.make("", (owner, &self.row, scope, note)).await?;
        self.tell_unknown().await?;
        // The queue of the chat waits now for the decision of a person.
        Err(HermesError::new(UNKNOWN, "managed_worker_unknown").because(&error))
    }

    async fn tell_unknown(&self) -> Done<()> {
        let (owner, sid) = (&self.owner, &self.sid);
        let live = open_chat(owner, sid).await?;
        owner.make("_publish_pending", [&self.chat]).await?;
        let id: Value = value_at(&self.row, "admission_id").await?;
        let event = json!({
            "text": UNKNOWN_LINE, "content": UNKNOWN_LINE, "admission_id": id, "outcome": "unknown",
            "status": "error",
        });
        let show = async {
            live.make("controls.snapshot", (sid, Value::Null)).await?;
            live.make("event_stream.publish", (sid, event)).await
        };
        live.hold("event_stream.lock", show).await?;
        let waiter = owner.later("waiters.pop", (id, Value::Null)).await?;
        if let Some(waiter) = waiter
            && !waiter.says("done", ()).await?
        {
            waiter.make("set_result", [UNKNOWN_LINE]).await?;
        }
        Ok(())
    }
}
