//! Watches a program in the background and tells the chat how it goes. It is the last part of
//! `gateway/run_notifications.py` of Hermes.
//!
//! The setting `display.background_process_notifications` says what the chat sees: `concise` is one line at the end,
//! `all` is each new output too, `result` is the output at the end, `error` is the same only after a failure, and
//! `off` is nothing. When the agent asked for the end of a program, the agent gets it and not the chat.

use serde_json::{Value, json};

use super::{
    Result, caught,
    notices::{MOST_REFUSALS, pause},
    objects::{method_in_thread, said, shown, translated},
    python_text::{is_blank, len, strip},
    values::is_true,
};
use crate::gateway::rules::{
    HermesError, Rule,
    live::Live,
    values::{Dict, Object, Set},
};

const REDACT: &str = "gateway.run:_redact_gateway_user_facing_secrets";
const SEND: &str =
    "gateway.run_notifications:GatewayNotificationsMixin._watch_process.<locals>.<lambda>";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._redacted_output_tail",
        &[],
        |call, limit: usize| async {
            let session = Live::argument(call, "session");
            let output: Option<String> = session.field("output_buffer").await?;
            let output = output.unwrap_or_default();
            clean(&session, last_letters(&output, limit)).await
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._launching_turn_active",
        &[],
        |call, platform_name: Value, watcher: Dict| async {
            let key = said(&watcher.0, "session_key");
            let key = strip(&key);
            if key.is_empty() {
                return Ok(false);
            }
            let (this, watcher) = (
                Live::argument(call, "self"),
                Live::argument(call, "watcher"),
            );
            let Some(adapter) = adapter_of(&this, &platform_name, &watcher).await? else {
                return Ok(false);
            };
            match adapter.child("_active_sessions").await? {
                Some(chats) => chats.says("__contains__", [key]).await,
                None => Ok(false),
            }
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._send_watcher_message",
        &[],
        |call, platform_name: Value, chat_id: Value, thread_id: Value, message_text: Value| async {
            let (this, watcher) = (
                Live::argument(call, "self"),
                Live::argument(call, "watcher"),
            );
            let adapter = adapter_of(&this, &platform_name, &watcher).await?;
            let Some(adapter) = adapter.filter(|_| is_true(&chat_id)) else {
                return Ok(());
            };
            let work = async {
                let metadata = is_true(&thread_id).then(|| json!({"thread_id": thread_id}));
                let mark = this.other("gateway.run:_non_conversational_metadata");
                let platform = json!({"platform": platform_name});
                let metadata: Value = mark.call_named("", [metadata], platform).await?;
                let metadata = json!({"metadata": metadata});
                adapter
                    .make_named("send", (chat_id, message_text), metadata)
                    .await
            };
            if let Err(error) = caught(work.await)? {
                let error = error.text();
                tracing::error!("Watcher delivery error: {error}");
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._build_process_completion_event",
        &[],
        |call, watcher: Dict, session_id: Value| async {
            end_event(&Live::argument(call, "session"), &watcher, session_id).await
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._format_process_final_message",
        &[],
        |call, session_id: Value, notify_mode: Value| async {
            let this = Live::argument(call, "self");
            let session = Live::argument(call, "session");
            let output: String = this.call("_redacted_output_tail", (&session, 1000)).await?;
            let start: Option<Value> = session.known_field("started_at").await?;
            let time = match start.as_ref().and_then(Value::as_f64) {
                Some(start) => {
                    let now: f64 = this
                        .function("gateway.run_notifications:time.time", ())
                        .await?;
                    Some((now - start).max(0.0))
                }
                None => None,
            };
            let time = json!({"duration_seconds": time});
            let command = command_of(&session).await?;
            let command: String = this.function(REDACT, [command]).await?;
            let code: Value = session.field("exit_code").await?;
            let write = this.other("gateway.run:_format_concise_process_notification");
            if notify_mode == "concise" {
                let line = (session_id, command, code, output);
                return write.call_named::<String>("", line, time).await;
            }
            let header = write
                .call_named("", (session_id, command, code, ""), time)
                .await?;
            with_output(&this, "gateway.background.final_output", header, &output).await
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._format_process_running_message",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let session = Live::argument(call, "session");
            let output: String = this.call("_redacted_output_tail", (&session, 500)).await?;
            let command: String = this.function(REDACT, [command_of(&session).await?]).await?;
            let shorten = "gateway.run:_shorten_command_for_display";
            let command: String = this.function(shorten, [command]).await?;
            let header = translated(&this, "gateway.background.still_running", json!({})).await?;
            let header = if command.is_empty() {
                header
            } else {
                format!("{header} — `{command}`")
            };
            with_output(&this, "gateway.background.recent_output", header, &output).await
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin.arm_process_watcher",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            if !this.is_on("_running").await? {
                return Ok(false);
            }
            let Some(events) = this.child("_gateway_loop").await? else {
                return Ok(false);
            };
            if !events.says("is_running", ()).await? {
                return Ok(false);
            }
            // In an empty context. The one of this call can belong to a helper agent, and then the turn that the end
            // of the program starts would run as that helper.
            let context = this.other("gateway.run_notifications:contextvars.Context");
            let context = context.part_of("", ()).await?;
            let watcher = Object::argument("watcher");
            let work = this.later("_run_process_watcher", [watcher]).await?;
            let named = json!({
                "logger": Object::name("gateway.run_notifications:logger"),
                "log_message": "Live process watcher arming failed",
            });
            let start = Object::name("agent.async_utils:safe_schedule_threadsafe");
            let task = context
                .make_named("run", (start, work, events), named)
                .await?;
            Ok(task.is_some())
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._run_process_watcher",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let watcher = Live::argument(call, "watcher");
            // A restart waits for these, because the end of a program starts a new turn.
            let none = Set::<Value> {
                items: Vec::new(),
                is_frozen: false,
            };
            let live = ("_live_process_watchers", none);
            let live = this.part_of("__dict__.setdefault", live).await?;
            let id: Value = watcher.call("__getitem__", ["session_id"]).await?;
            live.call::<Value>("add", [&id]).await?;
            let work = async {
                let enter = "gateway.run_notifications:completion_event_scope_or_refuse";
                let enter = this.other(enter);
                let scope = enter.make("", (&this, &watcher, "process watcher")).await?;
                let Some(scope) = scope else {
                    return Ok(());
                };
                let watch = this.call::<Value>("_watch_process", [&watcher]);
                scope.hold("", watch).await.map(drop)
            };
            let result = work.await;
            live.call::<Value>("discard", [id]).await?;
            result
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._watch_process",
        &[],
        |call, watcher: Dict| async {
            let about = watcher.0;
            let must = |name: &str| {
                let value = about.get(name).cloned();
                value.ok_or_else(|| HermesError::new("builtins:KeyError", name))
            };
            let known = |name: &str| about.get(name).cloned().unwrap_or_else(|| "".into());
            let this = Live::argument(call, "self");
            let watch = Watch {
                id: must("session_id")?,
                interval: must("check_interval")?,
                app: known("platform"),
                chat: known("chat_id"),
                topic: known("thread_id"),
                is_for_agent: about.get("notify_on_complete").is_some_and(is_true),
                mode: this.call("_load_background_notifications_mode", ()).await?,
                watcher: Live::argument(call, "watcher"),
                this,
            };
            Box::pin(watch.run()).await
        }
    ),
    inner!(SEND, &[], |call| async {
        let message = [
            Object::argument("app"),
            Object::argument("chat"),
            Object::argument("topic"),
            Object::argument("text"),
            Object::argument("watcher"),
        ];
        Live::argument(call, "self")
            .later("_send_watcher_message", message)
            .await
    }),
];

fn last_letters(text: &str, most: usize) -> &str {
    let skip = len(text).saturating_sub(most);
    let start = text.char_indices().nth(skip);
    start.map_or("", |(start, _)| &text[start..])
}

async fn command_of(session: &Live<'_>) -> Result<Value> {
    let command: Option<Value> = session.known_field("command").await?;
    Ok(command.filter(is_true).unwrap_or_else(|| "".into()))
}

/// The output without colors and without secrets.
async fn clean(session: &Live<'_>, output: &str) -> Result<String> {
    if output.is_empty() {
        return Ok(String::new());
    }
    let output: String = session.function("utils.text:strip_ansi", [output]).await?;
    if output.is_empty() {
        return Ok(output);
    }
    let command = command_of(session).await?;
    let task: Option<Value> = session.known_field("task_id").await?;
    let named = json!({
        "command": command,
        "returncode": session.field::<Value>("exit_code").await?,
        "task_id": task.filter(is_true).unwrap_or_else(|| "".into()),
    });
    let change = session.other("terminal_backends.process_registry:transform_process_output");
    let output: Value = change.call_named("", [output], named).await?;
    let redact = "agent.redact:redact_terminal_output";
    let output: Value = session.function(redact, (output, command)).await?;
    // The setting can switch the first one off, but never this one.
    session.function(REDACT, [output]).await
}

async fn with_output(this: &Live<'_>, key: &str, header: String, output: &str) -> Result<String> {
    if is_blank(output) {
        return Ok(header);
    }
    let values = json!({"header": header, "output": strip(output)});
    translated(this, key, values).await
}

async fn adapter_of<'a>(
    this: &Live<'a>,
    app: &Value,
    watcher: &Live<'a>,
) -> Result<Option<Live<'a>>> {
    let source = method_in_thread(this, "_build_process_event_source", json!([watcher])).await?;
    this.make("_resolve_injection_adapter", (app, source)).await
}

/// What the agent gets when a program ends.
async fn end_event(session: &Live<'_>, watcher: &Dict, id: Value) -> Result<Value> {
    let output: Option<String> = session.field("output_buffer").await?;
    let output = clean(session, &output.unwrap_or_default()).await?;
    // Who started the program can ask for more, for example when the output is the answer of another bot.
    let most: Option<Value> = session.known_field("completion_output_chars").await?;
    let most = match most.as_ref().and_then(Value::as_u64) {
        Some(most) if most > 0 => usize::try_from(most).unwrap_or(usize::MAX),
        _ => {
            let most = "terminal_backends.process_registry:COMPLETION_OUTPUT_CHARS";
            session.other(most).field("").await?
        }
    };
    let output = cut(&output, most);
    let output: String = session.function(REDACT, [output]).await?;
    let command = command_of(session).await?;
    let command: String = session.function(REDACT, [command]).await?;
    let known = async |name: &str| {
        let value: Option<Value> = session.known_field(name).await?;
        Result::<Value>::Ok(value.filter(is_true).unwrap_or_else(|| "".into()))
    };
    let mut event = json!({
        "type": "completion",
        "session_id": id,
        "owner_task_id": known("owner_task_id").await?,
        "task_id": known("task_id").await?,
        "started_at": session.child("started_at").await?,
        "command": command,
        "exit_code": session.field::<Value>("exit_code").await?,
        "output": output,
    });
    for name in [
        "session_key",
        "platform",
        "chat_type",
        "chat_id",
        "thread_id",
        "user_id",
        "user_name",
    ] {
        event[name] = watcher.0.get(name).cloned().unwrap_or_else(|| "".into());
    }
    let message = said(&watcher.0, "message_id");
    let message = strip(&message);
    event["message_id"] = if message.is_empty() {
        Value::Null
    } else {
        message.into()
    };
    for (name, other) in [("completion_reason", "exited"), ("termination_source", "")] {
        let value: Option<Value> = session.known_field(name).await?;
        event[name] = value.unwrap_or_else(|| other.into());
    }
    // After a `/new`, the result does not go to the new session.
    event["parent_session_id"] = match watcher.0.get("parent_session_id").filter(|id| is_true(id)) {
        Some(parent) => parent.clone(),
        None => known("parent_session_id").await?,
    };
    Ok(event)
}

/// The end of a long output. It starts with a whole line, when there is one.
fn cut(output: &str, most: usize) -> String {
    if len(output) <= most {
        return output.to_owned();
    }
    let mut end = last_letters(output, most);
    if let Some((_, lines)) = end.split_once('\n')
        && !is_blank(lines)
    {
        end = lines;
    }
    format!(
        "[… output truncated — showing last {} chars]\n{end}",
        len(end)
    )
}

struct Watch<'a> {
    this: Live<'a>,
    watcher: Live<'a>,
    id: Value,
    /// The seconds between two looks.
    interval: Value,
    app: Value,
    chat: Value,
    topic: Value,
    /// The agent asked for the end of the program.
    is_for_agent: bool,
    mode: Value,
}

/// What to do after the end of the program.
enum Next {
    /// The agent has the result.
    Done,
    /// The agent could not take it now, so try again after this many seconds.
    Again(f64),
    /// The chat gets the message in place of the agent.
    Tell,
}

const PROCESSES: &str = "terminal_backends.process_registry:process_registry";

impl Watch<'_> {
    async fn run(&self) -> Result<()> {
        let id = shown(&self.id);
        let (mode, interval) = (shown(&self.mode), shown(&self.interval));
        let is_for_agent = if self.is_for_agent { "True" } else { "False" };
        tracing::debug!(
            "Process watcher started: {id} (every {interval}s, notify={mode}, agent_notify={is_for_agent})"
        );
        let is_silent = self.mode == "off" && !self.is_for_agent;
        let processes = self.this.other(PROCESSES);
        let mut length = 0;
        let mut tries = 0;
        let mut pause = self.interval.clone();
        loop {
            let asyncio = self.this.other("gateway.run_notifications:asyncio");
            asyncio.call::<Value>("sleep", [&pause]).await?;
            let Some(session) = processes.make("get", [&self.id]).await? else {
                break;
            };
            let is_over = session.is_on("exited").await?;
            // The program can go to another owner while it runs, so look each time.
            if !self.is_shown(&session).await? || is_silent {
                if is_over {
                    break;
                }
                continue;
            }
            let now: usize = session.call("output_buffer.__len__", ()).await?;
            let has_more = now > length;
            length = now;
            if !is_over {
                if has_more && self.mode == "all" && !self.is_for_agent {
                    let text = "_format_process_running_message";
                    let text: Value = self.this.call(text, [&session]).await?;
                    self.send(&text).await?;
                }
                continue;
            }
            let is_held = self
                .this
                .other("gateway.session_finite:held_for_finite_turn");
            if is_held.says("", [&self.id]).await? {
                // The turn that started the program takes its end.
                continue;
            }
            let next = if self.is_for_agent && !self.is_known().await? {
                Box::pin(self.give_to_agent(&session, &mut tries)).await?
            } else {
                Next::Tell
            };
            match next {
                Next::Done => {}
                Next::Again(seconds) => {
                    pause = seconds.into();
                    continue;
                }
                Next::Tell => Box::pin(self.tell(&session)).await?,
            }
            break;
        }
        let kind = if is_silent { " (silent)" } else { "" };
        tracing::debug!("Process watcher ended{kind}: {id}");
        Ok(())
    }

    async fn is_shown(&self, session: &Live<'_>) -> Result<bool> {
        let mut about = json!({});
        for name in ["owner_task_id", "task_id"] {
            let value: Option<Value> = session.known_field(name).await?;
            about[name] = value.unwrap_or_else(|| "".into());
        }
        let is_shown = "agent.completion_notices.rendering:should_surface_notification";
        self.this.other(is_shown).says("", [about]).await
    }

    /// Whether the agent has the end of the program already.
    async fn is_known(&self) -> Result<bool> {
        let processes = self.this.other(PROCESSES);
        processes.says("is_completion_consumed", [&self.id]).await
    }

    async fn send(&self, text: &Value) -> Result<()> {
        let message = (&self.app, &self.chat, &self.topic, text, &self.watcher);
        let sent = self.this.call::<Value>("_send_watcher_message", message);
        sent.await.map(drop)
    }

    /// Whether the chat wants to see the end of this program.
    async fn is_wanted(&self, session: &Live<'_>) -> Result<bool> {
        Ok(match self.mode.as_str() {
            Some("concise" | "all" | "result") => true,
            Some("error") => has_failed(session).await?,
            _ => false,
        })
    }

    async fn give_to_agent(&self, session: &Live<'_>, tries: &mut i64) -> Result<Next> {
        let this = &self.this;
        let event = (&self.watcher, session, &self.id);
        let event = this
            .part_of("_build_process_completion_event", event)
            .await?;
        let write = "agent.completion_notices.rendering:format_process_notification";
        let text: Value = this.function(write, [&event]).await?;
        if !is_true(&text) {
            return Ok(Next::Done);
        }
        // Ask before, because the result itself starts a turn.
        let turn = (&self.app, &self.watcher);
        let is_busy = this.says("_launching_turn_active", turn).await?;
        let add = "_enqueue_process_completion_notification";
        let given: Value = this.call(add, (text, &event)).await?;
        if given != false {
            // The agent reads the result only after its turn, and the chat would see nothing until then.
            if is_busy && self.is_wanted(session).await? {
                let text = (&self.id, session, "concise");
                let text: Value = this.call("_format_process_final_message", text).await?;
                self.send(&text).await?;
            }
            return Ok(Next::Done);
        }
        *tries += 1;
        if *tries < MOST_REFUSALS {
            let first = self.interval.as_f64().unwrap_or_default().max(1.0) * 2.0;
            return Ok(Next::Again(pause(this, *tries, first).await?));
        }
        if this.child("session_authority").await?.is_some()
            && this
                .make("_completion_delivery_identity", [&event])
                .await?
                .is_some()
            && self.has_turn(&event).await?
        {
            return Ok(Next::Done);
        }
        let (id, mode) = (shown(&self.id), shown(&self.mode));
        tracing::warn!(
            "Process watcher: completion for {id} was refused {tries} times; falling back to the notify_mode={mode} \
             notice"
        );
        Ok(Next::Tell)
    }

    /// Whether the last refusal was wrong, and the turn is there.
    async fn has_turn(&self, event: &Live<'_>) -> Result<bool> {
        let look = async {
            let scope = self
                .this
                .part_of("_completion_event_scope", [event])
                .await?;
            let admission = "gateway.session_automation:completion_admission";
            let admission = self.this.made_by(admission, (&self.this, event));
            Ok(scope.hold("", admission).await?.is_some())
        };
        Ok(caught(look.await)?.unwrap_or_else(|_| {
            let id = shown(&self.id);
            tracing::debug!("Process watcher: admission recheck failed for {id}");
            false
        }))
    }

    /// Tells the chat that the program ended.
    async fn tell(&self, session: &Live<'_>) -> Result<()> {
        if self.is_known().await? {
            let id = shown(&self.id);
            tracing::debug!(
                "Process watcher: completion for {id} already consumed via wait/log — skipping raw notification (#65379)"
            );
            return Ok(());
        }
        if !self.is_wanted(session).await? {
            return Ok(());
        }
        let text = (&self.id, session, &self.mode);
        let text: Value = self
            .this
            .call("_format_process_final_message", text)
            .await?;
        let known = json!({
            "self": self.this,
            "app": self.app,
            "chat": self.chat,
            "topic": self.topic,
            "text": text,
            "watcher": self.watcher,
        });
        let work = self.this.callback(SEND, known, &[]).await?;
        // Only a failure is a warning, and a setting can hide warnings.
        let named = json!({"platform": self.app, "diagnostic": has_failed(session).await?});
        let present = self
            .this
            .other("gateway.warning_notifications:present_notification");
        present
            .call_named::<Value>("", [work], named)
            .await
            .map(drop)
    }
}

async fn has_failed(session: &Live<'_>) -> Result<bool> {
    let code: Value = session.field("exit_code").await?;
    Ok(!code.is_null() && code.as_f64() != Some(0.0))
}

#[cfg(test)]
mod tests {
    use super::cut;

    #[test]
    fn cuts_at_the_start_of_a_line() {
        assert_eq!(cut("one\ntwo", 7), "one\ntwo");
        assert_eq!(
            cut("one\ntwo", 5),
            "[… output truncated — showing last 3 chars]\ntwo"
        );
        // The only line break is at the end, so the text stays.
        assert_eq!(
            cut("first\n", 3),
            "[… output truncated — showing last 3 chars]\nst\n"
        );
    }
}
