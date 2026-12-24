//! Takes the messages of a chat app. A message starts work of its own, or it waits while the agent works in the same
//! chat. A few commands and answers to questions go through at once.

use serde_json::{Value, json};

use super::{Result, caught, tag};
use crate::gateway::{
    delivery::{
        objects::{method_in_thread, shown},
        python_text::strip,
        values::is_true,
    },
    rules::{Rule, live::Live},
};

const TAKEN: &str = "_gateway_accepted";
const WAITING: &str = "_pending_messages";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.handle_message",
        &[],
        |call| async { take(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._shared_runtime_owns_input",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let owner = this
                .child("_message_handler.__self__.session_authority")
                .await?;
            Ok(owner.is_some() && !this.given("event").says("get_command", ()).await?)
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._pending_recovery_owners",
        &[],
        |call, session_key: Value| async {
            owners(&Live::argument(call, "self"), &session_key).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._handle_message_while_active",
        &[],
        |call, session_key: Value| async {
            while_busy(&Live::argument(call, "self"), &session_key).await
        }
    ),
];

async fn is_busy(this: &Live<'_>, chat: &Value) -> Result<bool> {
    this.call("_active_sessions.__contains__", [chat]).await
}

/// Starts the work on the message of this call, and says in the message whether that worked.
async fn start(this: &Live<'_>, event: &Live<'_>, chat: &Value) -> Result<()> {
    let is_taken: Value = this
        .call("_start_session_processing", (event, chat))
        .await?;
    event.set(TAKEN, is_taken).await
}

async fn take(this: &Live<'_>) -> Result<()> {
    let event = this.given("event");
    event.set(TAKEN, false).await?;
    if !this.is_on("_message_handler").await? {
        // It says so only once, because each message would write the same line.
        const SAID: &str = "_no_message_handler_logged";
        let is_said: Option<Value> = this.known_field(SAID).await?;
        if !is_said.is_some_and(|said| is_true(&said)) {
            this.set(SAID, true).await?;
            let tag = tag(this).await?;
            tracing::error!(
                "{tag} Dropping inbound message: no gateway message handler is installed on this adapter. The adapter \
                 is connected and can send, but every inbound message is discarded."
            );
        }
        return Ok(());
    }
    if event.is_on("allow_gateway_control").await? {
        let read = this.other("gateway.platforms.base:coerce_plaintext_gateway_command");
        read.run("", [&event]).await?;
    }
    // All names below come from the place of the message, so this comes first.
    if this.says("_drop_unresolved", [&event]).await? {
        return Ok(());
    }
    let mut expected = String::new();
    if let Some(about) = event.child("metadata").await?
        && about.is_true().await?
    {
        let chat: Value = about.call("get", ["gateway_session_key"]).await?;
        if is_true(&chat) {
            strip(&shown(&chat)).clone_into(&mut expected);
        }
    }
    // An event for a known chat must not go to another topic.
    if expected.is_empty()
        && this.child("_topic_recovery_fn").await?.is_some()
        && event
            .known_field::<Value>("source.platform.value")
            .await?
            .is_some_and(|app| app == "telegram")
        && event.field::<Value>("source.chat_type").await? == "dm"
    {
        method_in_thread(this, "_apply_topic_recovery", json!([event])).await?;
    }
    let chat: Value = this.call("_event_session_key", [&event]).await?;
    if !expected.is_empty() && chat != expected.as_str() {
        let chat = shown(&chat);
        tracing::warn!(
            "Dropping internally routed event: expected session={expected} derived={chat}"
        );
        return Ok(());
    }
    // An app that reads one message after the other can have parts of the same message before this one.
    let wait = this.other("gateway.session_ingress_burst:burst_gate");
    let is_behind = wait.says("", (this, &event, &chat)).await?;
    if is_busy(this, &chat).await? {
        this.run("_heal_stale_session_lock", [&chat]).await?;
    }
    if is_busy(this, &chat).await? || is_behind {
        return this
            .run("_handle_message_while_active", (event, chat))
            .await;
    }
    start(this, &event, &chat).await
}

/// The adapters that can hold a waiting message: this one, and the one that took its place after a new connection.
async fn owners<'a>(this: &Live<'a>, chat: &Value) -> Result<Vec<Live<'a>>> {
    let mut owners = vec![this.given("self")];
    let Some(gateway) = this.child("gateway_runner").await? else {
        return Ok(owners);
    };
    let find = async {
        let source = this.given("event").part("source").await?;
        gateway.make("_delivery_adapter_for", [source]).await
    };
    match caught(find.await)? {
        Ok(Some(now)) if !now.same(this).await? && !is_busy(&now, chat).await? => owners.push(now),
        Ok(_) => {}
        Err(_) => {
            let tag = tag(this).await?;
            tracing::debug!("{tag} Delivery-adapter lookup failed during pending recovery");
        }
    }
    Ok(owners)
}

/// Logs the error of an answer that goes out at once.
async fn reported(this: &Live<'_>, what: &str, done: Result<()>) -> Result<()> {
    if let Err(error) = caught(done)? {
        let (tag, error) = (tag(this).await?, error.text());
        tracing::error!("{tag} {what} failed: {error}");
    }
    Ok(())
}

/// A message for a chat where the agent works.
async fn while_busy(this: &Live<'_>, chat: &Value) -> Result<()> {
    let event = this.given("event");
    if this.says("_shared_runtime_owns_input", [&event]).await? {
        let join = this.other("gateway.session_ingress_burst:dispatch_busy_burst");
        return join.run("", (this, event, chat)).await;
    }
    let source = event.part("source").await?;
    this.run("_canonicalize", [&source]).await?;
    let command: Value = event.call("get_command", ()).await?;
    let goes_through = this.other("hermes_cli.commands:should_bypass_active_session");
    if goes_through.says("", [&command]).await? {
        let name = shown(&command);
        let ends_work = this.other("hermes_cli.commands:is_interrupt_then_dispatch");
        let answer = async {
            if is_true(&command) && ends_work.says("", [&command]).await? {
                let args = (&event, chat, &command);
                return this.run("_dispatch_active_session_command", args).await;
            }
            let (tag, chat) = (tag(this).await?, shown(chat));
            tracing::debug!("{tag} Command '/{name}' bypassing active-session guard for {chat}");
            this.run("_dispatch_inline_reply", [&event]).await
        };
        let done = answer.await;
        return reported(this, &format!("Command '/{name}' dispatch"), done).await;
    }
    // The agent waits for the answer to a question. If the message waited too, nobody would ever answer.
    if !is_true(&command) && event.is_on("allow_gateway_control").await? {
        let find = this.other("approval.clarify_gateway:get_pending_for_session");
        let about = json!({"include_choice_prompts": true});
        let question = caught(find.make_named("", [chat], about).await)?;
        if question.is_ok_and(|question| question.is_some()) {
            let (tag, chat) = (tag(this).await?, shown(chat));
            tracing::debug!("{tag} Routing message to clarify text-intercept for {chat}");
            let done = this.run("_dispatch_inline_reply", [&event]).await;
            return reported(this, "Clarify text-intercept dispatch", done).await;
        }
    }
    if let Some(handler) = this.child("_busy_session_handler").await?
        && is_handled(this, &handler, &event, chat).await?
    {
        return Ok(());
    }
    wait(this, &event, chat).await
}

/// Gives the message to the gateway, which can keep it or stop the work. `false` leaves the message to the adapter.
async fn is_handled(
    this: &Live<'_>,
    handler: &Live<'_>,
    event: &Live<'_>,
    chat: &Value,
) -> Result<bool> {
    let mut is_handled = match caught(handler.call::<Value>("", (event, chat)).await)? {
        Ok(answer) => is_true(&answer),
        Err(error) => {
            let (tag, error) = (tag(this).await?, error.text());
            tracing::error!("{tag} Busy-session handler failed: {error}");
            // The gateway can have the message already. A second start would answer it two times.
            event.field::<Value>(TAKEN).await? == true
        }
    };
    if is_busy(this, chat).await? {
        return Ok(is_handled);
    }
    // The work ended in the meantime and saw no message. So start what waits now.
    let owners = this.part_of("_pending_recovery_owners", (event, chat));
    let mut waiting = None;
    for owner in owners.await?.items().await? {
        waiting = owner.make("get_pending_message", [chat]).await?;
        if let Some(waiting) = &waiting {
            owner
                .run("_start_session_processing", (waiting, chat))
                .await?;
            break;
        }
    }
    if waiting.is_none() && !is_handled {
        start(this, event, chat).await?;
        is_handled = true;
    }
    Ok(is_handled)
}

/// Keeps a message until the agent ends its work in the chat.
async fn wait(this: &Live<'_>, event: &Live<'_>, chat: &Value) -> Result<()> {
    let waiting = this.part(WAITING).await?;
    // An event of the gateway itself must not mix with the message of a person.
    if event.is_on("internal").await? && waiting.says("__contains__", [chat]).await? {
        return Ok(());
    }
    let kind: Option<Value> = event.known_field("message_type.value").await?;
    let (tag, name) = (tag(this).await?, shown(chat));
    let merge = this.other("gateway.platforms.base:merge_pending_message_event");
    if kind.as_ref().is_some_and(|kind| kind == "photo") {
        tracing::debug!("{tag} Queuing photo follow-up for session {name} without interrupt");
        merge.run("", (waiting, chat, event)).await?;
        return event.set(TAKEN, true).await;
    }
    if this
        .says("_is_queue_text_debounce_candidate", [event])
        .await?
    {
        let seconds: f64 = this.field("_busy_text_debounce_seconds").await?;
        tracing::debug!(
            "{tag} New text message while session {name} is active — debouncing follow-up (busy_text_mode=queue, \
             window={seconds:.2}s)"
        );
        return this.run("_queue_text_debounce", (chat, event)).await;
    }
    tracing::debug!(
        "{tag} New message while session {name} is active — queuing follow-up (no interrupt, will cascade after \
         current turn)"
    );
    let about = json!({"merge_text": kind.is_some_and(|kind| kind == "text")});
    merge.run_named("", (waiting, chat, event), about).await?;
    event.set(TAKEN, true).await
}
