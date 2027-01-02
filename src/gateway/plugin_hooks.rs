//! Gateway-level dispatch for plugin and hook extension points:
//! `pre_gateway_dispatch`, `post_gateway_admission`, `pre_command`, `command:<name>`,
//! and `gateway_platform_event`.
//!
//! Ported from `gateway/run_inbound_hooks.py`, `gateway/run_inbound_consumer.py`,
//! `gateway/session_commands.py`, and `gateway/run_adapters.py` of Hermes Agent v1.0.8
//! (MIT, see test-kit/HERMES-LICENSE).

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex, PoisonError},
    thread,
    time::UNIX_EPOCH,
};

use ferrmes_channels::{MessageEvent, RawMessage, Recipient, SessionSource};
use ferrmes_plugins::{AdapterSendOutcome, PostAdmissionResult, PreCommandCall, PreDispatchResult};
use ferrmes_types::{
    AssistantMessage, Content, Message, NewMessage, OtherMessage, Role, SessionId, SystemMessage,
    UserMessage,
};
use serde_json::{Map, Value, json};
use tokio::{
    runtime::Handle,
    sync::{mpsc, oneshot},
    task::spawn_blocking,
};
use tracing::{debug, warn};

use super::{Gateway, plugins};

/// Maximum queued `pre_command` deliveries per local session (`_PRE_COMMAND_PENDING` in Hermes).
const PRE_COMMAND_PENDING: usize = 32;

/// Outcome of `pre_command` + `command:<canonical>` hooks on a gateway chat-app command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum CommandHookOutcome {
    Continue,
    Deny(String),
    Handled(Option<String>),
    Rewrite(String),
}

struct LocalPreCommand {
    home: PathBuf,
    call: PreCommandCall,
    done: oneshot::Sender<()>,
}

static LOCAL_PRE_COMMAND_QUEUES: LazyLock<Mutex<HashMap<String, mpsc::Sender<LocalPreCommand>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Whether any loaded plugin for `home` registered a callback for `hook`.
/// Returns `false` when Python is not running in this process.
pub(super) fn has_hook(home: &Path, hook: &str) -> bool {
    let Some(loader) = plugins::loader() else {
        return false;
    };
    loader.has_hook(home, hook).unwrap_or(false)
}

/// Serializes `SessionSource` to match Hermes `SessionSource.to_dict()`.
pub(super) fn serialize_source(source: &SessionSource) -> Value {
    json!({
        "platform": source.platform.as_str(),
        "chat_id": source.chat_id,
        "chat_name": source.chat_name,
        "chat_type": source.chat_kind.as_str(),
        "user_id": source.user_id,
        "user_name": source.user_name,
        "thread_id": source.thread_id,
        "chat_topic": source.chat_topic,
        "is_bot": source.is_bot,
        "message_id": source.message_id,
        "profile": source.relay.as_ref().and_then(|relay| relay.profile.as_deref()),
    })
}

fn serialize_event(event: &MessageEvent) -> Value {
    let media_urls: Vec<String> = event
        .attachments
        .iter()
        .map(|attachment| attachment.path.to_string_lossy().into_owned())
        .collect();
    let media_types: Vec<&str> = event
        .attachments
        .iter()
        .map(|attachment| attachment.media_type.as_str())
        .collect();
    let timestamp = event
        .timestamp
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_secs_f64());
    let raw_message = match &event.raw {
        RawMessage::Json(value) => value.clone(),
        RawMessage::Form(form) => json!(form),
        RawMessage::None => Value::Null,
    };
    json!({
        "text": event.text,
        "message_type": event.kind.as_str(),
        "source": serialize_source(&event.source),
        "message_id": if event.message_id.is_empty() { Value::Null } else { Value::String(event.message_id.clone()) },
        "media_urls": media_urls,
        "media_types": media_types,
        "timestamp": timestamp,
        "reply_to_message_id": event.reply_to.as_ref().and_then(|reply| reply.message_id.as_deref()),
        "raw_message": raw_message,
        "allow_gateway_control": event.allow_gateway_control,
        "internal": false,
    })
}

fn build_send_callback(
    gateway: Arc<Gateway>,
    runtime: Handle,
    is_relay_event: bool,
) -> ferrmes_plugins::AdapterSendFn {
    Box::new(
        move |platform: &str,
              chat_id: &str,
              content: &str,
              reply_to: Option<&str>,
              metadata_json: Option<&str>| {
            let bots = gateway.bots.all();
            let bot = bots
                .iter()
                .find(|bot| bot.name() == platform)
                .or_else(|| {
                    is_relay_event
                        .then(|| bots.iter().find(|bot| bot.name() == "relay"))
                        .flatten()
                })
                .cloned();
            let Some(channel) = bot.and_then(|bot| bot.channel()) else {
                return AdapterSendOutcome {
                    success: false,
                    message_id: None,
                    error: Some(format!("platform '{platform}' is not connected")),
                };
            };
            let parsed_meta = metadata_json
                .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
                .and_then(|value| value.as_object().cloned())
                .unwrap_or_default();
            let thread_id = parsed_meta
                .get("thread_id")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let mut metadata = parsed_meta;
            if is_relay_event && !metadata.contains_key("platform") {
                metadata.insert("platform".to_owned(), Value::String(platform.to_owned()));
            }
            let to = Recipient {
                chat_id: chat_id.to_owned(),
                thread_id,
                reply_to: reply_to.map(str::to_owned),
                metadata,
                ..Recipient::default()
            };
            match runtime.block_on(channel.send(&to, content)) {
                Ok(sent) => AdapterSendOutcome {
                    success: true,
                    message_id: sent.message_id,
                    error: None,
                },
                Err(problem) => AdapterSendOutcome {
                    success: false,
                    message_id: None,
                    error: Some(problem.text),
                },
            }
        },
    )
}

fn build_append_callback(
    gateway: Arc<Gateway>,
    runtime: Handle,
) -> ferrmes_plugins::TranscriptAppendFn {
    Box::new(move |session_id: &str, message_json: &str| {
        let parsed: Value = serde_json::from_str(message_json)
            .map_err(|error| format!("invalid transcript message JSON: {error}"))?;
        let role_str = parsed.get("role").and_then(Value::as_str).unwrap_or("user");
        let content_str = parsed
            .get("content")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let body = match role_str {
            "user" => Message::User(UserMessage::new(Content::from(content_str))),
            "system" => Message::System(SystemMessage::new(Content::from(content_str))),
            "assistant" => Message::Assistant(Box::new(AssistantMessage {
                content: Content::from(content_str),
                ..AssistantMessage::default()
            })),
            other => Message::Other(Box::new(OtherMessage::new(
                Role::from(other),
                Content::from(content_str),
            ))),
        };
        let message = NewMessage::from(body);
        let session = SessionId::new(session_id).map_err(|error| error.to_string())?;
        runtime
            .block_on(gateway.storage.write(move |store| {
                store.append(&session, &message)?;
                Ok(())
            }))
            .map_err(|error| error.log_message())
    })
}

/// Runs `pre_gateway_dispatch` for one inbound `MessageEvent`.
///
/// Fails open on any error, returning `PreDispatchResult::Allow`.
pub(super) async fn pre_gateway_dispatch(
    gateway: &Arc<Gateway>,
    event: &MessageEvent,
) -> PreDispatchResult {
    let Some(loader) = plugins::loader() else {
        return PreDispatchResult::Allow;
    };
    let home = gateway.home.path();
    let event_json = serialize_event(event).to_string();
    let bots = gateway.bots.all();
    let mut platforms: Vec<String> = bots.iter().map(|bot| bot.name().to_owned()).collect();
    let event_platform = event.source.platform.as_str().to_owned();
    if !platforms.contains(&event_platform) {
        platforms.push(event_platform);
    }
    let runtime = Handle::current();
    let on_send = build_send_callback(
        Arc::clone(gateway),
        runtime.clone(),
        event.source.relay.is_some(),
    );
    let on_append = build_append_callback(Arc::clone(gateway), runtime);

    match loader
        .pre_gateway_dispatch(home, &event_json, &platforms, on_send, on_append)
        .await
    {
        Ok(result) => result,
        Err(error) => {
            warn!(target: "gateway.run", "pre_gateway_dispatch invocation failed: {error}");
            PreDispatchResult::Allow
        }
    }
}

/// Runs `post_gateway_admission` for one admitted inbound message.
///
/// Fails open on any error, returning `PostAdmissionResult::Continue`.
pub(super) async fn post_gateway_admission(
    home: &Path,
    session_key: &str,
    event: &MessageEvent,
) -> PostAdmissionResult {
    let Some(loader) = plugins::loader() else {
        return PostAdmissionResult::Continue;
    };
    let source_json = serialize_source(&event.source).to_string();
    match loader
        .post_gateway_admission(
            home,
            session_key,
            event.source.platform.as_str(),
            &source_json,
            &event.message_id,
            &event.text,
        )
        .await
    {
        Ok(result) => result,
        Err(error) => {
            warn!(
                target: "gateway.run_inbound_consumer",
                "post_gateway_admission failed; continuing with the agent turn: {error}"
            );
            PostAdmissionResult::Continue
        }
    }
}

/// Runs `pre_command` (observer) and `command:<canonical>` (interceptor) hooks on a gateway command.
pub(super) async fn run_gateway_command_hooks(
    home: &Path,
    event: &MessageEvent,
    session_key: &str,
    raw_command: &str,
    canonical: &str,
    raw_args: &str,
) -> CommandHookOutcome {
    let Some(loader) = plugins::loader() else {
        return CommandHookOutcome::Continue;
    };
    let home = home.to_owned();
    let platform = event.source.platform.as_str().to_owned();
    let user_id = event.source.user_id.clone();
    let raw_command_owned = raw_command.to_owned();
    let canonical_owned = canonical.to_owned();
    let raw_args_owned = raw_args.trim().to_owned();
    let session_key_owned = session_key.to_owned();

    let work = spawn_blocking(move || {
        let call = PreCommandCall {
            surface: "gateway".to_owned(),
            command: canonical_owned.clone(),
            alias_used: raw_command_owned.clone(),
            args_raw: raw_args_owned.clone(),
            session_key: session_key_owned,
            platform: platform.clone(),
        };
        if let Err(error) = loader.fire_pre_command(&home, &call) {
            debug!(target: "gateway.run", "pre_command hook dispatch failed (non-fatal): {error}");
        }

        let mut ctx = Map::new();
        ctx.insert("platform".to_owned(), Value::String(platform));
        ctx.insert(
            "user_id".to_owned(),
            user_id.map_or(Value::Null, Value::String),
        );
        ctx.insert("command".to_owned(), Value::String(canonical_owned.clone()));
        ctx.insert(
            "raw_command".to_owned(),
            Value::String(raw_command_owned.clone()),
        );
        ctx.insert("args".to_owned(), Value::String(raw_args_owned.clone()));
        ctx.insert("raw_args".to_owned(), Value::String(raw_args_owned));

        let event_name = format!("command:{canonical_owned}");
        let results = match loader.send_to_hooks_collect(&home, &event_name, &ctx) {
            Ok(results) => results,
            Err(error) => {
                debug!(
                    target: "gateway.run",
                    "command:{canonical_owned} hook dispatch failed (non-fatal): {error}"
                );
                return CommandHookOutcome::Continue;
            }
        };

        for result in results {
            let Some(obj) = result.as_object() else {
                continue;
            };
            let decision = obj
                .get("decision")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            let message = obj
                .get("message")
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty())
                .map(str::to_owned);
            match decision.as_str() {
                "deny" => {
                    return CommandHookOutcome::Deny(message.unwrap_or_else(|| {
                        format!("Command `/{raw_command_owned}` was blocked by a hook.")
                    }));
                }
                "handled" => return CommandHookOutcome::Handled(message),
                "rewrite" => {
                    let new_cmd = obj
                        .get("command_name")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .trim()
                        .trim_start_matches('/');
                    if !new_cmd.is_empty() {
                        let new_args = obj
                            .get("raw_args")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .trim();
                        let text = if new_args.is_empty() {
                            format!("/{new_cmd}")
                        } else {
                            format!("/{new_cmd} {new_args}")
                        };
                        return CommandHookOutcome::Rewrite(text);
                    }
                }
                _ => {}
            }
        }
        CommandHookOutcome::Continue
    });

    work.await.unwrap_or(CommandHookOutcome::Continue)
}

/// Queues `pre_command` for a local CLI session in strict per-session arrival order (max 32 pending).
///
/// Returns `Some(done_rx)` when queued, or `None` when the per-session cap is reached or no Python loader exists.
pub(super) fn queue_local_pre_command(
    home: &Path,
    session_id: &str,
    canonical: &str,
    alias: &str,
    args_raw: &str,
) -> Option<oneshot::Receiver<()>> {
    let loader = plugins::loader()?;
    let (done_tx, done_rx) = oneshot::channel();
    let item = LocalPreCommand {
        home: home.to_owned(),
        call: PreCommandCall {
            surface: "cli".to_owned(),
            command: canonical.to_owned(),
            alias_used: alias.to_owned(),
            args_raw: args_raw.to_owned(),
            session_key: session_id.to_owned(),
            platform: "cli".to_owned(),
        },
        done: done_tx,
    };

    let mut queues = LOCAL_PRE_COMMAND_QUEUES
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let sender = if let Some(tx) = queues.get(session_id)
        && !tx.is_closed()
    {
        tx.clone()
    } else {
        let (tx, mut rx) = mpsc::channel::<LocalPreCommand>(PRE_COMMAND_PENDING);
        let key = session_id.to_owned();
        tokio::spawn(async move {
            while let Some(next) = rx.recv().await {
                let (finished_tx, finished_rx) = oneshot::channel();
                let home = next.home;
                let call = next.call;
                let spawned = thread::Builder::new()
                    .name("hermes-pre-command".to_owned())
                    .spawn(move || {
                        if let Err(error) = loader.fire_pre_command(&home, &call) {
                            debug!(
                                target: "gateway.session_commands",
                                "pre_command delivery failed: {error}"
                            );
                        }
                        finished_tx.send(()).ok();
                    });
                match spawned {
                    Ok(_) => {
                        drop(finished_rx.await);
                    }
                    Err(error) => {
                        warn!(
                            target: "gateway.session_commands",
                            "pre_command delivery skipped: {error}"
                        );
                    }
                }
                next.done.send(()).ok();
            }
            let mut queues = LOCAL_PRE_COMMAND_QUEUES
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if queues.get(&key).is_some_and(mpsc::Sender::is_closed) {
                queues.remove(&key);
            }
        });
        queues.insert(session_id.to_owned(), tx.clone());
        tx
    };
    drop(queues);

    match sender.try_send(item) {
        Ok(()) => Some(done_rx),
        Err(mpsc::error::TrySendError::Full(_)) => {
            warn!(
                target: "gateway.session_commands",
                "pre_command for /{canonical} dropped: {PRE_COMMAND_PENDING} deliveries already queued for this session"
            );
            None
        }
        Err(mpsc::error::TrySendError::Closed(_)) => None,
    }
}

/// Fires `pre_command` for a local CLI command and waits for it to finish before executing the command.
pub(super) async fn await_local_pre_command(
    home: &Path,
    session_id: &str,
    canonical: &str,
    alias: &str,
    args_raw: &str,
) {
    if let Some(done) = queue_local_pre_command(home, session_id, canonical, alias, args_raw) {
        drop(done.await);
    }
}

/// Fires `gateway_platform_event` on a blocking thread.
pub(super) fn fire_platform_event(home: &Path, event: &Value) {
    let Some(loader) = plugins::loader() else {
        return;
    };
    let json = event.to_string();
    if let Err(error) = loader.fire_gateway_platform_event(home, &json) {
        debug!(target: "gateway.run_adapters", "gateway_platform_event hook dispatch failed: {error}");
    }
}

/// Resolves a typed command name or alias (leading `/` optional, `_` = `-`) to its canonical Hermes command name.
///
/// Exact match with `_COMMAND_LOOKUP` in `hermes_cli/commands.py` of Hermes Agent v1.0.8.
pub(super) fn resolve_canonical_command(name: &str) -> Option<&'static str> {
    let normalized = name
        .trim()
        .trim_start_matches('/')
        .to_ascii_lowercase()
        .replace('_', "-");
    Some(match normalized.as_str() {
        "agents" | "tasks" => "agents",
        "approvals" => "approvals",
        "approve" => "approve",
        "autoprune" => "autoprune",
        "backup" => "backup",
        "bg" => "bg",
        "billing" => "billing",
        "blueprint" | "bp" => "blueprint",
        "branch" | "fork" => "branch",
        "browser" => "browser",
        "btw" => "btw",
        "bundles" => "bundles",
        "busy" => "busy",
        "clear" => "clear",
        "compress" | "compact" => "compress",
        "config" => "config",
        "context" | "ctx" => "context",
        "copy" => "copy",
        "cron" => "cron",
        "curator" => "curator",
        "debug" => "debug",
        "deny" => "deny",
        "diff" => "diff",
        "discard" => "discard",
        "fast" => "fast",
        "footer" => "footer",
        "goal" => "goal",
        "handoff" => "handoff",
        "help" => "help",
        "history" => "history",
        "image" => "image",
        "init" => "init",
        "insights" => "insights",
        "journey" | "learning" | "memory-graph" => "journey",
        "kanban" => "kanban",
        "learn" => "learn",
        "login" => "login",
        "loop" => "loop",
        "mcp" => "mcp",
        "memory" => "memory",
        "moa" => "moa",
        "model" => "model",
        "mute" => "mute",
        "new" | "reset" => "new",
        "palette" => "palette",
        "paste" => "paste",
        "pause" => "pause",
        "personality" => "personality",
        "pet" => "pet",
        "plan" => "plan",
        "platforms" => "platforms",
        "plugins" => "plugins",
        "profile" => "profile",
        "prompt" | "compose" => "prompt",
        "queue" | "q" => "queue",
        "quit" | "exit" => "quit",
        "reasoning" => "reasoning",
        "redraw" => "redraw",
        "refine" => "refine",
        "reload" => "reload",
        "restart" => "restart",
        "resume" => "resume",
        "retry" => "retry",
        "review" => "review",
        "rewind" => "rewind",
        "rollback" => "rollback",
        "save" => "save",
        "sethome" => "sethome",
        "skills" => "skills",
        "skin" => "skin",
        "status" => "status",
        "statusbar" | "sb" => "statusbar",
        "steer" | "s" => "steer",
        "stop" => "stop",
        "suggestions" | "suggest" => "suggestions",
        "timestamps" | "ts" => "timestamps",
        "title" => "title",
        "tools" => "tools",
        "toolsets" => "toolsets",
        "topic" => "topic",
        "undo" => "undo",
        "update" => "update",
        "usage" => "usage",
        "verbose" => "verbose",
        "version" | "v" => "version",
        "voice" => "voice",
        "wake" => "wake",
        "whoami" => "whoami",
        "worktree" => "worktree",
        "yolo" => "yolo",
        "start" => "start",
        _ => return None,
    })
}
