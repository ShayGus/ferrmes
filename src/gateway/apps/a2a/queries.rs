//! What another agent asks about its tasks, and the events of a stream.

use serde_json::{Map, Value, json};

use super::{
    agents::{agent_or_first, reply_timeout, scope_of},
    app, count,
    messages::{
        CANCELED, COMPLETED, END, ERR_TASK_NOT_CANCELABLE, ERR_TASK_NOT_FOUND, FAILED, SUBMITTED,
        WORKING, artifact_update, count_in, error_of, event, is_terminal, result_of, shown,
        status_update, task, text_in,
    },
    security::Context,
    turns::{answer, finalize},
    waiting,
};
use crate::gateway::{
    apps::kit::{is_set, text_of},
    commands::step::{Step, is_a},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, for_python},
        values::{Plain, Tuple, is_true},
    },
};

/// An answer for another agent about its tasks.
macro_rules! rpc {
    ($name:literal, |$ask:ident| $work:expr) => {
        $crate::gateway::rules::macros::flow!(
            $name,
            |call, req_id: Plain, params: Plain, agent: Option<Value>, peer: String| async {
                let bot = $crate::gateway::rules::live::Live::argument(call, "self");
                let $ask = &Ask::new(&bot, req_id.0, params.0, agent, &peer).await?;
                $work.await
            }
        )
    };
}

pub(super) use rpc;

pub(in crate::gateway) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.a2a.adapter:A2AAdapter._sse_headers",
        |call| async { begin(&Live::argument(call, "handler")).await }
    ),
    flow!(
        "plugins.platforms.a2a.adapter:A2AAdapter._sse_write",
        |call, chunk: String| async { write(&Live::argument(call, "handler"), &chunk).await }
    ),
    app!(
        "_emit_terminal",
        |bot, task_id: String, context_id: String, state: String, reply: String, req_id: Plain| {
            async {
                let end = [&task_id, &context_id, &state, &reply].map(String::as_str);
                write_end(&bot.given("handler"), end, &req_id.0).await
            }
        }
    ),
    app!("_rpc_message_stream", |bot, req_id: Plain| async {
        let handler = bot.given("handler");
        count(bot, "streams_started", 1).await?;
        begin(&handler).await?;
        let mut pending = None;
        let Err(error) = stream(bot, &handler, &req_id.0, &mut pending).await else {
            return Ok(());
        };
        if !is_gone(bot, &error).await? {
            return Err(error);
        }
        if let Some(pending) = &pending {
            finalize(bot, pending, FAILED, "[client disconnected]").await?;
        }
        tracing::debug!("A2A: stream client disconnected");
        Ok(())
    }),
    app!(
        "_rpc_tasks_subscribe",
        |bot, req_id: Plain, params: Plain, agent: Option<Value>, peer: String| async {
            let handler = bot.given("handler");
            let ask = Ask::new(bot, req_id.0, params.0, agent, &peer).await?;
            let (id, saved) = ask.task().await?;
            let Some(saved) = saved else {
                return handler
                    .call::<()>("_json", (200, Plain(ask.no_task(&id))))
                    .await;
            };
            begin(&handler).await?;
            match watch(&ask, &handler, &id, &saved).await {
                Err(error) if is_gone(bot, &error).await? => {
                    tracing::debug!("A2A: subscribe client disconnected");
                    Ok(())
                }
                end => end,
            }
        }
    ),
    app!("_find_task", |bot,
                        req_id: Plain,
                        params: Plain,
                        agent: Option<Value>,
                        peer: String| async {
        let ask = Ask::new(bot, req_id.0, params.0, agent, &peer).await?;
        let (id, saved) = ask.task().await?;
        let error = saved.is_none().then(|| Plain(ask.no_task(&id)));
        Ok(Tuple {
            items: (id, saved, error),
        })
    }),
    rpc!(
        "plugins.platforms.a2a.adapter:A2AAdapter._rpc_tasks_get",
        |ask| async {
            match ask.task().await? {
                (_, Some(saved)) => ask.shows(&saved),
                (id, None) => Ok(Plain(ask.no_task(&id))),
            }
        }
    ),
    rpc!(
        "plugins.platforms.a2a.adapter:A2AAdapter._rpc_tasks_list",
        |ask| list(ask)
    ),
    rpc!(
        "plugins.platforms.a2a.adapter:A2AAdapter._rpc_tasks_cancel",
        |ask| cancel(ask)
    ),
];

/// A question of another agent.
pub(super) struct Ask<'a> {
    pub(super) bot: Live<'a>,
    id: Value,
    pub(super) params: Value,
    /// What the other agent may see: the short name and the key of the agent that it asks, and its own name as the
    /// owner of tasks.
    pub(super) scope: (String, String, String),
}

impl<'a> Ask<'a> {
    pub(super) async fn new(
        bot: &Live<'a>,
        id: Value,
        params: Value,
        agent: Option<Value>,
        peer: &str,
    ) -> Step<Self> {
        let (slug, tenant) = scope_of(&agent_or_first(bot, agent).await?);
        let owner = Context::of_bot(bot).await?.owner(peer);
        let (bot, scope) = (bot.clone(), (slug, tenant, owner));
        Ok(Self {
            bot,
            id,
            params,
            scope,
        })
    }

    pub(super) fn word(&self, name: &str) -> String {
        text_of(self.params.get(name))
    }

    pub(super) fn answer(&self, result: &Value) -> Plain {
        Plain(result_of(&self.id, result))
    }

    pub(super) fn error(&self, code: i64, why: &str) -> Plain {
        Plain(error_of(&self.id, code, why))
    }

    fn no_task(&self, id: &str) -> Value {
        error_of(
            &self.id,
            ERR_TASK_NOT_FOUND,
            &format!("task not found: {id}"),
        )
    }

    /// The task in the question with its number. Nobody learns of the task of another agent.
    async fn task(&self) -> Step<(String, Option<Map<String, Value>>)> {
        let id = Some(self.word("taskId")).filter(|id| !id.is_empty());
        let id = id.unwrap_or_else(|| self.word("id"));
        let saved = self.saved(&id).await?;
        Ok((id, saved))
    }

    async fn saved(&self, id: &str) -> Step<Option<Map<String, Value>>> {
        let (slug, tenant, owner) = &self.scope;
        self.bot.call("tasks.get", (id, slug, tenant, owner)).await
    }

    fn shows(&self, saved: &Map<String, Value>) -> Step<Plain> {
        Ok(self.answer(&shown(saved, true).ok_or_else(for_python)?))
    }
}

/// Some tasks, the place of the next ones, and the count of all.
type Page = (Vec<Map<String, Value>>, u64, u64);

async fn list(ask: &Ask<'_>) -> Step<Plain> {
    let (slug, tenant, owner) = &ask.scope;
    let size = count_in(ask.params.get("pageSize"), 50);
    let state = Some(ask.word("status")).filter(|state| !state.is_empty());
    let named = json!({
        "context_id": ask.word("contextId"),
        "state": state.unwrap_or_else(|| ask.word("state")),
        "page_size": size,
        "offset": count_in(ask.params.get("pageToken"), 0).max(0),
        "agent_slug": slug,
        "tenant": tenant,
        "with_total": true,
        "owner": owner,
    });
    let page: Tuple<Page> = ask.bot.call_named("tasks.list", (), named).await?;
    let (tasks, next, total) = page.items;
    let has_artifacts = ask
        .params
        .as_object()
        .is_some_and(|params| is_set(params, "includeArtifacts"));
    let tasks: Option<Vec<_>> = tasks
        .iter()
        .map(|task| shown(task, has_artifacts))
        .collect();
    Ok(ask.answer(&json!({
        "tasks": tasks.ok_or_else(for_python)?,
        "nextPageToken": if next == 0 { String::new() } else { next.to_string() },
        "pageSize": size.clamp(1, 100),
        "totalSize": total,
    })))
}

async fn cancel(ask: &Ask<'_>) -> Step<Plain> {
    let (id, saved) = ask.task().await?;
    let Some(saved) = saved else {
        return Ok(Plain(ask.no_task(&id)));
    };
    let state = text_of(saved.get("state"));
    if is_terminal(&state) {
        return Ok(ask.error(
            ERR_TASK_NOT_CANCELABLE,
            &format!("task {id} already {state}"),
        ));
    }
    let bot = &ask.bot;
    bot.call::<Value>("tasks.complete", (&id, CANCELED, ""))
        .await?;
    bot.call::<Value>("_turns.reset", [saved.get("context_id")])
        .await?;
    waiting::end_task(bot, &id, CANCELED, &"".into()).await?;
    let saved = ask.saved(&id).await?.unwrap_or(saved);
    ask.shows(&saved)
}

/// The other agent closed the connection.
async fn is_gone(any: &Live<'_>, error: &HermesError) -> Step<bool> {
    is_a(
        any,
        error,
        &["builtins:BrokenPipeError", "builtins:ConnectionResetError"],
    )
    .await
}

/// The start of a stream of events. The end of the connection is the end of the stream.
async fn begin(handler: &Live<'_>) -> Step<()> {
    handler.call::<Value>("send_response", [200]).await?;
    for header in [
        ("Content-Type", "text/event-stream"),
        ("Cache-Control", "no-cache"),
    ] {
        handler.call::<Value>("send_header", header).await?;
    }
    handler.call::<Value>("end_headers", ()).await?;
    handler.set("close_connection", true).await
}

async fn write(handler: &Live<'_>, text: &str) -> Step<()> {
    let bytes = crate::gateway::rules::values::Bytes(text.as_bytes().to_vec());
    handler.call::<Value>("wfile.write", [bytes]).await?;
    handler.call("wfile.flush", ()).await
}

async fn write_event(handler: &Live<'_>, payload: &Value, request: &Value) -> Step<()> {
    write(handler, &event(payload, request).ok_or_else(for_python)?).await
}

/// The last events of a stream. `end` has the number of the task, the conversation, the state and the answer.
async fn write_end(handler: &Live<'_>, end: [&str; 4], request: &Value) -> Step<()> {
    let [id, context, state, reply] = end;
    let is_done = !reply.is_empty() && state == COMPLETED;
    if is_done {
        write_event(handler, &artifact_update(id, context, reply), request).await?;
    }
    let text = if is_done { "" } else { reply };
    write_event(handler, &status_update(id, context, state, text), request).await?;
    write(handler, END).await
}

/// Takes a message and writes what happens with it. `pending` is the task while the agent works on it.
async fn stream(
    bot: &Live<'_>,
    handler: &Live<'_>,
    request: &Value,
    pending: &mut Option<Map<String, Value>>,
) -> Step<()> {
    let args = (bot.given("params"), bot.given("peer"));
    let named = json!({"agent": bot.given("agent")});
    let prepared: Tuple<(Value, Option<Map<String, Value>>)> =
        bot.call_named("_prepare_task", args, named).await?;
    let (done, waits) = prepared.items;
    if !done.is_null() {
        let status = &done["status"];
        let reply = match status.get("message").filter(|message| is_true(message)) {
            Some(message) => text_in(message).ok_or_else(for_python)?,
            None => String::new(),
        };
        let words =
            [&done["id"], &done["contextId"], &status["state"]].map(|word| text_of(Some(word)));
        return write_end(handler, [&words[0], &words[1], &words[2], &reply], request).await;
    }
    *pending = waits;
    let Some(work) = pending else {
        return Ok(());
    };
    let (id, context) = (
        text_of(work.get("task_id")),
        text_of(work.get("context_id")),
    );
    let start = json!({"task": task(&id, &context, SUBMITTED, "")});
    write_event(handler, &start, request).await?;
    write_event(handler, &status_update(&id, &context, WORKING, ""), request).await?;
    let keep = bot.part_of("_keepalive", [handler]).await?;
    let (state, reply) = answer(bot, work, Some(keep)).await?;
    *pending = None;
    write_end(handler, [&id, &context, &state, &reply], request).await
}

/// Writes the end of a task that another request began.
async fn watch(
    ask: &Ask<'_>,
    handler: &Live<'_>,
    id: &str,
    saved: &Map<String, Value>,
) -> Step<()> {
    let bot = &ask.bot;
    let (slug, tenant, owner) = &ask.scope;
    let Some(future) = bot.later("tasks.watch", (id, slug, tenant, owner)).await? else {
        return write(handler, END).await;
    };
    let end = bot.function::<f64>("time:time", ()).await? + reply_timeout(bot).await?;
    let keep = bot.part_of("_keepalive", [handler]).await?;
    let late = Tuple {
        items: (saved.get("state"), text_of(saved.get("reply"))),
    };
    let end: Tuple<(String, String)> = bot.call("_await_future", (future, end, keep, late)).await?;
    let (state, reply) = end.items;
    let context = text_of(saved.get("context_id"));
    write_end(handler, [id, &context, &state, &reply], &ask.id).await
}
