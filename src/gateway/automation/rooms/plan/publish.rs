//! What the log gets when a turn is over: the message of the bot and the end of the turn. The ids of these lines come
//! from the turn, so a second try writes the same lines.

use serde_json::{Value, json};

use super::{
    CHECK, NewEvent, Publication, Room, Task,
    events::{Line, REASONS, checked, is_pass},
    lead,
    next::must_answer,
    prompt::cut,
    record, roster, text_or_empty,
};
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    python::{first_letters, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{Items, Record, Tuple},
    },
};

/// Finds the reason of an error text.
pub(super) const CLASSIFY: &str = "bots.failure_reasons:classify_agent_error";
const PUBLICATION: &str = "gateway.hosted_room_discussion:PublicationPlan";
const MEMBER_BYTES: usize = 64 * 1024;
const TRUNCATED: &str = "\n\n[Reply truncated. Ask the Bot to share the full result as a file.]";
/// The tools of one turn that the log shows.
const MOST_TOOLS: usize = 32;
const MOST_IN_TOOL: usize = 128;

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    plain!(
        "gateway.hosted_room_discussion:turn_tool_records",
        &[],
        |_call, value: Value| tools_of(&value)
    ),
    plain!(
        "gateway.hosted_room_discussion:_cancelled_effects",
        &[],
        |_call, result: Value, newer_same_thread: bool| {
            let events: [Value; 0] = [];
            Tuple {
                items: (cancelled(&result, newer_same_thread), events),
            }
        }
    ),
    plain!(
        "gateway.hosted_room_discussion:EventPlan.append_kwargs",
        &[],
        |call, room_id: Value| {
            let event: NewEvent = call.get("self")?;
            event.fields.named(&room_id)
        }
    ),
    flow!(
        "gateway.hosted_room_discussion:plan_publication",
        |call,
         room_value: Value,
         events: Items<Value>,
         task: Record<Task>,
         status: Value,
         result: Value,
         execution_generation: Value| async {
            let profiles = roster::local_profiles(call).await?;
            let room = roster::room(&room_value, &profiles)?;
            let lines = checked(&events.0, &room)?;
            let end = End {
                room: &room,
                lines: &lines,
                task: &task.fields,
                attempt: execution_generation,
            };
            let near = Live::name(call, CLASSIFY);
            Ok(record(
                PUBLICATION,
                end.lines(&near, &status, result).await?,
            ))
        }
    ),
];

/// The text in the result of a turn.
/// `gateway.hosted_room_discussion:_terminal_text` of Hermes.
pub(super) fn end_text(result: &Value, field: &str, fallback: &str) -> String {
    let given = Dictionary::of(result);
    let value = given.map_or_else(
        || result.clone(),
        |given| {
            let field = if field == "error" && given.value("error").is_null() {
                "text"
            } else {
                field
            };
            given.value(field)
        },
    );
    let text = text_or_empty(&value);
    let text = strip(&text);
    if text.is_empty() { fallback } else { text }.to_owned()
}

/// `gateway.hosted_room_discussion:_cancelled_effects` of Hermes.
fn cancelled(result: &Value, is_old: bool) -> Dictionary {
    let mut end = Dictionary::default();
    if is_old {
        end.put("reason", "superseded_by_newer_user_event");
    } else {
        end.put(
            "reason",
            end_text(result, "reason", "member turn cancelled"),
        );
    }
    end
}

/// The tools of a turn, for the person who reads the room: the name, whether it worked, and the time. The log goes to
/// the gateways of all members, so nothing of the work of a tool is here.
pub(in crate::gateway::automation::rooms) fn tools_of(value: &Value) -> Vec<Dictionary> {
    let tools = value.as_array().map_or_default(Vec::as_slice);
    let tools = tools.iter().take(MOST_TOOLS).filter_map(|tool| {
        let tool = Dictionary::of(tool)?;
        let name = tool.value("name");
        let name = name.as_str().map(strip).filter(|name| !name.is_empty())?;
        let is_bad = tool.value("status") == "error";
        let mut row = Dictionary::default();
        row.put("name", first_letters(&tool_name(name), MOST_IN_TOOL));
        row.put("status", if is_bad { "error" } else { "ok" });
        let seconds = tool.value("duration_s");
        if let Some(seconds) = seconds.as_f64().filter(|seconds| *seconds >= 0.0) {
            let seconds: f64 = format!("{seconds:.3}").parse().unwrap_or(seconds);
            row.put("duration_s", seconds);
        }
        Some(row)
    });
    tools.collect()
}

/// The name of a tool without the name of its MCP server, because that name is from the settings of the member.
/// `session_rules.hosted_rooms:room_tool_name` of Hermes.
fn tool_name(name: &str) -> String {
    let Some(rest) = name.strip_prefix("mcp__") else {
        return name.to_owned();
    };
    let is_cut = name.chars().count() == 64
        && name
            .rsplit_once('_')
            .is_some_and(|(_, hash)| hash.len() == 8 && super::super::files::is_hex(hash));
    if is_cut {
        return "mcp__tool".to_owned();
    }
    let tool = rest.rsplit_once("__").map_or(rest, |(_, tool)| tool);
    format!("mcp__{tool}")
}

/// The end of one turn.
pub(super) struct End<'r> {
    pub(super) room: &'r Room,
    pub(super) lines: &'r [Line],
    pub(super) task: &'r Task,
    pub(super) attempt: Value,
}

impl End<'_> {
    pub(super) async fn lines(
        &self,
        near: &Live<'_>,
        status: &Value,
        result: Value,
    ) -> Done<Publication> {
        let (room, task) = (self.room, self.task);
        let names = &task.identity.fields;
        if names.room_id != room.room_id {
            return Err(CHECK.fail("task belongs to a different room"));
        }
        if !room.members.items.contains(&task.member) {
            return Err(CHECK.fail("task member is not in the frozen roster"));
        }
        let known = ["settled", "failed", "cancelled", "deferred"];
        let Some(mut status) = known.into_iter().find(|known| status == known) else {
            return Err(CHECK.fail("invalid terminal publication status"));
        };
        if status == "deferred" {
            let message = "deferred publication requires an execution generation";
            CHECK.number(&self.attempt, message, 1, None)?;
        }
        let is_old = self.is_old();
        if is_old && status != "deferred" {
            status = "cancelled";
        }
        let mut result = result;
        let mut source = self.lines.iter();
        let source = source.find(|line| line.id == task.discussion_event_id);
        let must = must_answer(room, source, task.member(), task.round_index);
        if status == "settled" && must && is_pass(&end_text(&result, "text", "")) {
            // The bot did its turn and gave no answer to the person. The log says this, and nothing runs again.
            status = "failed";
            let handle = &task.member().handle;
            let text = format!("@{handle} was directly addressed but returned no visible reply.");
            result = json!({"error": text});
        }
        let digest = task.digest();
        let mut events = Vec::new();
        if task.is_routing() {
            events.extend(lead::assignment(&result, task, room, status));
        }
        let (more, message) = self.end(near, status, &result, is_old).await?;
        let record = message
            .as_ref()
            .and_then(|line| self.tools(&result, &line.fields.event_id));
        events.extend(message);
        let id = if status == "deferred" {
            format!("ddeferred:{digest}:g{}", self.attempt)
        } else {
            format!("dterminal:{digest}")
        };
        let mut payload = task.place();
        payload.put("seen_through_seq", task.seen_through_seq);
        payload.update(more);
        let kind = format!("turn.{status}");
        events.push(room.event(id, &kind, room.writer(), payload));
        Ok(Publication {
            task_id: names.task_id.clone(),
            terminal_kind: kind,
            events: Tuple { items: events },
            record,
        })
    }

    /// Whether the person wrote a newer message in the thread. Then nobody waits for this answer.
    fn is_old(&self) -> bool {
        let source = self.task.payload.value("source_event_seq");
        let source = source.as_i64().unwrap_or_default();
        let thread = &self.task.identity.fields.thread_id;
        let mut messages = self.lines.iter().filter(|line| line.is("message.user"));
        messages.any(|line| line.seq > source && line.is_in(thread))
    }

    /// The other words of the end of a turn, and the message of the bot.
    async fn end(
        &self,
        near: &Live<'_>,
        status: &str,
        result: &Value,
        is_old: bool,
    ) -> Done<(Dictionary, Option<NewEvent>)> {
        let mut end = Dictionary::default();
        match status {
            "settled" => return Ok(self.settled(result)),
            // `gateway.hosted_room_discussion:_failed_effects` of Hermes.
            "failed" => {
                let error = end_text(result, "error", "member turn failed");
                let given = Dictionary::or_empty(Some(result));
                let code = given.some("reason_code").or_else(|| given.some("reason"));
                let code = code.map_or_default(text_or_empty);
                // `gateway.hosted_room_discussion:_all_failure_reasons` of Hermes.
                let code = REASONS.into_iter().find(|reason| *reason == strip(&code));
                let code = match code {
                    Some(code) => code.into(),
                    None => near.call::<Value>("", [&error]).await?,
                };
                end.put("error", error);
                end.put("reason_code", code);
            }
            // `gateway.hosted_room_discussion:_deferred_effects` of Hermes.
            "deferred" => {
                end.put("execution_generation", self.attempt.clone());
                end.put("reason", end_text(result, "reason", "member_unavailable"));
            }
            _ => end = cancelled(result, is_old),
        }
        Ok((end, None))
    }

    /// `gateway.hosted_room_discussion:_settled_effects` of Hermes.
    fn settled(&self, result: &Value) -> (Dictionary, Option<NewEvent>) {
        let (room, task) = (self.room, self.task);
        // The room shows who has the message now, and never the answer of the lead itself.
        let text = if task.is_routing() {
            String::new()
        } else {
            cut(end_text(result, "text", ""), MEMBER_BYTES, TRUNCATED)
        };
        let mut end = Dictionary::default();
        if is_pass(&text) {
            end.put("message_event_id", Value::Null);
            end.put("passed", true);
            return (end, None);
        }
        let id = format!("dmessage:{}", task.digest());
        end.put("message_event_id", id.clone());
        end.put("passed", false);
        let mut payload = task.place();
        payload.put("text", text);
        (
            end,
            Some(room.event(id, "message.member", self.writer(), payload)),
        )
    }

    /// `gateway.hosted_room_discussion:_member_actor` of Hermes.
    fn writer(&self) -> Dictionary {
        let member = self.task.member();
        let mut writer = Dictionary::default();
        writer.put("kind", "member");
        writer.put("id", member.member_id.clone());
        writer.put("profile", member.profile.clone());
        if let Some(peer) = member.peer() {
            writer.put("connection_id", peer);
        }
        if !member.display_name.is_empty() {
            writer.put("display_name", member.display_name.clone());
        }
        writer
    }

    /// `gateway.hosted_room_discussion:_tools_record` of Hermes.
    fn tools(&self, result: &Value, message: &str) -> Option<NewEvent> {
        let result = Dictionary::of(result)?;
        let tools = tools_of(&result.value("tools"));
        if tools.is_empty() {
            return None;
        }
        let mut payload = Dictionary::default();
        payload.put("member_id", self.task.member().member_id.clone());
        payload.put("message_event_id", message);
        payload.put("tools", json!(tools));
        let omitted = result.value("tools_omitted");
        if omitted.as_i64().is_some_and(|count| count > 0) {
            payload.put("omitted", omitted);
        }
        let id = format!("dtools:{}", self.task.digest());
        Some(
            self.room
                .event(id, "turn.tools", self.room.writer(), payload),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_shows_only_its_name() {
        let tools = json!([
            {"name": " mcp__my_server__read ", "status": "error", "duration_s": 1.23456, "args": "x"},
            {"name": "shell", "duration_s": true},
            {"name": ""},
            3,
        ]);
        let shown = json!([
            {"name": "mcp__read", "status": "error", "duration_s": 1.235},
            {"name": "shell", "status": "ok"},
        ]);
        assert_eq!(json!(tools_of(&tools)), shown);
        let cut = format!("mcp__{}_0123abcd", "s".repeat(50));
        assert_eq!(tool_name(&cut), "mcp__tool");
    }

    #[test]
    fn the_text_of_an_error_can_have_two_places() {
        assert_eq!(
            end_text(&json!({"error": null, "text": " a "}), "error", "x"),
            "a"
        );
        assert_eq!(
            end_text(&json!({"error": "", "text": "a"}), "error", "x"),
            "x"
        );
        assert_eq!(end_text(&json!("  "), "text", "x"), "x");
        assert_eq!(end_text(&Value::Null, "reason", "x"), "x");
    }
}
