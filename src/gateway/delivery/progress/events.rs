//! What the agent says besides the lines about its tools: each tool with its number for the viewers of the turn, the
//! first words of a voice call, warnings and other states, and the title of the session.

use serde_json::{Map, Value, json};

use super::{
    Result, caught, is_current, is_interrupted, is_local,
    objects::shown,
    track,
    values::{dictionary, is_true},
};
use crate::gateway::{
    delivery::{python_text::strip, sent::Sent},
    python::first_letters,
    rules::{
        Rule,
        live::Live,
        values::{Dict, Tuple},
    },
};

const LOCAL: &str = "gateway.run_turn_progress:Platform.LOCAL";
const PLATFORM: &str = ".runner._ctx.source.platform";
const OWNER: &str = ".runner._approval_owner";
const TITLE_FAILED: &str = "gateway.run_turn_progress:GatewayTurnProgressMixin._attach_session_title_callback.<locals>.failed";
const LOCAL_TITLE: &str = "gateway.run_turn_progress:GatewayTurnProgressMixin._attach_session_title_callback.<locals>.local_title";
const NEW_TITLE: &str = "gateway.run_turn_progress:GatewayTurnProgressMixin._attach_session_title_callback.<locals>.new_title";
const PUBLISH: &str = "gateway.run_turn_progress:GatewayTurnProgressMixin._attach_session_title_callback.<locals>.publish";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_turn_progress:_tool_lifecycle_payload",
        &[],
        |call, call_id: Value, tool_name: Value| async {
            Tool::argument(call, call_id, tool_name).started().await
        }
    ),
    flow!(
        "gateway.run_turn_progress:_tool_complete_payload",
        &[],
        |call, call_id: Value, tool_name: Value, is_error: Value, verbose: bool| async {
            let result = Live::argument(call, "result");
            let is_error = match is_error {
                Value::Null => has_failed(&result, &tool_name, &result).await?,
                is_error => is_true(&is_error),
            };
            let tool = Tool::argument(call, call_id, tool_name);
            tool.ended(&result, is_error, verbose).await
        }
    ),
    flow!(
        "gateway.run_turn_progress:publish_worker_tool_event",
        &[],
        |call, frame: Value| async {
            match dictionary(&frame) {
                Some(frame) => publish(&Live::argument(call, "authority"), frame).await,
                None => Ok(false),
            }
        }
    ),
    flow!(
        "gateway.run_turn_progress:local_viewer_turn",
        &[LOCAL, OWNER, PLATFORM],
        |call| async {
            let has_owner = call
                .maybe::<Value>(OWNER)
                .is_ok_and(|owner| owner.is_some_and(|owner| !owner.is_null()));
            if has_owner && call.need::<Value>(PLATFORM) == call.need::<Value>(LOCAL) {
                return Ok(true);
            }
            let runner = Live::argument(call, "runner");
            let source = if has_owner {
                runner.child("_ctx.source").await?
            } else {
                None
            };
            let route = "gateway.session_detached:detached_route_of";
            Ok(runner.made_by(route, [source]).await?.is_some())
        }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._schedule",
        &[],
        |call| async {
            let coroutine = Live::argument(call, "coro");
            let events = match Live::optional(call, "loop") {
                Some(events) => Some(events),
                None => coroutine.given("self._ctx").child("_loop_for_step").await?,
            };
            let named = json!({
                "logger": coroutine.other("gateway.run_turn_progress:logger"),
                "log_message": coroutine.given("log_message"),
            });
            let start = coroutine.other("gateway.run:safe_schedule_threadsafe");
            start.later_named("", (coroutine, events), named).await
        }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._track_progress_result",
        &[],
        |call, result: Value| async {
            track(
                &Live::argument(call, "self._ctx"),
                &Sent::read(call, result).await?,
            )
            .await
        }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._track_future_cleanup_id",
        &[],
        |call| async {
            let result = Live::argument(call, "fut")
                .call::<Value>("result", ())
                .await;
            match caught(result)? {
                Ok(result) => {
                    track(
                        &Live::argument(call, "self._ctx"),
                        &Sent::read(call, result).await?,
                    )
                    .await
                }
                Err(_) => Ok(()),
            }
        }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin.voice_ack_callback",
        &[],
        |call, tool_name: Value| async {
            speak_first(&Live::argument(call, "self"), &tool_name).await
        }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._native_card_gate",
        &[],
        |call| async { takes_cards(&Live::argument(call, "self._ctx")).await }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin.native_tool_start_callback",
        &[],
        |call, call_id: Value, tool_name: Value| async {
            Tool::argument(call, call_id, tool_name)
                .start_on_card()
                .await
        }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin.native_tool_complete_callback",
        &[],
        |call, call_id: Value, tool_name: Value| async {
            let result = Live::argument(call, "result");
            Tool::argument(call, call_id, tool_name)
                .end_on_card(&result)
                .await
        }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin.combined_tool_start_callback",
        &[],
        |call, call_id: Value, tool_name: Value| async {
            Tool::argument(call, call_id, tool_name).start().await
        }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin.combined_tool_complete_callback",
        &[],
        |call, call_id: Value, tool_name: Value| async {
            let result = Live::argument(call, "result");
            Tool::argument(call, call_id, tool_name).end(&result).await
        }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._step_callback_sync",
        &[],
        |call, iteration: i64, prev_tools: Option<Vec<Value>>| async {
            next_step(
                &Live::argument(call, "self"),
                iteration,
                prev_tools.unwrap_or_default(),
            )
            .await
        }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._event_callback_sync",
        &[],
        |call| async {
            let turn = Live::argument(call, "self._ctx");
            let work = async {
                let event = (turn.given("event_type"), turn.given("context"));
                let event = turn.later("_hooks_ref.emit", event).await?;
                let events = turn.child("_loop_for_step").await?;
                let start = "gateway.run_turn_progress:asyncio.run_coroutine_threadsafe";
                turn.other(start).later("", (event, events)).await
            };
            if let Err(error) = caught(work.await)? {
                tracing::debug!("event_callback hook error: {}", error.text());
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._local_notice_callback_sync",
        &[],
        |call| async {
            show_notice(
                &Live::argument(call, "self"),
                &Live::argument(call, "notice"),
            )
            .await
        }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._local_notice_clear_callback_sync",
        &[],
        |call, key: Value, scope: Value| async {
            let this = Live::argument(call, "self");
            if !is_true(&key) || !this.says("_status_live", ()).await? {
                return Ok(());
            }
            let mut about = json!({"key": shown(&key)});
            if is_true(&scope) {
                about["scope"] = scope;
            }
            this.run("_publish_execution", ("notification.clear", about))
                .await
        }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._status_live",
        &[],
        |call| async { can_tell(&Live::argument(call, "self._ctx")).await }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._send_status_text",
        &[],
        |call| async {
            let turn = Live::argument(call, "self._ctx");
            if !may_tell(&turn).await? {
                return Ok(());
            }
            let adapter = turn.part("_status_adapter").await?;
            let chat: Value = turn.field("_status_chat_id").await?;
            let metadata = json!({"metadata": turn.given("metadata")});
            let send = adapter
                .later_named("send", (chat, turn.given("text")), metadata)
                .await?;
            let work = (send, turn.given("log_message"));
            turn.given("self").later("_schedule", work).await.map(drop)
        }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._status_callback_sync",
        &[],
        |call, event_type: Value, message: Value| async {
            show_state(&Live::argument(call, "self"), &shown(&event_type), &message).await
        }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._attach_session_title_callback",
        &[],
        |call| async {
            if let Err(error) = caught(watch_title(&Live::argument(call, "self")).await)? {
                tracing::debug!("Failed to attach session title callback: {}", error.text());
            }
            Ok(())
        }
    ),
    inner!(TITLE_FAILED, &[], |call, task: Value| async {
        let error: String = Live::name(call, "builtins:str")
            .call("", [Live::argument(call, "exc")])
            .await?;
        let task = shown(&task);
        tracing::debug!(
            "Gateway auto-title failure suppressed (not user-visible): {task}: {error}"
        );
        Ok(())
    }),
    inner!(LOCAL_TITLE, &[], |call| async {
        let this = Live::argument(call, "self");
        let work = Live::argument(call, "publish").later("", ()).await?;
        let problem = "Local session title republish failed to schedule";
        this.later("_schedule", (work, problem)).await
    }),
    flow!(PUBLISH, &[], |call| async {
        let authority = Live::argument(call, "authority");
        let profile: Option<Value> = authority.known_field("profile_id").await?;
        let session = (
            profile.unwrap_or_else(|| "".into()),
            authority.given("canonical_id"),
        );
        let session = authority
            .made_by("gateway.session_contract:SessionRef", session)
            .await?;
        let publish = "gateway.session_local:publish_local_session_info";
        authority
            .function::<Value>(publish, (&authority, session))
            .await
            .map(drop)
    }),
    inner!(
        NEW_TITLE,
        &[],
        |call, title_source: Value, lane: String| async {
            // Each new name costs one of the few calls that the app allows, so only the title of the model counts.
            if title_source != "llm" {
                return Ok(Value::Bool(false));
            }
            let runner = Live::argument(call, "runner");
            let title = (
                runner.given("source"),
                runner.given("session_id"),
                runner.given("title"),
            );
            runner.call(&lane, title).await
        }
    ),
];

/// A tool that the agent uses.
struct Tool<'a> {
    id: Value,
    name: Value,
    args: Live<'a>,
}

impl<'a> Tool<'a> {
    fn argument(call: &'a crate::gateway::rules::Call, id: Value, name: Value) -> Self {
        let args = Live::argument(call, "args");
        Self { id, name, args }
    }

    fn id(&self) -> String {
        if is_true(&self.id) {
            shown(&self.id)
        } else {
            String::new()
        }
    }

    fn name(&self) -> String {
        if is_true(&self.name) {
            shown(&self.name)
        } else {
            "tool".to_owned()
        }
    }

    /// What a viewer gets at the start of the tool.
    async fn started(&self) -> Result<Map<String, Value>> {
        let (id, name) = (self.id(), self.name());
        let is_known = self.args.is_one_of(&["builtins:dict"]).await?;
        let args = if is_known {
            json!(self.args)
        } else {
            json!({})
        };
        let any = &self.args;
        let preview = any.other("agent.display:build_tool_preview");
        let preview: Value = preview
            .call_named("", (&name, &args), json!({"max_len": 80}))
            .await?;
        let small: Value = any
            .function("gateway.session_tool_events:bounded_args", [&args])
            .await?;
        let mut about = Map::from_iter([
            ("tool_id".to_owned(), id.clone().into()),
            ("name".to_owned(), name.clone().into()),
            (
                "context".to_owned(),
                Some(preview).filter(is_true).unwrap_or_else(|| "".into()),
            ),
            ("tool_call_id".to_owned(), id.into()),
            ("tool_name".to_owned(), name.clone().into()),
            ("args".to_owned(), small),
        ]);
        let labels = any
            .made_by("agent.display:tool_labels_for_call", (name, args))
            .await?;
        let mut all: Vec<Value> = Vec::new();
        if let Some(labels) = labels {
            for label in labels.items().await? {
                all.push(label.call("as_payload", ()).await?);
            }
        }
        if !all.is_empty() {
            about.insert("labels".to_owned(), all.into());
        }
        Ok(about)
    }

    /// The same at its end.
    async fn ended(
        &self,
        result: &Live<'_>,
        is_error: bool,
        has_all: bool,
    ) -> Result<Map<String, Value>> {
        let mut about = self.started().await?;
        about.insert("is_error".to_owned(), is_error.into());
        let small = "gateway.session_tool_events:bounded_result";
        about.insert(
            "result".to_owned(),
            result.function(small, (result, is_error)).await?,
        );
        if has_all {
            let text = "tui_gateway.tool_progress:_tool_result_text";
            about.insert(
                "result_text".to_owned(),
                result.function(text, [result]).await?,
            );
        }
        Ok(about)
    }

    async fn start(&self) -> Result<()> {
        let (this, turn) = (self.args.given("self"), self.args.given("self._ctx"));
        if is_local(&this).await? {
            let note = this.other("gateway.local_viewer_events:note_tool_start");
            note.call::<Value>("", (&this, &self.id, &self.name, &self.args))
                .await?;
        }
        let about = self.started().await?;
        this.call::<Value>("_publish_execution", ("tool.start", about))
            .await?;
        let about = ("tool.start", &self.id, &self.name, &self.args);
        this.call::<Value>("_publish_api_tool", about).await?;
        let args = (&self.id, &self.name, &self.args);
        if !turn
            .part("_voice_ack_guild")
            .await?
            .value::<Value>(0)
            .await?
            .is_null()
        {
            this.call::<Value>("voice_ack_callback", args).await?;
        }
        if turn.is_on("_native_slack_task_cards").await? {
            this.call::<Value>("native_tool_start_callback", args)
                .await?;
        }
        Ok(())
    }

    async fn end(&self, result: &Live<'_>) -> Result<()> {
        let (this, turn) = (self.args.given("self"), self.args.given("self._ctx"));
        let is_error = has_failed(&this, &self.name, result).await?;
        let mut has_all = false;
        if let Some(owner) = this.child("_approval_owner").await? {
            let id: Value = owner.value(1).await?;
            let sessions = owner.item(0).await?;
            let session = match sessions {
                Some(owner) => owner.make("sessions.get", [id]).await?,
                None => None,
            };
            if let Some(session) = session {
                let mode: Option<Value> = session.known_field("tool_progress_mode").await?;
                let mode = match mode.filter(is_true) {
                    Some(mode) => mode,
                    None => turn.field("progress_mode").await?,
                };
                has_all = mode == "verbose";
            }
        }
        let mut about = self.ended(result, is_error, has_all).await?;
        let is_local = is_local(&this).await?;
        if is_local {
            let more = this.other("gateway.local_viewer_events:complete_fields");
            let args = (&this, &self.id, &self.name, &self.args, result);
            let more: Dict = more
                .call_named("", args, json!({"is_error": is_error}))
                .await?;
            about.extend(more.0);
        }
        let publish = "_publish_execution";
        this.call::<Value>(publish, ("tool.complete", &about))
            .await?;
        if is_local && let Some(todos @ Value::Array(_)) = about.get("todos") {
            let revision = about.get("revision").cloned().unwrap_or_else(|| 0.into());
            let todos = json!({"todos": todos, "revision": revision});
            this.call::<Value>(publish, ("todo.updated", todos)).await?;
        }
        let args = ("tool.complete", &self.id, &self.name, &self.args, result);
        this.call::<Value>("_publish_api_tool", args).await?;
        if is_local {
            let publish = "gateway.local_viewer_events:publish_control_if_changed";
            this.function::<Value>(publish, [&this]).await?;
        }
        if turn.is_on("_native_slack_task_cards").await? {
            let args = (&self.id, &self.name, &self.args, result);
            this.call::<Value>("native_tool_complete_callback", args)
                .await?;
        }
        Ok(())
    }

    async fn start_on_card(&self) -> Result<()> {
        let turn = self.args.given("self._ctx");
        if !self
            .args
            .given("self")
            .says("_native_card_gate", ())
            .await?
        {
            return Ok(());
        }
        let args = if self.args.is_true().await? {
            json!(self.args)
        } else {
            json!({})
        };
        let preview = turn.other("agent.display:build_tool_preview");
        let preview: Value = preview
            .call_named("", (self.name(), args), json!({"max_len": 64}))
            .await?;
        let event = json!({
            "type": "tool.started",
            "tool_call_id": self.id(),
            "tool_name": self.name(),
            "preview": Some(preview).filter(is_true).unwrap_or_else(|| "".into()),
        });
        turn.call::<Value>("progress_queue.put", [event])
            .await
            .map(drop)
    }

    async fn end_on_card(&self, result: &Live<'_>) -> Result<()> {
        let turn = self.args.given("self._ctx");
        if !self
            .args
            .given("self")
            .says("_native_card_gate", ())
            .await?
        {
            return Ok(());
        }
        let is_error = has_failed(&turn, &self.name().into(), result).await?;
        let event = json!({
            "type": "tool.completed",
            "tool_call_id": self.id(),
            "tool_name": self.name(),
            "is_error": is_error,
        });
        turn.call::<Value>("progress_queue.put", [event])
            .await
            .map(drop)
    }
}

async fn has_failed(any: &Live<'_>, tool: &Value, result: &Live<'_>) -> Result<bool> {
    let look = "agent.display:_detect_tool_failure";
    let answer: Tuple<(Value, Value)> = any.function(look, (tool, result)).await?;
    Ok(is_true(&answer.items.0))
}

async fn takes_cards(turn: &Live<'_>) -> Result<bool> {
    Ok(turn.child("progress_queue").await?.is_some()
        && is_current(turn).await?
        && !is_interrupted(turn).await?
        && !turn.is_on("voice_consult_silent").await?)
}

/// Publishes a tool of a worker, which is another process, as if the turn was in this one. `false` is another event.
async fn publish(authority: &Live<'_>, frame: &Map<String, Value>) -> Result<bool> {
    let kind = frame
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let is_end = kind == "tool.complete";
    let get = |name: &str| frame.get(name);
    let (Some(id @ Value::String(_)), Some(name @ Value::String(_)), Some(args)) =
        (get("tool_call_id"), get("name"), get("args"))
    else {
        return Ok(false);
    };
    let is_known = dictionary(args).is_some()
        && match (kind, frame.len(), get("result"), get("is_error")) {
            ("tool.start", 4, ..) => true,
            ("tool.complete", 6, Some(result), Some(is_error)) => {
                result.is_string() && is_error.is_boolean()
            }
            _ => false,
        };
    if !is_known {
        return Ok(false);
    }
    let session = authority.given("session_id");
    let generation = authority.given("generation");
    let (result, is_error) = (get("result"), get("is_error"));
    let about: Value = if is_end {
        let session = authority.make("sessions.__getitem__", [&session]).await?;
        let mode: Option<Value> = match session {
            Some(session) => session.known_field("tool_progress_mode").await?,
            None => None,
        };
        let named =
            json!({"is_error": is_error, "verbose": mode.is_some_and(|mode| mode == "verbose")});
        let write = authority.other("gateway.run_turn_progress:_tool_complete_payload");
        write
            .call_named("", (id, name, args, result), named)
            .await?
    } else {
        let write = "gateway.run_turn_progress:_tool_lifecycle_payload";
        authority.function(write, (id, name, args)).await?
    };
    let publish = (&session, &generation, kind, about);
    authority
        .call::<Value>("publish_execution", publish)
        .await?;
    let api = "gateway.session_api_turn:publish_api_tool_event";
    let event = (
        authority,
        &session,
        &generation,
        kind,
        id,
        name,
        args,
        result,
    );
    authority.function::<Value>(api, event).await?;
    // A worker sends no other events about its work, so who wants only those gets them from here.
    let api = authority.other("gateway.session_api_turn:publish_api_tool_progress");
    if is_end {
        let named = json!({"is_error": is_error, "result": result, "tool_call_id": id});
        let none = Value::Null;
        let event = (
            authority,
            session,
            generation,
            "tool.completed",
            name,
            &none,
            &none,
        );
        api.call_named::<Value>("", event, named).await?;
    } else {
        let preview = "agent.display:build_tool_preview";
        let preview: Value = authority.function(preview, (name, args)).await?;
        let event = (
            authority,
            session,
            generation,
            "tool.started",
            name,
            preview,
            args,
        );
        api.call_named::<Value>("", event, json!({"tool_call_id": id}))
            .await?;
    }
    Ok(true)
}

/// Says one time in the voice channel that the agent works.
async fn speak_first(this: &Live<'_>, tool: &Value) -> Result<()> {
    let turn = this.given("self._ctx");
    let guild: Value = turn.part("_voice_ack_guild").await?.value(0).await?;
    if guild.is_null() || !is_current(&turn).await? {
        return Ok(());
    }
    let runner = this.part("_runner").await?;
    if turn.is_on("voice_consult_turn").await? {
        let talk = runner
            .make("_voice_realtime_controller_for_ack", [&turn])
            .await?;
        if let Some(talk) = talk {
            talk.call::<Value>("narrate_tool", [tool]).await?;
        }
        return Ok(());
    }
    let source = turn.child("source").await?;
    let adapter = runner.make("_delivery_adapter_for", [&source]).await?;
    if let Some(adapter) = &adapter
        && let Some(talk) = adapter.child("voice_realtime_session").await?
        && talk.make("", [&guild]).await?.is_some()
    {
        // The voice model speaks now, and nobody else.
        return Ok(());
    }
    let fired = turn.part("_voice_ack_fired").await?;
    if is_true(&fired.value(0).await?) {
        return Ok(());
    }
    fired.call::<Value>("__setitem__", (0, true)).await?;
    // The bot of the profile whose call it is.
    let Some(adapter) = runner.make("_delivery_adapter_for", [source]).await? else {
        return Ok(());
    };
    if adapter.child("play_ack_in_voice").await?.is_none() {
        return Ok(());
    }
    let work = async {
        let play = adapter.later("play_ack_in_voice", [guild]).await?;
        let events = json!({"loop": turn.child("_voice_ack_loop").await?});
        this.later_named("_schedule", (play, "voice ack scheduling error"), events)
            .await
    };
    if let Err(error) = caught(work.await)? {
        tracing::debug!("voice ack schedule failed: {}", error.text());
    }
    Ok(())
}

/// The agent asked its model again.
async fn next_step(this: &Live<'_>, number: i64, tools: Vec<Value>) -> Result<()> {
    let turn = this.given("self._ctx");
    if !is_current(&turn).await? {
        return Ok(());
    }
    let about = json!({"iteration": number});
    this.call::<Value>("_publish_execution", ("agent.step", about))
        .await?;
    if number > 1 && is_local(this).await? {
        let agent = turn.part("agent_holder").await?.item(0).await?;
        this.function::<Value>("gateway.session_usage:publish_usage", (this, agent))
            .await?;
    }
    let hooks = turn.part("_hooks_ref").await?;
    if !hooks.is_on("loaded_hooks").await? {
        return Ok(());
    }
    let names = tools.iter().map(|tool| match dictionary(tool) {
        Some(tool) => tool
            .get("name")
            .filter(|name| is_true(name))
            .cloned()
            .unwrap_or_else(|| "".into()),
        None => shown(tool).into(),
    });
    let platform = turn.child("source.platform").await?;
    let app: Value = match platform {
        Some(platform) if platform.is_true().await? => platform.field("value").await?,
        _ => "".into(),
    };
    let about = json!({
        "platform": app,
        "user_id": turn.field::<Value>("source.user_id").await?,
        "session_id": turn.field::<Value>("session_id").await?,
        "iteration": number,
        "tool_names": names.collect::<Vec<_>>(),
        "tools": this.given("prev_tools"),
    });
    let work = hooks.later("emit", ("agent:step", about)).await?;
    this.later("_schedule", (work, "agent:step hook scheduling error"))
        .await
        .map(drop)
}

/// Whether the settings allow it to show this. They can switch off warnings.
pub(super) async fn may_warn(turn: &Live<'_>, is_warning: bool) -> Result<bool> {
    if !is_warning {
        return Ok(true);
    }
    let is_on = turn.other("gateway.warning_notifications:warning_notifications_enabled");
    let about = (
        turn.child("source.platform").await?,
        turn.child("user_config").await?,
    );
    is_on.says("", about).await
}

/// Whether the turn is still the current one and has a chat for its states.
async fn can_tell(turn: &Live<'_>) -> Result<bool> {
    match turn.child("_status_adapter").await? {
        Some(adapter) => Ok(adapter.is_true().await? && is_current(turn).await?),
        None => Ok(false),
    }
}

/// Not to another bot, because its answer would start a new turn.
async fn may_tell(turn: &Live<'_>) -> Result<bool> {
    let source = turn.child("source").await?;
    turn.other("gateway.bot_peer_notices:automatic_notices_allowed")
        .says("", [source])
        .await
}

/// Shows a notice of the agent to the viewers on this computer.
async fn show_notice(this: &Live<'_>, notice: &Live<'_>) -> Result<()> {
    let turn = this.given("self._ctx");
    if turn.is_on("mute_notification_reply").await? || !this.says("_status_live", ()).await? {
        return Ok(());
    }
    let text: Value = notice.field("text").await?;
    let text = if is_true(&text) {
        shown(&text)
    } else {
        String::new()
    };
    let text = strip(&text);
    if text.is_empty() {
        return Ok(());
    }
    let is_warning = "gateway.warning_notifications:is_diagnostic_notice";
    if !may_warn(&turn, notice.function(is_warning, [notice]).await?).await? {
        return Ok(());
    }
    let mut about = json!({"text": text});
    for (name, field) in [
        ("level", "level"),
        ("kind", "kind"),
        ("ttl_ms", "ttl_ms"),
        ("key", "key"),
        ("id", "id"),
    ] {
        about[name] = notice.field(field).await?;
    }
    this.run("_publish_execution", ("notification.show", about))
        .await
}

/// Shows a state of the agent in the chat, such as "the chat gets shorter now". The same kind of state changes one
/// message.
async fn show_state(this: &Live<'_>, kind: &str, message: &Value) -> Result<()> {
    let turn = this.given("self._ctx");
    if turn.is_on("mute_notification_reply").await? || !this.says("_status_live", ()).await? {
        return Ok(());
    }
    if !may_tell(&turn).await? {
        tracing::debug!("status_callback suppressed for bot-authored message: {kind}");
        return Ok(());
    }
    let source = turn.child("source").await?;
    let platform = turn.child("source.platform").await?;
    let given = this.given("message");
    let chat = "gateway.run_status_filter:status_chat_type";
    let chat: Value = this.function(chat, [source]).await?;
    let prepare = "gateway.run:_prepare_gateway_status_message";
    let text: Value = this
        .function(prepare, (&platform, kind, &given, chat))
        .await?;
    if text.is_null() {
        let app = match platform {
            Some(platform) if platform.is_true().await? => shown(&platform.field("value").await?),
            _ => "unknown".to_owned(),
        };
        let text = if is_true(message) {
            shown(message)
        } else {
            String::new()
        };
        let redact = "gateway.run:_redact_gateway_user_facing_secrets";
        let text: String = this.function(redact, [text]).await?;
        let text = first_letters(&text, 160);
        tracing::debug!("status_callback suppressed for {app}/{kind}: {text}");
        return Ok(());
    }
    let is_warning = "gateway.warning_notifications:is_warning_status";
    if !may_warn(&turn, this.function(is_warning, (kind, &given)).await?).await? {
        return Ok(());
    }
    if is_local(this).await? {
        let group = "agent.conversation_compression:compaction_status_kind";
        let group: Value = this.function(group, (kind, given)).await?;
        let about = json!({"kind": group, "text": text});
        return this
            .run("_publish_execution", ("status.update", about))
            .await;
    }
    let session: Value = turn.field("session_key").await?;
    let generation: Value = turn.field("run_generation").await?;
    // Another turn of the same session gets a message of its own.
    let key = if is_true(&session) && !generation.is_null() {
        format!("{}:run:{}:{kind}", shown(&session), shown(&generation))
    } else {
        kind.to_owned()
    };
    let place = (
        turn.child("_status_adapter").await?,
        turn.field::<Value>("_status_chat_id").await?,
        key,
        text,
        turn.child("_status_thread_metadata").await?,
    );
    let send = this
        .other("gateway.run:_send_or_update_status_coro")
        .later("", place)
        .await?;
    let work = (send, format!("status_callback ({kind}) scheduling error"));
    let task = this.later("_schedule", work).await?;
    if let Some(task) = task
        && turn.is_on("_cleanup_progress").await?
    {
        let remember = this.part("_track_future_cleanup_id").await?;
        task.call::<Value>("add_done_callback", [remember]).await?;
    }
    Ok(())
}

/// Gives the agent the functions for a new title of the session.
async fn watch_title(this: &Live<'_>) -> Result<()> {
    let (agent, turn) = (this.given("agent"), this.given("ctx"));
    // Nobody can do something about a title that failed.
    let failed = this
        .callback(TITLE_FAILED, json!({}), &["task", "exc"])
        .await?;
    agent.set("_title_failure_callback", failed).await?;
    let session: Option<Value> = agent.known_field("session_id").await?;
    let parameters = &["title", "title_source"];
    if is_local(this).await? {
        let owner = this.part("_approval_owner").await?;
        let known = json!({
            "authority": owner.item(0).await?,
            "canonical_id": owner.value::<Value>(1).await?,
        });
        // It reads and publishes in the event loop, as all others do. So the last one has the newest values.
        let publish = this.callback(PUBLISH, known, &[]).await?;
        let known = json!({"self": this, "publish": publish});
        let title = this.callback(LOCAL_TITLE, known, parameters).await?;
        return agent.set("_on_session_title", title).await;
    }
    let runner = this.part("_runner").await?;
    let source = (
        turn.child("source").await?,
        turn.field::<Value>("session_key").await?,
    );
    let source = runner
        .make("_recover_discord_auto_thread_source", source)
        .await?;
    let lane = if runner.says("_is_telegram_topic_lane", [&source]).await? {
        "_schedule_telegram_topic_title_rename"
    } else if runner
        .says("_is_discord_auto_thread_lane", [&source])
        .await?
        || runner
            .says("_is_relay_discord_channel_lane", [&source])
            .await?
    {
        "_schedule_discord_semantic_thread_rename"
    } else {
        return Ok(());
    };
    let known = json!({"runner": runner, "lane": lane, "source": source, "session_id": session});
    let title = this.callback(NEW_TITLE, known, parameters).await?;
    agent.set("_on_session_title", title).await
}
