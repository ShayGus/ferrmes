//! A program talks in one chat: `POST /api/sessions/{session_id}/chat`, the same with a stream, and the fixed model of a
//! chat.
//!
//! Ported from `gateway/platforms/api_server.py` of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::sync::Arc;

use axum::{http::StatusCode, response::Response};
use ferrmes_channels::{ApiCall, api_json, utf8_json};
use ferrmes_storage::client_message;
use ferrmes_tools::json_fmt::json_to_value;
use ferrmes_types::{Json, JsonObject, ModelConfig, SessionId as SavedId};
use serde_json::{Map, Value, json};
use tokio::{sync::mpsc, time::timeout};
use tracing::{error, info, warn};

use super::{
    Api, LOG, NAME, Place,
    chat::SESSION,
    follow::AsRun,
    model::{ModelRequest, metadata},
    reply::{Events, Gone, Kind, Refused, events, put_header, put_name},
    request::{field, is_visible, normalized},
    responses::status_of,
    run_table::{Fields, fields},
    runs::{BETWEEN_SIGNS, CONVERSATION, end_of},
    turns::{ApiRefusal, ApiResult, NewTurn, Seen, TurnSettings, now},
};
use crate::gateway::{
    failure_reasons::can_work_again, ids::random_hex, is_python_truthy, session::Observed,
    text::strip,
};

/// A message for a chat after its checks.
struct Asked {
    session: SavedId,
    conversation: Option<String>,
    /// What the request calls the model.
    named_model: Value,
    model: ModelRequest,
    /// The turn without the chat before it.
    turn: NewTurn,
    scope: String,
}

/// The side of one stream that writes. Each event says its chat, its run, its number and its time.
struct Told<'e> {
    events: &'e Events,
    session: &'e str,
    run: &'e str,
    message: &'e str,
    count: u64,
}

impl Told<'_> {
    async fn tell(&mut self, name: &str, mut event: Value) -> Result<(), Gone> {
        self.count += 1;
        if let Some(event) = event.as_object_mut() {
            let about = [
                ("session_id", self.session.into()),
                ("run_id", self.run.into()),
                ("seq", self.count.into()),
                ("ts", now().into()),
            ];
            for (name, value) in about {
                event.entry(name).or_insert_with(|| value);
            }
        }
        let event = utf8_json(&event, false);
        self.events
            .write(format!("event: {name}\ndata: {event}\n\n"))
            .await
    }

    /// An event about the message of the agent.
    async fn tell_of_message(&mut self, name: &str, about: Value) -> Result<(), Gone> {
        let mut event = json!({"message_id": self.message});
        if let (Some(event), Value::Object(about)) = (event.as_object_mut(), about) {
            event.extend(about);
        }
        self.tell(name, event).await
    }

    async fn step(&mut self, step: Observed) -> Result<(), Gone> {
        match step {
            Observed::Text(text) if !text.is_empty() => {
                self.tell_of_message("assistant.delta", json!({"delta": text}))
                    .await
            }
            Observed::ToolStarted { call, preview } => {
                let mut event =
                    json!({"tool_name": call.tool, "preview": preview, "args": *call.args});
                if !call.id.is_empty() {
                    event["tool_call_id"] = call.id.into();
                }
                self.tell_of_message("tool.started", event).await
            }
            Observed::ToolEnded { call, is_error, .. } => {
                let mut event = json!({"tool_name": call.tool, "preview": null, "args": null});
                if !call.id.is_empty() {
                    event["tool_call_id"] = call.id.into();
                }
                let name = if is_error {
                    "tool.failed"
                } else {
                    "tool.completed"
                };
                self.tell_of_message(name, event).await
            }
            Observed::Comment {
                text,
                already_streamed,
            } if !strip(&text).is_empty() => {
                let event = json!({"text": text, "already_streamed": already_streamed});
                self.tell_of_message("assistant.commentary", event).await
            }
            Observed::Question { kind, payload } => self.tell(kind, payload).await,
            Observed::Text(_)
            | Observed::Comment { .. }
            | Observed::Thoughts(_)
            | Observed::Status { .. } => Ok(()),
        }
    }
}

/// The messages that the turn added, as a program sees them (`_turn_transcript_messages`).
fn messages_of(result: &Map<String, Value>) -> Vec<Value> {
    let messages = field(result, "messages").as_array().into_iter().flatten();
    let messages = messages.filter_map(Value::as_object);
    let of_agent = messages
        .filter(|message| matches!(message["role"].as_str(), Some("assistant" | "tool")))
        .map(|message| client_message(&JsonObject::from(message.clone())))
        .map(|message| json_to_value(&Json::from(&message)))
        .filter(|message| message["display_kind"] != "hidden");
    of_agent.collect()
}

fn put_names(response: &mut Response, session: &str, conversation: Option<&str>) {
    put_header(response, SESSION, session);
    if let Some(name) = conversation {
        put_name(response, CONVERSATION, name);
    }
}

impl Api {
    /// The checks of a message for a chat (`_prepare_session_chat`).
    async fn asked_of_session(&self, id: &str, mut call: ApiCall) -> Result<Asked, Refused> {
        let conversation = Self::conversation_key(&call)?;
        let scope = self.scope(&call);
        let session = SavedId::new(id).map_err(|_| self.no_session(id))?;
        let name = session.clone();
        let chat = self.read(move |db| db.session(&name)).await?;
        let chat = chat.ok_or_else(|| self.no_session(id))?;
        let body = self.read_object(&mut call).await?;
        let text = self.message_in(&body)?;
        let author = self.author_of(&body)?;
        let prompt = match ["system_message", "instructions"].map(|name| field(&body, name)) {
            [prompt, _] if is_python_truthy(prompt) => prompt,
            [_, prompt] => prompt,
        };
        let system_prompt = match prompt {
            Value::Null => None,
            Value::String(prompt) => Some(prompt.clone()),
            _ => {
                let message = "system_message must be a string";
                return Err(self.bad_request(message, "invalid_system_message"));
            }
        };
        let config = match &chat.model_config {
            ModelConfig::Known(config) => json_to_value(&config.into()),
            ModelConfig::Damaged => Value::Null,
        };
        let model = self.model_for(&config, &body);
        self.check_fixed(&model)?;
        self.fix_model(&session, &model).await?;
        let mut settings = TurnSettings {
            system_prompt: system_prompt.map(Value::from),
            requested_runtime: Some(model.requested.clone()),
            route_source: Some(model.route_source.to_owned()),
            has_fixed_model: model.is_fixed,
            // The program reads this chat, so later news can go there.
            history_delivery: Some("1".to_owned()),
            ..TurnSettings::default()
        };
        if model.is_fixed {
            let filled = |text: &String| Some(text.clone()).filter(|text| !text.is_empty());
            settings.route.clone_from(&model.route);
            settings.requested_model = filled(&model.model);
            settings.requested_provider = filled(&model.provider);
            let options = Some(&model.model_options).filter(|options| !options.is_empty());
            settings.model_options = options.cloned().map(Value::Object);
        } else {
            let saved = chat.details.model;
            let saved = saved.filter(|name| !name.is_empty() && name != self.own_name());
            let of_chat = saved.as_deref().and_then(|name| self.alias(name));
            settings.session_model = saved.filter(|_| of_chat.is_none());
            let named = field(&body, "model").as_str();
            settings.route = of_chat.or_else(|| named.and_then(|name| self.alias(name)));
            let overrides = self.overrides(&body, true);
            let of_key = conversation.as_deref().or(Some(session.as_str()));
            self.check_route(&overrides, settings.route.as_ref(), of_key)
                .await?;
            settings.requested_model = overrides.model;
            settings.requested_provider = overrides.provider;
            settings.model_options = overrides.model_options;
        }
        let named_model = body.get("model").cloned();
        Ok(Asked {
            turn: NewTurn {
                session: Some(session.to_string()),
                caller_key: conversation.clone(),
                text,
                author,
                settings,
                ..NewTurn::default()
            },
            session,
            conversation,
            named_model: named_model.unwrap_or_else(|| self.own_name().into()),
            model,
            scope,
        })
    }

    /// `_session_chat_user_message`
    fn message_in(&self, body: &Map<String, Value>) -> Result<Value, Refused> {
        let message = match field(body, "message") {
            message if is_python_truthy(message) => message,
            _ => field(body, "input"),
        };
        if !is_visible(message) {
            return Err(self.bad_request("Missing 'message' field", "missing_message"));
        }
        normalized(message, false).map_err(|problem| self.wrong_part(&problem, "message"))
    }

    /// Notes a newly fixed model in the row of the chat (`_persist_session_runtime_lock`).
    async fn fix_model(&self, session: &SavedId, model: &ModelRequest) -> Result<(), Refused> {
        if !model.is_fixed || model.is_from_chat {
            return Ok(());
        }
        let (id, lock) = (session.clone(), Json::from(model.lock()));
        let name = Some(model.model.clone()).filter(|name| !name.is_empty());
        let fixed = self
            .gateway
            .storage
            .write(move |store| store.lock_model(&id, lock, name.as_deref()));
        fixed.await.map_err(|problem| {
            let problem = problem.log_message();
            warn!(
                target: LOG,
                { python.details = problem },
                "[{NAME}] failed to persist session runtime lock for {}", session.as_str()
            );
            self.refuse(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Could not persist the requested session model lock",
                Kind::code("model_lock_persistence_failed"),
            )
        })
    }

    /// The chat as it is now. The turn keeps it, so a message that waits does not see the one before it
    /// (`_conversation_history_for_session`).
    async fn history_of(&self, session: &SavedId) -> Vec<Value> {
        let id = session.clone();
        let read = self
            .gateway
            .storage
            .read(move |db| db.messages_for_a_request(&id));
        match read.await {
            Ok(messages) => {
                let messages = messages.iter().map(Json::from);
                messages.map(|message| json_to_value(&message)).collect()
            }
            Err(problem) => {
                let problem = problem.log_message();
                warn!(target: LOG, "Failed to load session history for {}: {problem}", session.as_str());
                Vec::new()
            }
        }
    }

    /// `POST /api/sessions/{session_id}/chat`
    pub(super) async fn session_chat(
        self: &Arc<Self>,
        id: &str,
        call: ApiCall,
    ) -> Result<Response, Refused> {
        let _place = self.take_place()?;
        Self::check_limit(&call)?;
        let asked = self.asked_of_session(id, call).await?;
        let turn = self.turn_with_retry(&asked).await;
        let turn = turn.map_err(|refusal| self.not_accepted_or_broken(&refusal))?;
        let session = turn.text("session_id").filter(|id| !id.is_empty());
        let session = session.unwrap_or(asked.session.as_str());
        let text = self.with_pictures(turn.response()).await;
        let body = json!({
            "object": "hermes.session.chat.completion", "status": status_of(&turn.result),
            "session_id": session, "message": {"role": "assistant", "content": text},
            "usage": turn.usage, "runtime": asked.model.of_turn(&turn),
        });
        let mut response = api_json(StatusCode::OK, &body);
        put_names(&mut response, session, asked.conversation.as_deref());
        Ok(response)
    }

    /// Runs the turn. After a failure that can pass, the same question runs once more.
    async fn turn_with_retry(self: &Arc<Self>, asked: &Asked) -> Result<ApiResult, ApiRefusal> {
        let with_history = async |answers_the_last_question| NewTurn {
            history: Some(self.history_of(&asked.session).await),
            answers_the_last_question,
            ..asked.turn.clone()
        };
        let first = self.whole_turn(with_history(false).await).await?;
        if can_work_again(&first.result) {
            self.whole_turn(with_history(true).await).await
        } else {
            Ok(first)
        }
    }

    /// `POST /api/sessions/{session_id}/chat/stream`
    pub(super) async fn session_chat_stream(
        self: &Arc<Self>,
        id: &str,
        call: ApiCall,
    ) -> Result<Response, Refused> {
        let place = self.take_place()?;
        Self::check_limit(&call)?;
        let mut asked = self.asked_of_session(id, call).await?;
        let run = format!("run_{}", random_hex());
        asked.turn.run_id = Some(run.clone());
        let about = json!({"session_id": asked.session.as_str(), "model": asked.named_model});
        self.runs
            .add_request(&run, &asked.scope, "queued", fields(about));
        let (events, mut response) = events();
        put_names(
            &mut response,
            asked.session.as_str(),
            asked.conversation.as_deref(),
        );
        let api = Arc::clone(self);
        tokio::spawn(async move { api.stream_session(asked, run, &events, place).await });
        Ok(response)
    }

    async fn stream_session(
        self: Arc<Self>,
        asked: Asked,
        run: String,
        events: &Events,
        _place: Place,
    ) {
        let message = format!("msg_{}", random_hex());
        let told = Told {
            events,
            session: asked.session.as_str(),
            run: &run,
            message: &message,
            count: 0,
        };
        let (steps, seen) = mpsc::unbounded_channel();
        let work = {
            let (api, turn, session) =
                (Arc::clone(&self), asked.turn.clone(), asked.session.clone());
            let run = AsRun {
                id: run.clone(),
                about: fields(json!({"message_id": message})),
                ends_with_caller: false,
            };
            tokio::spawn(async move { api.run_of_stream(turn, &session, &run, &steps).await })
        };
        if self.write_session(&asked, told, seen).await.is_err() {
            info!(target: LOG, "Session SSE client disconnected; interrupted live run {run}");
        }
        if let Err(problem) = work.await {
            error!(target: LOG, { python.details = problem.to_string() }, "[{NAME}] session chat stream failed");
        }
    }

    /// The turn of a stream. It goes on when the caller leaves.
    async fn run_of_stream(
        self: &Arc<Self>,
        turn: NewTurn,
        session: &SavedId,
        run: &AsRun,
        steps: &mpsc::UnboundedSender<Seen>,
    ) {
        let started = fields(json!({"last_event": "run.started"}));
        self.set_run_status(&run.id, "running", started).await;
        let turn = NewTurn {
            history: Some(self.history_of(session).await),
            ..turn
        };
        let end = self.follow(turn, Some(run), steps).await;
        let (status, about) = match &end {
            None => ("cancelled", fields(json!({"last_event": "run.cancelled"}))),
            Some(Err(refusal)) => {
                error!(target: LOG, { python.details = refusal.log_message() }, "[{NAME}] session chat stream failed");
                let problem = self.redact(&refusal.to_string());
                let about = json!({"error": problem, "last_event": "run.failed"});
                ("failed", fields(about))
            }
            Some(Ok(turn)) => {
                let (status, more) = end_of(&turn.result);
                let mut about = fields(json!({
                    "session_id": turn.text("session_id").unwrap_or(session.as_str()),
                    "output": self.with_pictures(turn.response()).await,
                    "usage": turn.usage, "last_event": format!("run.{status}"),
                }));
                about.extend(more);
                (status, about)
            }
        };
        self.set_run_status(&run.id, status, about).await;
        if let Some(end) = end {
            // The caller can be gone.
            steps.send(Seen::End(end)).ok();
        }
    }

    async fn write_session(
        &self,
        asked: &Asked,
        mut told: Told<'_>,
        mut seen: mpsc::UnboundedReceiver<Seen>,
    ) -> Result<(), Gone> {
        let lock = if asked.model.is_fixed { "accepted" } else { "" };
        let (requested, source) = (&asked.model.requested, asked.model.route_source);
        let runtime = metadata(&Value::Null, requested, source, lock);
        let question = json!({"role": "user", "content": asked.turn.text});
        let started = json!({"user_message": question, "runtime": runtime});
        told.tell("run.started", started).await?;
        let message = json!({"id": told.message, "role": "assistant"});
        told.tell("message.started", json!({"message": message}))
            .await?;
        let end = loop {
            match timeout(BETWEEN_SIGNS, seen.recv()).await {
                Err(_) => told.events.keep_alive().await?,
                // The task broke. Its log has the reason.
                Ok(None) => break None,
                Ok(Some(Seen::End(end))) => break Some(end),
                Ok(Some(Seen::Step(step))) => told.step(step).await?,
            }
        };
        match end {
            Some(Ok(turn)) => self.write_end(asked, &mut told, &turn).await?,
            Some(Err(refusal)) => {
                let problem = self.redact(&refusal.to_string());
                told.tell("error", json!({"message": problem})).await?;
            }
            None => {}
        }
        told.tell("done", json!({})).await
    }

    async fn write_end(
        &self,
        asked: &Asked,
        told: &mut Told<'_>,
        turn: &ApiResult,
    ) -> Result<(), Gone> {
        let (status, more) = end_of(&turn.result);
        let session = turn.text("session_id").unwrap_or(asked.session.as_str());
        let runtime = asked.model.of_turn(turn);
        let with = |before: Value, after: Value| {
            let mut event: Fields = fields(before);
            event.extend(more.clone());
            event.extend(fields(after));
            Value::Object(event)
        };
        let text = self.with_pictures(turn.response()).await;
        let names = json!({"session_id": session, "message_id": told.message});
        let mut said = names.clone();
        said["content"] = text.into();
        told.tell(
            "assistant.completed",
            with(said, json!({"runtime": runtime})),
        )
        .await?;
        let after = json!({
            "messages": messages_of(&turn.result), "usage": turn.usage, "runtime": runtime,
        });
        told.tell(&format!("run.{status}"), with(names, after))
            .await
    }

    /// `POST /api/sessions/{session_id}/model`
    pub(super) async fn fix_session_model(
        &self,
        id: &str,
        mut call: ApiCall,
    ) -> Result<Response, Refused> {
        let session = SavedId::new(id).map_err(|_| self.no_session(id))?;
        let name = session.clone();
        let chat = self.read(move |db| db.chat_record(&name)).await?;
        chat.ok_or_else(|| self.no_session(id))?;
        let body = self.read_object(&mut call).await?;
        let model = ModelRequest {
            is_fixed: true,
            ..self.model_for_new(&body)
        };
        self.check_fixed(&model)?;
        self.fix_model(&session, &model).await?;
        let body = json!({
            "object": "hermes.session.model_lock", "session_id": id, "runtime": model.accepted(),
        });
        Ok(api_json(StatusCode::OK, &body))
    }
}
