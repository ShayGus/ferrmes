//! `/stop`, `/new` and `/reset` while the agent works in the chat. Such a command does not wait for the agent.
//!
//! The work of the agent ends only when the gateway accepted the command. Somebody without the right for it cannot stop
//! the work of another user.

use serde_json::{Value, json};

use super::{Result, tag};
use crate::gateway::rules::{Rule, live::Live};

const BUSY: &str = "_active_sessions";
/// The mark of a command, and the mark that was there before. The marks are events of Python.
const BEFORE: &str = "gateway.platforms.base_session_command:_replaced_guard";
/// The marks of the commands that are not finished.
const RUNNING: &str = "gateway.platforms.base_session_command:_in_flight";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.platforms.base_session_command:guard_under_commands",
        &[],
        |call| async {
            let mut mark = Live::optional(call, "guard");
            while let Some(command) = &mark
                && is_command(command).await?
            {
                mark = before(command).await?;
            }
            Ok(mark)
        }
    ),
    flow!(
        "gateway.platforms.base_session_command:command_in_flight",
        &[],
        |call| async {
            match Live::optional(call, "guard") {
                Some(mark) => is_running(&mark).await,
                None => Ok(false),
            }
        }
    ),
    flow!(
        "gateway.platforms.base_session_command:dispatch_active_session_command",
        &[],
        |call, session_key: String, cmd: String| async {
            let this = Live::argument(call, "adapter");
            let name = tag(&this).await?;
            tracing::debug!(
                "{name} Command '/{cmd}' bypassing active-session guard for {session_key}"
            );
            let chat = Chat {
                this,
                key: session_key,
            };
            chat.run(&cmd).await
        }
    ),
    flow!(
        "gateway.platforms.base_session_command:_restore_after_refused_command",
        &[],
        |call, session_key: String| async {
            let chat = Chat {
                this: Live::argument(call, "adapter"),
                key: session_key,
            };
            let mark = Live::argument(call, "command_guard");
            let old = Live::optional(call, "current_guard");
            let held = Live::optional(call, "held");
            chat.give_back(&mark, old.as_ref(), held.as_ref()).await
        }
    ),
];

async fn is_command(mark: &Live<'_>) -> Result<bool> {
    mark.other(BEFORE).call("__contains__", [mark]).await
}

async fn is_running(mark: &Live<'_>) -> Result<bool> {
    mark.other(RUNNING).call("__contains__", [mark]).await
}

async fn before<'a>(command: &Live<'a>) -> Result<Option<Live<'a>>> {
    command.other(BEFORE).make("get", [command]).await
}

struct Chat<'a> {
    this: Live<'a>,
    key: String,
}

impl Chat<'_> {
    async fn run(&self, command: &str) -> Result<()> {
        let Self { this, key } = self;
        let busy = this.part(BUSY).await?;
        let old = busy.make("get", [key]).await?;
        let mark = this.other("asyncio:Event").part_of("", ()).await?;
        busy.run("__setitem__", (key, &mark)).await?;
        let all = this.other(BEFORE);
        all.run("__setitem__", (&mark, &old)).await?;
        let running = this.other(RUNNING);
        running.run("add", [&mark]).await?;
        let texts = this.part_of("_text_debounce_store", ()).await?;
        let held = texts.make("pop", (key, None::<()>)).await?;
        if let Some(held) = &held {
            held.run("cancel_timer", ()).await?;
        }
        let done = self.answer(command).await;
        running.run("discard", [&mark]).await?;
        if !matches!(done, Ok(true)) {
            let mut old = old;
            while let Some(earlier) = &old
                && is_command(earlier).await?
                && !is_running(earlier).await?
            {
                old = before(earlier).await?;
            }
            let restore = "gateway.platforms.base_session_command:_restore_after_refused_command";
            let restore = this.other(restore);
            restore.run("", (this, key, &mark, &old, &held)).await?;
        }
        if done? {
            this.run("_drain_pending_after_session_command", (key, &mark))
                .await?;
        }
        Ok(())
    }

    /// Answers the command, and ends the work of the agent if the gateway accepted the command.
    async fn answer(&self, command: &str) -> Result<bool> {
        let Self { this, key } = self;
        let event = this.given("event");
        let about = json!({ "log_cmd": command });
        this.run_named("_dispatch_inline_reply", [&event], about)
            .await?;
        let is_accepted = this.child("_authorization_check").await?.is_none()
            || event.known_field("_interrupt_accepted").await? == Some(Value::Bool(true));
        if is_accepted {
            this.run("_discard_text_debounce", [key]).await?;
            let about = json!({"release_guard": false, "discard_pending": false});
            this.run_named("cancel_session_processing", [key], about)
                .await?;
        }
        Ok(is_accepted)
    }

    /// Gives the chat back as the command found it.
    async fn give_back(
        &self,
        mark: &Live<'_>,
        old: Option<&Live<'_>>,
        held: Option<&Live<'_>>,
    ) -> Result<()> {
        let Self { this, key } = self;
        if let Some(held) = held {
            let texts = this.part_of("_text_debounce_store", ()).await?;
            texts.run("__setitem__", (key, held)).await?;
        }
        let busy = this.part(BUSY).await?;
        let now = busy.make("get", [key]).await?;
        // Somebody else has the chat now, and takes the held text.
        let is_mine = match &now {
            Some(now) => now.same(mark).await?,
            None => false,
        };
        if is_mine {
            let has_work = old.is_some()
                && this.call("_session_tasks.__contains__", [key]).await?
                && !this.call::<bool>("_session_task_is_stale", [key]).await?;
            let Some(old) = old.filter(|_| has_work) else {
                return this
                    .run("_drain_pending_after_session_command", (key, mark))
                    .await;
            };
            busy.run("__setitem__", (key, old)).await?;
        }
        this.run("_flush_text_debounce_now", [key]).await
    }
}
