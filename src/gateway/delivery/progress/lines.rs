//! The line for a tool, such as "🔍 Searching the web for rust". The agent calls these functions from its own thread.

use serde_json::{Map, Value, json};

use super::{
    Result,
    bubble::counted,
    caught, is_current, is_interrupted, is_local,
    objects::{shown, translated},
    values::{dictionary, is_true},
};
use crate::gateway::{
    delivery::python_text::{after_letters, is_blank, len, lines, rstrip},
    python::number,
    rules::{
        Call, Rule,
        live::Live,
        values::{Dict, Tuple},
    },
};

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._skip_discord_voice_consult_text_progress",
        &["_ctx.voice_consult_silent"],
        |call| call
            .maybe::<Value>("_ctx.voice_consult_silent")
            .ok()?
            .unwrap_or(Value::Bool(false))
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._agent_interrupted",
        &[],
        |call| async { is_interrupted(&Live::argument(call, "self._ctx")).await }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._stream_consumer",
        &[],
        |call| async { consumer_of(&Live::argument(call, "self._ctx")).await }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._drain_progress_queue",
        &[],
        |call| async {
            let turn = Live::argument(call, "self._ctx");
            let work = async {
                let queue = turn.part("progress_queue").await?;
                while !queue.says("empty", ()).await? {
                    queue.call::<Value>("get_nowait", ()).await?;
                }
                Ok(())
            };
            caught(work.await).map(|_| ())
        }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin.progress_callback",
        &[],
        |call, event_type: Value, tool_name: Value, preview: Value, kwargs: Dict| async {
            let event = Event {
                kind: shown(&event_type),
                tool: tool_name,
                preview,
                more: kwargs.0,
            };
            Box::pin(event.show(call)).await
        }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._progress_subagent_notice",
        &[],
        |call, preview: Value, kwargs: Dict| async {
            let this = Live::argument(call, "self");
            if let Err(error) = caught(tell_failure(&this, &preview, &kwargs.0).await)? {
                tracing::debug!("subagent failure notice failed: {}", error.text());
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._progress_live_status",
        &[],
        |call, event_type: String, tool_name: Value| async {
            show_status(call, &event_type, &tool_name).await
        }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._progress_onboarding_hint",
        &[],
        |call, kwargs: Dict| async {
            let turn = Live::argument(call, "self._ctx");
            if let Err(error) = caught(tell_setting(&turn, &kwargs.0).await)? {
                tracing::debug!("tool-progress onboarding hint failed: {}", error.text());
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._preview_cap",
        &[],
        |call| async { longest_preview(&Live::name(call, "builtins:len")).await }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._progress_terminal_blocks",
        &[],
        |call, tool_name: Value, args: Value, emoji: Value| async {
            let turn = Live::argument(call, "self._ctx");
            let adapter = Live::optional(call, "adapter");
            let blocks = blocks(&turn, adapter.as_ref(), &tool_name, &args, &emoji).await?;
            Ok(Tuple {
                items: blocks.map_or((None, None), |(full, short)| (Some(full), Some(short))),
            })
        }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._progress_build_message",
        &[],
        |call, tool_name: Value, preview: Value, args: Value| async {
            line(call, &tool_name, &preview, &args).await
        }
    ),
    flow!(
        "gateway.run_turn_progress:GatewayTurnProgressMixin._progress_emit",
        &[],
        |call, msg: Value| async { add(&Live::argument(call, "self"), msg).await }
    ),
];

async fn consumer_of<'a>(turn: &Live<'a>) -> Result<Option<Live<'a>>> {
    match turn.child("stream_consumer_holder").await? {
        Some(holder) if holder.is_true().await? => holder.item(0).await,
        _ => Ok(None),
    }
}

/// `holder[0]` of a list with one thing, which the turn shares with other functions.
async fn held(turn: &Live<'_>, holder: &str) -> Result<Value> {
    turn.part(holder).await?.value(0).await
}

async fn hold(turn: &Live<'_>, holder: &str, value: impl serde::Serialize) -> Result<()> {
    turn.call(&format!("{holder}.__setitem__"), (0, json!(value)))
        .await
}

/// What the agent says about a tool.
struct Event {
    /// Such as `tool.started`.
    kind: String,
    tool: Value,
    preview: Value,
    more: Map<String, Value>,
}

impl Event {
    async fn show(self, call: &Call) -> Result<()> {
        let this = Live::argument(call, "self");
        let turn = Live::argument(call, "self._ctx");
        if is_local(&this).await? {
            let publish = this.other("gateway.local_viewer_events:publish_progress");
            let about = json!([this, self.kind, self.tool, self.preview, self.more]);
            if let Err(error) = caught(publish.call::<Value>("", about).await)? {
                // With the error itself, because the notice about a helper that failed can be lost with it.
                let log = this.other("gateway.run_turn_progress:logger");
                let line = format!("Local viewer progress publish failed for {}", self.kind);
                let error = json!({"exc_info": error});
                log.call_named::<Value>("debug", ["%s", &line], error)
                    .await?;
            }
        }
        // The person hears about a helper that failed also when the chat shows no tools.
        if self.kind == "subagent.complete" {
            let about = (&self.preview, &self.more);
            return this.call("_progress_subagent_notice", about).await;
        }
        show_status(call, &self.kind, &self.tool).await?;
        let is_thought = self.tool == "_thinking";
        if self.kind == "tool.started"
            && is_true(&self.tool)
            && !is_thought
            && let Some(log) = turn.child("log_queue").await?
        {
            log.call::<Value>("put", [self.log_line(&this).await?])
                .await?;
        }
        let Some(queue) = turn.child("progress_queue").await? else {
            return Ok(());
        };
        if !is_current(&turn).await? || turn.is_on("voice_consult_silent").await? {
            return Ok(());
        }
        if self.kind == "tool.completed" && !is_true(&held(&turn, "long_tool_hint_fired").await?) {
            return this.call("_progress_onboarding_hint", [&self.more]).await;
        }
        if self.kind == "_thinking" || is_thought {
            let text = if is_thought {
                &self.preview
            } else {
                &self.tool
            };
            if turn.is_on("_thinking_enabled").await? && is_true(text) {
                let key = "gateway.progress.thinking_prefix";
                let line = translated(&turn, key, json!({"text": text})).await?;
                queue.call::<Value>("put", [line]).await?;
            }
            return Ok(());
        }
        // The cards of Slack get the tools with their numbers from other functions. The question of the tool
        // `clarify` is a message of its own.
        if self.kind != "tool.started"
            || self.tool == "clarify"
            || turn.is_on("_native_slack_task_cards").await?
            || !turn.is_on("tool_progress_enabled").await?
            || is_interrupted(&turn).await?
        {
            return Ok(());
        }
        let mode: Value = turn.field("progress_mode").await?;
        if mode == "new" && self.tool == held(&turn, "last_tool").await? {
            return Ok(());
        }
        hold(&turn, "last_tool", &self.tool).await?;
        let args: Value = call.get("args").unwrap_or_default();
        match line(call, &self.tool, &self.preview, &args).await? {
            Some(line) => add(&this, line.into()).await,
            None => Ok(()),
        }
    }

    async fn log_line(&self, this: &Live<'_>) -> Result<String> {
        let now = this.other("gateway.run_turn_progress:datetime");
        let now = now.part_of("now", ()).await?;
        let time: String = now.call("strftime", ["%Y-%m-%d %H:%M:%S"]).await?;
        let tool = shown(&self.tool);
        let line = if is_true(&self.preview) {
            format!("{time}  {tool}: \"{}\"", shown(&self.preview))
        } else {
            format!("{time}  {tool}:")
        };
        Ok(rstrip(&line).to_owned())
    }
}

/// Tells the chat that a helper agent failed.
async fn tell_failure(this: &Live<'_>, preview: &Value, about: &Map<String, Value>) -> Result<()> {
    let get = |name: &str| about.get(name).cloned().unwrap_or_default();
    let status = get("status");
    let turn = this.given("self._ctx");
    let failures = this.other("agent.subagents.spawn:SUBAGENT_FAILURE_STATUSES");
    if !failures.says("__contains__", [&status]).await? || !is_current(&turn).await? {
        return Ok(());
    }
    let error = Some(get("summary")).filter(is_true);
    let named = json!({
        "error": error.unwrap_or_else(|| preview.clone()),
        "duration_seconds": get("duration_seconds"),
        "failure_reason": get("failure_reason"),
    });
    let write = this.other("agent.subagents.spawn:format_subagent_failure_line");
    let line: Value = write.call_named("", (get("goal"), status), named).await?;
    if !super::events::may_warn(&turn, true).await? {
        return Ok(());
    }
    let source = turn.child("source").await?;
    let send = this
        .later("_runner._deliver_platform_notice", (source, line))
        .await?;
    this.later(
        "_schedule",
        (send, "subagent failure notice scheduling error"),
    )
    .await
    .map(drop)
}

/// Shows the tool in the status line of the app.
async fn show_status(call: &Call, kind: &str, tool: &Value) -> Result<()> {
    let turn = Live::argument(call, "self._ctx");
    let Some(adapter) = turn.child("_live_status_adapter").await? else {
        return Ok(());
    };
    let mode: Value = turn.field("_live_status_mode").await?;
    if mode == "off" || tool == "_thinking" {
        return Ok(());
    }
    let work = async {
        let text = if kind == "tool.started" && is_true(tool) && is_current(&turn).await? {
            let args = (mode == "full")
                .then(|| Live::optional(call, "args"))
                .flatten();
            let phrase = "agent.display:build_status_phrase";
            turn.function::<Value>(phrase, (tool, args)).await?
        } else if kind == "tool.completed" {
            Value::Null
        } else {
            return Ok(());
        };
        let chat: Value = turn.field("source.chat_id").await?;
        adapter
            .call::<Value>("set_status_text", (chat, text))
            .await
            .map(drop)
    };
    if let Err(error) = caught(work.await)? {
        tracing::debug!("live status update failed: {}", error.text());
    }
    Ok(())
}

/// Tells the person one time that the command `/verbose` shows less tools.
async fn tell_setting(turn: &Live<'_>, about: &Map<String, Value>) -> Result<()> {
    let time = about.get("duration").and_then(number).unwrap_or_default();
    let is_long = time >= turn.field::<f64>("_LONG_TOOL_THRESHOLD_S").await?;
    if !is_long || turn.field::<Value>("progress_mode").await? != "all" {
        return Ok(());
    }
    let settings = turn.made_by("gateway.run:_load_gateway_config", ()).await?;
    let get = "gateway.run_turn_progress:cfg_get";
    let setting = (&settings, "display", "tool_progress_command");
    let is_on: Value = turn.function(get, setting).await?;
    let is_on: bool = turn
        .other("gateway.run_turn_progress:is_truthy_value")
        .call_named("", [is_on], json!({"default": false}))
        .await?;
    let flag: Value = turn
        .other("agent.onboarding:TOOL_PROGRESS_FLAG")
        .field("")
        .await?;
    if !is_on
        || turn
            .function("agent.onboarding:is_seen", (&settings, &flag))
            .await?
    {
        return Ok(());
    }
    hold(turn, "long_tool_hint_fired", true).await?;
    let hint = "agent.onboarding:tool_progress_hint_gateway";
    let hint: Value = turn.function(hint, ()).await?;
    turn.call::<Value>("progress_queue.put", [hint]).await?;
    let home = turn.other("gateway.run:_hermes_home");
    let file = home.make("__truediv__", ["config.yaml"]).await?;
    turn.function::<Value>("agent.onboarding:mark_seen", (file, flag))
        .await
        .map(drop)
}

async fn longest_preview(any: &Live<'_>) -> Result<i64> {
    let most: i64 = any
        .function("agent.display:get_tool_preview_max_len", ())
        .await?;
    Ok(if most > 0 { most } else { 40 })
}

/// A command as a block of code, complete and as one short line. `None` is another tool, or an app without such blocks.
async fn blocks(
    turn: &Live<'_>,
    adapter: Option<&Live<'_>>,
    tool: &Value,
    args: &Value,
    emoji: &Value,
) -> Result<Option<(String, String)>> {
    let command = dictionary(args).and_then(|args| args.get("command")?.as_str());
    let command = command.filter(|command| tool == "terminal" && !is_blank(command));
    let (Some(adapter), Some(command)) = (adapter, command) else {
        return Ok(None);
    };
    if !adapter.is_on("supports_code_blocks").await? {
        return Ok(None);
    }
    let command = rstrip(command);
    // The next command stands directly below the last one, without the name of the tool.
    let head = if is_true(&held(turn, "last_was_terminal_block").await?) {
        String::new()
    } else {
        let values = json!({"emoji": emoji, "tool": tool});
        translated(turn, "gateway.progress.tool_head", values).await? + "\n"
    };
    let most = usize::try_from(longest_preview(turn).await?).unwrap_or(usize::MAX);
    let all = lines(command);
    let first = all.first().copied().unwrap_or(command);
    let short = if len(first) > most {
        // Python counts from the end when the number is less than zero.
        let end = most
            .checked_sub(3)
            .unwrap_or_else(|| (len(first) + most).saturating_sub(3));
        format!("{}...", &first[..after_letters(first, end)])
    } else if all.len() > 1 {
        format!("{first} ...")
    } else {
        first.to_owned()
    };
    let block = |text: &str| format!("{head}```\n{text}\n```");
    Ok(Some((block(command), block(&short))))
}

/// The line for a tool. In the mode `verbose` it goes into the queue at once, and the answer is `None`.
async fn line(call: &Call, tool: &Value, preview: &Value, args: &Value) -> Result<Option<String>> {
    let turn = Live::argument(call, "self._ctx");
    let emoji = turn.other("agent.display:get_tool_emoji");
    let emoji: Value = emoji
        .call_named("", [tool], json!({"default": "⚙️"}))
        .await?;
    let this = Live::argument(call, "self");
    let source = turn.child("source").await?;
    let adapter = this.make("_runner._delivery_adapter_for", [source]).await;
    let adapter = caught(adapter)?.ok().flatten();
    let blocks = blocks(&turn, adapter.as_ref(), tool, args, &emoji).await?;
    hold(&turn, "last_was_terminal_block", blocks.is_some()).await?;
    let simple = async |key: &str, more: Value| {
        let mut values = json!({"emoji": emoji, "tool": tool});
        if !more.is_null() {
            values["preview"] = more;
        }
        translated(&turn, &format!("gateway.progress.{key}"), values).await
    };
    if turn.field::<Value>("progress_mode").await? == "verbose" {
        let line = if let Some((full, _)) = blocks {
            full
        } else if let Some(content) = dictionary(args).filter(|args| !args.is_empty()) {
            let most: Value = turn
                .function("agent.display:get_tool_preview_max_len", ())
                .await?;
            let has_blocks = match &adapter {
                Some(adapter) => adapter.is_on("supports_code_blocks").await?,
                None => false,
            };
            let write = "agent.display:verbose_tool_args_text";
            let text: Value = turn.function(write, (args, most, has_blocks)).await?;
            let keys: Vec<_> = content.keys().collect();
            let values = json!({"emoji": emoji, "tool": tool, "keys": keys, "args": text});
            translated(&turn, "gateway.progress.tool_verbose", values).await?
        } else if is_true(preview) {
            simple("tool_preview", preview.clone()).await?
        } else {
            simple("tool_pending", Value::Null).await?
        };
        turn.call::<Value>("progress_queue.put", [line]).await?;
        return Ok(None);
    }
    if let Some((_, short)) = blocks {
        return Ok(Some(short));
    }
    if !is_true(preview) {
        return simple("tool_pending", Value::Null).await.map(Some);
    }
    let prepare = turn.other("agent.display:prepare_tool_preview");
    let named = json!({"fallback": preview, "max_len": longest_preview(&turn).await?});
    let prepared = prepare.part_of_named("", (tool, args), named).await?;
    let preview: Value = match &adapter {
        Some(adapter) => adapter.call("format_tool_preview", [prepared]).await?,
        None => prepared.field("text").await?,
    };
    // A tool of Hermes itself has words of its own, such as "Reading the file ...".
    let verb: Value = turn.function("agent.display:get_tool_verb", [tool]).await?;
    if !is_true(&verb) {
        return simple("tool_preview", preview).await.map(Some);
    }
    let start = format!("{} {}", shown(&emoji), shown(&verb));
    if turn
        .other("agent.display:verb_drops_preview")
        .says("", [tool])
        .await?
    {
        return Ok(Some(start));
    }
    let between: String = turn
        .function("agent.display:tool_verb_connector", [tool])
        .await?;
    Ok(Some(format!("{start}{between}{}", shown(&preview))))
}

/// Gives the line to the live text, when that one can show tools, or else to the queue. The same line again only
/// changes a number.
async fn add(this: &Live<'_>, line: Value) -> Result<()> {
    let turn = this.given("self._ctx");
    let stream = this.make("_stream_consumer", ()).await?;
    let shows_tools = match &stream {
        Some(stream) => stream.is_on("accepts_tool_progress").await?,
        None => false,
    };
    let stream = stream.filter(|_| shows_tools);
    if line != held(&turn, "last_progress_msg").await? {
        hold(&turn, "last_progress_msg", &line).await?;
        hold(&turn, "repeat_count", 0).await?;
        return match stream {
            Some(stream) => stream.call::<Value>("on_tool_progress", [line]).await,
            None => turn.call("progress_queue.put", [line]).await,
        }
        .map(drop);
    }
    let times = held(&turn, "repeat_count").await?;
    let times = times.as_i64().unwrap_or_default() + 1;
    hold(&turn, "repeat_count", times).await?;
    if let Some(stream) = stream {
        let text = counted(&shown(&line), times + 1);
        return stream.call("on_tool_progress", [text]).await;
    }
    let items = ("__dedup__", line, times);
    turn.call("progress_queue.put", [Tuple { items }]).await
}
