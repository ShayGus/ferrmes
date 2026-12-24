//! The first round of the calls that get the messages, after a start or a new connection.
//!
//! A first start of the bot needs a good answer of Telegram, or the start fails and Hermes tries again with a new
//! adapter. A later start can end without one, because the way back goes on by itself.

use serde_json::{Value, json};

use super::{
    ADAPTER, Done,
    adapter::Adapter,
    polling::{ENDED, IS_BROKEN},
    recovery::error_of,
    tasks::{event_loop, is_running, with_limit},
};
use crate::gateway::{
    access::ask::is_a,
    delivery::caught,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, for_python, inner},
        values::{Object, Truth},
    },
};

const FIRST_ERROR: &str = "plugins.platforms.telegram.adapter:TelegramAdapter._start_polling_resilient.<locals>._strict_error_callback";
const LATER_ERROR: &str = "plugins.platforms.telegram.adapter:TelegramAdapter._start_polling_mode.<locals>._polling_error_callback";
/// Whether the first round still waits for its first answer.
const IS_FIRST: &str = "strict_gate_open";

fn os_error(text: &str) -> HermesError {
    HermesError::new("builtins:OSError", text)
}

/// What a first start waits for.
struct First<'a> {
    /// The first error of the calls, in a list.
    errors: Live<'a>,
    has_error: Live<'a>,
    state: Live<'a>,
}

impl<'a> Adapter<'a> {
    async fn is_fault(&self, error: &HermesError) -> Done<bool> {
        self.it
            .call::<Truth>("_looks_like_network_error", [error])
            .await
            .map(|is_it| is_it.0)
    }

    /// Whether another program gets the messages of this bot.
    async fn is_conflict(&self, error: &HermesError) -> Done<bool> {
        self.it
            .call::<Truth>("_looks_like_polling_conflict", [error])
            .await
            .map(|is_it| is_it.0)
    }

    /// The text of an error without the token. `proxy` hides a login in the address of a proxy too.
    pub(super) async fn redacted(&self, error: &HermesError, proxy: Option<Value>) -> Done<String> {
        let args: Vec<Value> = std::iter::once(json!(error)).chain(proxy).collect();
        self.it
            .function(&format!("{ADAPTER}:_redact_telegram_error_text"), args)
            .await
    }

    /// Takes an old webhook away. With one, Telegram gives no messages to these calls.
    async fn take_webhook_away(&self, is_first: bool) -> Done<bool> {
        let near = &self.it;
        if !near
            .known_field::<Truth>("_bot")
            .await?
            .is_some_and(|bot| bot.0)
        {
            return Ok(false);
        }
        let Some(method) = near.child("_bot.delete_webhook").await? else {
            return Ok(true);
        };
        if !near
            .function::<bool>("builtins:callable", [&method])
            .await?
        {
            return Ok(true);
        }
        let work = async {
            let work = method
                .later_named("", (), json!({"drop_pending_updates": false}))
                .await?;
            with_limit(near, work, "_UPDATER_START_TIMEOUT", json!({})).await
        };
        let Err(error) = caught(work.await)? else {
            return Ok(true);
        };
        if !self.is_fault(&error).await? {
            return Err(error);
        }
        if is_first {
            let text = "Telegram deleteWebhook did not complete during initial connect";
            return Err(os_error(text).because(&error));
        }
        let shown = self.redacted(&error, None).await?;
        tracing::warn!(
            "[{}] deleteWebhook failed with a recoverable network error; continuing to polling so getUpdates/retry \
             can recover: {shown}",
            self.name()
        );
        near.set(IS_BROKEN, true).await?;
        Ok(false)
    }

    /// Waits for the first good answer of the round or for its first error.
    async fn wait_for_first(
        &self,
        news: &Live<'a>,
        has_error: &Live<'a>,
        errors: &Live<'a>,
    ) -> Done<()> {
        let near = &self.it;
        let soon = async |event: &Live<'a>| {
            let wait = event.later("wait", ()).await?;
            near.other("asyncio:ensure_future")
                .later("", [wait])
                .await?
                .ok_or_else(for_python)
        };
        let waits = [soon(news).await?, soon(has_error).await?];
        let first = async {
            let named = json!({"return_when": Object::name("asyncio:FIRST_COMPLETED")});
            let both = near
                .other("asyncio:wait")
                .later_named("", [&waits], named)
                .await?;
            with_limit(near, both, "_INITIAL_POLLING_PROGRESS_TIMEOUT", json!({}))
                .await
                .map(drop)
        };
        let result = first.await;
        for wait in &waits {
            if is_running(Some(wait)).await? {
                wait.call::<Value>("cancel", ()).await?;
            }
        }
        let end = near.other("asyncio:gather");
        end.call_named::<()>("", &waits, json!({"return_exceptions": true}))
            .await?;
        if let Err(error) = result {
            if error.is_cancel() || !is_a(near, &error, &["builtins:TimeoutError"]).await? {
                return Err(error);
            }
            let most: f64 = near
                .other(&format!("{ADAPTER}:_INITIAL_POLLING_PROGRESS_TIMEOUT"))
                .field("")
                .await?;
            let text = format!(
                "Telegram getUpdates made no progress within {most:.0}s during initial connect — failing startup so \
                 the gateway retries with a fresh adapter (#67498)"
            );
            return Err(os_error(&text).because(&error));
        }
        if news.call::<Truth>("is_set", ()).await?.0 {
            return Ok(());
        }
        let errors: Vec<HermesError> = near.function("builtins:list", [errors]).await?;
        let Some(error) = errors.first() else {
            return Err(os_error(
                "Telegram getUpdates did not become ready during initial connect",
            ));
        };
        let shown = self.redacted(error, None).await?;
        let text = format!(
            "Telegram polling errored before first getUpdates success during initial connect: {shown}"
        );
        Err(os_error(&text).because(error))
    }

    /// Starts the calls. `false` means that the way back starts them later.
    async fn start_first_round(
        &self,
        forgets_old: &Value,
        on_error: Option<Live<'a>>,
        is_first: bool,
    ) -> Done<bool> {
        let near = &self.it;
        if self.is_ending().await? {
            return Ok(false);
        }
        let is_there = async |path: &str| {
            Ok::<_, HermesError>(
                near.known_field::<Truth>(path)
                    .await?
                    .is_some_and(|value| value.0),
            )
        };
        if !is_there("_app").await? || !is_there("_app.updater").await? {
            let text = "Telegram application/updater not initialized";
            return Err(HermesError::new("builtins:RuntimeError", text));
        }
        let new = async |name: &str| near.other(name).part_of("", ()).await;
        let first = if is_first {
            let state = new("builtins:dict").await?;
            state.put("", IS_FIRST, true).await?;
            Some(First {
                errors: new("builtins:list").await?,
                has_error: new("asyncio:Event").await?,
                state,
            })
        } else {
            None
        };
        let work = async {
            let told = match &first {
                Some(first) => {
                    let known = json!({
                        "state": first.state, "strict_error": first.errors, "strict_error_event": first.has_error,
                        "error_callback": on_error, "loop": event_loop(near).await?,
                    });
                    near.callback(FIRST_ERROR, known, &["error"]).await?
                }
                None => None,
            };
            let named = json!({
                "drop_pending_updates": forgets_old,
                "error_callback": if is_first { &told } else { &on_error },
                "abandon_app_on_timeout": is_first,
                // A first start looks itself whether the round works.
                "schedule_verifier": !is_first,
            });
            let round = near
                .part_of_named("_start_polling_once", [near.part("_app").await?], named)
                .await?;
            if let Some(First {
                errors,
                has_error,
                state,
            }) = &first
            {
                let news = round.item(1).await?.ok_or_else(for_python)?;
                near.call::<()>("_await_cold_start_readiness", (news, has_error, errors))
                    .await?;
                // From now on an error starts the way back.
                state.put("", IS_FIRST, false).await?;
                near.set("_polling_error_callback_ref", &on_error).await?;
            }
            Ok(())
        };
        let Err(error) = caught(work.await)? else {
            return Ok(true);
        };
        if is_a(near, &error, &[ENDED]).await? || self.is_ending().await? {
            return Ok(false);
        }
        if is_first {
            return Err(error);
        }
        if self.is_conflict(&error).await? {
            let shown = self.redacted(&error, None).await?;
            tracing::warn!(
                "[{}] Telegram polling bootstrap conflict; gateway stays alive while conflict retry runs: {shown}",
                self.name()
            );
            let work = near.later("_handle_polling_conflict", [error]).await?;
            near.call::<()>("_spawn_polling_recovery", (event_loop(near).await?, work))
                .await?;
            return Ok(false);
        }
        if self.is_fault(&error).await? {
            let reason = json!({"reason": "polling bootstrap"});
            near.call_named::<()>("_schedule_polling_recovery", [error], reason)
                .await?;
            return Ok(false);
        }
        Err(error)
    }

    async fn start_calls(&self, again: &Truth) -> Done<()> {
        let near = &self.it;
        let named = json!({"require_success": !again.0});
        near.call_named::<Value>("_delete_webhook_best_effort", (), named)
            .await?;
        let known = json!({"self": near, "loop": event_loop(near).await?});
        let on_error = near.callback(LATER_ERROR, known, &["error"]).await?;
        near.set("_polling_error_callback_ref", &on_error).await?;
        let forgets_old: Value = near
            .call_named(
                "_cold_boot_drop_pending",
                (),
                json!({"is_reconnect": again.0}),
            )
            .await?;
        let named = json!({"drop_pending_updates": forgets_old, "error_callback": on_error, "require_progress": !again.0});
        if !near
            .call_named::<Truth>("_start_polling_resilient", (), named)
            .await?
            .0
        {
            tracing::warn!(
                "[{}] Connected in degraded Telegram mode: gateway is alive, polling will be retried in the background",
                self.name()
            );
        }
        Ok(())
    }

    /// An error of the library while it gets the messages.
    async fn take_error(&self, error: HermesError, event_loop: &Live<'a>) -> Done<()> {
        let near = &self.it;
        if self.is_ending().await? || near.call::<Truth>("_recovery_in_flight", ()).await?.0 {
            return Ok(());
        }
        let own: String = near.field("name").await?;
        let shown = async |error: &HermesError| {
            let proxy = near
                .known_field("_ptb_proxy_url")
                .await?
                .unwrap_or_default();
            self.redacted(error, Some(proxy)).await
        };
        let work = if self.is_conflict(&error).await? {
            // The library must stop its own tries first. Two of them at the same time are a new conflict.
            near.call::<()>("_disarm_ptb_retry_loop", ()).await?;
            near.later("_handle_polling_conflict", [error]).await?
        } else if self.is_fault(&error).await? {
            tracing::warn!(
                "[{own}] Telegram network error, scheduling reconnect: {}",
                shown(&error).await?
            );
            near.later("_handle_polling_network_error", [error]).await?
        } else {
            let shown = shown(&error).await?;
            let proxy: Value = near
                .known_field("_ptb_proxy_url")
                .await?
                .unwrap_or_default();
            let hidden: Value = near
                .function(&format!("{ADAPTER}:describe_proxy_error"), (&error, proxy))
                .await?;
            if !hidden.is_null() {
                tracing::error!("[{own}] Telegram polling error: {shown}");
                return Ok(());
            }
            // The place of the error shows no login here, so it can go into the log.
            let log = near.other(&format!("{ADAPTER}:logger"));
            let line = ("[%s] Telegram polling error: %s", own, shown);
            return log
                .call_named("error", line, json!({"exc_info": error}))
                .await;
        };
        near.call("_spawn_polling_recovery", (event_loop, work))
            .await
    }
}

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._delete_webhook_best_effort",
        &["name"],
        |call, require_success: Truth| async {
            Adapter::of(call).take_webhook_away(require_success.0).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._await_cold_start_readiness",
        |call| async {
            let [news, has_error, errors] = ["progress", "strict_error_event", "strict_error"]
                .map(|name| Live::argument(call, name));
            Adapter::of(call)
                .wait_for_first(&news, &has_error, &errors)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._start_polling_resilient",
        &["name"],
        |call, drop_pending_updates: Value, require_progress: Truth| async {
            let on_error = Live::optional(call, "error_callback");
            Adapter::of(call)
                .start_first_round(&drop_pending_updates, on_error, require_progress.0)
                .await
        }
    ),
    inner!(FIRST_ERROR, |call| async {
        let get = |name: &str| Live::argument(call, name);
        if !get("state").call::<Truth>("get", [IS_FIRST]).await?.0 {
            return match Live::optional(call, "error_callback") {
                Some(tell) => tell.call("", [get("error")]).await,
                None => Ok(()),
            };
        }
        if get("strict_error").length().await? == 0 {
            get("strict_error")
                .call::<()>("append", [get("error")])
                .await?;
        }
        let wake = get("strict_error_event").part("set").await?;
        get("loop").call::<()>("call_soon_threadsafe", [wake]).await
    }),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._start_polling_mode",
        &["name"],
        |call, is_reconnect: Truth| async { Adapter::of(call).start_calls(&is_reconnect).await }
    ),
    inner!(LATER_ERROR, |call| async {
        Adapter::of(call)
            .take_error(error_of(call)?, &Live::argument(call, "loop"))
            .await
    }),
];
