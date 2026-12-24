//! Notices about programs that work in the background, and small records about the gateway for other programs.

use serde_json::{Value, json};

use super::super::tools::{all_of, or_nothing, quiet, some, tell};
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    busy::values,
    commands::loose::split_lines,
    delivery::objects::translated,
    python::{first_letters, number, str_of, strip, words},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{is_true, is_word},
    },
};

const FORMAT: &str = "agent.completion_notices.rendering:format_process_notification";
const KINDS: &str = "agent.completion_notices.rendering:WAKE_NOTICE_KINDS";
const TAKE: &str = "agent.completion_notices.awaiting:take_ready";
const PLACE: &[&str] = &[
    ".source.platform",
    ".source.platform.value",
    ".source.chat_id",
    ".source.chat_name",
    ".source.thread_id",
];

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    plain!(
        "gateway.run:_shorten_command_for_display",
        &[],
        |_call, command: Value, limit: usize| short(&or_nothing(&command), limit)
    ),
    flow!(
        "gateway.run:_format_concise_process_notification",
        |call, command: Value, exit_code: Value, output: Value, duration_seconds: Value| async {
            let near = Live::argument(call, "session_id");
            let program = Program {
                command: short(&or_nothing(&command), 80),
                output: or_nothing(&output),
                seconds: Some(&duration_seconds)
                    .filter(|seconds| !seconds.is_string())
                    .and_then(number)
                    .filter(|seconds| *seconds >= 0.0),
                code: exit_code,
            };
            program.line(&near).await
        }
    ),
    flow!(
        "gateway.run:_format_gateway_process_notification",
        |call, evt: Dictionary| async {
            let near = Live::name(call, FORMAT);
            let value = |name: &str, other: &str| match evt.named(name) {
                Some(value) => str_of(value),
                None => other.to_owned(),
            };
            let kind = evt.named("type").cloned();
            let kind = kind.unwrap_or_else(|| "completion".into());
            let is = |words: &[&str]| words.iter().any(|word| is_word(&kind, word));
            if is(&[
                "watch_disabled",
                "watch_overflow_tripped",
                "watch_overflow_released",
            ]) {
                return Ok(Some(format!("[IMPORTANT: {}]", value("message", ""))));
            }
            if is(&["watch_match"]) {
                let dropped = evt.some("suppressed").map_or_default(|count| {
                    let count = str_of(count);
                    format!("\n({count} earlier matches were suppressed by rate limit)")
                });
                return Ok(Some(format!(
                    "[IMPORTANT: Background process {} matched watch pattern \"{}\".\nCommand: {}\nMatched \
                     output:\n{}{dropped}]",
                    value("session_id", "unknown"),
                    value("pattern", "?"),
                    value("command", "unknown"),
                    value("output", ""),
                )));
            }
            if is(&["async_delegation", "heartbeat"])
                || near.other(KINDS).says("__contains__", [&kind]).await?
            {
                return near.call("", [evt]).await;
            }
            Ok(None)
        }
    ),
    flow!("gateway.run:_drain_gateway_watch_events", |call| async {
        let queue = Live::argument(call, "completion_queue");
        let ready = queue.other(TAKE).part_of("", (&queue, 0)).await?;
        let events = for_gateway(&queue, &ready).await;
        // Until here a stop of the gateway still counts these notices as open.
        let release = "agent.completion_notices.awaiting:release";
        queue.function::<Value>(release, [&ready]).await?;
        events.map(|events| json!(events))
    })
    .keeps(&["completion_queue"]),
    flow!("gateway.run:_write_runtime_status_quiet", |call| async {
        let fields = all_of(call, "fields").await?;
        let write = Live::name(call, "gateway.status:publish_runtime_status");
        let write = write.call_named::<Value>("", (), json!(fields));
        quiet(write.await).map(drop)
    }),
    plain!("gateway.run:_command_origin_for_source", PLACE, |call| {
        let [platform, value, chat, name, thread] = PLACE else {
            return None;
        };
        let value_of = |path: &&str| -> Option<Value> {
            let value: Option<Value> = call.maybe(path).ok()?;
            Some(value.unwrap_or_default())
        };
        let platform = match value_of(value)? {
            value if is_true(&value) => value,
            _ => or_nothing(&value_of(platform)?).into(),
        };
        let chat = value_of(chat)?;
        if is_true(&platform) && is_true(&chat) {
            json!({
                "platform": platform,
                "chat_id": str_of(&chat),
                "chat_name": value_of(name)?,
                "thread_id": value_of(thread)?,
            })
        } else {
            Value::Null
        }
    })
    .keeps(&["source"]),
];

/// A command on one line, with an end when it is too long.
fn short(command: &str, limit: usize) -> String {
    let line = words(command).collect::<Vec<_>>().join(" ");
    if first_letters(&line, limit).len() == line.len() {
        return line;
    }
    format!("{}…", first_letters(&line, limit.saturating_sub(1)))
}

/// A program in the background that ended.
struct Program {
    command: String,
    code: Value,
    output: String,
    seconds: Option<f64>,
}

impl Program {
    /// One line about the program. After an error it also has the last lines that the program wrote.
    async fn line(&self, near: &Live<'_>) -> Done<String> {
        let say = async |key: &str, values: Value| {
            translated(near, &format!("gateway.background.{key}"), values).await
        };
        let is_good = self.code.is_null() || number(&self.code) == Some(0.0);
        let start = if is_good {
            "task_finished"
        } else {
            "task_failed"
        };
        let mut text = say(start, json!({})).await?;
        if !self.command.is_empty() {
            text = format!("{text} — `{}`", self.command);
        }
        let mut details: Vec<_> = self.seconds.map(time).into_iter().collect();
        if !is_good {
            details.push(say("exit_code", json!({"code": self.code})).await?);
        }
        if !details.is_empty() {
            text = format!("{text} ({})", details.join(", "));
        }
        if is_good {
            return Ok(text);
        }
        let end = last_lines(&self.output);
        if !end.is_empty() {
            text += &say("last_output", json!({"tail": end})).await?;
        }
        text += &say("rerun_hint", json!({})).await?;
        Ok(text)
    }
}

/// How long a program worked, such as `2m 5s`.
fn time(seconds: f64) -> String {
    let seconds = seconds.trunc();
    let (hours, minutes) = ((seconds / 3600.0).floor(), (seconds / 60.0).floor());
    if hours > 0.0 {
        format!("{hours:.0}h {:.0}m", minutes % 60.0)
    } else if minutes > 0.0 {
        format!("{minutes:.0}m {:.0}s", seconds % 60.0)
    } else {
        format!("{seconds:.0}s")
    }
}

/// The end of the output: at most five lines and 500 letters.
fn last_lines(output: &str) -> String {
    let lines: Vec<_> = split_lines(strip(output))
        .into_iter()
        .filter(|line| !strip(line).is_empty())
        .collect();
    let end = lines[lines.len().saturating_sub(5)..].join("\n");
    let letters = end.chars().count();
    end.chars().skip(letters.saturating_sub(500)).collect()
}

/// The notices that the gateway itself gives to a chat. All others go back into the queue.
async fn for_gateway<'a>(queue: &Live<'a>, ready: &Live<'a>) -> Done<Vec<Live<'a>>> {
    let mut events = Vec::new();
    let ready = ready.items().await?;
    if ready.is_empty() {
        return Ok(events);
    }
    let kinds = queue.other(KINDS);
    let own = [
        "watch_match",
        "watch_disabled",
        "watch_overflow_tripped",
        "watch_overflow_released",
        "heartbeat",
    ];
    for event in ready {
        let [kind, id]: [Value; 2] = values(&event, &["type", "session_id"]).await?;
        let is_visible = "terminal_backends.hosted_scope:event_visible";
        let is_held = "gateway.session_finite:held_for_finite_turn";
        let id = some(&id).map_or_default(str_of);
        if !queue.function::<bool>(is_visible, [&event]).await?
            || kind == "async_delegation"
            || queue.function::<bool>(is_held, [id]).await?
        {
            tell(queue, "put", [&event]).await?;
        } else if own.iter().any(|own| kind == *own) || kinds.says("__contains__", [kind]).await? {
            events.push(event);
        }
    }
    Ok(events)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortens_a_command_and_an_output() {
        assert_eq!(short(" a \n b ", 80), "a b");
        assert_eq!(short("abcdef", 5), "abcd…");
        assert_eq!(last_lines("1\n\n2\n3\n4\n5\n6\n"), "2\n3\n4\n5\n6");
        assert_eq!(last_lines(&"x".repeat(600)).len(), 500);
    }

    #[test]
    fn writes_the_time_of_a_program() {
        assert_eq!([5.9, 65.0, 7_260.0].map(time), ["5s", "1m 5s", "2h 1m"]);
    }
}
