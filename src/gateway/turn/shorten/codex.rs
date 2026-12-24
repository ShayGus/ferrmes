//! The model of a Codex server has the chat on that server. So the server makes the chat shorter, and the agent stays.

use serde_json::{Value, json};

use super::{
    super::tools::{or_nothing, some},
    main_file,
};
use crate::gateway::{
    access::{
        ask::{Done, except, is_a, must},
        dictionary::Dictionary,
    },
    busy::{NONE, fields, made, partial},
    commands::loose::grouped,
    python::str_of,
    rules::{Rule, live::Live, values::Object},
};

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_turn_hygiene:GatewayTurnHygieneMixin._hmwa_hygiene_codex_compaction",
        |call, session_key: Value| async {
            let run = Live::argument(call, "self");
            let settings = Live::argument(call, "hs");
            let mut mode = "native".to_owned();
            if let Some(data) = super::settings::as_dict(&settings).await? {
                let rules: Value = data.call("get", ["compression"]).await?;
                let rules = Dictionary::or_empty(Some(&rules));
                if let Some(own) = rules.some("codex_app_server_auto") {
                    mode = str_of(own);
                }
            }
            let session: Value = Live::argument(call, "session_entry")
                .field("session_id")
                .await?;
            let (most, pause): (f64, f64) = fields(
                &settings,
                &["total_ceiling_seconds", "failure_cooldown_seconds"],
            )
            .await?;
            let tokens: i64 = Live::argument(call, "plan").field("approx_tokens").await?;
            let named = json!({
                "auto_mode": mode,
                "history": Object::argument("history"),
                "approx_tokens": tokens,
                "timeout_seconds": most,
                "failure_cooldown_seconds": pause,
            });
            let work = run.other(main_file!("run_codex_hygiene_compaction"));
            let end: String = work
                .call_named("", (&run, session_key, &session), named)
                .await?;
            tracing::info!(
                "Session hygiene (codex app-server): {end} (session={}, mode={mode}, ~{} tokens)",
                str_of(&session),
                grouped(tokens)
            );
            Ok(())
        }
    )
    .keeps(&["hs", "plan", "history", "session_entry", "_hyg_runtime"]),
    turn!(
        "gateway.run:run_codex_hygiene_compaction",
        |call,
         session_key: Value,
         session_id: Value,
         auto_mode: Value,
         approx_tokens: Value,
         timeout_seconds: f64,
         failure_cooldown_seconds: f64| async {
            let mode = Some(or_nothing(&auto_mode).to_lowercase());
            let mode = mode.filter(|mode| ["hermes", "off"].contains(&mode.as_str()));
            let mode = mode.unwrap_or_else(|| "native".to_owned());
            if mode != "hermes" {
                return Ok(format!("skipped:mode={mode}"));
            }
            let gateway = Live::argument(call, "gateway");
            let find = main_file!("_cached_agent_for_hygiene");
            let Some(agent) = gateway.made_by(find, (&gateway, &session_key)).await? else {
                return Ok("skipped:no-cached-agent".to_owned());
            };
            let starts = gateway.other(main_file!("_AGENT_PENDING_SENTINEL"));
            if agent.same(&starts).await? {
                return Ok("skipped:no-cached-agent".to_owned());
            }
            if agent.child("_codex_session").await?.is_none() {
                return Ok("skipped:no-live-thread".to_owned());
            }
            let compressor = agent.child("context_compressor").await?;
            let before = count(compressor.as_ref()).await?;
            let named = json!({
                "approx_tokens": approx_tokens,
                "task_id": task_of(&session_id),
                "trigger": "gateway_hygiene",
            });
            let history = Object::argument("history");
            let work = start(&agent, (history, ""), named).await?;
            if let Some(keep) = gateway.method("_track_deferred_agent_worker").await? {
                keep.call::<()>("", (&work, &agent)).await?;
            }
            let shield = made("asyncio:shield", &[&work]);
            let args = (shield, timeout_seconds.max(1.0));
            let done = gateway.made_by("asyncio:wait_for", args).await;
            let session = str_of(&session_id);
            if let Err(error) = except(done)? {
                if !is_a(&gateway, &error, &["builtins:TimeoutError"]).await? {
                    let error = error.text();
                    tracing::warn!(
                        "Session hygiene: codex app-server thread compaction for session {session} failed: {error}"
                    );
                    return Ok(format!("failed:{error}"));
                }
                // The worker goes on. A pause keeps the next turn away from a server that hangs.
                if failure_cooldown_seconds >= 0.0 {
                    let save = main_file!("_record_hygiene_cooldown");
                    let reason = "codex app-server thread compaction timed out";
                    let args = (&gateway, &session_id, failure_cooldown_seconds, reason);
                    gateway.function::<()>(save, args).await?;
                }
                tracing::warn!(
                    "Session hygiene: codex app-server thread compaction for session {session} timed out after \
                     {timeout_seconds:.1}s; continuing without compaction"
                );
                return Ok("failed:timeout".to_owned());
            }
            if count(compressor.as_ref()).await? <= before {
                return Ok("failed:no-boundary".to_owned());
            }
            let forget = main_file!("_reset_hygiene_failure_streak");
            gateway
                .function::<()>(forget, (&gateway, &session_key))
                .await?;
            Ok("compacted".to_owned())
        }
    )
    .keeps(&["gateway", "history"]),
];

/// How many times the agent made its chat shorter.
async fn count(compressor: Option<&Live<'_>>) -> Done<i64> {
    let Some(compressor) = compressor else {
        return Ok(0);
    };
    let count = compressor.known_field("compression_count").await?;
    Ok(count.unwrap_or_default())
}

/// The agent keeps some notes for each chat under this name.
pub(super) fn task_of(session: &Value) -> Value {
    match some(session) {
        Some(session) => session.clone(),
        None => "default".into(),
    }
}

/// The agent makes the chat shorter in another thread, which has the settings of this profile. The threads for the
/// normal work of agents stay free.
pub(super) async fn start<'a>(
    agent: &Live<'a>,
    args: (impl serde::Serialize, &str),
    named: Value,
) -> Done<Live<'a>> {
    let work = agent.part("_compress_context").await?;
    let work = partial(agent, (work, args.0, args.1), named).await?;
    let settings = must(agent.made_by("contextvars:copy_context", NONE).await?)?;
    let enter = settings.part("run").await?;
    let threads = must(agent.made_by("asyncio:get_running_loop", NONE).await?)?;
    let work = threads.later("run_in_executor", (Value::Null, enter, work));
    must(work.await?)
}
