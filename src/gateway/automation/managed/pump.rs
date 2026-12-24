//! What the program of a turn says while it works: pieces of the answer, its tools, its questions, and its result.

use serde_json::{Value, json};

use super::{KEPT, chat_of, launch::kind_of, open_chat, value_at};
use crate::gateway::{
    access::{
        ask::{Done, is_a},
        dictionary::Dictionary,
    },
    automation::tools::{has_only, off_loop, refusal},
    busy::{NONE, made},
    python::str_of,
    rules::{
        Call, Rule,
        live::Live,
        macros::flow,
        values::{Object, is_true},
    },
    turn::tools::{in_worker, inside},
};

const TIMEOUT: &str = "subprocess:TimeoutExpired";
/// What a question for a permission can say.
const APPROVAL: [&str; 7] = [
    "request_id",
    "command",
    "description",
    "allow_session",
    "allow_permanent",
    "smart_denied",
    "edit",
];
/// The most open questions of one program.
const MOST: usize = 16;

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_managed_worker:_prompt_frame",
        |call, frame: Dictionary| async {
            let worker = Live::argument(call, "worker");
            Turn::of(call, worker).await?.question(&frame).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_managed_worker:_with_stop_cause",
        |call| async {
            let accepted = Live::argument(call, "accepted");
            with_cause(&accepted, &Live::argument(call, "worker")).await
        }
    )
    .keeps(KEPT),
    flow!("gateway.session_managed_worker:_pump", |call| async {
        let worker = Live::argument(call, "worker");
        let turn = Turn::of(call, worker).await?;
        let (process, scope) = (
            Live::argument(call, "process"),
            Live::argument(call, "scope"),
        );
        turn.read(&process, &scope).await
    })
    .keeps(KEPT),
];

/// A result says that somebody stopped the turn. The gateway knows if it was its own stop.
async fn with_cause(accepted: &Live<'_>, worker: &Live<'_>) -> Done<Value> {
    let is_stopped: Value = accepted.call("get", ["interrupted"]).await?;
    let cause: Value = worker.field("stop_cause").await?;
    if !is_true(&is_stopped) || !is_true(&cause) {
        return Ok(json!(accepted));
    }
    let named = json!({"interrupt_message": cause});
    let new = accepted.other("builtins:dict");
    Ok(json!(new.part_of_named("", [accepted], named).await?))
}

/// A turn whose program works.
struct Turn<'a> {
    owner: Live<'a>,
    chat: Live<'a>,
    sid: Value,
    row: Live<'a>,
    generation: Value,
    worker: Live<'a>,
}

impl<'a> Turn<'a> {
    async fn of(call: &'a Call, worker: Live<'a>) -> Done<Self> {
        let (chat, row) = (Live::argument(call, "ref"), Live::argument(call, "row"));
        Ok(Self {
            owner: Live::argument(call, "authority"),
            sid: chat_of(&chat).await?,
            generation: value_at(&row, "generation").await?,
            chat,
            row,
            worker,
        })
    }

    /// Reads until the program is ready. The result counts only after the program wrote it into the database.
    async fn read(&self, process: &Live<'_>, scope: &Live<'_>) -> Done<Value> {
        let owner = &self.owner;
        let limit = Object::name("gateway.session_managed_worker:STOP_ACK_SECONDS");
        let mut result: Option<Live<'_>> = None;
        loop {
            let named = json!({"ack": limit});
            let wait = self.worker.call_named("next_frame", [Value::Null], named);
            let frame: Dictionary = wait.await?;
            let now: Value = owner.call("executing.get", [&self.sid]).await?;
            if now != self.generation {
                return Err(refusal("stale_generation"));
            }
            let kind = frame.value("type");
            let kind = kind.as_str().unwrap_or_default();
            match kind {
                "prompt_settled" | "approval" | "clarify" => {
                    let live = open_chat(owner, &self.sid).await?;
                    if live
                        .hold("event_stream.lock", self.question(&frame))
                        .await?
                    {
                        continue;
                    }
                }
                "error"
                    if has_only(&frame, &["type", "reason"])
                        && frame.value("reason") == "managed_worker_failed" =>
                {
                    return Err(refusal("managed_worker_failed"));
                }
                "ready" if has_only(&frame, &["type", "pid"]) => {
                    if value_at::<Value>(scope, "pid").await? == frame.value("pid") {
                        continue;
                    }
                }
                "delta" if has_only(&frame, &["type", "text"]) => {
                    let text = frame.value("text");
                    if text.is_string() {
                        let args = (
                            &self.sid,
                            &self.generation,
                            "message.delta",
                            json!({"text": text}),
                        );
                        owner.make("publish_execution", args).await?;
                        continue;
                    }
                }
                _ => {}
            }
            let show = "gateway.run_turn_progress:publish_worker_tool_event";
            let args = (owner, &self.sid, &self.generation, &frame);
            if is_true(&owner.function(show, args).await?) {
                continue;
            }
            match &result {
                None if kind == "result" && has_only(&frame, &["type", "result"]) => {
                    result = Some(self.accept(frame.value("result")).await?);
                }
                Some(result) if kind == "finished" && has_only(&frame, &["type"]) => {
                    return self.finish(process, scope, result).await;
                }
                _ => return Err(refusal("invalid_worker_frame")),
            }
        }
    }

    /// Checks the result, and lets the program write it.
    async fn accept(&self, result: Value) -> Done<Live<'a>> {
        let owner = &self.owner;
        let check = owner.other("agent.managed_worker:accept_result");
        let found = match check.part_of("", [result]).await {
            Err(error) if is_a(owner, &error, &["builtins:ValueError"]).await? => {
                return Err(refusal("invalid_worker_result").because(&error));
            }
            found => found?,
        };
        let live = open_chat(owner, &self.sid).await?;
        live.make("controls.snapshot", (&self.sid, Value::Null))
            .await?;
        in_worker::<Value>(&self.worker, "send", [json!({"type": "finish"})]).await?;
        Ok(found)
    }

    async fn finish(&self, process: &Live<'_>, scope: &Live<'_>, result: &Live<'_>) -> Done<Value> {
        let owner = &self.owner;
        // The turn is ready. When the program itself ends late or with an error, this is not a loss.
        match in_worker::<Value>(process, "wait", [10]).await {
            Err(error) if is_a(owner, &error, &[TIMEOUT]).await? => {}
            done => drop(done?),
        }
        let accepted = result.part_of("__getitem__", [0]).await?;
        let usage = result.part_of("__getitem__", [1]).await?;
        let accepted = with_cause(&accepted, &self.worker).await?;
        let own: Value = value_at(scope, "session_id").await?;
        let refuse = "gateway.session_managed_worker:_finalize_managed_refusal";
        owner.made_by(refuse, (owner, &own, &accepted)).await?;
        let settle = Object::name("gateway.reply_delivery:settle_managed_reply");
        let kind = kind_of(&self.row).await?;
        let target: Value = owner.call("physical_target", [&self.chat]).await?;
        let args = (settle, inside(owner, "persistence"), &accepted, kind);
        let named = json!({"session_id": target});
        let thread = owner.other("asyncio:to_thread");
        let response: Value = thread.call_named("", args, named).await?;
        let execution: Value = value_at(scope, "execution_id").await?;
        let count = "gateway.session_managed_worker:_settled_session_usage";
        let args = vec![json!(owner), own, accepted.clone(), execution];
        let used = off_loop(owner, count, args).await?;
        let new = owner.other("builtins:dict");
        let named = json!({"local_viewer": true});
        let accepted = new.part_of_named("", [accepted], named).await?;
        let all = new
            .part_of_named("", (), json!({"result": accepted, "usage": usage}))
            .await?;
        all.make("update", [used]).await?;
        let id: Value = value_at(&self.row, "admission_id").await?;
        owner.put("pending_results", id, all).await?;
        Ok(response)
    }

    /// Whether the frame was about a question for a person. A question stays open until the person answers, or until
    /// the program goes on without an answer.
    async fn question(&self, frame: &Dictionary) -> Done<bool> {
        let (owner, sid) = (&self.owner, &self.sid);
        let kind = frame.value("type");
        let is_approval = kind == "approval";
        if kind == "prompt_settled" && has_only(frame, &["type", "prompt_id"]) {
            self.settled(&frame.value("prompt_id")).await?;
            return Ok(true);
        }
        if !is_approval && kind != "clarify" {
            return Ok(false);
        }
        let live = open_chat(owner, sid).await?;
        let controls = live.part("controls").await?;
        let open = controls.part("remote_responders").await?;
        if open.length().await? >= MOST {
            return Err(refusal("worker_control_backpressure"));
        }
        let id = if is_approval {
            approval_id(frame)
        } else {
            clarify_id(frame)
        };
        let id = id.filter(|id| id.as_str().is_some_and(|id| !id.is_empty()));
        let invalid = || refusal("invalid_worker_frame");
        let id = id.ok_or_else(invalid)?;
        if controls.says("pending.__contains__", [&id]).await? {
            return Err(invalid());
        }
        open.put("", &id, self.worker.part("respond").await?)
            .await?;
        if is_approval {
            let route: Value = live.field("route").await?;
            let args = (sid, &self.generation, route, frame.value("data"));
            owner.make("register_approval", args).await?;
            return Ok(true);
        }
        let entry = owner.other("types:SimpleNamespace");
        let named = json!({
            "clarify_id": id,
            "question": frame.value("question"),
            "choices": frame.value("choices"),
            "multi_select": frame.value("multi_select"),
            "event": made("threading:Event", &NONE),
        });
        let entry = entry.part_of_named("", (), named).await?;
        let args = (sid, &self.generation, entry);
        owner.make("register_clarify", args).await?;
        Ok(true)
    }

    async fn settled(&self, id: &Value) -> Done<()> {
        let (owner, sid) = (&self.owner, &self.sid);
        let live = open_chat(owner, sid).await?;
        let nothing = (id, Value::Null);
        live.make("controls.remote_responders.pop", &nothing)
            .await?;
        if let Some(saved) = live.make("controls.pending.pop", &nothing).await? {
            let kind = saved.part_of("__getitem__", [1]).await?;
            let kind: Value = value_at(&kind, "kind").await?;
            let event = json!({"prompt_id": id, "execution_generation": self.generation});
            let named = json!({"event_type": format!("{}.settled", str_of(&kind))});
            live.make_named("event_stream.publish", (sid, event), named)
                .await?;
        }
        let settle = owner.other("gateway.session_prompt_restore:settle_prompt");
        settle.make("", (owner, sid, id)).await.map(drop)
    }
}

fn approval_id(frame: &Dictionary) -> Option<Value> {
    let data = Dictionary::of(&frame.value("data"))?;
    let is_known = |(key, _): &(Value, Value)| APPROVAL.iter().any(|name| key == name);
    let is_right = has_only(frame, &["type", "data"]) && data.0.iter().all(is_known);
    is_right.then(|| data.value("request_id"))
}

fn clarify_id(frame: &Dictionary) -> Option<Value> {
    let wanted = ["type", "prompt_id", "question", "choices", "multi_select"];
    let choices = frame.value("choices");
    let is_right = has_only(frame, &wanted)
        && frame.value("question").is_string()
        && choices.as_array()?.iter().all(Value::is_string)
        && frame.value("multi_select").is_boolean();
    is_right.then(|| frame.value("prompt_id"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(value: &Value) -> Dictionary {
        Dictionary::of(value).unwrap()
    }

    #[test]
    fn a_question_must_have_the_right_form() {
        let right = json!({"type": "approval", "data": {"request_id": "a", "command": "ls"}});
        assert_eq!(approval_id(&frame(&right)), Some(json!("a")));
        let other = json!({"type": "approval", "data": {"request_id": "a", "secret": 1}});
        assert_eq!(approval_id(&frame(&other)), None);
        let right = json!({
            "type": "clarify", "prompt_id": "b", "question": "Which one?", "choices": ["1", "2"],
            "multi_select": false,
        });
        assert_eq!(clarify_id(&frame(&right)), Some(json!("b")));
        for (key, value) in [("choices", json!([1])), ("multi_select", json!(0))] {
            let mut wrong = right.clone();
            wrong[key] = value;
            assert_eq!(clarify_id(&frame(&wrong)), None);
        }
    }
}
