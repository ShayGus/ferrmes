//! The work of a run: the agent answers in the background, and all who watch the run see it.

use serde_json::{Map, Value, json};

use super::{
    results::fields,
    run_state::status_of,
    run_table::{event, retire, without_questions},
};
use crate::gateway::{
    profiles::http::{
        Halt, Made, all_of, ask, finish, is_a, later, or_python, part_of, tell, text_of,
    },
    python::{is_true, repr, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Tuple, is_true as is_set},
    },
};

const TEXT: &str = "gateway.platforms.api_server_runs:_execute_run.<locals>._text_cb";
const REMARK: &str = "gateway.platforms.api_server_runs:_execute_run.<locals>._interim_cb";
const QUESTION: &str = "gateway.platforms.api_server_runs:_execute_run.<locals>._control_cb";
const TOOL_START: &str = "gateway.platforms.api_server_runs:_execute_run.<locals>._tool_start";
const TOOL_END: &str = "gateway.platforms.api_server_runs:_execute_run.<locals>._tool_complete";
const PROGRESS: &str =
    "gateway.platforms.api_server_runs:_make_run_event_callback.<locals>._callback";
const APPROVAL: &str =
    "gateway.platforms.api_server_runs:_make_approval_notify.<locals>._approval_notify";
const DELAYS: &str = "gateway.wake:_RETRY_DELAYS_SECONDS";
const LONGEST_PREVIEW: usize = 500;
/// What a client sees of the work of a second agent.
const HELPER_FIELDS: [&str; 21] = [
    "goal",
    "task_count",
    "task_index",
    "subagent_id",
    "child_session_id",
    "delegation_id",
    "parent_id",
    "depth",
    "model",
    "tool_count",
    "status",
    "summary",
    "duration_seconds",
    "input_tokens",
    "output_tokens",
    "reasoning_tokens",
    "api_calls",
    "cost_usd",
    "files_read",
    "files_written",
    "output_tail",
];
/// These can have the output of a tool, so they can have secrets.
const HELPER_TEXTS: [&str; 3] = ["goal", "summary", "output_tail"];
/// The names for a client, and the counters of the agent.
const TOKENS: [(&str, &str); 5] = [
    ("input_tokens", "session_prompt_tokens"),
    ("output_tokens", "session_completion_tokens"),
    ("total_tokens", "session_total_tokens"),
    ("cache_read_tokens", "session_cache_read_tokens"),
    ("cache_write_tokens", "session_cache_write_tokens"),
];

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.platforms.api_server_runs:_execute_run",
        &[],
        |call| {
            Box::pin(async move {
                let done = execute(&call).await;
                Some(Answer::result(done.map(|()| Value::Null)))
            })
        },
    )
    .in_step(),
    Rule::flow(
        "gateway.platforms.api_server_runs:_execute_run_via_live_owner",
        &[],
        |call| {
            Box::pin(async move {
                let done = follow(&call).await;
                Some(Answer::result(done.map(|()| Value::Null)))
            })
        },
    )
    .in_step(),
    Rule::flow(TEXT, &[], |call| {
        Box::pin(async move { finish(text(&call).await.map(|()| Value::Null)) })
    }),
    Rule::flow(REMARK, &[], |call| {
        Box::pin(async move { finish(remark(&call).await.map(|()| Value::Null)) })
    }),
    Rule::flow(QUESTION, &[], |call| {
        Box::pin(async move {
            let name: String = call.get("event_type")?;
            finish(
                tell_all(&call, &name, call.get("prompt")?)
                    .await
                    .map(|()| Value::Null),
            )
        })
    }),
    Rule::flow(TOOL_START, &[], |call| {
        Box::pin(async move { Some(Answer::result(tool_starts(&call).await)) })
    }),
    Rule::flow(TOOL_END, &[], |call| {
        Box::pin(async move { Some(Answer::result(tool_ends(&call).await)) })
    }),
    // `gateway.platforms.api_server:APIServerAdapter._make_run_event_callback` of Hermes is only a call of this one.
    Rule::flow(
        "gateway.platforms.api_server_runs:_make_run_event_callback",
        &[],
        |call| {
            Box::pin(async move {
                let known = json!({
                    "self": Object::argument("self"), "run_id": call.get::<Value>("run_id")?,
                    "loop": Object::argument("loop"), "_api_server": Object::argument("_api_server"),
                });
                let own = Live::argument(&call, "self");
                let names = ["event_type", "tool_name", "preview", "args"];
                let callback = own.callback(PROGRESS, known, &names).await;
                Some(Answer::result(callback.map(|callback| json!(callback))))
            })
        },
    ),
    Rule::flow(PROGRESS, &[], |call| {
        Box::pin(async move { finish(progress(&call).await.map(|()| Value::Null)) })
    }),
    Rule::flow(
        "gateway.platforms.api_server_runs:_make_approval_notify",
        &[],
        |call| Box::pin(async move { Some(Answer::result(approval_callback(&call).await)) }),
    ),
    Rule::flow(APPROVAL, &[], |call| {
        Box::pin(async move { Some(Answer::result(approval(&call).await)) })
    }),
    Rule::flow(
        "gateway.platforms.api_server_runs:_run_agent_sync",
        &[],
        |call| Box::pin(async move { finish(run_agent(&call).await) }),
    ),
    // `gateway.platforms.api_server:APIServerAdapter.run_internal_session_turn` of Hermes is only a call of this one.
    Rule::flow(
        "gateway.platforms.api_server_runs:run_internal_session_turn",
        &[DELAYS],
        |call| Box::pin(async move { finish(wake(&call).await) }),
    )
    .in_step(),
];

/// An error that Hermes ignores there. Only the end of the whole work goes on.
pub(super) fn unless_cancelled(done: Result<Value, HermesError>) -> Result<(), HermesError> {
    match done {
        Err(error) if error.is_cancel() => Err(error),
        Err(error) => {
            tracing::debug!("a run did not take an event: {}", error.class_name());
            Ok(())
        }
        Ok(_) => Ok(()),
    }
}

/// What the result of a turn says about its end, with the answer. Something else than a dictionary says nothing.
pub(super) async fn turn_end(call: &Call, result: Option<&Live<'_>>) -> Result<Value, HermesError> {
    let mut known = Map::new();
    if let Some(result) = result
        && result.is_one_of(&["builtins:dict"]).await?
    {
        let names = [
            "interrupted",
            "failed",
            "partial",
            "completed",
            "turn_exit_reason",
            "pending_steer",
            "error",
        ];
        let get = |name| later(result, "get", json!([name]), json!({}));
        let values = all_of(call, names.map(get)).await?;
        known.extend(names.map(str::to_owned).into_iter().zip(values));
        let text: Value = result.call("get", ["final_response", ""]).await?;
        known.insert("final_response".to_owned(), text);
    }
    Ok(known.into())
}

/// A run while it works.
struct Work<'a> {
    call: &'a Call,
    own: Live<'a>,
    run: Live<'a>,
    /// The event loop. The threads of the agent give it the events.
    event_loop: Live<'a>,
    id: String,
}

impl<'a> Work<'a> {
    async fn of(call: &'a Call) -> Result<Self, HermesError> {
        let run = Live::argument(call, "run");
        let find = Live::name(call, "asyncio:get_running_loop");
        Ok(Self {
            call,
            own: Live::argument(call, "self"),
            id: run.field("run_id").await?,
            run,
            event_loop: find.part_of("", ()).await?,
        })
    }

    async fn is_in(&self, table: &str) -> Result<bool, HermesError> {
        let has = format!("{table}.__contains__");
        self.own.call(&has, [&self.id]).await
    }

    async fn state(&self, status: &str, more: Value) -> Result<(), HermesError> {
        let set = self
            .own
            .call_named::<Value>("_set_run_status", [&self.id, status], more);
        set.await.map(drop)
    }

    /// Gives an event to all who watch, after the events that already wait in the event loop.
    async fn tell_all(&self, event: &Value) -> Result<(), HermesError> {
        let put = part_of(&self.run, "put_event");
        let told = self.event_loop.call("call_soon", json!([put, event]));
        unless_cancelled(told.await)
    }

    /// The last state of the run and its last event. `more` comes after `first` in both.
    async fn end(
        &self,
        status: &str,
        first: Map<String, Value>,
        more: Map<String, Value>,
    ) -> Result<(), HermesError> {
        let (status, first, more) = self.real_end(status, first, more).await?;
        let name = format!("run.{status}");
        let mut state = first.clone();
        state.insert("last_event".to_owned(), name.as_str().into());
        state.extend(more.clone());
        self.state(status, state.into()).await?;
        let mut all = first;
        all.extend(more);
        self.tell_all(&event(&self.id, &name, all)).await
    }

    /// When the gateway ends, it is the reason for the end of each run.
    async fn real_end<'s>(
        &self,
        status: &'s str,
        first: Map<String, Value>,
        more: Map<String, Value>,
    ) -> Result<(&'s str, Map<String, Value>, Map<String, Value>), HermesError> {
        if self.is_in("_shutdown_interrupted_run_ids").await? {
            let why = json!({"error": "Gateway shutdown interrupted the run."});
            return Ok(("interrupted", fields(why), Map::new()));
        }
        Ok((status, first, more))
    }

    /// A function of Rust that the agent calls. `more` has the things that it needs besides the run.
    async fn callback(
        &self,
        name: &str,
        more: Value,
        parameters: &[&str],
    ) -> Result<Value, HermesError> {
        let mut known = fields(json!({
            "self": self.own, "run": self.run, "loop": self.event_loop, "run_id": self.id,
        }));
        known.extend(fields(more));
        let callback = self.own.callback(name, known.into(), parameters).await?;
        Ok(json!(callback))
    }
}

/// Does the turn of a run, and tells its end.
async fn execute(call: &Call) -> Result<(), HermesError> {
    let work = Work::of(call).await?;
    let done = match work.turn().await {
        Err(error) => work.failed(error).await,
        done => done,
    };
    // The thread of the agent can still wait for an answer.
    let key: Value = work.run.field("approval_session_key").await?;
    without_questions(call, &key).await?;
    work.tell_all(&Value::Null).await?;
    retire(call, &work.id).await?;
    done
}

impl Work<'_> {
    async fn turn(&self) -> Result<(), HermesError> {
        let started: f64 = ask(self.call, "time:perf_counter", json!([])).await?;
        // The gateway can end, or the client can stop the run, before the work starts.
        if self.is_in("_shutdown_interrupted_run_ids").await? {
            return self.end("interrupted", Map::new(), Map::new()).await;
        }
        self.state("running", json!({})).await?;
        if self.is_in("_stopping_run_ids").await? {
            return self.end("cancelled", Map::new(), Map::new()).await;
        }
        let (result, usage, runtime) = match self.run.child("admission").await? {
            Some(admission) => self.watch(&admission).await?,
            None => self.agent().await?,
        };
        let now: f64 = ask(self.call, "time:perf_counter", json!([])).await?;
        self.own
            .call::<Value>("_record_api_metrics", json!([usage, now - started]))
            .await?;
        self.answered(result.as_ref(), &usage, runtime).await
    }

    /// The owner of all chats does the turn. The run only watches it.
    async fn watch(
        &self,
        admission: &Live<'_>,
    ) -> Result<(Option<Live<'_>>, Value, Value), HermesError> {
        let tools = self
            .own
            .make(
                "_make_run_event_callback",
                json!([self.id, self.event_loop]),
            )
            .await?;
        let tools = json!({"tool_cb": tools});
        let question = self
            .callback(QUESTION, json!({}), &["event_type", "prompt"])
            .await?;
        let named = json!({
            "stream_delta_callback": self.callback(TEXT, json!({}), &["delta"]).await?,
            "tool_start_callback":
                self.callback(TOOL_START, tools.clone(), &["call_id", "name", "args"]).await?,
            "tool_complete_callback":
                self.callback(TOOL_END, tools, &["call_id", "name", "args", "result"]).await?,
        });
        let turn = Live::name(self.call, "gateway.session_api_turn:observe_api_turn");
        let turn = turn.part_of_named("", [admission], named);
        let questions = Live::name(self.call, "gateway.session_api_turn:observe_api_controls");
        let both = questions
            .within("", json!([admission, question]), turn)
            .await?;
        let (result, usage) = (both.item(0).await?, both.value::<Value>(1).await?);
        let mut runtime = usage.get("runtime").cloned().unwrap_or_default();
        if !is_set(&runtime)
            && let Some(result) = &result
            && result.is_one_of(&["builtins:dict"]).await?
        {
            runtime = result.call("get", ["runtime"]).await?;
        }
        Ok((result, usage, runtime))
    }

    /// An agent of this listener does the turn, in its own thread.
    async fn agent(&self) -> Result<(Option<Live<'_>>, Value, Value), HermesError> {
        let Self {
            call,
            own,
            run,
            id,
            event_loop,
            ..
        } = self;
        let make = async {
            let mut named: Value = run.field("agent_kwargs").await?;
            named["stream_delta_callback"] = self.callback(TEXT, json!({}), &["delta"]).await?;
            named["tool_progress_callback"] = own
                .call("_make_run_event_callback", json!([id, event_loop]))
                .await?;
            named["interim_assistant_callback"] =
                self.callback(REMARK, json!({}), &["text"]).await?;
            own.make_named("_create_agent", (), named).await
        };
        let agent = own
            .within("_profile_scope", [part_of(run, "request_profile")], make)
            .await?;
        own.call::<Value>("_active_run_agents.__setitem__", json!([id, agent]))
            .await?;
        let server = json!({"_api_server": Object::argument("_api_server")});
        let of_runs = |name| format!("gateway.platforms.api_server_runs:{name}");
        let approval = Live::name(call, &of_runs("_make_approval_notify"));
        let approval = approval
            .make_named("", json!([own, run]), server.clone())
            .await?;
        let work = Object::name(&of_runs("_run_agent_sync"));
        let work = json!([work, own, run, agent, approval]);
        let work = Made::by("functools:partial", work, server);
        let gate = "gateway.platforms.api_server_drain:drain_gate";
        let gate = json!({"drain_gate": Made::by(gate, json!([own]), json!({}))});
        let submit = Live::name(call, &of_runs("_submit_api_worker"));
        let all = submit
            .part_of_named("", json!([event_loop, work]), gate)
            .await?;
        Ok((all.item(0).await?, all.value(1).await?, all.value(2).await?))
    }

    async fn answered(
        &self,
        result: Option<&Live<'_>>,
        usage: &Value,
        runtime: Value,
    ) -> Result<(), HermesError> {
        // Another client can stop the turn too, so the result says how it ended.
        let known = turn_end(self.call, result).await?;
        let (status, more) = status_of(&known);
        if status == "cancelled" {
            return self.end(status, Map::new(), more).await;
        }
        let get = |name| known.get(name).filter(|value| is_set(value));
        if get("failed").is_some() {
            let error = get("error").cloned();
            let error = Self::error_text(&error.unwrap_or_else(|| "agent run failed".into()));
            return self
                .end(status, fields(json!({"error": error})), more)
                .await;
        }
        let asked = ["requested_provider", "requested_model", "route"];
        let ask = |name| {
            let choice = part_of(&self.run, "agent_kwargs");
            later(choice, "get", json!([name]), json!({}))
        };
        let [provider, model, route] = all_of(self.call, asked.map(ask)).await?;
        let is_asked = is_set(&provider) || is_set(&model);
        let source = if is_set(&route) {
            "model_routes"
        } else if is_asked {
            "raw_request"
        } else {
            "global"
        };
        let runtime = if is_set(&runtime) { runtime } else { json!({}) };
        let asked = is_asked.then(|| json!({"provider": provider, "model": model}));
        let named = json!({"runtime": runtime, "requested_runtime": asked, "route_source": source});
        let runtime: Value = self
            .own
            .call_named("_sanitize_runtime_metadata", (), named)
            .await?;
        let first = json!({
            "output": known.get("final_response").cloned().unwrap_or_else(|| "".into()), "usage": usage,
            "runtime": runtime,
        });
        self.end(status, fields(first), more).await
    }

    fn error_text(error: &Value) -> Value {
        let server = Object::argument("_api_server");
        later(server, "_redact_api_error_text", json!([error]), json!({}))
    }

    async fn failed(&self, error: HermesError) -> Result<(), HermesError> {
        let Self { call, id, .. } = self;
        if error.class_name() == "CancelledError" {
            self.end("cancelled", Map::new(), Map::new()).await?;
            return Err(error);
        }
        if error.is_cancel() {
            return Err(error);
        }
        let end = |text: Value| self.end("failed", fields(json!({"error": text})), Map::new());
        let no_login = part_of(
            Object::argument("_api_server"),
            "_ProviderAuthResolutionError",
        );
        if is_a(call, &error, no_login).await {
            let why = text_of(call, &error).await;
            tracing::warn!("Provider resolution failed for run={id}: {why}");
            return end(later(&error, "user_text", json!([]), json!({}))).await;
        }
        if error.field("reason") == "admission_queued" {
            // The next owner of the chats does it, so the client must not send it again.
            self.state("queued", json!({"last_event": "run.queued"}))
                .await?;
            let text = fields(json!({"message": text_of(call, &error).await}));
            return self.tell_all(&event(id, "run.queued", text)).await;
        }
        tracing::error!("[api_server] run {id} failed: {}", error.class_name());
        end(Self::error_text(&json!(error))).await
    }
}

/// Another program has the chat open and does the turn. The run waits for its answer.
async fn follow(call: &Call) -> Result<(), HermesError> {
    let work = Work::of(call).await?;
    let how = |is_done: bool, is_stopped: bool| {
        fields(json!({"completed": is_done, "partial": false, "interrupted": is_stopped}))
    };
    // This program cannot take the message back, so a stop ends only the run.
    let wait = async {
        let record = Live::argument(call, "record");
        let delivery: Value = record.call("__getitem__", ["delivery_id"]).await?;
        work.state("running", json!({"delivery_id": delivery}))
            .await?;
        let stops = part_of(&work.own, "_stopping_run_ids.__contains__");
        let stops = Made::by("functools:partial", json!([stops, work.id]), json!({}));
        let wait = Live::name(
            call,
            "gateway.platforms.api_server_bot_chat:await_live_delivery",
        );
        let args = json!([work.own, Object::argument("home"), record, null]);
        let end: Map<String, Value> = wait
            .call_named("", args, json!({"should_stop": stops}))
            .await?;
        let get = |name| end.get(name).filter(|value| is_true(value)).cloned();
        let status = end
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or_default();
        match status {
            "queued" | "claimed" | "cancelled" => work.end_now("cancelled", how(false, true)).await,
            "settled" => {
                let mut more = how(true, false);
                let text = get("reply").unwrap_or_else(|| "".into());
                more.extend(fields(json!({"output": text, "usage": {}})));
                work.end_now("completed", more).await
            }
            _ => {
                let mut more = how(false, false);
                let text = || format!("Bot Chat delivery {status}").into();
                more.insert("error".to_owned(), get("error").unwrap_or_else(text));
                more.extend(get("reason").map(|reason| ("reason".to_owned(), reason)));
                work.end_now("failed", more).await
            }
        }
    };
    let done = match wait.await {
        Err(error) if error.class_name() == "CancelledError" => {
            work.end_now("cancelled", how(false, true)).await?;
            Err(error)
        }
        Err(error) if !error.is_cancel() => {
            let kind = error.class_name();
            tracing::error!(
                "[api_server] run {} (live Bot Chat) failed: {kind}",
                work.id
            );
            let mut more = how(false, false);
            more.insert("error".to_owned(), text_of(call, &error).await.into());
            work.end_now("failed", more).await
        }
        done => done,
    };
    let last = work.run.call("put_event", [Value::Null]).await;
    unless_cancelled(last)?;
    retire(call, &work.id).await?;
    done
}

impl Work<'_> {
    /// The same as [`Work::end`], but nothing waits in the event loop.
    async fn end_now(&self, status: &str, more: Map<String, Value>) -> Result<(), HermesError> {
        let (status, more, _) = self.real_end(status, more, Map::new()).await?;
        let name = format!("run.{status}");
        let mut state = more.clone();
        state.insert("last_event".to_owned(), name.as_str().into());
        self.state(status, state.into()).await?;
        let event = event(&self.id, &name, more);
        unless_cancelled(self.run.call("put_event", [event]).await)
    }
}

/// A callback gives an event to the event loop, from any thread. The run drops it when nobody can watch it any more.
async fn tell_all(call: &Call, name: &str, more: Map<String, Value>) -> Result<(), Halt> {
    let id: String = or_python(call.get("run_id"))?;
    let put = part_of(Object::argument("run"), "put_event");
    let args = json!([put, event(&id, name, more)]);
    let told = tell(call, "loop", "call_soon_threadsafe", args).await;
    Ok(unless_cancelled(told)?)
}

/// The next part of the answer.
async fn text(call: &Call) -> Result<(), Halt> {
    let part: Value = call.get("delta").unwrap_or_default();
    if part.is_null() {
        return Ok(());
    }
    tell_all(call, "message.delta", fields(json!({"delta": part}))).await
}

/// A remark of the agent between two steps. It is not a part of the answer.
async fn remark(call: &Call) -> Result<(), Halt> {
    let text: Value = call.get("text").unwrap_or_default();
    let is_empty = text.as_str().is_none_or(|text| text.trim().is_empty());
    if is_empty && text.get(HALVES).is_none() {
        return Ok(());
    }
    let is_old = is_set(&call.get("already_streamed").unwrap_or_default());
    let more = json!({"text": text, "already_streamed": is_old});
    tell_all(call, "message.interim", fields(more)).await
}

async fn tool_starts(call: &Call) -> Result<Value, HermesError> {
    let get = |name| call.get::<Value>(name).unwrap_or_default();
    let (id, name, args) = (get("call_id"), get("name"), get("args"));
    let known = if is_set(&args) {
        args.clone()
    } else {
        json!({})
    };
    let preview = "agent.display:build_tool_preview";
    let preview: Value = ask(call, preview, json!([name, known])).await?;
    let preview = if is_set(&preview) { preview } else { "".into() };
    let args = json!(["tool.started", name, preview, args]);
    let progress = Live::argument(call, "tool_cb");
    progress
        .call_named("", args, json!({"tool_call_id": id}))
        .await
}

async fn tool_ends(call: &Call) -> Result<Value, HermesError> {
    let get = |name| call.get::<Value>(name).unwrap_or_default();
    let (id, name) = (get("call_id"), get("name"));
    let find = "agent.display:_detect_tool_failure";
    let found: Tuple<(Value, Value)> = ask(call, find, json!([name, get("result")])).await?;
    let named = json!({"tool_call_id": id, "is_error": is_set(&found.items.0)});
    let args = json!(["tool.completed", name, null, get("args")]);
    Live::argument(call, "tool_cb")
        .call_named("", args, named)
        .await
}

/// `round(number, 3)` of Python.
fn rounded(number: &Value) -> Value {
    match number.as_f64().filter(|_| number.is_f64()) {
        Some(number) => format!("{number:.3}")
            .parse::<f64>()
            .map_or_else(|_| number.into(), Value::from),
        None => number.clone(),
    }
}

async fn without_secrets(call: &Call, text: Value) -> Result<Value, HermesError> {
    let hide = "redact_sensitive_text";
    let server = Live::argument(call, "_api_server");
    server
        .call_named(hide, [text], json!({"force": true}))
        .await
}

/// What a text with half of a surrogate pair has in place of its letters.
const HALVES: &str = "$codes";

fn is_known_text(value: &Value) -> bool {
    value.is_string() || value.get(HALVES).is_some()
}

/// The start of the result of a tool. The secrets go out first, so that no half of one stays at the end.
/// `gateway.platforms.api_server_runs:_tool_completed_preview` of Hermes.
async fn preview(call: &Call) -> Result<Value, HermesError> {
    let result: Value = call.get("result").unwrap_or_default();
    let text = match result {
        Value::Null => return Ok("".into()),
        text if is_known_text(&text) => text,
        result => {
            let named = json!({"ensure_ascii": false, "default": Object::name("builtins:str")});
            json!(Made::by("json:dumps", [result], named))
        }
    };
    let mut text = without_secrets(call, text).await?;
    if let Some(known) = text.as_str() {
        if known.chars().count() > LONGEST_PREVIEW {
            let start: String = known.chars().take(LONGEST_PREVIEW - 3).collect();
            text = format!("{start}...").into();
        }
    } else if let Some(Value::Array(letters)) = text.get_mut(HALVES)
        && letters.len() > LONGEST_PREVIEW
    {
        letters.truncate(LONGEST_PREVIEW - 3);
        letters.extend(vec![u32::from('.').into(); 3]);
    }
    Ok(text)
}

/// What the agent and its tools do now. A client does not see all of it.
async fn progress(call: &Call) -> Result<(), Halt> {
    let id: String = or_python(call.get("run_id"))?;
    let name: String = or_python(call.get("event_type"))?;
    let get = |name| call.get::<Value>(name).unwrap_or_default();
    let number = |more: &mut Map<String, Value>| {
        let id = get("tool_call_id");
        if is_set(&id) {
            more.insert("tool_call_id".to_owned(), id);
        }
    };
    let more = match name.as_str() {
        "tool.started" => {
            let mut more = fields(json!({"tool": get("tool_name"), "preview": get("preview")}));
            number(&mut more);
            more
        }
        "tool.completed" => {
            let time = call.get::<Value>("duration").unwrap_or_else(|| json!(0));
            let is_wrong = call
                .get::<Value>("is_error")
                .unwrap_or_else(|| false.into());
            let mut more = fields(json!({
                "tool": get("tool_name"), "duration": rounded(&time), "error": is_wrong,
            }));
            number(&mut more);
            more.insert("preview".to_owned(), preview(call).await?);
            more
        }
        "reasoning.available" => {
            let text = Some(get("preview")).filter(is_set);
            fields(json!({"text": text.unwrap_or_else(|| "".into())}))
        }
        "subagent.start" | "subagent.complete" => {
            let mut more = Map::new();
            if !get("preview").is_null() {
                let text = json!(Made::by("builtins:str", [get("preview")], json!({})));
                more.insert("preview".to_owned(), without_secrets(call, text).await?);
            }
            for field in HELPER_FIELDS {
                let mut value = get(field);
                if value.is_null() {
                    continue;
                }
                if HELPER_TEXTS.contains(&field) && is_known_text(&value) {
                    value = without_secrets(call, value).await?;
                }
                more.insert(field.to_owned(), value);
            }
            more
        }
        _ => return Ok(()),
    };
    let own = Live::argument(call, "self");
    let state: Option<Live<'_>> = own.make("_run_statuses.get", [&id]).await?;
    let status = match state {
        Some(state) => state.call("get", ["status", "running"]).await?,
        None => Value::from("running"),
    };
    let last = json!({"last_event": name});
    own.call_named::<Value>("_set_run_status", json!([id, status]), last)
        .await?;
    if let Some(events) = own.make("_run_streams.get", [&id]).await? {
        let args = json!([part_of(events, "put_nowait"), event(&id, &name, more)]);
        let told = tell(call, "loop", "call_soon_threadsafe", args).await;
        unless_cancelled(told)?;
    }
    Ok(())
}

/// What the agent calls when it asks for a permission.
async fn approval_callback(call: &Call) -> Result<Value, HermesError> {
    let run = Live::argument(call, "run");
    let event_loop = Made::by("asyncio:get_running_loop", json!([]), json!({}));
    let known = json!({
        "self": Object::argument("self"), "run_id": part_of(&run, "run_id"), "q": part_of(&run, "queue"),
        "loop": event_loop, "_api_server": Object::argument("_api_server"),
    });
    let callback = run.callback(APPROVAL, known, &["approval_data"]).await?;
    Ok(json!(callback))
}

/// A client sees the question without the secrets in the command.
async fn approval(call: &Call) -> Result<Value, HermesError> {
    let id = Object::argument("run_id");
    let make = json!([id, Object::argument("approval_data")]);
    let event: Value = tell(call, "_api_server", "_approval_request_event", make).await?;
    let named = json!({"last_event": "approval.request", "approval": event});
    let own = Live::argument(call, "self");
    let state = json!([id, "waiting_for_approval"]);
    own.call_named::<Value>("_set_run_status", state, named)
        .await?;
    let args = json!([part_of(Object::argument("q"), "put_nowait"), event]);
    let told = tell(call, "loop", "call_soon_threadsafe", args).await;
    unless_cancelled(told)?;
    Ok(Value::Null)
}

/// The turn of a run in the thread of its agent. The result has the answer, the tokens, and the model that answered.
async fn run_agent(call: &Call) -> Result<Value, Halt> {
    let run = Live::argument(call, "run");
    let own = Live::argument(call, "self");
    let agent = Live::argument(call, "agent");
    // What the thread knows about the run, with the function that takes it back.
    let mut known: Vec<(Live<'_>, &str)> = Vec::new();
    let work = async {
        let done = start(call, &run, &mut known).await;
        end(call, &run, known).await?;
        done
    };
    let result = own
        .within("_profile_scope", [part_of(&run, "request_profile")], work)
        .await?;
    let get = |name: &str, or: Value| {
        let args = json!([agent, name, or]);
        json!(Made::by("builtins:getattr", args, json!({})))
    };
    let tokens = TOKENS.map(|(_, counter)| get(counter, 0.into()));
    let tokens = all_of(call, tokens).await?;
    let usage: Map<String, Value> = TOKENS
        .iter()
        .zip(&tokens)
        .map(|((name, _), count)| ((*name).to_owned(), whole(count).into()))
        .collect();
    let model = ["provider", "model"].map(|name| get(name, "".into()));
    let [provider, model] = all_of(call, model).await?;
    let text = |value: Value| if value.is_string() { value } else { "".into() };
    let runtime = json!({"provider": text(provider), "model": text(model)});
    Ok(json!(Tuple {
        items: (result, usage, runtime)
    }))
}

/// A counter of an agent. An agent does not always have it.
fn whole(count: &Value) -> i64 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "`int(count)` of Python does it too"
    )]
    let cut = || count.as_f64().map(|count| count as i64);
    count.as_i64().or_else(cut).unwrap_or_default()
}

/// Tells the thread which run it works for, and does the turn. The things are in variables of the thread, because more
/// than one run can work in this process.
async fn start<'a>(
    call: &'a Call,
    run: &Live<'a>,
    known: &mut Vec<(Live<'a>, &'static str)>,
) -> Result<Option<Live<'a>>, HermesError> {
    let key = part_of(run, "approval_session_key");
    let python = |name| Live::name(call, name);
    let set = python("approval.context:set_current_session_key");
    let set = set.part_of("", [&key]).await?;
    known.push((set, "approval.context:reset_current_session_key"));
    let parts = [
        "session_id",
        "run_id",
        "request_profile",
        "session_history_delivery",
    ];
    let [chat, id, profile, is_saved] = all_of(call, parts.map(|name| part_of(run, name))).await?;
    let or_empty = |value: &Value| {
        if is_set(value) {
            value.clone()
        } else {
            "".into()
        }
    };
    let own = Live::argument(call, "self");
    let named = json!({
        "chat_id": or_empty(&chat), "session_key": key, "session_id": or_empty(&chat),
        "profile": or_empty(&profile),
        // Work in the background may wake this chat only when the next run reads the saved chat.
        "session_history_delivery": if is_set(&is_saved) { "1" } else { "" },
    });
    let set = own
        .make_named("_bind_api_server_session", (), named)
        .await?;
    if let Some(set) = set
        && set.is_true().await?
    {
        known.push((set, "gateway.session_context:clear_session_vars"));
    }
    let choice = |name| {
        let choices = part_of(run, "agent_kwargs");
        json!(Made::by(
            "operator:getitem",
            json!([choices, name]),
            json!({})
        ))
    };
    let [room, policy, author] = [
        choice("room_dispatch"),
        choice("room_execution_policy"),
        part_of(run, "turn_author"),
    ];
    let [room, author] = all_of(call, [room, author]).await?;
    if !room.is_null() {
        let [policy] = all_of(call, [policy]).await?;
        let policy = if is_set(&policy) { policy } else { json!({}) };
        let read = "gateway.hosted_room_execution_policy:RoomExecutionPolicy.from_mapping";
        let policy = Made::by(read, [policy], json!({}));
        let set = python("gateway.hosted_room_execution_policy:bind_room_execution_policy");
        let set = set.part_of("", [policy]).await?;
        let reset = "gateway.hosted_room_execution_policy:reset_room_execution_policy";
        known.push((set, reset));
    }
    let ask_client = Object::argument("approval_notify");
    python("approval.gate:register_gateway_notify")
        .call::<Value>("", json!([key, ask_client]))
        .await?;
    // A stop ends only the processes that this run started.
    let work = if is_set(&chat) { chat } else { id };
    let agent = Live::argument(call, "agent");
    tell::<Value>(
        call,
        "_api_server",
        "_publish_turn_process_ownership",
        json!([agent, work]),
    )
    .await?;
    let mut named = json!({
        "user_message": part_of(run, "user_message"),
        "conversation_history": part_of(run, "conversation_history"), "task_id": work,
    });
    if !author.is_null() {
        named["turn_author"] = author;
    }
    agent.make_named("run_conversation", (), named).await
}

/// Takes back all that the thread knew. A process that the run left behind may go on.
async fn end(
    call: &Call,
    run: &Live<'_>,
    known: Vec<(Live<'_>, &'static str)>,
) -> Result<(), HermesError> {
    let agent = Live::argument(call, "agent");
    let own = Live::argument(call, "self");
    let done = async {
        let forget = "_clear_turn_process_ownership";
        tell::<Value>(call, "_api_server", forget, json!([agent])).await?;
        own.call::<Value>("_memory_sessions.checkin", [&agent])
            .await?;
        let names = ["declared_selected", "session_id", "gateway_session_key"];
        let [is_named, chat, name] = all_of(call, names.map(|name| part_of(run, name))).await?;
        if is_set(&is_named) {
            let now: Option<Value> = agent.known_field("session_id").await?;
            let chat = now.filter(is_set).unwrap_or(chat);
            own.call::<Value>("_bind_declared_conversation", (chat, name))
                .await?;
        }
        Ok(())
    };
    let done = done.await;
    let key = json!([part_of(run, "approval_session_key")]);
    let ended = match &done {
        Ok(()) => ask::<Value>(call, "approval.gate:unregister_gateway_notify", key).await,
        Err(_) => Ok(Value::Null),
    };
    if done.is_ok() {
        for (token, reset) in known {
            unless_cancelled(ask(call, reset, json!([token])).await)?;
        }
    }
    done.and(ended.map(drop))
}

/// Wakes a chat with a message of the gateway itself, for example when work in the background is done.
async fn wake(call: &Call) -> Result<Value, Halt> {
    let given: Option<String> = or_python(call.get("profile"))?;
    let profile = given.as_deref().map_or("", strip);
    if profile.is_empty() {
        let text = "run_internal_session_turn requires the owning profile";
        return Err(HermesError::new("builtins:ValueError", text).into());
    }
    let chat: String = or_python(call.get("session_id"))?;
    let Tuple { items: delays }: Tuple<Vec<f64>> = or_python(call.need(DELAYS))?;
    // All that the turn reads and writes is of this profile.
    let variable = "_api_request_profile";
    let server = Live::argument(call, "_api_server");
    let token = server.make(&format!("{variable}.set"), [profile]).await?;
    let done = wake_once(call, &chat, &delays).await;
    if let Some(token) = token {
        server
            .call::<Value>(&format!("{variable}.reset"), [token])
            .await?;
    }
    Ok(done.map(|()| Value::Null)?)
}

async fn wake_once(call: &Call, chat: &str, delays: &[f64]) -> Result<(), HermesError> {
    let own = Live::argument(call, "self");
    let stopped = |text: String| HermesError::new("builtins:RuntimeError", text);
    let most = delays.len() + 1;
    let mut last = None;
    for count in 0..most {
        if let Some(delay) = count.checked_sub(1).and_then(|before| delays.get(before)) {
            ask::<Value>(call, "asyncio:sleep", json!([delay])).await?;
        }
        if own.make("_draining_response", ()).await?.is_some() {
            let text = format!("internal wake refused for session {chat}: the gateway is draining");
            return Err(stopped(text));
        }
        // A place can become free soon.
        if own
            .make("_concurrency_limited_response", ())
            .await?
            .is_some()
        {
            let why = "internal wake deferred: the API server is at its concurrent-run cap";
            tracing::warn!("{why}; attempt {}/{most}", count + 1);
            last = Some(why);
            continue;
        }
        return wake_now(call, chat).await;
    }
    let why = last.unwrap_or("None");
    let text = format!("internal wake gave up for session {chat} after {most} attempts: {why}");
    Err(stopped(text))
}

async fn wake_now(call: &Call, chat: &str) -> Result<(), HermesError> {
    let own = Live::argument(call, "self");
    let stopped = |text: String| HermesError::new("builtins:RuntimeError", text);
    // The chat can go on with another id after Hermes made it shorter.
    let newest = "gateway.platforms.api_server_runs:_resolve_live_session_id";
    let chat: String = ask(call, newest, json!([own, chat])).await?;
    let shown = repr(&chat.as_str().into());
    let found: Tuple<(Value, Value)> = own.call("_get_existing_session_or_404", [&chat]).await?;
    let (saved, refusal) = found.items;
    if !refusal.is_null() || !is_set(&saved) {
        let text =
            format!("internal wake target session {shown} is not in the active profile store");
        return Err(stopped(text));
    }
    let history = own
        .make("_conversation_history_for_session", [&chat])
        .await?;
    let model = part_of(&own, "_model_name");
    let named = json!({"session_id": chat, "gateway_session_key": null, "model_alias": model});
    let route: Tuple<(Value, Map<String, Value>, Value)> = own
        .call_named("_select_request_route", json!([{"model": model}]), named)
        .await?;
    let (route, choice, refusal) = route.items;
    if !refusal.is_null() {
        let text = format!("internal wake route conflict for session {shown}");
        return Err(stopped(text));
    }
    let mut named = fields(json!({
        "user_message": Object::argument("text"), "conversation_history": history, "session_id": chat,
        "gateway_session_key": null, "route": route, "requested_runtime": {}, "route_source": "global",
        "session_history_delivery": "1", "notification_category": Object::argument("notification_category"),
    }));
    named.extend(choice);
    own.make_named("_run_agent", (), named.into()).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_has_three_digits_as_in_python() {
        assert_eq!(rounded(&json!(1.23456)), json!(1.235));
        assert_eq!(rounded(&json!(2.0005)), json!(2.001));
        assert_eq!(rounded(&json!(7)), json!(7));
    }
}
