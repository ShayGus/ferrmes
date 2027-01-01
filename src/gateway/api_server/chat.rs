//! `POST /v1/chat/completions`: a program sends a whole chat and gets the next message of the agent.
//!
//! Ported from `gateway/platforms/api_server_openai_routes.py` of Hermes Agent v1.0.8 (MIT, see
//! test-kit/HERMES-LICENSE).

use std::{collections::HashSet, sync::Arc};

use axum::{http::StatusCode, response::Response};
use ferrmes_channels::{ApiCall, api_json, python_text};
use ferrmes_tools::json_fmt::{json_loads, sha256_hex};
use serde::Deserialize;
use serde_json::{Map, Value, json, value::RawValue};
use tokio::{sync::mpsc, time::timeout};
use tracing::{error, info, warn};

use super::{
    Api, LOG, LONGEST_NAME, Place, crash, crash_by,
    follow::AsRun,
    reply::{
        Events, Gone, Kind, Refused, SERVER_ERROR, events, first_characters, invalid_request,
        put_header, put_name,
    },
    request::{
        WrongPart, breaks_a_header, field, has_sound, is_on, is_visible, normalized, plain_text,
    },
    run_table::fields,
    runs::{BETWEEN_SIGNS, CONVERSATION, end_of},
    turns::{ApiRefusal, ApiResult, NewTurn, Seen, TurnSettings, is_unsafe_name, now},
};
use crate::gateway::{
    chat_apps::emoji_for_programs,
    ids::random_hex,
    is_python_truthy,
    session::{Observed, Wants},
    text::strip,
};

/// The name of a chat in a request and in its answer.
pub(super) const SESSION: &str = "x-hermes-session-id";

/// The chat that a request brings.
struct Brought {
    /// The system messages.
    prompt: Option<String>,
    /// The messages of the person and of the agent.
    messages: Vec<Value>,
}

/// A request after its checks.
struct Chat {
    id: String,
    /// What the request calls the model.
    model: Value,
    created: u64,
    /// The chat that the request named.
    named: Option<String>,
    /// The chat of the turn.
    session: String,
    conversation: Option<String>,
    turn: NewTurn,
}

/// What the result of a turn says in the words of `OpenAI` (`_result_flags`, `_finish_reason`).
#[expect(
    clippy::struct_excessive_bools,
    reason = "Hermes gives these as separate values, and more than one can be true"
)]
struct Ending {
    has_finished: bool,
    is_partial: bool,
    has_failed: bool,
    error: Option<String>,
    reason: &'static str,
    /// The turn made all the calls that the settings allow.
    has_no_calls_left: bool,
}

impl Ending {
    fn of(api: &Api, turn: Result<&ApiResult, &ApiRefusal>) -> Self {
        let nothing = Map::new();
        let result = turn.map_or(&nothing, |turn| &turn.result);
        let is_set = |name: &str| is_python_truthy(field(result, name));
        let has_finished =
            result.get("completed").is_none_or(is_python_truthy) && !is_set("interrupted");
        let is_partial = is_set("partial");
        let has_failed = is_set("failed") || turn.is_err();
        let error = match turn {
            Err(refusal) => Some(refusal.to_string()),
            Ok(_) => is_set("error").then(|| python_text(field(result, "error"))),
        };
        let error = error.map(|error| api.redact(&error));
        let exit = field(result, "turn_exit_reason")
            .as_str()
            .unwrap_or_default();
        let has_no_calls_left =
            exit.starts_with("budget_exhausted") || exit.starts_with("max_iterations_reached(");
        let is_cut = |error: &String| error.to_lowercase().contains("truncat");
        let reason = if is_partial && error.as_ref().is_some_and(is_cut) {
            "length"
        } else if has_failed || (!has_finished && error.is_some()) {
            "error"
        } else if has_no_calls_left {
            "length"
        } else if has_finished {
            "stop"
        } else {
            "cancelled"
        };
        Self {
            has_finished,
            is_partial,
            has_failed,
            error,
            reason,
            has_no_calls_left,
        }
    }

    /// `_hermes_extras`
    fn details(&self) -> Value {
        let code = match self.reason {
            "length" if self.has_no_calls_left => "iteration_budget_exhausted",
            "length" => "output_truncated",
            _ => "agent_error",
        };
        json!({
            "completed": self.has_finished, "partial": self.is_partial, "failed": self.has_failed,
            "error": self.error, "error_code": code,
        })
    }
}

/// `_chat_usage_payload`
fn usage_of(usage: &Map<String, Value>) -> Value {
    let count = |name: &str| usage.get(name).cloned().unwrap_or_else(|| 0.into());
    json!({
        "prompt_tokens": count("input_tokens"), "completion_tokens": count("output_tokens"),
        "total_tokens": count("total_tokens"),
    })
}

/// What the model thought in the turn (`_turn_reasoning_text`).
fn thoughts_of(result: &Map<String, Value>) -> String {
    let messages = field(result, "messages").as_array().into_iter().flatten();
    let thoughts = messages
        .filter(|message| message["role"] == "assistant")
        .filter_map(|message| message["reasoning"].as_str())
        .filter(|thoughts| !strip(thoughts).is_empty());
    thoughts.collect::<Vec<_>>().join("\n\n")
}

/// Whether the texts that name the chat have half of a surrogate pair. Python cannot hash such a text, so the request
/// breaks off there.
fn begins_with_a_half(body: &str) -> bool {
    #[derive(Deserialize)]
    struct Body<'a> {
        #[serde(borrow)]
        messages: Vec<Message<'a>>,
    }
    #[derive(Deserialize)]
    struct Message<'a> {
        #[serde(borrow)]
        role: Option<&'a RawValue>,
        #[serde(borrow)]
        content: Option<&'a RawValue>,
    }
    if !body.contains(r"\ud") && !body.contains(r"\uD") {
        return false;
    }
    let Ok(body) = serde_json::from_str::<Body<'_>>(body) else {
        return false;
    };
    let of = |role: &'static str| {
        let messages = body.messages.iter();
        messages.filter(move |message| message.role.is_some_and(|name| name.get() == role))
    };
    let texts = of(r#""system""#).chain(of(r#""user""#).take(1));
    let mut texts = texts.filter_map(|message| message.content);
    // `serde_json` takes no other text that Python takes as JSON.
    texts.any(|text| {
        text.get().starts_with('"') && serde_json::from_str::<String>(text.get()).is_err()
    })
}

impl Api {
    /// `POST /v1/chat/completions`
    pub(super) async fn chat_completions(
        self: &Arc<Self>,
        mut call: ApiCall,
    ) -> Result<Response, Refused> {
        let place = self.take_place()?;
        Self::check_limit(&call)?;
        let text = call.text().await.ok();
        let body = text.as_deref().and_then(|text| json_loads(text).ok());
        let body = body.ok_or_else(|| self.bad_request("Invalid JSON in request body", ""))?;
        let Value::Object(body) = body else {
            return Err(crash());
        };
        let has_half = text.is_some_and(|text| begins_with_a_half(&text));
        let messages = field(&body, "messages")
            .as_array()
            .filter(|messages| !messages.is_empty());
        let messages =
            messages.ok_or_else(|| invalid_request("Missing or invalid 'messages' field"))?;
        let chat = self.chat_of(call, &body, messages, has_half).await?;
        if !is_on(field(&body, "stream"), false) {
            return self.answer_chat(chat).await;
        }
        let (events, mut response) = events();
        match &chat.named {
            Some(name) => put_name(&mut response, SESSION, name),
            None => put_header(&mut response, SESSION, &chat.session),
        }
        if let Some(name) = &chat.conversation {
            put_name(&mut response, CONVERSATION, name);
        }
        let api = Arc::clone(self);
        tokio::spawn(async move { api.stream_chat(chat, &events, place).await });
        Ok(response)
    }

    /// `_parse_chat_messages`
    fn brought(&self, messages: &[Value], takes_sound: bool) -> Result<Brought, Refused> {
        let mut brought = Brought {
            prompt: None,
            messages: Vec::new(),
        };
        for (place, message) in messages.iter().enumerate() {
            let message = message.as_object().ok_or_else(crash)?;
            let nothing = Value::from("");
            let content = message.get("content").unwrap_or(&nothing);
            let role = field(message, "role");
            match role.as_str() {
                Some("system") => {
                    let text = plain_text(content);
                    brought.prompt = Some(match brought.prompt {
                        Some(before) => format!("{before}\n{text}"),
                        None => text,
                    });
                }
                Some(role @ ("user" | "assistant")) => {
                    let wrong = |problem: WrongPart| {
                        self.wrong_part(&problem, &format!("messages[{place}].content"))
                    };
                    let content = normalized(content, takes_sound && role == "user");
                    let content = content.map_err(wrong)?;
                    brought
                        .messages
                        .push(json!({"role": role, "content": content}));
                }
                // Hermes looks for the role in a set, which takes no list and no object.
                _ if role.is_array() || role.is_object() => return Err(crash()),
                _ => {}
            }
        }
        Ok(brought)
    }

    /// The chat that the request names in a header. The chat is on the disk, so its name can be no path.
    fn named_chat(&self, call: &ApiCall) -> Result<Option<String>, Refused> {
        let name = call.header(SESSION);
        let name = strip(&name);
        if name.is_empty() {
            return Ok(None);
        }
        if !self.settings.has_usable_key() {
            warn!(target: LOG, "Session continuation via X-Hermes-Session-Id rejected: no API key configured.  Set API_SERVER_KEY to enable session continuity.");
            return Err(self.refuse(
                StatusCode::FORBIDDEN,
                "Session continuation requires API key authentication. Configure API_SERVER_KEY to enable this \
                 feature.",
                Kind::default(),
            ));
        }
        if breaks_a_header(name) || is_unsafe_name(name) {
            return Err(invalid_request("Invalid session ID"));
        }
        if name.chars().count() > LONGEST_NAME {
            return Err(invalid_request("Session ID too long"));
        }
        Ok(Some(name.to_owned()))
    }

    async fn chat_of(
        &self,
        call: ApiCall,
        body: &Map<String, Value>,
        messages: &[Value],
        has_half: bool,
    ) -> Result<Chat, Refused> {
        let Brought {
            prompt,
            mut messages,
        } = self.brought(messages, true)?;
        let has_sound = has_sound(&messages);
        let first = messages.iter().find(|message| message["role"] == "user");
        let first = first.map_or_else(String::new, |message| python_text(&message["content"]));
        let question = messages.pop().map(|mut message| message["content"].take());
        let question = question.filter(is_visible);
        let question =
            question.ok_or_else(|| invalid_request("No user message found in messages"))?;
        let conversation = Self::conversation_key(&call)?;
        let scope = self.scope(&call);
        let request_key = Some(call.header("idempotency-key")).filter(|key| !key.is_empty());
        let before_key = format!("chat:{scope}:");
        let unsaved_session = call.unsaved_header(SESSION, "");
        let unsaved_key = call.unsaved_header("idempotency-key", &before_key);
        let request_key = request_key.map(|key| before_key + &key);
        let named = self.named_chat(&call)?;
        let session = if let Some(name) = &named {
            self.live_part(name.clone()).await
        } else if has_half {
            return Err(crash_by("surrogates not allowed"));
        } else {
            // The same beginning is the same chat, because such a program sends the whole chat each time
            // (`_derive_chat_session_id`).
            let seed = format!("{}\n{first}", prompt.as_deref().unwrap_or_default());
            let chain = format!("api-{}", &sha256_hex(&seed)[..16]);
            let found = self.continued(Some(&chain), request_key.as_deref()).await?;
            found.unwrap_or(chain)
        };
        let model = body.get("model").cloned();
        let model = model.unwrap_or_else(|| self.own_name().into());
        let takes_any_model = self.settings.takes_any_model();
        let chat = conversation.as_deref().or(Some(&session));
        let chosen = self.select_route(body, &model, takes_any_model, chat);
        let (route, overrides) = chosen.await?;
        if has_sound {
            // The agent of ferrmes cannot give a sound to the model yet, so each model is one that takes none.
            self.brought(
                field(body, "messages")
                    .as_array()
                    .map_or(&[], Vec::as_slice),
                false,
            )?;
        }
        let metadata = Some(field(body, "metadata"));
        let turn = NewTurn {
            session: Some(session.clone()),
            caller_key: conversation.clone(),
            text: question,
            history: named.is_none().then_some(messages),
            settings: TurnSettings {
                system_prompt: prompt.map(Value::from),
                requested_model: overrides.model,
                requested_provider: overrides.provider,
                model_options: overrides.model_options,
                route,
                route_source: Some("global".to_owned()),
                history_delivery: Some(if named.is_some() { "1" } else { "" }.to_owned()),
                ..TurnSettings::default()
            },
            owner_scope: Some(scope),
            relay_metadata: metadata
                .filter(|metadata| metadata.is_object() && is_python_truthy(metadata))
                .cloned(),
            request_key,
            unsaved_session,
            unsaved_key,
            ..NewTurn::default()
        };
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "whole seconds"
        )]
        let created = now() as u64;
        Ok(Chat {
            id: format!("chatcmpl-{}", &random_hex()[..29]),
            model,
            created,
            named,
            session,
            conversation,
            turn,
        })
    }

    /// Runs the turn and answers with its whole text.
    async fn answer_chat(self: &Arc<Self>, chat: Chat) -> Result<Response, Refused> {
        let turn = self.whole_turn(chat.turn).await;
        let turn = turn.map_err(|refusal| self.no_answer("chat completions", &refusal))?;
        let text = self.with_pictures(turn.response()).await;
        let end = Ending::of(self, Ok(&turn));
        let is_hard = text.is_empty() && (end.has_failed || end.is_partial);
        let mut response = if is_hard {
            // Without a text, a program has to see a failure and no message.
            let problem = end.error.as_deref();
            let kind = Kind {
                group: SERVER_ERROR,
                ..Kind::code("agent_incomplete")
            };
            let problem = problem.unwrap_or("Agent run did not produce a response.");
            let mut body = self.problem(problem, kind);
            body["error"]["hermes"] = json!({
                "completed": end.has_finished, "partial": end.is_partial, "failed": end.has_failed,
            });
            api_json(StatusCode::BAD_GATEWAY, &body)
        } else {
            let mut message = json!({"role": "assistant", "content": text});
            let thoughts = thoughts_of(&turn.result);
            if !thoughts.is_empty() {
                message["reasoning_content"] = thoughts.into();
            }
            let mut body = json!({
                "id": chat.id, "object": "chat.completion", "created": chat.created, "model": chat.model,
                "choices": [{"index": 0, "message": message, "finish_reason": end.reason}],
                "usage": usage_of(&turn.usage),
            });
            if end.is_partial || end.has_failed || !end.has_finished {
                body["hermes"] = end.details();
            }
            api_json(StatusCode::OK, &body)
        };
        let session = chat.named.as_deref().or_else(|| turn.text("session_id"));
        put_header(&mut response, SESSION, session.unwrap_or(&chat.session));
        if let Some(name) = &chat.conversation {
            put_name(&mut response, CONVERSATION, name);
        }
        if end.is_partial || end.has_failed || !end.has_finished {
            put_header(&mut response, "x-hermes-completed", "false");
            let is_partial = if end.is_partial { "true" } else { "false" };
            put_header(&mut response, "x-hermes-partial", is_partial);
            if let Some(problem) = end.error.as_ref().filter(|_| !is_hard) {
                let problem = first_characters(problem, 200);
                put_header(&mut response, "x-hermes-error", problem);
            }
        }
        Ok(response)
    }

    /// Why a request of an `OpenAI` route got no answer (`_run_idempotent`).
    pub(super) fn no_answer(&self, route: &str, refusal: &ApiRefusal) -> Refused {
        let ApiRefusal::Store { text, log, .. } = refusal else {
            return self.not_accepted(refusal);
        };
        error!(target: LOG, "Error running agent for {route}: {log}");
        let kind = Kind {
            group: SERVER_ERROR,
            ..Kind::default()
        };
        let message = format!("Internal server error: {text}");
        self.refuse(StatusCode::INTERNAL_SERVER_ERROR, &message, kind)
    }

    /// Runs a turn whose caller waits for the end.
    pub(super) async fn whole_turn(
        self: &Arc<Self>,
        turn: NewTurn,
    ) -> Result<ApiResult, ApiRefusal> {
        let admitted = self.admit(turn).await?;
        self.watch(admitted, Wants::TheEnd).await?.end().await
    }

    /// Runs the turn and sends each step at once.
    async fn stream_chat(self: Arc<Self>, mut chat: Chat, events: &Events, _place: Place) {
        let run = AsRun {
            id: chat.id.clone(),
            about: fields(json!({"session_id": chat.session})),
            ends_with_caller: true,
        };
        let scope = chat.turn.owner_scope.as_deref().unwrap_or_default();
        self.runs
            .add_request(&run.id, scope, "running", run.about.clone());
        let (steps, seen) = mpsc::unbounded_channel();
        let (api, turn) = (Arc::clone(&self), std::mem::take(&mut chat.turn));
        let work = tokio::spawn(async move {
            let end = api.follow(turn, Some(&run), &steps).await;
            let status = match &end {
                None => "cancelled",
                Some(Ok(turn)) => end_of(&turn.result).0,
                Some(Err(_)) => "failed",
            };
            api.set_run_status(&run.id, status, fields(json!({}))).await;
            if let Some(end) = end {
                // The caller can be gone.
                steps.send(Seen::End(end)).ok();
            }
        });
        if self.write_chat(&chat, seen, events).await.is_err() {
            info!(target: LOG, "SSE client disconnected; interrupted agent task {}", chat.id);
        }
        // `write_chat` dropped its side, so the turn of a caller that left ends here.
        if let Err(problem) = work.await {
            error!(target: LOG, "Agent crashed mid-stream for {}: {problem}", chat.id);
        }
    }

    /// `_write_sse_chat_completion`
    async fn write_chat(
        &self,
        chat: &Chat,
        mut seen: mpsc::UnboundedReceiver<Seen>,
        events: &Events,
    ) -> Result<(), Gone> {
        let chunk = |delta: Value, reason: Option<&str>| {
            json!({
                "id": chat.id, "object": "chat.completion.chunk", "created": chat.created, "model": chat.model,
                "choices": [{"index": 0, "delta": delta, "finish_reason": reason}],
            })
        };
        let mut has_text = false;
        // An end without a begin would be new to the caller.
        let mut open = HashSet::new();
        events
            .data(&chunk(json!({"role": "assistant"}), None))
            .await?;
        let end = loop {
            let Ok(seen) = timeout(BETWEEN_SIGNS, seen.recv()).await else {
                events.keep_alive().await?;
                continue;
            };
            let step = match seen {
                None => {
                    // The task broke. An error is better than a stream without an end.
                    events.data(&chunk(json!({}), Some("error"))).await?;
                    return events.write("data: [DONE]\n\n".to_owned()).await;
                }
                Some(Seen::End(end)) => break end,
                Some(Seen::Step(step)) => step,
            };
            match step {
                Observed::Text(text) => {
                    has_text |= !text.is_empty();
                    events.data(&chunk(json!({"content": text}), None)).await?;
                }
                Observed::Thoughts(text) if !text.is_empty() => {
                    events
                        .data(&chunk(json!({"reasoning_content": text}), None))
                        .await?;
                }
                Observed::Status { kind, text } => self.write_status(kind, &text, events).await?,
                Observed::ToolStarted { call, preview } => {
                    if call.id.is_empty() || call.tool.starts_with('_') {
                        continue;
                    }
                    if self.settings.shows_tools() {
                        let label = preview.filter(|text| !text.is_empty());
                        let begin = json!({
                            "tool": call.tool, "emoji": emoji_for_programs(&call.tool),
                            "label": label.unwrap_or_else(|| call.tool.clone()),
                            "toolCallId": call.id, "status": "running",
                        });
                        events.event("hermes.tool.progress", &begin).await?;
                    }
                    open.insert(call.id);
                }
                Observed::ToolEnded { call, .. } => {
                    if open.remove(&call.id) && self.settings.shows_tools() {
                        let end = json!({
                            "tool": call.tool, "toolCallId": call.id, "status": "completed",
                        });
                        events.event("hermes.tool.progress", &end).await?;
                    }
                }
                Observed::Question { kind, payload } => events.event(kind, &payload).await?,
                Observed::Thoughts(_) | Observed::Comment { .. } => {}
            }
        };
        if let Err(refusal) = &end {
            let problem = refusal.log_message();
            error!(target: LOG, "Agent task {} failed during SSE streaming: {problem}", chat.id);
        }
        // Some turns have a text that no step brought.
        if let Ok(turn) = &end
            && !has_text
        {
            let text = self.with_pictures(turn.response()).await;
            if !text.is_empty() {
                events.data(&chunk(json!({"content": text}), None)).await?;
            }
        }
        let ending = Ending::of(self, end.as_ref());
        let mut last = chunk(json!({}), Some(ending.reason));
        last["usage"] = usage_of(end.as_ref().map_or(&Map::new(), |turn| &turn.usage));
        if ending.reason != "stop" {
            if let Some(problem) = &ending.error {
                let kind = match &end {
                    Ok(_) => "agent_error",
                    Err(refusal) => refusal.name(),
                };
                last["error"] = json!({"message": problem, "type": kind});
            }
            last["hermes"] = ending.details();
        }
        events.data(&last).await?;
        events.write("data: [DONE]\n\n".to_owned()).await
    }

    /// Says why nothing else comes, such as a wait for the model server.
    pub(super) async fn write_status(
        &self,
        kind: &str,
        text: &str,
        events: &Events,
    ) -> Result<(), Gone> {
        let text = self.redact(text);
        let text = strip(&text);
        if text.is_empty() {
            return Ok(());
        }
        let status = json!({"kind": kind, "text": text});
        events.event("hermes.status", &status).await
    }
}
