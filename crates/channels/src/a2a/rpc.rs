//! JSON-RPC task admission and completion, for legacy and v1 requests alike.
//! See test-kit/HERMES-LICENSE.
use axum::{http::StatusCode, response::Response};
use serde_json::{Value, json};
use std::{future::Future, sync::Arc, time::Duration};
use tokio::{
    sync::{mpsc, oneshot},
    time::{Instant, timeout},
};
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use tracing::{debug, warn};

use super::{
    A2aForward, A2aReceipt, Core, LOG,
    conversation::{self, Direction},
    protocol::{self, Identity, Outcome, State, data, either, error, result},
    security,
    server::{events, json_response},
    settings::Agent,
    store::{Query, Scope, Subscription},
};
use crate::{MessageEvent, MessageKind, Platform, RawMessage, SessionSource, python};

const UNSAFE_ID: &str = "contextId may only contain ASCII letters, digits, '-' and '_'. Omit contextId to start a new conversation.";

enum Method {
    Send { v1: bool },
    Stream,
    Subscribe,
    Query(Query),
}
fn method(name: &str) -> Option<Method> {
    Some(match name {
        "message/send" | "SendMessage" => Method::Send {
            v1: name == "SendMessage",
        },
        "message/stream" | "SendStreamingMessage" => Method::Stream,
        "tasks/subscribe" | "SubscribeToTask" => Method::Subscribe,
        "tasks/get" | "GetTask" => Method::Query(Query::Get),
        "tasks/list" | "ListTasks" => Method::Query(Query::List),
        "tasks/cancel" | "CancelTask" => Method::Query(Query::Cancel),
        "CreateTaskPushNotificationConfig"
        | "tasks/pushNotificationConfig/create"
        | "tasks/pushNotificationConfig/set"
        | "tasks/pushNotification/set" => Method::Query(Query::CreatePush),
        "GetTaskPushNotificationConfig" | "tasks/pushNotificationConfig/get" => {
            Method::Query(Query::GetPush)
        }
        "ListTaskPushNotificationConfigs" | "tasks/pushNotificationConfig/list" => {
            Method::Query(Query::ListPush)
        }
        "DeleteTaskPushNotificationConfig" | "tasks/pushNotificationConfig/delete" => {
            Method::Query(Query::DeletePush)
        }
        _ => return None,
    })
}

#[derive(Clone)]
pub(super) struct Dispatch {
    pub core: Arc<Core>,
    pub stop: CancellationToken,
    pub jobs: TaskTracker,
}

struct Request {
    id: Value,
    params: Value,
    peer: String,
    agent: Agent,
}
struct Turn {
    identity: Identity,
    text: String,
    key: Option<String>,
}

type Events = mpsc::Sender<String>;

fn json(body: &Value) -> Response {
    json_response(StatusCode::OK, body)
}

impl Dispatch {
    pub(super) async fn rpc(
        &self,
        mut body: Value,
        path: &str,
        version: &str,
        peer: String,
    ) -> Response {
        let id = body["id"].take();
        let name = body
            .get("method")
            .map_or_else(String::new, python::json_str);
        let params = if body["params"].is_null() {
            json!({})
        } else {
            body["params"].take()
        };
        if !params.is_object() {
            return json(&error(&id, protocol::INVALID, "params must be an object"));
        }
        if !matches!(version, "" | "1.0" | "1.0.0") {
            return json(&error(
                &id,
                protocol::INVALID,
                &format!("unsupported A2A-Version: {version}"),
            ));
        }
        let core = &self.core;
        let settings = &core.settings;
        let agent = match settings.rpc_agent(path, &params) {
            Ok(agent) => agent,
            Err(reason) => {
                return json_response(
                    StatusCode::BAD_REQUEST,
                    &error(&id, protocol::INVALID, &reason),
                );
            }
        };
        let rate_limit = settings.rate_limit();
        if !core.store().allowed(&peer, core.wire.time(), rate_limit) {
            core.metrics().rate_limit_triggers += 1;
            return json_response(
                StatusCode::TOO_MANY_REQUESTS,
                &error(&id, -32051, "rate limit exceeded"),
            );
        }
        if !settings.security.trusts(&peer) {
            return json_response(
                StatusCode::FORBIDDEN,
                &error(&id, -32052, &format!("peer '{peer}' not trusted")),
            );
        }
        let Some(method) = method(&name) else {
            return json(&error(&id, -32601, &format!("method not found: {name}")));
        };
        let scope = Scope::new(agent, settings.security.owner(&peer));
        let request = Request {
            id,
            params,
            peer,
            agent: agent.clone(),
        };
        match method {
            Method::Query(query) => {
                json(
                    &core
                        .store()
                        .query(query, &request.id, &request.params, &scope, &core.wire),
                )
            }
            Method::Subscribe => self.subscribe(request, &scope),
            Method::Stream => {
                core.metrics().streams_started += 1;
                let (tx, response) = events();
                let dispatcher = self.clone();
                // The client may leave after receiving the first event. The
                // task must still finish, persist the result and notify watchers.
                drop(self.jobs.spawn(async move {
                    dispatcher.stream(request, scope, &tx).await;
                }));
                response
            }
            Method::Send { v1 } => {
                let dispatcher = self.clone();
                let sender = self.jobs.spawn(async move {
                    let task = dispatcher.execute(&request, scope, None).await;
                    let response = if v1 { json!({"task":task}) } else { task };
                    result(&request.id, response)
                });
                match sender.await {
                    Ok(body) => json(&body),
                    Err(error) => {
                        warn!(target:LOG,"A2A: task handler failed: {error}");
                        json(&protocol::error(
                            &Value::Null,
                            -32603,
                            "failed to prepare task",
                        ))
                    }
                }
            }
        }
    }

    fn subscribe(&self, request: Request, scope: &Scope) -> Response {
        let task = either(&request.params["taskId"], &request.params["id"]);
        let Some(sub) = self.core.store().subscribe(&task, scope) else {
            return json(&error(
                &request.id,
                protocol::NOT_FOUND,
                &format!("task not found: {task}"),
            ));
        };
        let (tx, response) = events();
        let dispatcher = self.clone();
        drop(self.jobs.spawn(async move {
            let Subscription {
                id,
                current,
                receiver,
            } = sub;
            let outcome = if let Some(mut receiver) = receiver {
                let watch = async move {
                    receiver.changed().await.ok()?;
                    Some(receiver.borrow_and_update().clone())
                };
                dispatcher.wait(watch, Some(&tx), current).await
            } else {
                current
            };
            deliver(
                &tx,
                dispatcher.core.wire.terminal(&request.id, &id, &outcome),
            )
            .await;
        }));
        response
    }

    async fn stream(&self, request: Request, scope: Scope, tx: &Events) {
        let terminal = self.execute(&request, scope, Some(tx)).await;
        if let Some(chunk) = terminal.as_str() {
            deliver(tx, chunk.to_owned()).await;
        }
    }

    fn turn(&self, request: &Request) -> Turn {
        let params = &request.params;
        let mut context = protocol::extract_context_id(params);
        let msg = if request.agent.local {
            String::new()
        } else {
            protocol::extract_message_id(params)
        };
        if context.is_empty() {
            context = if msg.is_empty() {
                self.core.wire.context_id()
            } else {
                let scope = format!(
                    "{}\0{}\0{}",
                    request.agent.slug, request.agent.tenant, request.peer
                );
                format!("ctx-{}", &protocol::digest(&scope, &msg)[..16])
            };
        }
        let key =
            (!msg.is_empty()).then(|| format!("a2a-msg:{}", protocol::digest(&context, &msg)));
        Turn {
            identity: Identity {
                context,
                task: self.core.wire.task_id(),
            },
            text: protocol::message(params),
            key,
        }
    }

    async fn admit(&self, turn: &Turn, scope: Scope) -> Result<bool, String> {
        let core = &self.core;
        let context = &turn.identity.context;
        let seen = if turn.text.is_empty() {
            Err("Empty task — nothing to do.")
        } else if !conversation::safe(context) {
            Err(UNSAFE_ID)
        } else {
            core.files
                .admit(
                    context,
                    &scope.owner,
                    core.settings.security.has_peers(),
                    core.wire.time(),
                    turn.key.as_deref(),
                )
                .await
        };
        let max = core.settings.max_turns();
        let mut tasks = core.store();
        tasks.create(&turn.identity, scope, &core.wire);
        let seen = seen.map_err(str::to_owned)?;
        let retry = turn
            .key
            .as_deref()
            .is_some_and(|key| tasks.remember(key) || seen);
        let count = if retry {
            0
        } else {
            tasks.turn(context, core.wire.time())
        };
        if count > max {
            if let Some(key) = &turn.key {
                tasks.forget(key);
            }
            core.metrics().anti_loop_triggers += 1;
            warn!(target:LOG,"A2A: anti-loop triggered for context {context} (turn {count} > {max})");
            return Err(format!(
                "Anti-loop protection: context {context} exceeded {max} turns. Start a new context or increase A2A_MAX_PINGPONG_TURNS."
            ));
        }
        Ok(retry)
    }

    async fn execute(&self, request: &Request, scope: Scope, stream: Option<&Events>) -> Value {
        let core = &self.core;
        let turn = self.turn(request);
        let id = &turn.identity;
        let retry = match self.admit(&turn, scope).await {
            Ok(retry) => retry,
            Err(reason) => {
                return self.refused(&request.id, id, State::Rejected, &reason, stream.is_some());
            }
        };
        let framed = security::frame(&request.peer, &turn.text);
        core.files
            .record(
                id,
                &request.peer,
                core.wire.time(),
                &turn.text,
                Direction::In {
                    input: turn.key.as_deref(),
                    retry,
                },
            )
            .await;
        if !retry {
            core.metrics().inbound_total += 1;
        }
        core.store().inline(&id.task, &request.params, &core.wire);
        if !request.agent.local {
            core.store().activate(&id.task, false);
            let outcome = self.forward(request, &turn, framed).await;
            self.finish(id, &request.peer, &outcome, None).await;
            return self.immediate(&request.id, id, &outcome, stream.is_some());
        }
        if !core.runtime.ready() {
            return self.refused(
                &request.id,
                id,
                State::Failed,
                "Agent gateway not ready to accept A2A tasks.",
                stream.is_some(),
            );
        }
        let Some(receiver) = core.store().activate(&id.task, true) else {
            return self.refused(
                &request.id,
                id,
                State::Failed,
                "failed to prepare task",
                stream.is_some(),
            );
        };
        let started = core.wire.time();
        let mut source = SessionSource::new(Platform::A2A, &id.context);
        source.chat_name = Some(format!("a2a:{}", request.peer));
        source.user_id = Some(request.peer.clone());
        source.mark_bot(&core.settings.bots);
        source.user_name = Some(request.peer.clone());
        let mut event = MessageEvent::new(source, framed, MessageKind::Text, RawMessage::None);
        event.message_id.clone_from(&id.task);
        core.runtime.handle_message(event);
        let mut outcome = self.await_reply(request, id, receiver, stream).await;
        outcome.reply = core.redact(&outcome.reply);
        outcome.clarification();
        self.finish(id, &request.peer, &outcome, Some(started))
            .await;
        if stream.is_some() {
            Value::String(core.wire.terminal(&request.id, id, &outcome))
        } else {
            core.wire.task(id, &outcome)
        }
    }

    fn refused(&self, rpc: &Value, id: &Identity, state: State, text: &str, stream: bool) -> Value {
        // Hermes returns the rejection message to this caller, but retains
        // only the state for a later GetTask.
        self.core
            .store()
            .complete(&id.task, Outcome::new(state, ""));
        if state == State::Failed {
            self.core.metrics().tasks_failed += 1;
        }
        self.immediate(rpc, id, &Outcome::new(state, text), stream)
    }

    fn immediate(&self, rpc: &Value, id: &Identity, outcome: &Outcome, stream: bool) -> Value {
        let wire = &self.core.wire;
        let task = wire.task(id, outcome);
        if !stream {
            return task;
        }
        let text = protocol::message(&task["status"]["message"]);
        Value::String(wire.terminal(rpc, id, &Outcome::new(outcome.state, text)))
    }

    async fn forward(&self, request: &Request, turn: &Turn, framed: String) -> Outcome {
        let core = &self.core;
        let agent = &request.agent;
        let message = A2aForward {
            profile: agent.profile.clone(),
            agent: agent.slug.clone(),
            tenant: agent.tenant.clone(),
            peer: request.peer.clone(),
            context_id: turn.identity.context.clone(),
            text: framed,
            input_id: turn.key.as_ref().unwrap_or(&turn.identity.task).clone(),
            timeout: if agent.timeout == 0 {
                i64::try_from(core.settings.timeout().as_secs()).unwrap_or(i64::MAX)
            } else {
                agent.timeout
            },
        };
        let receipt = tokio::select! {
            receipt=core.runtime.forward_to_owner(message)=>receipt,
            ()=self.stop.cancelled()=>A2aReceipt::TimedOut,
        };
        match receipt {
            A2aReceipt::Unavailable => Outcome::failed("[profile unavailable]"),
            A2aReceipt::TimedOut => {
                Outcome::failed("[profile reply unverified; accepted work was not cancelled]")
            }
            A2aReceipt::Unverified(reason) => {
                warn!(target:LOG,"A2A: dispatch to profile {} unverified",python::str_repr(&agent.profile));
                Outcome::failed(&core.redact(&format!("Profile dispatch unverified: {reason}")))
            }
            A2aReceipt::Failed(reply) => Outcome::failed(&core.redact(&reply)),
            A2aReceipt::Completed(reply) => Outcome::new(State::Completed, core.redact(&reply)),
        }
    }

    async fn finish(&self, id: &Identity, peer: &str, outcome: &Outcome, start: Option<f64>) {
        let core = &self.core;
        core.files
            .record(id, peer, core.wire.time(), &outcome.reply, Direction::Out)
            .await;
        core.metrics()
            .finish(outcome.state, start.map(|time| core.wire.time() - time));
        core.store().complete(&id.task, outcome.clone());
        core.push(id, outcome).await;
        core.store().release(&id.task);
    }

    async fn await_reply(
        &self,
        request: &Request,
        id: &Identity,
        rx: oneshot::Receiver<Outcome>,
        stream: Option<&Events>,
    ) -> Outcome {
        if let Some(tx) = stream {
            let wire = &self.core.wire;
            let first = wire.task(id, &Outcome::new(State::Submitted, ""));
            let chunks = [
                data(&request.id, json!({"task":first})),
                data(&request.id, wire.update(id, State::Working, "")),
            ];
            for chunk in chunks {
                if tx.send(chunk).await.is_err() {
                    return Outcome::failed("[client disconnected]");
                }
            }
        }
        self.wait(
            async move { rx.await.ok() },
            stream,
            Outcome::failed("[agent did not reply in time]"),
        )
        .await
    }

    async fn wait(
        &self,
        future: impl Future<Output = Option<Outcome>>,
        stream: Option<&Events>,
        fallback: Outcome,
    ) -> Outcome {
        let started = Instant::now();
        let limit = self.core.settings.timeout();
        let slice = if stream.is_some() {
            Duration::from_secs(5)
        } else {
            limit
        };
        tokio::pin!(future);
        loop {
            tokio::select! {
                biased;
                result=timeout(slice,&mut future)=>match result{
                    Ok(outcome)=>return outcome.unwrap_or(fallback),
                    Err(_)if started.elapsed()>=limit=>return fallback,
                    Err(_)=>if let Some(tx)=stream && tx.send(": keepalive\n\n".to_owned()).await.is_err(){
                        return Outcome::failed("[client disconnected]")
                    }
                },
                ()=self.stop.cancelled()=>return Outcome::failed("[agent shutting down]"),
            }
        }
    }
}

async fn deliver(tx: &Events, body: String) {
    if tx.send(body).await.is_err() {
        debug!(target:LOG,"A2A: stream client disconnected");
    }
}
