//! The agent of one turn at work. It is a part of `gateway/run_turn.py` of Hermes.
//!
//! The agent works in its own thread. Some small tasks run next to it: they show what it does, look for a new message
//! of the person, and stop it when it does nothing for too long.

use serde_json::{Value, json};

use super::{
    handle::tool_log,
    tools::{
        CANCELLED, all_of, attributes, is_dict, or_nothing, quiet, sleep, some, spawn, tell,
        wait_for,
    },
};
use crate::gateway::{
    access::{
        ask::{Done, except, is_a, must},
        dictionary::Dictionary,
    },
    busy::made,
    delivery::objects::translated,
    python::{first_letters, number, str_of},
    rules::{
        Call, Rule,
        live::Live,
        values::{Object, is_true, to_text},
    },
};

const IS_CURRENT: &str =
    "gateway.run_turn:GatewayTurnMixin._run_agent_start_turn_worker.<locals>.<lambda>";
const WORK: &str = "gateway.run_turn:GatewayTurnMixin._run_agent_start_turn_worker.<locals>.\
    _run_sync_with_timeout_lifecycle";
const MAY_NOTIFY: &str = "gateway.run_turn:automatic_notices_allowed";

pub(super) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_turn:GatewayTurnMixin._run_agent",
        |call| async {
            const FIRST: [&str; 5] = [
                "message",
                "context_prompt",
                "history",
                "source",
                "session_id",
            ];
            let run = Live::argument(call, "self");
            let given = FIRST.map(Object::argument);
            let named = all_of(call, "turn_kwargs").await?;
            let work = run.make_named("_run_agent_inner", given, named.into());
            let source = [Object::argument("source")];
            run.within("_profile_scope_for_source", source, work).await
        }
    ),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._run_agent_inner",
        |call| async { Box::pin(run_agent(call)).await }
    ),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._run_agent_write_tool_log",
        |call| async {
            match Live::optional(call, "log_queue") {
                Some(queue) => write_log(&queue).await,
                None => Ok(()),
            }
        }
    )
    .keeps(&["log_queue"]),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._await_stream_task",
        |call| async { end_stream(&Live::argument(call, "stream_task")).await }
    )
    .keeps(&["stream_task"]),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._run_agent_track_agent",
        |call| async { Turn::of(call).await?.keep_agent().await }
    ),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._run_agent_fire_pending_interrupt",
        |call, session_key: Value| async {
            let given = |name| Live::argument(call, name);
            let interrupt = Interrupt {
                run: given("self"),
                adapter: given("adapter"),
                agent: given("agent"),
                detected: given("_interrupt_detected"),
                voices: given("streaming_tts_consumer_holder"),
            };
            interrupt
                .fire(&session_key, tell(&given("log"), "", ()))
                .await
        }
    ),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._run_agent_monitor_for_interrupt",
        |call| async {
            let detected = Live::argument(call, "_interrupt_detected");
            Turn::of(call).await?.watch_messages(&detected).await
        }
    ),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._run_agent_backup_interrupt_check",
        |call| async {
            let detected = Live::argument(call, "_interrupt_detected");
            let monitor = Live::argument(call, "interrupt_monitor");
            let turn = Turn::of(call).await?;
            turn.look_again(&detected, &monitor).await
        }
    ),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._run_agent_start_turn_worker",
        |call| async {
            let turn = Turn::of(call).await?;
            turn.start_worker(&Live::argument(call, "run_sync")).await
        }
    ),
    inner!(IS_CURRENT, |call,
                        session_key: Value,
                        run_generation: Value| async {
        if run_generation.is_null() {
            return Ok(true);
        }
        let args = (session_key, run_generation);
        Live::argument(call, "self")
            .says("_is_session_run_current", args)
            .await
    }),
    inner!(WORK, |call| async {
        let done = Live::argument(call, "run_sync").make("", ()).await;
        tell(&Live::argument(call, "worker"), "worker_done.set", ()).await?;
        // `/stop` after the turn must not end the work that the agent left running.
        let holder = Live::argument(call, "agent_holder");
        if holder.is_true().await?
            && let Some(agent) = holder.item(0).await?
        {
            agent.set("_gateway_turn_process_task_id", "").await?;
            let none = json!({"$set": [], "frozen": true});
            agent.set("_gateway_turn_process_baseline", none).await?;
        }
        done
    }),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._reaper_kwargs",
        |call| async { reaper(&Live::argument(call, "worker")).await }
    ),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._agent_activity_summary",
        |call| async {
            let agent = Live::optional(call, "agent");
            let empty = || json!({});
            let Some(agent) = agent else {
                return Ok(empty());
            };
            if agent.child("get_activity_summary").await?.is_none() {
                return Ok(empty());
            }
            let summary = agent.make("get_activity_summary", ()).await;
            Ok(quiet(summary)?.map_or_else(empty, |summary| json!(summary)))
        }
    ),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._run_agent_inactivity_warning",
        |call| async {
            let [run, worker, source] =
                ["self", "worker", "source"].map(|name| Live::argument(call, name));
            warn_person(&run, &worker, &source).await
        }
    ),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._run_agent_timeout_result",
        |call| async {
            let turn = Turn::of(call).await?;
            turn.end_idle(&Live::argument(call, "worker")).await
        }
    ),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._run_agent_await_turn_worker",
        |call| async {
            let given = |name| Live::argument(call, name);
            let turn = Turn::of(call).await?;
            let detected = given("_interrupt_detected");
            let monitor = given("interrupt_monitor");
            turn.wait(&given("worker"), &detected, &monitor).await
        }
    ),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._run_agent_evict_on_fallback",
        |call| async { Turn::of(call).await?.forget_backup().await }
    ),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._run_agent_finalize_streaming_tts",
        |call| async {
            let turn = Turn::of(call).await?;
            let adapter = Live::optional(call, "adapter");
            turn.end_voice(adapter.as_ref()).await
        }
    ),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._run_agent_notify_long_running",
        |call| async {
            let turn = Turn::of(call).await?;
            let disp = Live::argument(call, "disp");
            turn.show_life(&disp, &Live::argument(call, "_executor_task_holder"))
                .await
        }
    ),
];

/// The small tasks next to the agent.
struct Tasks<'a> {
    progress: Option<Live<'a>>,
    log: Option<Live<'a>>,
    stream: Live<'a>,
    tracking: Live<'a>,
    interrupt: Live<'a>,
    life: Option<Live<'a>>,
}

impl<'a> Tasks<'a> {
    async fn start(
        disp: &Live<'a>,
        context: &Live<'a>,
        runner: &Live<'a>,
        id: &Value,
        detected: &Live<'a>,
    ) -> Done<Self> {
        let run = disp.given("self");
        let fields = ["needs_progress_queue", "log_mode_enabled"];
        let [has_progress, has_log] = attributes(disp, fields).await?;
        let mut progress = None;
        if is_true(&has_progress) {
            progress = Some(spawn(runner, "send_progress_messages", ()).await?);
        }
        let mut log = None;
        if is_true(&has_log) {
            let queue = disp.child("log_queue").await?;
            log = Some(spawn(&run, "_run_agent_write_tool_log", [queue]).await?);
        }
        let consumer = run.other("gateway.run_turn:run_turn_stream_consumer");
        let holder = context.part("stream_consumer_holder").await?;
        let stream = spawn(&consumer, "", (holder, id)).await?;
        let tracking = spawn(&run, "_run_agent_track_agent", [context]).await?;
        let watch = "_run_agent_monitor_for_interrupt";
        let interrupt = spawn(&run, watch, (context, detected)).await?;
        Ok(Tasks {
            progress,
            log,
            stream,
            tracking,
            interrupt,
            life: None,
        })
    }
}

/// Runs the agent for one message. Messages that come in this time get their answer after it.
async fn run_agent(call: &Call) -> Done<Option<Live<'_>>> {
    let given = Object::argument;
    let [run, source] = ["self", "source"].map(|name| Live::argument(call, name));
    let is_heartbeat = is_true(&call.get("scheduled_heartbeat").unwrap_or_default());
    if run.says("_get_proxy_url", ()).await? {
        return far_away(&run).await;
    }
    let show = "_run_agent_display_settings";
    let work = (run.part(show).await?, &source);
    let mut disp = must(run.made_by("asyncio:to_thread", work).await?)?;
    if is_heartbeat {
        // Nobody asked for this work, so the chat shows only its result.
        let quiet = json!({
            "tool_progress_enabled": false, "_thinking_enabled": false, "_native_slack_task_cards": false,
            "needs_progress_queue": false,
        });
        let replace = run.other("dataclasses:replace");
        disp = replace.part_of_named("", [&disp], quiet).await?;
    }
    let mut named = Dictionary::default();
    for name in call.others(&["self", "message_type"]).keys() {
        named.put(name, json!(given(name)));
    }
    let voice = Live::optional(call, "message_type");
    let voice = match &voice {
        Some(kind) => kind.known_field::<Value>("value").await?,
        None => None,
    };
    let kind = voice
        .or_else(|| call.get("message_type"))
        .unwrap_or_default();
    let is_voice = to_text(&kind).is_some_and(|kind| kind.to_lowercase() == "voice");
    named.put("voice_turn", is_voice);
    let args = (&disp, Object::name("run_agent:AIAgent"));
    let build = "_run_agent_build_turn_context";
    let parts = run.part_of_named(build, args, named.into()).await?;
    let context = must(parts.item(0).await?)?;
    let runner = must(parts.item(1).await?)?;
    let answered = given("event_message_id");
    let cards = disp.part("_native_slack_task_cards").await?;
    let args = (&context, &runner, &source, answered, cards);
    let place = run.make("_run_agent_bind_turn_wiring", args).await?;
    let args = (&context, given("message_type"));
    tell(&run, "_voice_consult_mark_turn", args).await?;
    let fields = [
        "mute_notification_reply",
        "voice_consult_turn",
        "session_id",
        "run_generation",
    ];
    let [is_muted, is_consult, id, generation] = attributes(&context, fields).await?;
    if !is_heartbeat && !is_true(&is_muted) && !is_true(&is_consult) {
        let holder = context.part("streaming_tts_consumer_holder").await?;
        let args = (&source, given("message_type"), place, holder);
        tell(&run, "_run_agent_start_streaming_tts", args).await?;
    }

    let detected = must(run.made_by("asyncio:Event", ()).await?)?;
    let at_work = must(run.made_by("builtins:list", [json!([null])]).await?)?;
    let shows_life =
        !is_heartbeat && !is_true(&is_muted) && run.other(MAY_NOTIFY).says("", [&source]).await?;
    let tasks = Tasks::start(&disp, &context, &runner, &id, &detected).await?;
    let tasks = if shows_life {
        let args = (&disp, &context, &at_work);
        let life = spawn(&run, "_run_agent_notify_long_running", args).await?;
        let life = Some(life);
        Tasks { life, ..tasks }
    } else {
        tasks
    };
    let work = Work {
        run: &run,
        source: &source,
        context: &context,
        runner: &runner,
        tasks: &tasks,
        detected: &detected,
        holder: &at_work,
        generation,
    };
    let done = Box::pin(work.answer(given("session_key"))).await;
    let named = json!({
        "progress_task": tasks.progress, "log_task": tasks.log, "interrupt_monitor": tasks.interrupt,
        "_notify_task": tasks.life, "tracking_task": tasks.tracking, "stream_task": tasks.stream,
    });
    let clean = "_run_agent_cleanup_turn_tasks";
    run.call_named::<()>(clean, [&context], named).await?;
    let response = match done? {
        End::Response(response) => response,
        End::NextTurn(result) => return Ok(result),
    };
    let mark = "_run_agent_mark_streamed_delivery";
    tell(&run, mark, (&response, &context)).await?;
    let clean = "gateway.run_turn:register_bubble_cleanup";
    run.function::<()>(clean, (&response, context)).await?;
    Ok(response)
}

/// The agent runs in another Hermes.
async fn far_away<'a>(run: &Live<'a>) -> Done<Option<Live<'a>>> {
    let mut named = Dictionary::default();
    for name in [
        "message",
        "context_prompt",
        "history",
        "source",
        "session_id",
        "session_key",
        "run_generation",
        "event_message_id",
        "scheduled_heartbeat",
    ] {
        named.put(name, json!(Object::argument(name)));
    }
    let far = "_run_agent_via_proxy";
    let result = run.make_named(far, (), named.into()).await?;
    // The turn did run, and the queue of the gateway must know it.
    let own = run.other("gateway.session_results:execution_result");
    if let Some(own) = own.make("get", ()).await?
        && !own.call("__contains__", ["result"]).await?
    {
        tell(&own, "__setitem__", ("result", &result)).await?;
    }
    Ok(result)
}

enum End<'a> {
    /// What the agent gave.
    Response(Option<Live<'a>>),
    /// The result of the messages that waited behind this one.
    NextTurn(Option<Live<'a>>),
}

/// The agent at work, with all that belongs to its turn.
struct Work<'r, 'a> {
    run: &'r Live<'a>,
    source: &'r Live<'a>,
    context: &'r Live<'a>,
    runner: &'r Live<'a>,
    tasks: &'r Tasks<'a>,
    detected: &'r Live<'a>,
    /// A list with the task of the agent. The task for the signs of life begins before it.
    holder: &'r Live<'a>,
    generation: Value,
}

impl<'a> Work<'_, 'a> {
    async fn answer(&self, key: Object) -> Done<End<'a>> {
        let (run, context) = (self.run, self.context);
        let start = "_run_agent_start_turn_worker";
        let work = self.runner.part("run_sync").await?;
        let worker = run.part_of(start, (context, work)).await?;
        let task = worker.child("executor_task").await?;
        tell(self.holder, "__setitem__", (0, task)).await?;
        let wait = "_run_agent_await_turn_worker";
        let args = (&worker, context, self.detected, &self.tasks.interrupt);
        let response = run.make(wait, args).await?;
        if let Some(response) = &response
            && is_dict(response).await?
        {
            let is_muted = context.part("mute_notification_reply").await?;
            let args = ("_notification_reply_muted", is_muted);
            tell(response, "__setitem__", args).await?;
        }
        tell(run, "_run_agent_evict_on_fallback", [context]).await?;
        let result = context.part("result_holder").await?.item(0).await?;
        let adapter = run.make("_delivery_adapter_for", [self.source]).await?;
        let end_voice = "_run_agent_finalize_streaming_tts";
        tell(run, end_voice, (context, &adapter)).await?;
        let named = json!({"run_generation": self.generation});
        let args = (&result, &adapter, self.source, &key);
        let drain = "_run_agent_drain_pending";
        let next = run.part_of_named(drain, args, named).await?;
        let (event, text) = (next.item(0).await?, next.value::<Value>(1).await?);
        if event.is_none() && !is_true(&text) {
            return Ok(End::Response(response));
        }
        // The notes of these tasks belong to this turn, and not to the next one.
        let settle = "gateway.run_turn:settle_turn_senders";
        let senders = (&self.tasks.progress, &self.tasks.life);
        run.function::<()>(settle, senders).await?;
        let args = (
            context,
            adapter,
            text,
            event,
            response,
            result,
            &self.tasks.stream,
        );
        let next = "_run_agent_queued_followup";
        run.make(next, args).await.map(End::NextTurn)
    }
}

/// Writes the tools that the agent uses into a file, until somebody ends this task.
async fn write_log(queue: &Live<'_>) -> Done<()> {
    let log = tool_log(queue).await?;
    let done = async {
        loop {
            let line = match queue.make("get_nowait", ()).await {
                Ok(line) => tell(&log, "info", ("%s", line)).await,
                Err(error) => Err(error),
            };
            let Err(error) = except(line)? else {
                continue;
            };
            if is_a(queue, &error, &["queue:Empty"]).await? {
                sleep(queue, 0.3).await?;
            } else {
                let error = error.text();
                tracing::error!("write_tool_log error: {error}");
                sleep(queue, 1).await?;
            }
        }
    };
    let done: Done<()> = done.await;
    // The last tools of the agent can still be in the queue.
    while let Some(line) = quiet(queue.make("get_nowait", ()).await)? {
        if quiet(tell(&log, "info", ("%s", line)).await)?.is_none() {
            break;
        }
    }
    let flush = async {
        for handler in log.part("handlers").await?.items().await? {
            tell(&handler, "flush", ()).await?;
        }
        Ok(())
    };
    quiet(flush.await)?;
    match done {
        Err(error) if error.is(CANCELLED) => Ok(()),
        done => done,
    }
}

/// Gives the task that shows the answer five seconds for its last letters.
pub(super) async fn end_stream(task: &Live<'_>) -> Done<()> {
    let wait = task.other("asyncio:wait_for");
    let done = wait.call_named::<()>("", [task], json!({"timeout": 5.0}));
    let Err(error) = done.await else {
        return Ok(());
    };
    if !error.is(CANCELLED) && !is_a(task, &error, &["builtins:TimeoutError"]).await? {
        return Err(error);
    }
    tell(task, "cancel", ()).await?;
    cancelled(wait_for(task).await)
}

/// `with suppress(asyncio.CancelledError):`.
pub(super) fn cancelled(done: Done<()>) -> Done<()> {
    match done {
        Err(error) if error.is(CANCELLED) => Ok(()),
        done => done,
    }
}

/// The threads that end the work of an agent that does nothing need these parts of its worker.
async fn reaper(worker: &Live<'_>) -> Done<Dictionary> {
    let mut named = Dictionary::default();
    for name in [
        "task_id",
        "process_baseline",
        "worker_done",
        "timeout_fired",
        "cleanup_lock",
    ] {
        named.put(name, json!(worker.part(name).await?));
    }
    named.put("is_still_current", json!(worker.part("is_current").await?));
    Ok(named)
}

/// `threading.Thread(target=target, kwargs=named, name=name, daemon=True).start()`.
async fn start_thread(near: &Live<'_>, target: &str, named: Dictionary, name: &str) -> Done<()> {
    let thread = near.other("threading:Thread");
    let named =
        json!({"target": Object::name(target), "kwargs": named, "name": name, "daemon": true});
    let thread = thread.part_of_named("", (), named).await?;
    tell(&thread, "start", ()).await
}

/// Tells the person that the agent does nothing, before Hermes stops it.
async fn warn_person(run: &Live<'_>, worker: &Live<'_>, source: &Live<'_>) -> Done<()> {
    if !run.other(MAY_NOTIFY).says("", [source]).await? {
        return Ok(());
    }
    let Some(adapter) = run.make("_delivery_adapter_for", [source]).await? else {
        return Ok(());
    };
    let [warning, limit] = attributes(worker, ["agent_warning", "agent_timeout"]).await?;
    let [warning, limit] = [warning, limit].map(|time| number(&time).unwrap_or_default());
    let send = async {
        let named = json!({"minutes": minutes(warning), "remaining": minutes(limit - warning)});
        let text = translated(run, "gateway.progress.stuck_warning", named).await?;
        let place = Object::argument("_status_thread_metadata");
        let place = run
            .made_by("gateway.run:_interim_metadata", [place])
            .await?;
        let app = source.part("platform").await?;
        let named = json!({"metadata": place, "logical_platform": app});
        let chat = source.part("chat_id").await?;
        adapter
            .call_named::<()>("emit_warning", (chat, text), named)
            .await
    };
    if let Err(error) = except(send.await)? {
        let error = error.text();
        tracing::debug!("Inactivity warning send error: {error}");
    }
    Ok(())
}

/// The seconds in whole minutes, and one minute for less.
fn minutes(seconds: f64) -> Value {
    let minutes = (seconds / 60.0).floor();
    let minutes = if minutes == 0.0 { 1.0 } else { minutes };
    crate::gateway::python::whole_number(&minutes.into()).into()
}

/// How the turn of a new message stops the agent.
struct Interrupt<'a> {
    run: Live<'a>,
    adapter: Live<'a>,
    agent: Live<'a>,
    detected: Live<'a>,
    /// A list with the object that speaks the answer.
    voices: Live<'a>,
}

impl Interrupt<'_> {
    /// The new message stays in its queue. The turn takes it from there when the agent has ended.
    async fn fire(&self, key: &Value, log: impl Future<Output = Done<()>>) -> Done<()> {
        let messages = self.adapter.part("_pending_messages").await?;
        let text: Value = match messages.make("get", [key]).await? {
            Some(message) => {
                let text = "_busy_interrupt_text";
                let text: Value = self.run.call(text, [message]).await?;
                some(&text).cloned().unwrap_or_else(|| "".into())
            }
            None => Value::Null,
        };
        log.await?;
        tell(&self.agent, "interrupt", [text]).await?;
        tell(&self.detected, "set", ()).await?;
        if let Some(voice) = self.voices.item(0).await? {
            tell(&voice, "abort", ["barge-in"]).await?;
        }
        Ok(())
    }
}

/// One turn, with the chat that it belongs to.
struct Turn<'a> {
    run: Live<'a>,
    context: Live<'a>,
    key: Value,
}

impl<'a> Turn<'a> {
    async fn of(call: &'a Call) -> Done<Self> {
        let context = Live::argument(call, "turn_ctx");
        Ok(Self {
            run: Live::argument(call, "self"),
            key: context.field("session_key").await?,
            context,
        })
    }

    /// The agent, when it is there. It comes after the start of the turn.
    async fn agent(&self) -> Done<Option<Live<'a>>> {
        let holder = self.context.part("agent_holder").await?;
        holder.item(0).await
    }

    async fn adapter(&self) -> Done<Option<Live<'a>>> {
        let source = self.context.part("source").await?;
        self.run.make("_delivery_adapter_for", [source]).await
    }

    /// Waits for the agent and gives it to the chat, so that `/stop` finds it.
    async fn keep_agent(&self) -> Done<()> {
        let run = &self.run;
        let holder = self.context.part("agent_holder").await?;
        let agent = loop {
            if let Some(agent) = holder.item(0).await? {
                break agent;
            }
            sleep(run, 0.05).await?;
        };
        if !is_true(&self.key) {
            return Ok(());
        }
        let generation: Value = self.context.field("run_generation").await?;
        let args = (&self.key, &generation);
        if !generation.is_null() && !run.says("_is_session_run_current", args).await? {
            let [key, generation] = [&self.key, &generation].map(str_of);
            tracing::info!(
                "Skipping stale agent promotion for {key} — generation {generation} is no longer current"
            );
            return Ok(());
        }
        let state = run.part_of("_session_state", [&self.key]).await?;
        let turn = state.part("turn").await?;
        turn.set("agent", agent).await?;
        turn.set("ctx", &self.context).await?;
        if run.is_on("_draining").await? {
            tell(run, "_update_runtime_status", ["draining"]).await?;
        }
        Ok(())
    }

    /// The adapter and the agent, if a new message waits for the end of the agent.
    async fn waiting(&self) -> Done<Option<Interrupt<'a>>> {
        let Some(adapter) = self.adapter().await? else {
            return Ok(None);
        };
        let has = "has_pending_interrupt";
        if adapter.child(has).await?.is_none() || !adapter.says(has, [&self.key]).await? {
            return Ok(None);
        }
        let Some(agent) = self.agent().await? else {
            return Ok(None);
        };
        Ok(Some(Interrupt {
            run: self.run.clone(),
            adapter,
            agent,
            detected: self.run.given("_interrupt_detected"),
            voices: self.context.part("streaming_tts_consumer_holder").await?,
        }))
    }

    /// Looks for a new message five times in a second, and tells the agent about it.
    async fn watch_messages(&self, detected: &Live<'_>) -> Done<()> {
        if !is_true(&self.key) {
            return Ok(());
        }
        loop {
            sleep(detected, 0.2).await?;
            let look = async {
                let Some(interrupt) = self.waiting().await? else {
                    return Ok(false);
                };
                let log = async {
                    tracing::debug!("Interrupt detected from adapter, signaling agent...");
                    Ok(())
                };
                interrupt.fire(&self.key, log).await.map(|()| true)
            };
            match except(look.await)? {
                Ok(true) => return Ok(()),
                Ok(false) => {}
                Err(error) => {
                    let error = error.text();
                    tracing::debug!("monitor_for_interrupt error (will retry): {error}");
                }
            }
        }
    }

    /// The same look for the case that the task of [`Self::watch_messages`] died.
    async fn look_again(&self, detected: &Live<'_>, monitor: &Live<'_>) -> Done<()> {
        if !is_true(&self.key) || detected.says("is_set", ()).await? {
            return Ok(());
        }
        let Some(interrupt) = self.waiting().await? else {
            return Ok(());
        };
        let log = async {
            let is_done = monitor.says("done", ()).await?;
            let (key, state) = (str_of(&self.key), if is_done { "done" } else { "running" });
            tracing::info!(
                "Backup interrupt detected for session {key} (monitor task state: {state})"
            );
            Ok(())
        };
        interrupt.fire(&self.key, log).await
    }

    /// Starts the agent in its thread. Another thread ends it when it does nothing for too long. That one also works when
    /// this program has too little memory for its other tasks.
    async fn start_worker(&self, work: &Live<'a>) -> Done<Live<'a>> {
        let (run, context) = (&self.run, &self.context);
        let limit = async |name: &str, seconds: u32| -> Done<Option<f64>> {
            let limit = run.function("gateway.run:_float_env", (name, seconds));
            let limit: f64 = limit.await?;
            Ok(Some(limit).filter(|limit| *limit > 0.0))
        };
        let limits = (
            limit("HERMES_AGENT_TIMEOUT", 1800).await?,
            limit("HERMES_AGENT_TIMEOUT_WARNING", 900).await?,
        );
        let [id, generation] = attributes(context, ["session_id", "run_generation"]).await?;
        let id = or_nothing(&id);
        let known = run.other("terminal_backends.process_registry:process_registry");
        let known = known.make("snapshot_running_ids", [&id]).await?;
        context.set("process_task_id", &id).await?;
        context.set("process_baseline", &known).await?;
        let holder = context.part("agent_holder").await?;
        let is_current =
            json!({"self": run, "session_key": self.key, "run_generation": generation});
        let is_current = run.callback(IS_CURRENT, is_current, &[]).await?;
        let new = |name: &str| made(name, &[(); 0]);
        let named = json!({
            "agent_timeout": limits.0, "agent_warning": limits.1, "task_id": id, "process_baseline": known,
            "worker_done": new("threading:Event"), "timeout_fired": new("threading:Event"),
            "cleanup_lock": new("threading:Lock"), "is_current": is_current,
        });
        let worker = run.part_of_named("_RunAgentWorker", (), named).await?;
        if let Some(limit) = limits.0 {
            let mut named = reaper(&worker).await?;
            named.put("agent_holder", json!(holder));
            named.put("timeout", limit);
            named.put("poll_interval", 5.0);
            let watch = "gateway.run:_watch_gateway_turn_inactivity";
            let name = format!("gateway-turn-watchdog-{}", first_letters(&id, 12));
            start_thread(run, watch, named, &name).await?;
        }
        let known = json!({"run_sync": work, "worker": worker, "agent_holder": holder});
        let work = run.callback(WORK, known, &[]).await?;
        let start = "gateway.session_runtime_workers:start_turn_worker";
        run.function::<()>(start, (run, &worker, holder, work))
            .await?;
        Ok(worker)
    }

    /// What the agent did last, and when.
    async fn activity(&self) -> Done<Dictionary> {
        let find = "_agent_activity_summary";
        let activity: Value = self.run.call(find, [self.agent().await?]).await?;
        Ok(Dictionary::or_empty(Some(&activity)))
    }

    /// The result of the agent. After too much time without any work, it is a failed one.
    async fn wait(
        &self,
        worker: &Live<'a>,
        detected: &Live<'_>,
        monitor: &Live<'_>,
    ) -> Done<Option<Live<'a>>> {
        let (run, context) = (&self.run, &self.context);
        let mut was_warned = false;
        loop {
            let task = worker.part("executor_task").await?;
            let tasks = made("builtins:set", &([&task],));
            let wait = run.other("asyncio:wait");
            let ended = wait
                .part_of_named("", [tasks], json!({"timeout": 5.0}))
                .await?;
            if must(ended.item(0).await?)?.is_true().await? {
                return task.make("result", ()).await;
            }
            let fields = ["agent_timeout", "agent_warning"];
            let [limit, warning] = attributes(worker, fields).await?;
            if let Some(limit) = number(&limit) {
                if worker.says("timeout_fired.is_set", ()).await? {
                    break;
                }
                let idle = self.activity().await?;
                let idle = idle.named("seconds_since_activity").cloned();
                let idle = [idle.unwrap_or_else(|| 0.0.into())];
                let idle: f64 = context.call("awake_idle.measure", idle).await?;
                if !was_warned && number(&warning).is_some_and(|warning| idle >= warning) {
                    was_warned = true;
                    let source = context.part("source").await?;
                    let place = context.child("_status_thread_metadata").await?;
                    let warn = "_run_agent_inactivity_warning";
                    tell(run, warn, (worker, source, place)).await?;
                }
                if idle >= limit {
                    let mut named = reaper(worker).await?;
                    let holder = context.part("agent_holder").await?;
                    named.put("agent_holder", json!(holder));
                    let id = or_nothing(&worker.field("task_id").await?);
                    let name = format!("gateway-turn-reaper-{}", first_letters(&id, 12));
                    let end = "gateway.run:_abandon_timed_out_gateway_turn";
                    start_thread(run, end, named, &name).await?;
                    break;
                }
            }
            let look = "_run_agent_backup_interrupt_check";
            tell(run, look, (context, detected, monitor)).await?;
        }
        run.make("_run_agent_timeout_result", (worker, context))
            .await
    }

    /// The result for an agent that did nothing for too long. It says what the agent did last.
    async fn end_idle(&self, worker: &Live<'_>) -> Done<Option<Live<'a>>> {
        let (run, context) = (&self.run, &self.context);
        let agent = self.agent().await?;
        let did = self.activity().await?;
        let or = |name: &str, other: Value| did.named(name).cloned().unwrap_or(other);
        let last = str_of(&or("last_activity_desc", "unknown".into()));
        let idle = or("seconds_since_activity", 0.into());
        let idle = number(&idle).unwrap_or_default();
        let tool = did.some("current_tool").map(str_of);
        let count = or("api_call_count", 0.into());
        let most = or("max_iterations", 0.into());
        let limit: f64 = worker.field("agent_timeout").await?;
        let (key, step, steps) = (str_of(&self.key), str_of(&count), str_of(&most));
        let shown = tool.as_deref().unwrap_or("none");
        tracing::error!(
            "Agent idle for {idle:.0}s (timeout {limit:.0}s) in session {key} | last_activity={last} | \
             iteration={step}/{steps} | tool={shown}"
        );
        if let Some(agent) = agent {
            let why = [
                "_INTERRUPT_REASON_TIMEOUT",
                "_INTERRUPT_TOOL_REASON_TIMEOUT",
            ];
            let [why, of_tool] = why.map(|name| Object::name(&format!("gateway.run:{name}")));
            let end = run.other("gateway.run:request_hard_interrupt");
            let named = json!({"tool_reason": of_tool});
            end.call_named::<()>("", (agent, why), named).await?;
        }
        let progress = "gateway.run_turn:format_iteration_progress";
        let progress: Value = run.function(progress, (&count, most)).await?;
        let seconds = format!("{idle:.0}");
        let (what, named) = match tool {
            Some(tool) => (
                "stuck_tool",
                json!({"tool": tool, "seconds": seconds, "progress": progress}),
            ),
            None => (
                "last_activity",
                json!({"activity": last, "seconds": seconds, "progress": progress}),
            ),
        };
        let mut lines = Vec::new();
        for (what, named) in [
            ("header", json!({"minutes": minutes(limit)})),
            (what, named),
            ("hint", json!({})),
        ] {
            let key = format!("gateway.progress.timeout_{what}");
            lines.push(translated(run, &key, named).await?);
        }
        let mut messages = None;
        if let Some(result) = context.part("result_holder").await?.item(0).await?
            && result.is_true().await?
        {
            messages = result.make("get", ("messages", json!([]))).await?;
        }
        let tools = context.part("tools_holder").await?.item(0).await?;
        let or_empty = |list: Option<Live<'_>>| list.map_or_else(|| json!([]), |list| json!(list));
        let result = json!({
            "final_response": lines.join("\n"), "messages": or_empty(messages), "api_calls": count,
            "tools": or_empty(tools), "history_offset": 0, "failed": true,
        });
        let record = "gateway.session_results:record_terminal_failure";
        run.made_by(record, [result]).await
    }

    /// After an answer from a backup model, the next message tries the first model again with a new agent.
    async fn forget_backup(&self) -> Done<()> {
        let (run, context) = (&self.run, &self.context);
        let Some(agent) = self.agent().await? else {
            return Ok(());
        };
        let Some(model) = agent.known_field::<Value>("model").await? else {
            return Ok(());
        };
        if let Some(result) = context.part("result_holder").await?.item(0).await?
            && result.is_true().await?
            && result.says("get", ["failed"]).await?
        {
            return Ok(());
        }
        let is_benched = run.other("agent.fallback_cooldown:primary_still_benched");
        if is_benched.says("", [&agent]).await? {
            return Ok(());
        }
        // Another provider can have a model with the same name.
        let is_backup: Option<Value> = agent.known_field("_provider_fallback_active").await?;
        if is_backup != Some(true.into()) {
            let source = context.part("source").await?;
            let policy = "gateway.session_policy:policy_for_source";
            let mut own_model = None;
            if let Some(policy) = run.made_by(policy, (run, &source)).await?
                && policy.is_on("model").await?
            {
                let find = "gateway.session_authorities:active_authority";
                let authority = run.made_by(find, [run]).await?;
                let find = "gateway.session_policy:turn_model";
                own_model = run.made_by(find, (policy, authority)).await?;
            }
            let args = (&self.key, source, &agent);
            let named = json!({"policy_model": own_model});
            let first = "_fallback_baseline_model";
            let first: Value = run.call_named(first, args, named).await?;
            let args = (&self.key, &agent, &first);
            if model == first || run.says("_is_intentional_model_switch", args).await? {
                return Ok(());
            }
        }
        let key = some(&self.key).cloned().unwrap_or_else(|| true.into());
        agent.set("_evicted_on_fallback", key).await?;
        tell(run, "_evict_cached_agent", [&self.key]).await
    }

    /// Ends the spoken answer. A voice that already spoke does not speak the same answer again.
    async fn end_voice(&self, adapter: Option<&Live<'_>>) -> Done<()> {
        let holder = "streaming_tts_consumer_holder";
        let Some(voice) = self.context.part(holder).await?.item(0).await? else {
            return Ok(());
        };
        tell(&voice, "finish", ()).await?;
        let wait = async |seconds: f64| {
            let named = json!({"timeout": seconds});
            voice.call_named::<()>("wait_complete", (), named).await
        };
        if let Err(error) = except(wait(10.0).await)? {
            let error = error.text();
            tracing::debug!("streaming TTS wait_complete error: {error}");
        }
        if !voice.is_on("done").await? {
            tell(&voice, "abort", ["streaming TTS finalisation timeout"]).await?;
            wait(2.0).await?;
        }
        if let Some(adapter) = adapter
            && voice.is_on("suppress_whole_file").await?
            && let Some(mark) = adapter.method("_mark_streaming_tts_completed_turn").await?
        {
            let generation: Value = self.context.field("run_generation").await?;
            tell(&mark, "", (&self.key, generation)).await?;
        }
        Ok(())
    }

    /// Tells the person every few minutes that the agent still works.
    async fn show_life(&self, disp: &Live<'_>, at_work: &Live<'_>) -> Done<()> {
        let run = &self.run;
        let clock = run.other("time:time");
        let began: f64 = clock.call("", ()).await?;
        let wait = ("HERMES_AGENT_NOTIFY_INTERVAL", 180);
        let wait: f64 = run.function("gateway.run:_float_env", wait).await?;
        let named = json!({"default": true, "allow_generic": true});
        let mode = ["long_running_notifications"];
        let mode: Value = disp
            .call_named("_display_surface_mode", mode, named)
            .await?;
        if wait <= 0.0 || mode == "off" {
            return Ok(());
        }
        let Some(mut adapter) = self.adapter().await? else {
            return Ok(());
        };
        let mut sign = Sign {
            turn: self,
            at_work,
            message: None,
        };
        loop {
            sleep(run, wait).await?;
            if !sign.is_wanted().await? {
                return Ok(());
            }
            if let Some(new) = self.adapter().await? {
                adapter = new;
            }
            let time = clock.call::<f64>("", ()).await? - began;
            let time = crate::gateway::python::whole_number(&(time / 60.0).floor().into());
            let settings = disp.part("user_config").await?;
            let app = disp.part("platform_key").await?;
            let args = (settings, app, "busy_ack_detail", true);
            let has_steps = disp.says("resolve_display_setting", args).await?;
            let did = self.activity().await?;
            let detail = quiet(about_work(run, &did, has_steps).await)?.unwrap_or_default();
            let text = if mode == "generic" {
                let text: Value = disp.call("_generic_status_phrase", ["status"]).await?;
                str_of(&text)
            } else {
                let named = json!({"minutes": time, "detail": detail});
                translated(run, "gateway.progress.working_heartbeat", named).await?
            };
            match except(sign.show(&adapter, &text).await)? {
                Ok(true) => {}
                Ok(false) => return Ok(()),
                Err(error) => {
                    let error = error.text();
                    tracing::debug!("Long-running notification error: {error}");
                }
            }
        }
    }
}

/// How far the agent is, and what it does now.
async fn about_work(run: &Live<'_>, did: &Dictionary, has_steps: bool) -> Done<String> {
    if did.0.is_empty() {
        return Ok(String::new());
    }
    let mut parts = Vec::new();
    if has_steps {
        let [Some(step), Some(steps)] =
            ["api_call_count", "max_iterations"].map(|name| did.named(name))
        else {
            return Ok(String::new());
        };
        let progress = "gateway.run_turn:format_iteration_progress";
        let progress: Value = run.function(progress, (step, steps)).await?;
        parts.push(str_of(&progress));
    }
    let now = did.some("current_tool");
    parts.extend(now.or_else(|| did.some("last_activity_desc")).map(str_of));
    if parts.is_empty() {
        return Ok(String::new());
    }
    Ok(format!(" — {}", parts.join(", ")))
}

/// The message in the chat that says that the agent still works.
struct Sign<'r, 'a> {
    turn: &'r Turn<'a>,
    at_work: &'r Live<'r>,
    /// The id of the message. The next sign changes this message, if the app can do it.
    message: Option<String>,
}

impl Sign<'_, '_> {
    async fn is_wanted(&self) -> Done<bool> {
        let (agent, task) = (self.turn.agent().await?, self.at_work.item(0).await?);
        let is_wanted = "_should_emit_long_running_notification";
        let args = (&self.turn.key, agent, task);
        self.turn.run.says(is_wanted, args).await
    }

    /// `false` means that nobody wants another sign.
    async fn show(&mut self, adapter: &Live<'_>, text: &str) -> Done<bool> {
        let (run, context) = (&self.turn.run, &self.turn.context);
        let source = context.part("source").await?;
        let chat = source.part("chat_id").await?;
        if let Some(message) = &self.message {
            let edit = adapter.make("edit_message", (&chat, message, text)).await;
            match except(edit)? {
                Ok(Some(edited)) if edited.is_on("success").await? => return Ok(true),
                Ok(_) => {}
                Err(error) => {
                    let error = error.text();
                    tracing::debug!("Heartbeat edit failed: {error}");
                }
            }
        }
        // A new message after the note about a restart would say the opposite of it.
        if !self.is_wanted().await? {
            return Ok(false);
        }
        let app = source.part("platform").await?;
        let place = context.child("_status_thread_metadata").await?;
        let mark = run.other("gateway.run:_non_conversational_metadata");
        let place = mark
            .make_named("", [place], json!({"platform": app}))
            .await?;
        let place = run
            .made_by("gateway.run:_interim_metadata", [place])
            .await?;
        let named = json!({"metadata": place});
        let Some(sent) = adapter.make_named("send", (chat, text), named).await? else {
            return Ok(true);
        };
        let [is_sent, id] = attributes(&sent, ["success", "message_id"]).await?;
        if is_true(&is_sent) && is_true(&id) {
            let id = str_of(&id);
            if context.is_on("_cleanup_progress").await? {
                tell(context, "_cleanup_msg_ids.append", [&id]).await?;
            }
            self.message = Some(id);
        }
        Ok(true)
    }
}
