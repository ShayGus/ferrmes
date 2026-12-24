//! One more try for a lost bot of the first profile.

use serde_json::{Value, json};

use super::{
    BOTS, Fault, REGISTRY, WAITING, app_of, backoff::unavailable, gateway, module, name_of,
    or_else, own, status,
};
use crate::gateway::{
    profiles::{
        bots::get,
        http::{ask, later, made, part_of, text_of},
        served::quiet,
    },
    python::number,
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth},
    },
};

const DROP: &str = "gateway.run:_dispose_unused_adapter";
const HAND_OVER: &str = module!("hand_over_held_inbound");

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(gateway!("_reconnect_failed_platform"), &[], |call| {
        Box::pin(async move { Some(Answer::result(retry(&call).await)) })
    })
    .in_step(),
    Rule::flow(gateway!("_drop_from_reconnect_queue"), &[], |call| {
        Box::pin(async move {
            let app = app_of(&call);
            let reason: String = call.get("reason").unwrap_or_default();
            tracing::warn!(
                "Reconnect {}: {reason}, removing from retry queue",
                name_of(&app)
            );
            let own = own(&call);
            let drop = own.call::<Value>("_failed_platforms.__delitem__", [app]);
            Some(Answer::result(drop.await))
        })
    }),
    Rule::flow(gateway!("_publish_primary_adapter"), &[], |call| {
        Box::pin(async move { Some(Answer::result(publish(&call).await)) })
    }),
    Rule::flow(gateway!("_install_reconnected_adapter"), &[], |call| {
        Box::pin(async move { Some(Answer::result(install(&call).await)) })
    })
    .in_step(),
];

/// The place of a waiting bot, and the bot that this try makes for it.
struct Try<'a> {
    call: &'a Call,
    own: Live<'a>,
    entry: Live<'a>,
    app: Value,
    attempt: u64,
}

impl<'a> Try<'a> {
    fn name(&self) -> &str {
        name_of(&self.app)
    }

    fn config(&self) -> Value {
        made("operator:getitem", json!([self.entry, "config"]))
    }

    fn before(&self) -> Value {
        later(&self.entry, "get", json!(["predecessor"]), json!({}))
    }

    /// Whether the bot still waits in this place. A person can stop it, and a change of the settings can give the app a
    /// new place.
    async fn is_its(&self) -> Result<bool, HermesError> {
        match get(&self.own.part(WAITING).await?, &self.app).await? {
            Some(now) => now.same(&self.entry).await,
            None => Ok(false),
        }
    }

    async fn is_over(&self) -> Result<bool, HermesError> {
        Ok(!self.is_its().await? || is_paused(&self.entry).await?)
    }

    async fn drop(&self, bot: &Live<'_>) -> Result<(), HermesError> {
        ask::<Value>(self.call, DROP, json!([bot])).await?;
        Ok(())
    }

    /// The next bot gets the messages that this one has.
    async fn give_back(&self, bot: &Live<'_>) -> Result<(), HermesError> {
        ask::<Value>(self.call, HAND_OVER, json!([bot, self.before()])).await?;
        Ok(())
    }

    async fn bump(&self, code: Value, text: String) -> Result<f64, HermesError> {
        let args = json!([self.app, self.entry, self.attempt, code, text]);
        self.own.call("_bump_reconnect_backoff", args).await
    }

    async fn drop_place(&self, reason: &str) -> Result<(), HermesError> {
        let args = json!([self.app, reason]);
        self.own
            .call::<Value>("_drop_from_reconnect_queue", args)
            .await?;
        Ok(())
    }

    /// Makes the bot and connects it. `kept` has the bot for the case of an error.
    async fn work(&self, kept: &mut Option<Live<'a>>) -> Result<(), HermesError> {
        let (own, name) = (&self.own, self.name());
        // The first use of a plugin loads its code, and that can take long.
        let load = json!([part_of(Object::name(REGISTRY), "get"), name]);
        own.call::<Value>("_run_in_executor_with_context", load)
            .await?;
        let args = json!([self.app, self.config()]);
        let done = own.part_of("_create_adapter_off_loop_probed", args).await?;
        let (bot, is_ready) = (done.item(0).await?, done.value::<Value>(1).await?);
        kept.clone_from(&bot);
        if self.is_over().await? {
            if let Some(bot) = bot {
                self.drop(&bot).await?;
            }
            return Ok(());
        }
        let bot = match bot {
            Some(bot) if bot.is_true().await? => bot,
            _ => return self.without_bot(&is_ready).await,
        };
        let carry = module!("carry_inbound_dedup");
        ask::<Value>(self.call, carry, json!([self.before(), bot])).await?;
        own.call::<Value>("_wire_adapter_handlers", [&bot]).await?;
        // With this, the app keeps the messages that came while the bot was away.
        let again = json!({"is_reconnect": true});
        let connect = json!([bot, self.app]);
        let Truth(is_connected) = own
            .call_named("_connect_adapter_with_timeout", connect, again)
            .await?;
        if self.is_over().await? {
            tracing::info!("Reconnect {name}: superseded or paused during connect, discarding");
            return self.drop(&bot).await;
        }
        if is_connected {
            own.call::<Value>("_install_reconnected_adapter", json!([self.app, bot]))
                .await?;
            return Ok(());
        }
        self.failed(&bot).await
    }

    async fn without_bot(&self, is_ready: &Value) -> Result<(), HermesError> {
        let (own, name) = (&self.own, self.name());
        let args = json!([self.app, self.config(), is_ready]);
        let Truth(may_heal) = own.call("_adapter_may_heal", args).await?;
        if !may_heal {
            let state = json!({"retrying": false, "needs_attention": true});
            own.call_named::<Value>("_mark_adapter_unavailable", json!([name, self.app]), state)
                .await?;
            return self.drop_place("adapter creation returned None").await;
        }
        own.call::<Value>("_rearm_failed_plugin_load", json!([self.app, self.entry]))
            .await?;
        if self.is_over().await? {
            return Ok(());
        }
        let text = unavailable(&self.app, true);
        let backoff = self.bump(json!("adapter_unavailable"), text).await?;
        tracing::info!("Reconnect {name}: no adapter yet, next retry in {backoff:.0}s");
        Ok(())
    }

    /// The bot did not connect. It has open files already, so it must end here.
    async fn failed(&self, bot: &Live<'_>) -> Result<(), HermesError> {
        let name = self.name();
        let fault = Fault::of(bot).await?;
        let Truth(has_fault) = bot.field("has_fatal_error").await?;
        if has_fault && !fault.may_heal {
            self.own
                .call::<Value>("_mark_platform_fatal", json!([name, bot]))
                .await?;
            let text = or_else(&fault.text, "None");
            tracing::warn!(
                "Reconnect {name}: non-retryable error ({text}), removing from retry queue"
            );
            self.drop(bot).await?;
            self.own
                .call::<Value>("_failed_platforms.__delitem__", [&self.app])
                .await?;
            return Ok(());
        }
        let text = or_else(&fault.text, "failed to reconnect");
        let backoff = self.bump(fault.code, text).await?;
        tracing::info!("Reconnect {name} failed, next retry in {backoff:.0}s");
        self.drop(bot).await?;
        self.give_back(bot).await
    }

    async fn after_error(
        &self,
        bot: Option<Live<'_>>,
        error: &HermesError,
    ) -> Result<(), HermesError> {
        if let Some(bot) = bot {
            self.drop(&bot).await?;
            let now = self.own.make("adapters.get", [&self.app]).await?;
            let is_there = match now {
                Some(now) => now.same(&bot).await?,
                None => false,
            };
            if !is_there {
                self.give_back(&bot).await?;
            }
        }
        if !self.is_its().await? {
            return Ok(());
        }
        let text = text_of(self.call, error).await;
        let backoff = self.bump(Value::Null, text).await?;
        let (name, kind) = (self.name(), error.class_name());
        tracing::warn!("Reconnect {name} error: {kind}, next retry in {backoff:.0}s");
        Ok(())
    }
}

async fn is_paused(entry: &Live<'_>) -> Result<bool, HermesError> {
    let Truth(is_paused) = entry.call("get", ["paused"]).await?;
    Ok(is_paused)
}

async fn retry(call: &Call) -> Result<Value, HermesError> {
    let (own, app) = (own(call), app_of(call));
    let now: f64 = call.get("now").unwrap_or_default();
    let Some(entry) = get(&own.part(WAITING).await?, &app).await? else {
        return Ok(Value::Null);
    };
    // The install of the packages of an app keeps the place until it ends.
    let Truth(installs) = entry.call("get", ["deferred_install"]).await?;
    if installs || is_paused(&entry).await? {
        return Ok(Value::Null);
    }
    own.call::<Value>("_flag_reconnect_needs_attention", json!([app, entry, now]))
        .await?;
    let next: Value = entry.call("__getitem__", ["next_retry"]).await?;
    // A place that waits for a person has no end: `inf`.
    let next = number(next.get("$float").unwrap_or(&next));
    if next.is_some_and(|next| now < next) {
        return Ok(Value::Null);
    }
    if entry.make("get", ["hot_start"]).await?.is_some() {
        own.call::<Value>("_hot_start_queued_platform", json!([app, entry]))
            .await?;
        return Ok(Value::Null);
    }
    let attempts: u64 = entry.call("__getitem__", ["attempts"]).await?;
    let this = Try {
        call,
        own,
        entry,
        app,
        attempt: attempts + 1,
    };
    // This try has all that somebody wanted a new try for.
    this.entry
        .call::<Value>("pop", json!(["retry_now", null]))
        .await?;
    // Without a token no try helps. With more than one profile, another profile can have the bot.
    let has_token = "gateway.run:_platform_has_bot_credential";
    let Truth(has_token) = ask(call, has_token, json!([this.app, this.config()])).await?;
    if !has_token {
        this.drop_place("no bot credential on queued config")
            .await?;
        return Ok(Value::Null);
    }
    tracing::info!("Reconnecting {} (attempt {})...", this.name(), this.attempt);
    let mut bot = None;
    match this.work(&mut bot).await {
        Err(error) if !error.is_cancel() => this.after_error(bot, &error).await?,
        done => done?,
    }
    Ok(Value::Null)
}

/// Gives a connected bot to the gateway.
async fn publish(call: &Call) -> Result<Value, HermesError> {
    let (own, bot, app) = (own(call), Object::argument("adapter"), app_of(call));
    own.call::<Value>(&format!("{BOTS}.__setitem__"), json!([app, bot]))
        .await?;
    if name_of(&app) == "api_server" {
        let recover = "gateway.session_api_turn:recover_api_turns";
        ask::<Value>(call, recover, json!([bot])).await?;
    }
    own.call::<Value>("_sync_voice_mode_state_to_adapter", [&bot])
        .await?;
    own.call::<Value>("_bind_voice_input_callback", [&bot])
        .await?;
    Ok(Value::Null)
}

/// Gives a bot that is back to the gateway, with all that it missed.
async fn install(call: &Call) -> Result<Value, HermesError> {
    let (own, bot, app) = (own(call), Live::argument(call, "adapter"), app_of(call));
    let name = name_of(&app);
    own.call::<Value>("_publish_primary_adapter", json!([app, bot]))
        .await?;
    let router = own.part("delivery_router").await?;
    router.set(BOTS, own.part(BOTS).await?).await?;
    let entry = own.part_of(&format!("{WAITING}.pop"), [&app]).await?;
    let before = later(&entry, "get", json!(["predecessor"]), json!({}));
    ask::<Value>(call, HAND_OVER, json!([before, bot])).await?;
    // Telegram can say that it is connected while it still tries to read messages.
    let Truth(is_weak) = bot.field("send_path_degraded").await?;
    let part = |name| part_of(&bot, name);
    let state = json!({
        "platform_state": if is_weak { "retrying" } else { "connected" },
        "error_code": if is_weak { part("DEGRADED_STATUS_CODE") } else { Value::Null },
        "error_message": if is_weak { part("DEGRADED_STATUS_MESSAGE") } else { Value::Null },
        "needs_attention": false,
        "retrying_since": null,
    });
    status(&own, name, state).await?;
    if is_weak {
        tracing::info!("⚠ {name} reconnected in degraded mode (receive path not yet confirmed)");
    } else {
        tracing::info!("✓ {name} reconnected successfully");
    }
    own.call::<Value>("_schedule_restart_notice_replay", ())
        .await?;
    let send = own.call::<Value>("_redeliver_failed_obligations_for_platform", [&app]);
    quiet(send, |error| {
        let kind = error.class_name();
        tracing::debug!("failed-obligation redelivery after {name} reconnect failed ({kind})");
    })
    .await?;
    if name == "relay" {
        let replay = "gateway.relay.obligation_replay:replay_on_relay_replacement";
        ask::<Value>(call, replay, json!([own, bot])).await?;
    }
    let list = "gateway.channel_directory:build_channel_directory";
    quiet(
        ask::<Value>(call, list, json!([own.part(BOTS).await?])),
        |_| (),
    )
    .await?;
    if name == "relay" {
        // The messages that the gateway accepted before it lost the relay wait in its queue.
        let recover = "gateway.session_native_recovery_routes:recover_after_late_connection";
        ask::<Value>(call, recover, json!([own])).await?;
    }
    // A bot that was away at the start still has the chats that the last stop interrupted.
    let resume = "_schedule_resume_pending_sessions";
    let resume = own.call_named::<Value>(resume, (), json!({"platform": app}));
    quiet(resume, |error| {
        let kind = error.class_name();
        tracing::debug!("resume-pending reschedule after {name} reconnect failed ({kind})");
    })
    .await?;
    Ok(Value::Null)
}
