//! What happens when a bot of the first profile loses its app.

use serde_json::{Value, json};

use super::{
    BOTS, CANCELLED, CLOCK, Fault, Seconds, WAITING, gateway, has, is_ending, module, name_of,
    or_else, own, set_in, status,
};
use crate::gateway::{
    profiles::{
        http::{ask, later, made},
        served::{and_then_always, quiet},
    },
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth},
    },
};

const POLICY: &str = "config.on_all_adapters_down";
const STAY: &str = "stay_alive";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(gateway!("_handle_reaction_event"), &[], |call| {
        Box::pin(async move { Some(Answer::result(reaction(&call).await)) })
    })
    .in_step(),
    Rule::flow(gateway!("_handle_adapter_fatal_error"), &[], |call| {
        Box::pin(async move { Some(Answer::result(handle(&call).await)) })
    })
    .in_step(),
    Rule::flow(gateway!("_reconnect_queue_entry"), &[], |call| {
        Box::pin(async move { Some(Answer::result(entry(&call).await)) })
    }),
    Rule::flow(gateway!("_queue_retryable_fatal_platform"), &[], |call| {
        Box::pin(async move { Some(Answer::result(wait_for_a_try(&call).await)) })
    }),
    Rule::plain(gateway!("_on_all_adapters_down"), &[POLICY], |call| {
        let policy: Option<Value> = call.need(POLICY);
        let policy = policy.filter(|policy| policy == STAY);
        Some(Answer::from(policy.unwrap_or_else(|| json!("exit"))))
    }),
    Rule::flow(
        gateway!("_handle_adapter_fatal_error_detached"),
        &[],
        |call| Box::pin(async move { Some(Answer::result(handle_alone(&call).await)) }),
    )
    .in_step(),
    Rule::flow(gateway!("_queue_retryable_best_effort"), &[], |call| {
        Box::pin(async move { Some(Answer::result(try_to_wait(&call).await)) })
    }),
    Rule::flow(gateway!("_handle_adapter_fatal_error_impl"), &[], |call| {
        Box::pin(async move { Some(Answer::result(take_off(&call).await)) })
    })
    .in_step(),
];

async fn reaction(call: &Call) -> Result<Value, HermesError> {
    let event = Live::argument(call, "ctx");
    let name: Value = event.call("get", ["event_name"]).await?;
    let args = json!([or_else(&name, "reaction:added"), event]);
    let own = own(call);
    let emit = own.call::<Value>("hooks.emit", args);
    quiet(emit, |error| {
        let kind = error.class_name();
        tracing::debug!("[Gateway] reaction hook emit failed ({kind})");
    })
    .await?;
    Ok(Value::Null)
}

/// Starts the work in a task of its own and waits for it. The bot that calls this ends in the middle of the work, and
/// then the work must still go on.
async fn handle(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let tasks = set_in(&own, "_fatal_handler_tasks").await?;
    let bot = json!([Object::argument("adapter")]);
    let work = later(&own, "_handle_adapter_fatal_error_detached", bot, json!({}));
    let task = made("asyncio:create_task", json!([work]));
    let task = later(&own, "_track_task_in", json!([tasks, task]), json!({}));
    ask::<Value>(call, "asyncio:shield", json!([task])).await?;
    Ok(Value::Null)
}

/// The place of a bot that waits for its next try.
async fn entry(call: &Call) -> Result<Value, HermesError> {
    let (own, given) = (Object::argument("self"), Object::argument);
    let now: f64 = ask(call, CLOCK, json!([])).await?;
    let claim = |method| {
        let args = json!([given("platform"), given("adapter")]);
        later(&own, method, args, json!({}))
    };
    let mut entry = json!({
        "config": given("platform_config"),
        "attempts": given("attempts"),
        "next_retry": made("operator:add", json!([now, given("delay")])),
    });
    let Truth(is_waiting) = call.get("queued").unwrap_or_default();
    if is_waiting {
        entry["queued_at"] = json!(now);
    }
    entry["credential_claim"] = claim("_adapter_credential_claim");
    entry["listener_claim"] = claim("_adapter_listener_claim");
    // The next bot knows from the old one which messages it had already, and it gets the ones that wait.
    entry["predecessor"] = json!(given("adapter"));
    Ok(entry)
}

/// Gives a bot a place among the ones that wait for their next try. It must not wait for anything: the caller does it
/// before the end of the connection, because that end can take for ever.
async fn wait_for_a_try(call: &Call) -> Result<bool, HermesError> {
    let (own, bot) = (own(call), Live::argument(call, "adapter"));
    let Truth(may_heal) = bot.field("fatal_error_retryable").await?;
    if !may_heal {
        return Ok(false);
    }
    let app: Value = bot.field("platform").await?;
    let config = own.make("config.platforms.get", [&app]).await?;
    let Some(config) = config else {
        return Ok(false);
    };
    if !config.is_true().await? {
        return Ok(false);
    }
    let is_new = !has(&own, WAITING, &app).await?;
    if is_new {
        let args = json!([app, bot, config]);
        let named = json!({"attempts": 0, "delay": Object::argument("delay")});
        let entry = own.part_of_named("_reconnect_queue_entry", args, named);
        let args = json!([app, entry.await?]);
        own.call::<Value>(&format!("{WAITING}.__setitem__"), args)
            .await?;
        tracing::info!("{} queued for background reconnection", name_of(&app));
    }
    // The task that tries again can be dead, also when the bot waits already. Then nothing would ever try it.
    own.call::<Value>("_ensure_reconnect_watcher_running", ())
        .await?;
    Ok(is_new)
}

async fn must_stay(own: &Live<'_>) -> Result<bool, HermesError> {
    let policy: String = own.call("_on_all_adapters_down", ()).await?;
    Ok(policy == STAY)
}

/// The work with a limit. A bot that is lost at the end, without a place among the waiting ones, ends the gateway, so
/// the service manager starts it again.
async fn handle_alone(call: &Call) -> Result<Value, HermesError> {
    let (own, bot) = (own(call), Live::argument(call, "adapter"));
    let app: Value = bot.field("platform").await?;
    let name = name_of(&app);
    let try_to_wait = async |why| {
        own.call::<Value>("_queue_retryable_best_effort", json!([bot, why]))
            .await
    };
    let work = async {
        match with_limit(&own, &bot, &app).await {
            Err(error) if error.class() == CANCELLED => {
                try_to_wait("cancellation").await?;
                Err(error)
            }
            Err(error) if !error.is_cancel() => {
                let kind = error.class_name();
                tracing::error!("Fatal-error handling for {name} raised unexpectedly: {kind}");
                try_to_wait("exception").await?;
                Ok(())
            }
            done => done,
        }
    };
    and_then_always(work, end_if_lost(&own, &bot, &app)).await?;
    Ok(Value::Null)
}

async fn with_limit(own: &Live<'_>, bot: &Live<'_>, app: &Value) -> Result<(), HermesError> {
    let Seconds(timeout) = own.call("_adapter_disconnect_timeout_secs", ()).await?;
    if timeout <= 0.0 {
        own.call::<Value>("_handle_adapter_fatal_error_impl", [bot])
            .await?;
        return Ok(());
    }
    let limit = timeout + timeout.clamp(0.05, 2.0);
    let work = later(
        own,
        "_handle_adapter_fatal_error_impl",
        json!([bot]),
        json!({}),
    );
    let Truth(is_done) = own
        .call(
            "_await_adapter_cleanup_with_timeout",
            json!([work, Seconds(limit)]),
        )
        .await?;
    if !is_done {
        tracing::error!(
            "Fatal-error handling for {} timed out after {limit:.1}s; ensuring reconnect queue is populated",
            name_of(app)
        );
        own.call::<Value>("_queue_retryable_fatal_platform", [bot])
            .await?;
    }
    Ok(())
}

async fn end_if_lost(own: &Live<'_>, bot: &Live<'_>, app: &Value) -> Result<(), HermesError> {
    let Truth(may_heal) = bot.field("fatal_error_retryable").await?;
    if !may_heal
        || has(own, BOTS, app).await?
        || has(own, WAITING, app).await?
        || is_ending(own).await?
    {
        return Ok(());
    }
    let name = name_of(app);
    if must_stay(own).await? {
        // No service manager would start this program again. The timed jobs and the HTTP API still work.
        tracing::warn!(
            "{name} adapter was lost without entering the reconnection queue; on_all_adapters_down=stay_alive — \
             gateway staying alive, reconnect watcher owns recovery."
        );
        own.call::<Value>("_ensure_reconnect_watcher_running", ())
            .await?;
        return Ok(());
    }
    tracing::error!(
        "{name} adapter was lost without entering the reconnection queue; exiting gateway so the service manager \
         restarts it."
    );
    let reason = format!("{name} adapter lost without reconnection queue");
    own.set("_exit_reason", reason).await?;
    own.set("_exit_with_failure", true).await?;
    own.call::<Value>("stop", ()).await?;
    Ok(())
}

async fn try_to_wait(call: &Call) -> Result<Value, HermesError> {
    let (own, bot) = (own(call), Live::argument(call, "adapter"));
    let app: Value = bot.field("platform").await?;
    let why: Option<String> = call.get("why");
    let work = own.call::<Value>("_queue_retryable_fatal_platform", [&bot]);
    quiet(work, |error| {
        let (name, why, kind) = (name_of(&app), why.unwrap_or_default(), error.class_name());
        tracing::debug!("Failed to queue {name} after fatal-handler {why} ({kind})");
    })
    .await?;
    Ok(Value::Null)
}

/// Takes a lost bot off and gives it a place among the waiting ones. Without a bot and without a waiting one, the
/// gateway ends.
async fn take_off(call: &Call) -> Result<Value, HermesError> {
    let (own, bot) = (own(call), Live::argument(call, "adapter"));
    let app: Value = bot.field("platform").await?;
    let name = name_of(&app);
    let now = own.make(&format!("{BOTS}.get"), [&app]).await?;
    let fault = Fault::of(&bot).await?;
    let is_its = match &now {
        Some(now) => now.same(&bot).await?,
        None => false,
    };
    let code = or_else(&fault.code, "unknown");
    if now.is_some() && !is_its {
        tracing::debug!(
            "Ignoring stale fatal error from a superseded {name} adapter instance: {code}"
        );
        return Ok(Value::Null);
    }
    let text = or_else(&fault.text, "unknown error");
    tracing::error!("Fatal {name} adapter error ({code}): {text}");
    let delay: Value = own
        .call("_token_contention_reconnect_delay", json!([name, bot]))
        .await?;
    // The step before can say that no try helps.
    let fault = Fault::of(&bot).await?;
    let state = match (&fault.code, fault.may_heal) {
        (code, _) if code == "relay_disabled" => "disabled",
        (_, true) => "retrying",
        (_, false) => "fatal",
    };
    let state = json!({
        "platform_state": state, "error_code": fault.code, "error_message": fault.text,
    });
    status(&own, name, state).await?;
    if is_its {
        let note = module!("record_platform_disconnect");
        ask::<Value>(call, note, json!([bot])).await?;
        // Off the list before the end of the connection, so a second error does not end it twice.
        own.call::<Value>(&format!("{BOTS}.pop"), json!([app, null]))
            .await?;
        let router = own.part("delivery_router").await?;
        router.set(BOTS, own.part(BOTS).await?).await?;
    }
    // The place comes before the end of the connection, because that end can take for ever.
    own.call::<Value>("_queue_retryable_fatal_platform", json!([bot, delay]))
        .await?;
    if is_its {
        own.call::<Value>("_safe_adapter_disconnect", json!([bot, app]))
            .await?;
    }
    without_bots(&own, &bot, name).await?;
    Ok(Value::Null)
}

async fn without_bots(own: &Live<'_>, bot: &Live<'_>, name: &str) -> Result<(), HermesError> {
    if own.part(BOTS).await?.is_true().await? {
        return Ok(());
    }
    let waiting: usize = own
        .other("builtins:len")
        .call("", [own.part(WAITING).await?])
        .await?;
    if waiting > 0 {
        tracing::warn!(
            "No connected messaging platforms remain, but {waiting} platform(s) queued for reconnection — gateway \
             staying alive, watcher will retry in background."
        );
        return Ok(());
    }
    let fault = Fault::of(bot).await?;
    if fault.may_heal && must_stay(own).await? {
        tracing::warn!(
            "No connected messaging platforms remain; on_all_adapters_down=stay_alive — gateway staying alive, \
             reconnect watcher owns recovery of {name}."
        );
        own.call::<Value>("_ensure_reconnect_watcher_running", ())
            .await?;
        return Ok(());
    }
    let Truth(is_parked) = own.call("_park_last_fatal_platform", [bot]).await?;
    if is_parked {
        return Ok(());
    }
    let reason = or_else(&fault.text, "All messaging adapters disconnected");
    own.set("_exit_reason", reason).await?;
    if fault.may_heal {
        own.set("_exit_with_failure", true).await?;
        tracing::error!(
            "No connected messaging platforms remain. Shutting down gateway for service restart."
        );
    } else {
        tracing::error!("No connected messaging platforms remain. Shutting down gateway cleanly.");
    }
    own.call::<Value>("stop", ()).await?;
    Ok(())
}
