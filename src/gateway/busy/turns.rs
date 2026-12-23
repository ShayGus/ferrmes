//! A command that becomes a turn of its own, such as `/queue`, `/steer` without a turn that can take it, and a skill.
//!
//! It goes to the end of the queue in the database, as a text does, so it runs after the turns that are there. Until
//! it is there, nothing reads it as a word that the person types now, and a `/stop` drops it.

use serde_json::{Map, Value, json};

use super::{
    Step,
    carry::is_admission,
    dispatch::{accept, arguments},
    fifo::shown,
    running::{Agent, has},
};
use crate::gateway::{
    delivery::{caught, objects::translated},
    python::{first_letters, strip},
    rules::{
        Call, Rule,
        live::Live,
        macros::{answer, flow},
        values::{Object, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._busy_queue_command",
        |call, quick_key: Value| async {
            let command = Command::of(call, &quick_key);
            command.queue().await
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._queued_turn_event",
        |call, text: Value, has_media: Value| async {
            let event = Live::argument(call, "event");
            own_turn(&event, &text, is_true(&has_media)).await
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._busy_steer_command",
        |call, quick_key: Value| async { Command::of(call, &quick_key).steer().await }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._command_turn_admitted",
        |call, session_key: Value| async {
            let gateway = Live::argument(call, "self");
            let event = Live::argument(call, "event");
            if authority(&gateway).await?.is_none()
                || is_admission(&gateway).await?
                || is_true(&event.field("internal").await?)
                || event.says("get_command", ()).await?
            {
                return Ok(false);
            }
            let state = gateway.make("_peek_session_state", [session_key]).await?;
            // The next turn has another model for one time, and this one must not take it.
            Ok(match state {
                Some(state) => {
                    let restore: Value = state.field("conversation.one_turn_restore").await?;
                    !is_true(&restore)
                }
                None => true,
            })
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._route_stop_epoch",
        |call, session_key: Value| async {
            let gateway = Live::argument(call, "self");
            Ok(match authority(&gateway).await? {
                Some(authority) => authority.call("route_epoch", [session_key]).await?,
                None => json!(0),
            })
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._as_fifo_turn",
        |call, stop_epoch: Value| async {
            let event = Live::argument(call, "event");
            let kind: Value = event.field("message_type").await?;
            if kind.get("v") == Some(&json!("command")) {
                event.set("message_type", Object::name(TEXT)).await?;
            }
            event.set("_fifo_only", true).await?;
            event.set("_stop_epoch", stop_epoch).await?;
            Ok(event)
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._admit_command_turn",
        |call, session_key: Value, stop_epoch: Value| async {
            let gateway = Live::argument(call, "self");
            let [event, source] = ["event", "source"].map(|name| Live::argument(call, name));
            if !gateway
                .says("_command_turn_admitted", (&event, &session_key))
                .await?
            {
                return Ok(json!(not_done()));
            }
            let turn = gateway.make("_as_fifo_turn", (event, stop_epoch)).await?;
            let done = gateway
                .make(
                    "_hm_authority_admission",
                    (turn, source, session_key, false),
                )
                .await?;
            Ok(json!(done))
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._queue_command_turn",
        |call, session_key: Value, ack: Value, stop_epoch: Value| async {
            let gateway = Live::argument(call, "self");
            let [command, event, adapter] =
                ["command", "event", "adapter"].map(|name| Live::argument(call, name));
            // A muted chat still runs a command.
            event.set("_mute_exempt", true).await?;
            if !gateway
                .says("_command_turn_admitted", (&event, &session_key))
                .await?
            {
                gateway
                    .call::<Value>("_enqueue_fifo", (session_key, event, adapter))
                    .await?;
                return Ok(false);
            }
            gateway
                .function::<Value>(
                    "gateway.session_ingress_context:carry_callback",
                    (command, &event),
                )
                .await?;
            let epoch = if stop_epoch.is_null() {
                gateway.call("_route_stop_epoch", [&session_key]).await?
            } else {
                stop_epoch
            };
            if is_true(&ack) {
                let work = gateway.part("_send_after_commit").await?;
                let work = gateway
                    .made_by("functools:partial", (work, &adapter, &event, ack))
                    .await?;
                event.set("_on_commit", work).await?;
            }
            let turn = gateway.make("_as_fifo_turn", (event, epoch)).await?;
            gateway
                .function::<Value>(
                    "gateway.session_ingress:dispatch_shared_busy",
                    (adapter, turn, session_key),
                )
                .await?;
            Ok(true)
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._send_after_commit",
        |call, text: Value| async {
            let gateway = Live::argument(call, "self");
            let [adapter, event] = ["adapter", "event"].map(|name| Live::argument(call, name));
            let known = json!({"self": gateway, "adapter": adapter, "event": event, "text": text});
            let Some(send) = gateway.callback(SEND, known, &[]).await? else {
                return Ok(());
            };
            let work = send.later("", ()).await?;
            let events = gateway
                .other("asyncio:get_running_loop")
                .part_of("", ())
                .await?;
            let Some(task) = events.later("create_task", [work]).await? else {
                return Ok(());
            };
            adapter
                .call::<Value>("_background_tasks.add", [&task])
                .await?;
            let forget = adapter.part("_background_tasks.discard").await?;
            task.call::<Value>("add_done_callback", [forget]).await?;
            Ok(())
        }
    ),
    flow!(SEND, |call, text: Value| async {
        let gateway = Live::argument(call, "self");
        let [adapter, event] = ["adapter", "event"].map(|name| Live::argument(call, name));
        let sent = gateway
            .call::<Value>("_send_busy_reply", (event, adapter, text))
            .await;
        if caught(sent)?.is_err() {
            tracing::warn!("Queued-turn acknowledgement failed");
        }
        Ok(())
    }),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._busy_command_turn",
        |call, session_key: Value| async {
            let gateway = Live::argument(call, "self");
            let event = Live::argument(call, "event");
            let source = event.part("source").await?;
            // The text of a message from Hermes is the content of a plugin, and no command of a person.
            if !is_true(&event.field("internal").await?) {
                let command: Value = event.call("get_command", ()).await?;
                let done = gateway
                    .part_of("_hm_busy_plugin_command", (&event, &source, command))
                    .await?;
                if is_true(&done.value(0).await?) {
                    return Ok(done);
                }
            }
            let adapter = Live::argument(call, "adapter");
            gateway
                .part_of("_busy_skill_turn", (event, source, session_key, adapter))
                .await
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._busy_skill_turn",
        |call, session_key: Value| async { skill(call, &session_key).await }
    ),
    Rule::flow(REWRITE, &[], |call| {
        Box::pin(async move { answer(rewrite(&call).await) })
    }),
];

const SEND: &str = "gateway.run_busy:GatewayBusySessionMixin._send_after_commit.<locals>.send";
const REWRITE: &str = "gateway.run_busy:GatewayBusySessionMixin._busy_skill_turn.<locals>.rewrite";
const TEXT: &str = "gateway.platforms.event:MessageType.TEXT";

/// The queue in the database, if this chat has one.
async fn authority<'a>(gateway: &Live<'a>) -> Step<Option<Live<'a>>> {
    gateway
        .made_by("gateway.session_authorities:active_authority", [gateway])
        .await
}

fn not_done() -> Tuple<(bool, Value)> {
    Tuple {
        items: (false, Value::Null),
    }
}

/// The fields of a message that go to its own turn as they are.
const KEPT: [&str; 14] = [
    "source",
    "raw_message",
    "message_id",
    "reply_to_message_id",
    "reply_to_text",
    "reply_to_author_id",
    "reply_to_author_name",
    "reply_to_is_own_message",
    "auto_skill",
    "channel_prompt",
    "channel_context",
    "internal",
    "timestamp",
    "edit_revision",
];
/// The fields with a list for the files of the message. The new turn gets lists of its own.
const FILES: [&str; 4] = [
    "media_urls",
    "media_types",
    "media_text_inlined",
    "media_filenames",
];

/// The fields of a message for another one.
async fn copied(event: &Live<'_>, names: &[&str]) -> Step<Map<String, Value>> {
    let mut content = Map::new();
    for name in names {
        content.insert((*name).to_owned(), json!(event.child(name).await?));
    }
    Ok(content)
}

/// The turn of a message with another text, for example the text after `/queue`.
async fn own_turn<'a>(event: &Live<'a>, text: &Value, has_files: bool) -> Step<Live<'a>> {
    let mut content = copied(event, &KEPT).await?;
    for name in FILES {
        let files: Option<Value> = event.known_field(name).await?;
        content.insert(name.to_owned(), files.filter(is_true).unwrap_or(json!([])));
    }
    let kind = if has_files {
        json!(event.child("message_type").await?)
    } else {
        Object::name(TEXT).into()
    };
    content.insert("message_type".to_owned(), kind);
    content.insert("text".to_owned(), text.clone());
    event
        .other("gateway.platforms.event:MessageEvent")
        .part_of_named("", (), content.into())
        .await
}

/// A command that comes during a turn.
struct Command<'a, 'k> {
    gateway: Live<'a>,
    event: Live<'a>,
    source: Live<'a>,
    key: &'k Value,
}

impl<'a, 'k> Command<'a, 'k> {
    fn of(call: &'a Call, key: &'k Value) -> Self {
        Self {
            gateway: Live::argument(call, "self"),
            event: Live::argument(call, "event"),
            source: Live::argument(call, "source"),
            key,
        }
    }

    async fn t(&self, name: &str, values: Value) -> Step<String> {
        translated(&self.gateway, &format!("gateway.{name}"), values).await
    }

    /// `/queue`: the text gets a turn of its own after the others. A picture without a text can wait too.
    async fn queue(&self) -> Step<Value> {
        let Self {
            gateway,
            event,
            source,
            key,
        } = self;
        let text = arguments(event).await?;
        let text = strip(&text);
        let has_files = event.is_on("media_urls").await?;
        if text.is_empty() && !has_files {
            return Ok(self.t("queue.usage", json!({})).await?.into());
        }
        accept(gateway).await?;
        let done = self.t("queue.queued", json!({})).await?;
        let adapter = gateway.make("_delivery_adapter_for", [source]).await?;
        if let Some(adapter) = &adapter {
            let turn = gateway
                .make("_queued_turn_event", (event, text, has_files))
                .await?;
            let is_saved = gateway
                .says("_queue_command_turn", (key, event, turn, adapter, &done))
                .await?;
            if is_saved {
                // The person gets the answer when the database has the turn.
                return Ok(Value::Null);
            }
        }
        let named = json!({"adapter": adapter});
        let count: i64 = gateway.call_named("_queue_depth", [key], named).await?;
        let rest = if count > 1 {
            let count = json!({"depth": count});
            self.t("queue.queued_depth", count).await?
        } else {
            String::new()
        };
        Ok((done + &rest).into())
    }

    /// `/steer`: the agent reads the text after its next step. The turn goes on.
    async fn steer(&self) -> Step<Value> {
        let Self {
            gateway,
            event,
            source,
            key,
        } = self;
        // The agent takes only a text, so a picture waits for its own turn.
        if event.is_on("media_urls").await? || event.is_on("media_types").await? {
            let answer = gateway
                .make("_busy_queue_command", (event, key, source))
                .await?;
            return Ok(json!(answer));
        }
        let text = arguments(event).await?;
        let text = strip(&text);
        if text.is_empty() {
            return Ok(self.t("steer.usage", json!({})).await?.into());
        }
        accept(gateway).await?;
        let state = gateway.make("_peek_session_state", [key]).await?;
        let agent = match state {
            Some(state) => state.child("turn.agent").await?,
            None => None,
        };
        let has_a_turn = agent.is_some();
        let agent = match Agent::at_work(agent).await? {
            Some(Agent(agent)) if has(&agent, "steer").await? => agent,
            // The turn begins and has no agent yet.
            None if has_a_turn => return self.queue_steer(text, "steer.queued_starting").await,
            _ => return self.queue_steer(text, "steer.queued_no_agent").await,
        };
        let give = async {
            let text: Value = gateway
                .call("_steer_text_with_origin", (text, event))
                .await?;
            gateway.says("_steer_running_agent", (&agent, text)).await
        };
        match caught(give.await)? {
            Ok(true) => {}
            Ok(false) => return Ok(self.t("steer.rejected_empty", json!({})).await?.into()),
            Err(error) => {
                let (id, error) = (shown(key), error.text());
                tracing::warn!("Steer failed for session {id}: {error}");
                return Ok(self
                    .t("steer.failed", json!({"error": error}))
                    .await?
                    .into());
            }
        }
        gateway
            .make("_fold_into_running_turn", (&agent, key, event))
            .await?;
        // An agent that waits for the answer to a question reads the text only when the question is closed.
        gateway
            .call::<Value>("_release_clarify_owning_turn", (key, source))
            .await?;
        let mut start = first_letters(text, 60).to_owned();
        if start.len() < text.len() {
            start += "...";
        }
        let has_helpers = gateway.says("_agent_has_active_subagents", [agent]).await?;
        let who = if has_helpers {
            "steer.target_subagents"
        } else {
            "steer.target_run"
        };
        let who = self.t(who, json!({})).await?;
        let values = json!({"target": who, "preview": start});
        Ok(self.t("steer.queued", values).await?.into())
    }

    /// The text of a `/steer` that no agent can take gets a turn of its own.
    async fn queue_steer(&self, text: &str, reply: &str) -> Step<Value> {
        let Self {
            gateway,
            event,
            source,
            key,
        } = self;
        let reply = self.t(reply, json!({})).await?;
        let Some(adapter) = gateway.make("_delivery_adapter_for", [source]).await? else {
            return Ok(reply.into());
        };
        let names = [
            "source",
            "message_id",
            "channel_prompt",
            "channel_context",
            "edit_revision",
        ];
        let mut content = copied(event, &names).await?;
        content.insert("text".to_owned(), text.into());
        content.insert("message_type".to_owned(), Object::name(TEXT).into());
        // Slack gives a dictionary, with the message that the person answers. The object of another app is no message.
        let mut raw = event.child("raw_message").await?;
        if let Some(message) = &raw
            && !message.is_one_of(&["builtins:dict"]).await?
        {
            raw = None;
        }
        content.insert("raw_message".to_owned(), json!(raw));
        let turn = gateway
            .other("gateway.platforms.event:MessageEvent")
            .part_of_named("", (), content.into())
            .await?;
        let is_saved = gateway
            .says("_queue_command_turn", (key, event, turn, adapter, &reply))
            .await?;
        Ok(if is_saved { Value::Null } else { reply.into() })
    }
}

/// A skill or a bundle that a person calls during a turn. It becomes a turn with the text of the skill.
async fn skill(call: &Call, key: &Value) -> Step<Value> {
    let gateway = Live::argument(call, "self");
    let event = Live::argument(call, "event");
    let source = Live::argument(call, "source");
    let command: Value = event.call("get_command", ()).await?;
    if !is_true(&command)
        || is_true(&event.field("internal").await?)
        || authority(&gateway).await?.is_none()
        || is_admission(&gateway).await?
    {
        return Ok(json!(not_done()));
    }
    let quick = gateway.part_of("_hm_quick_command", [&command]).await?;
    let is_known = gateway.other("hermes_cli.commands:is_gateway_known_command");
    if quick.item(1).await?.is_some() || is_known.says("", [&command]).await? {
        return Ok(json!(not_done()));
    }
    let route: Value = gateway.call("_session_key_for_source", [&source]).await?;
    // To read the skills takes a while. A /stop in this time drops the turn.
    let epoch: Value = gateway.call("_route_stop_epoch", [route]).await?;
    let known = json!({
        "self": gateway, "event": event, "source": source, "session_key": key, "command": command,
    });
    let work = gateway.callback(REWRITE, known, &[]).await?;
    let done = gateway
        .part_of("_run_in_executor_with_context", [work])
        .await?;
    let is_skill = is_true(&done.value(0).await?);
    if !is_skill || done.item(1).await?.is_some() {
        return Ok(json!(done));
    }
    let Some(adapter) = Live::optional(call, "adapter") else {
        let done = gateway
            .make("_admit_command_turn", (event, source, key, epoch))
            .await?;
        return Ok(json!(done));
    };
    if !gateway
        .says("_command_turn_admitted", (&event, key))
        .await?
    {
        return Ok(json!(not_done()));
    }
    gateway
        .call_named::<Value>(
            "_queue_command_turn",
            (key, &event, &event, adapter),
            json!({"stop_epoch": epoch}),
        )
        .await?;
    Ok(json!(Tuple {
        items: (true, Value::Null)
    }))
}

/// Puts the text of the skill into the message. It runs in another thread, because it reads files.
async fn rewrite(call: &Call) -> Step<Value> {
    let gateway = Live::argument(call, "self");
    let command: Value = call.get("command").unwrap_or_default();
    let mut is_found = false;
    for find in [
        "agent.skill_bundles:resolve_bundle_command_key",
        "agent.skill_commands:resolve_skill_command_key",
    ] {
        let key: Value = gateway.function(find, [&command]).await?;
        is_found = is_found || !key.is_null();
    }
    if !is_found {
        return Ok(json!(not_done()));
    }
    let [event, source, key] =
        ["event", "source", "session_key"].map(|name| Live::argument(call, name));
    let reply = gateway
        .make("_hm_skill_slash_rewrite", (event, source, key, command))
        .await?;
    Ok(json!(Tuple {
        items: (true, reply)
    }))
}
