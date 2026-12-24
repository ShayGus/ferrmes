//! `/stop`, `/new` and `/reset` in a chat in which the agent works. The command does not wait for the agent. It stops the
//! turn only when the gateway accepts it: a person without this right must not end the turn of another person.

use serde_json::Value;

use super::{NONE, Step};
use crate::gateway::rules::{Rule, live::Live, macros::flow};

const MODULE: &str = "gateway.platforms.base_session_command:";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.platforms.base_session_command:guard_under_commands",
        |call| async {
            let near = Live::name(
                call,
                "gateway.platforms.base_session_command:_replaced_guard",
            );
            under(near.given_or_none("guard"), &near, None).await
        }
    ),
    flow!(
        "gateway.platforms.base_session_command:command_in_flight",
        |call| async {
            let near = Live::name(call, "gateway.platforms.base_session_command:_in_flight");
            near.call::<bool>("__contains__", [near.given_or_none("guard")])
                .await
        }
    ),
    flow!(
        "gateway.platforms.base_session_command:dispatch_active_session_command",
        |call, session_key: String, cmd: String| async {
            let adapter = Live::argument(call, "adapter");
            let name: String = adapter.field("name").await?;
            tracing::debug!(
                "[{name}] Command '/{cmd}' bypassing active-session guard for {session_key}"
            );
            let command = Command::begin(&adapter, session_key).await?;
            let done = command.run(&adapter.given("event"), &cmd).await;
            command
                .replies
                .call::<Value>("discard", [&command.slot])
                .await?;
            if !matches!(done, Ok(true)) {
                command.go_back().await?;
            }
            if done? {
                let known = (&command.key, &command.slot);
                adapter
                    .call::<Value>("_drain_pending_after_session_command", known)
                    .await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.platforms.base_session_command:_restore_after_refused_command",
        |call, session_key: String| async {
            let adapter = Live::argument(call, "adapter");
            let slot = adapter.given("command_guard");
            let (before, held) = (
                adapter.given_or_none("current_guard"),
                adapter.given_or_none("held"),
            );
            restore(&adapter, &session_key, &slot, before.as_ref(), held).await
        }
    ),
];

/// The slot under all commands, or only under those that are not in `replies` any more.
async fn under<'a>(
    slot: Option<Live<'a>>,
    replaced: &Live<'a>,
    replies: Option<&Live<'a>>,
) -> Step<Option<Live<'a>>> {
    let mut slot = slot;
    while let Some(now) = &slot {
        let is_reply = match replies {
            Some(replies) => replies.call("__contains__", [now]).await?,
            None => false,
        };
        if is_reply || !replaced.call::<bool>("__contains__", [now]).await? {
            break;
        }
        slot = replaced.make("__getitem__", [now]).await?;
    }
    Ok(slot)
}

/// A command in a busy chat. It has the slot of the chat while it answers.
struct Command<'a, 'b> {
    adapter: &'b Live<'a>,
    key: String,
    slot: Live<'a>,
    /// The slot of the turn, or of a command before this one.
    before: Option<Live<'a>>,
    /// A text that waited for more parts.
    held: Option<Live<'a>>,
    /// The commands that did not answer yet.
    replies: Live<'a>,
    replaced: Live<'a>,
}

impl<'a, 'b> Command<'a, 'b> {
    async fn begin(adapter: &'b Live<'a>, key: String) -> Step<Self> {
        let before = adapter.make("_active_sessions.get", [&key]).await?;
        let slot = adapter.other("asyncio:Event").part_of("", NONE).await?;
        adapter.put("_active_sessions", &key, &slot).await?;
        let replaced = adapter.other(&format!("{MODULE}_replaced_guard"));
        replaced
            .call::<Value>("__setitem__", (&slot, &before))
            .await?;
        let replies = adapter.other(&format!("{MODULE}_in_flight"));
        replies.call::<Value>("add", [&slot]).await?;
        let store = adapter.part_of("_text_debounce_store", NONE).await?;
        let held = store.make("pop", (&key, Value::Null)).await?;
        if let Some(held) = &held {
            held.call::<Value>("cancel_timer", NONE).await?;
        }
        Ok(Self {
            adapter,
            key,
            slot,
            before,
            held,
            replies,
            replaced,
        })
    }

    /// Answers the command. The result says whether it ended the turn.
    async fn run(&self, event: &Live<'a>, name: &str) -> Step<bool> {
        let adapter = self.adapter;
        let named = serde_json::json!({"log_cmd": name});
        adapter
            .call_named::<Value>("_dispatch_inline_reply", [event], named)
            .await?;
        let is_open = adapter
            .field::<Value>("_authorization_check")
            .await?
            .is_null();
        if !is_open
            && event.known_field::<Value>("_interrupt_accepted").await? != Some(Value::Bool(true))
        {
            return Ok(false);
        }
        // Telegram also keeps files here.
        adapter
            .call::<Value>("_discard_text_debounce", [&self.key])
            .await?;
        let named = serde_json::json!({"release_guard": false, "discard_pending": false});
        adapter
            .call_named::<Value>("cancel_session_processing", [&self.key], named)
            .await?;
        Ok(true)
    }

    /// Gives the chat back to the turn, or to a command before this one that still answers.
    async fn go_back(&self) -> Step<()> {
        let before = under(self.before.clone(), &self.replaced, Some(&self.replies)).await?;
        let restore = self
            .adapter
            .other(&format!("{MODULE}_restore_after_refused_command"));
        restore
            .call(
                "",
                (self.adapter, &self.key, &self.slot, before, &self.held),
            )
            .await
    }
}

/// A turn that still runs gets its slot again, and reads the text that waited. When the turn ended while the command
/// answered, nobody else reads this text, so it starts now.
async fn restore(
    adapter: &Live<'_>,
    key: &str,
    slot: &Live<'_>,
    before: Option<&Live<'_>>,
    held: Option<Live<'_>>,
) -> Step<()> {
    if let Some(held) = held {
        adapter
            .part_of("_text_debounce_store", NONE)
            .await?
            .put("", key, held)
            .await?;
    }
    let is_own = match adapter.make("_active_sessions.get", [key]).await? {
        Some(now) => now.same(slot).await?,
        None => false,
    };
    let mut goes_on = !is_own;
    if is_own
        && let Some(before) = before
        && adapter
            .call::<bool>("_session_tasks.__contains__", [key])
            .await?
        && !adapter
            .call::<bool>("_session_task_is_stale", [key])
            .await?
    {
        adapter.put("_active_sessions", key, before).await?;
        goes_on = true;
    }
    if goes_on {
        return adapter
            .call::<Value>("_flush_text_debounce_now", [key])
            .await
            .map(drop);
    }
    adapter
        .call::<Value>("_drain_pending_after_session_command", (key, slot))
        .await
        .map(drop)
}
