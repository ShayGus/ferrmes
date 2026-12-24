//! The plugins at the end of a conversation. They can write a last message into its chat. It is
//! `gateway/run_shutdown_session_end.py` of Hermes.

use serde_json::{Value, json};

use super::objects::text_of;
use crate::gateway::{
    commands::step::{Step, except, is_a, log_error},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Dict, Items, Tuple},
    },
};

const RESET: &str = "gateway.run_shutdown_session_end:GatewaySessionEndMixin._reset_session_off_loop.<locals>._call";
const FINALIZE: &str = "gateway.run_shutdown_session_end:GatewaySessionEndMixin._finalize_session_off_loop.<locals>._call";
const LIMIT: &str = "_FINALIZE_TIMEOUT_S";

/// A method of the gateway. The work gets the gateway itself.
macro_rules! method {
    ($name:literal, |$runner:ident, $call:ident $(, $param:ident: $type:ty)*| $work:expr) => {
        flow!(concat!("gateway.run_shutdown_session_end:", $name), |$call $(, $param: $type)*| async {
            let $runner = &Live::argument($call, "self");
            $work.await
        })
    };
}

pub(in crate::gateway::life) const RULES: &[Rule] = &[
    method!(
        "GatewaySessionEndMixin._deliver_session_end_messages",
        |runner, call, session_key: Option<String>| async {
            let messages = runner.given("messages");
            if !messages.is_true().await? {
                return Ok(());
            }
            let mut source = Live::optional(call, "source");
            if let (None, Some(key)) = (&source, session_key.as_ref().filter(|key| !key.is_empty()))
                && let Some(target) = runner.make("_shutdown_notification_target", [key]).await?
            {
                source = target.item(0).await?;
            }
            let adapter = match &source {
                Some(source) => runner.make("_delivery_adapter_for", [source]).await?,
                None => None,
            };
            let (Some(source), Some(adapter)) = (source, adapter) else {
                let key = session_key.unwrap_or_else(|| "None".to_owned());
                tracing::info!("Session-end plugin message(s) dropped: no chat for session {key}");
                return Ok(());
            };
            let about = runner
                .make("_thread_metadata_for_source", [&source])
                .await?;
            let Items(messages): Items<Value> =
                runner.function("builtins:list", [messages]).await?;
            for message in messages {
                let chat = text_of(runner, &source.field("chat_id").await?).await?;
                let app = match source.child("platform").await? {
                    Some(platform) => platform.field::<Value>("value").await?,
                    None => "".into(),
                };
                let failed = "Failed to send session-end plugin message to %s:%s: %s";
                runner
                    .call_named::<Value>(
                        "_send_notice_logged",
                        (&adapter, chat, message, app, failed),
                        json!({"metadata": about}),
                    )
                    .await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "GatewaySessionEndMixin._reset_session_off_loop",
        |runner, call, session_key: Value, kwargs: Dict| async {
            let Dict(about) = kwargs;
            let old = about.get("old_session_id").cloned().unwrap_or_default();
            let work = runner
                .callback(RESET, json!({"kwargs": about}), &[])
                .await?;
            let Err(error) = except(in_a_thread(runner, work, &session_key).await)? else {
                return Ok(());
            };
            let old = text_of(runner, &old).await?;
            if is_a(runner, &error, &["builtins:TimeoutError"]).await? {
                let limit = text_of(runner, &runner.field(LIMIT).await?).await?;
                tracing::warn!(
                    "Session reset hooks ({old}) exceeded {limit}s; proceeding without blocking the event loop."
                );
            } else {
                log(
                    runner,
                    &format!("Session reset hooks ({old}) failed"),
                    &error,
                )
                .await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    inner!(RESET, |call, kwargs: Value| async {
        Live::name(call, "hermes_cli.lifecycle:invoke_hook")
            .call_named::<Value>("", ["on_session_reset"], kwargs)
            .await?;
        Ok::<_, HermesError>(())
    }),
    method!(
        "GatewaySessionEndMixin._finalize_session_off_loop",
        |runner,
         call,
         session_id: Value,
         platform: Value,
         reason: Value,
         session_key: Value,
         extra: Dict| async {
            let messages = runner.other("builtins:list").part_of("", ()).await?;
            let Dict(mut about) = extra;
            about.insert("session_id".to_owned(), session_id.clone());
            about.insert("platform".to_owned(), platform);
            about.insert("reason".to_owned(), reason.clone());
            let known = json!({"messages": messages, "kwargs": about});
            let work = runner.callback(FINALIZE, known, &[]).await?;
            if let Err(error) = except(in_a_thread(runner, work, &session_key).await)? {
                let (id, reason) = (
                    text_of(runner, &session_id).await?,
                    text_of(runner, &reason).await?,
                );
                if is_a(runner, &error, &["builtins:TimeoutError"]).await? {
                    let limit = text_of(runner, &runner.field(LIMIT).await?).await?;
                    tracing::warn!(
                        "Session finalize hooks ({id}, reason={reason}) exceeded {limit}s; proceeding without blocking \
                         the event loop (the worker thread is left to finish on its own)."
                    );
                } else {
                    let text = format!("Session finalize hooks ({id}, reason={reason}) failed");
                    log(runner, &text, &error).await?;
                }
            }
            // The thread can still write into the first list.
            runner.function::<Value>("builtins:list", [messages]).await
        }
    ),
    inner!(FINALIZE, |call, kwargs: Value| async {
        let messages = Live::argument(call, "messages");
        let ended = messages
            .other("hermes_cli.lifecycle:finalize_session")
            .make_named("", (), kwargs)
            .await?;
        let texts = messages
            .made_by("hermes_cli.lifecycle:session_end_messages", [ended])
            .await?;
        messages.call::<Value>("extend", [texts]).await?;
        Ok::<_, HermesError>(())
    }),
];

/// Runs the work in a thread with the settings of the profile, but not longer than the time limit.
async fn in_a_thread(runner: &Live<'_>, work: Option<Live<'_>>, key: &Value) -> Step<()> {
    let scope = runner.part("_run_release_in_profile_scope").await?;
    let nothing = Tuple { items: [(); 0] };
    let work = runner
        .later("_run_housekeeping_in_executor", (scope, work, nothing, key))
        .await?;
    let limit = json!({"timeout": runner.field::<Value>(LIMIT).await?});
    runner
        .other("gateway.run_shutdown_session_end:asyncio.wait_for")
        .call_named::<Value>("", [work], limit)
        .await?;
    Ok(())
}

async fn log(runner: &Live<'_>, text: &str, error: &HermesError) -> Step<()> {
    let module = "gateway.run_shutdown_session_end";
    log_error(runner, module, "debug", text, error).await
}
