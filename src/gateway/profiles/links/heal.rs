//! How a lost bot of another profile comes back. Each one has a task of its own, in the scope of its profile.

use serde_json::{Value, json};

use super::{
    HEALERS, HOME_SCOPE, OTHERS, REGISTRY, Seconds, app_of, boot::has_shared_listener, gateway,
    healer, is_running, limits::in_scope, module, name_of, of_app, or_else, own, profile_of,
    recovery, set_in,
};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    profiles::{
        bots::of_profile,
        http::{ask, later, made, part_of},
        served::{and_then_always, is_set, quiet, says},
    },
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth},
    },
};

const INSTALLS: &str = "_deferred_install_tasks";
const RETRIES: &str = "_startup_secondary_retry_queued";
const HAS_TOKEN: &str = "gateway.run:_platform_has_bot_credential";
const DROP: &str = "gateway.run:_dispose_unused_adapter";
const CLOCK: &str = recovery!("time.monotonic");
const CURRENT: &str = "asyncio:current_task";
const HAND_OVER: &str = recovery!("hand_over_held_inbound");
const BRIDGE: &str =
    healer!("_schedule_secondary_profile_startup_reconnect.<locals>._await_running_then_schedule");
const DELAYED: &str = healer!("_schedule_secondary_profile_reconnect.<locals>._after_delay");

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(
        gateway!("_handle_profile_adapter_fatal_error"),
        &[],
        |call| Box::pin(async move { Some(Answer::result(lost(&call).await)) }),
    )
    .in_step(),
    Rule::flow(
        gateway!("_cancel_secondary_profile_reconnect_tasks"),
        &[],
        |call| Box::pin(async move { Some(Answer::result(cancel_all(&call).await)) }),
    )
    .in_step(),
    Rule::flow(healer!("_defer_secondary_install"), &[], |call| {
        Box::pin(async move { Some(Answer::result(install_later(&call).await)) })
    })
    .in_step(),
    Rule::flow(healer!("_install_then_start_secondary"), &[], |call| {
        Box::pin(async move { Some(Answer::result(install(&call).await)) })
    })
    .in_step(),
    Rule::flow(healer!("_secondary_slot"), &[], |call| {
        Box::pin(async move {
            let own = own(&call);
            let (profile, app) = (profile_of(&call), app_of(&call));
            let task = of_app(&own, HEALERS, &profile, &app).await;
            Some(Answer::result(task.map(|task| json!(task))))
        })
    }),
    Rule::flow(healer!("_await_running"), &[], |call| {
        Box::pin(async move { Some(Answer::result(runs(&call).await)) })
    })
    .in_step(),
    Rule::flow(healer!("_only_a_restart_is_pending"), &[], |call| {
        Box::pin(async move { Some(Answer::result(only_restarts(&call).await)) })
    }),
    Rule::flow(healer!("_secondary_reconnect_attempt"), &[], |call| {
        Box::pin(async move { Some(Answer::result(attempt(&call).await)) })
    })
    .in_step(),
    Rule::flow(healer!("_end_secondary_reconnect"), &[], |call| {
        Box::pin(async move { Some(Answer::result(is_final(&call).await)) })
    }),
    Rule::flow(healer!("_run_secondary_profile_reconnect"), &[], |call| {
        Box::pin(async move { Some(Answer::result(heal(&call).await)) })
    })
    .in_step(),
    Rule::flow(healer!("_release_secondary_reconnect_slot"), &[], |call| {
        Box::pin(async move { Some(Answer::result(free(&call).await)) })
    }),
    Rule::flow(
        healer!("_schedule_secondary_profile_startup_reconnect"),
        &[],
        |call| Box::pin(async move { Some(Answer::result(schedule_at_start(&call).await)) }),
    ),
    Rule::flow(BRIDGE, &[], |call| {
        Box::pin(async move { Some(Answer::result(bridge(&call).await)) })
    })
    .in_step(),
    Rule::flow(
        healer!("_schedule_secondary_profile_reconnect"),
        &[],
        |call| Box::pin(async move { Some(Answer::result(schedule(&call).await)) }),
    ),
    Rule::flow(DELAYED, &[], |call| {
        Box::pin(async move { Some(Answer::result(delayed(&call).await)) })
    })
    .in_step(),
];

/// Takes a lost bot of a profile off and starts the task that brings it back.
async fn lost(call: &Call) -> Result<Value, HermesError> {
    let (own, bot) = (own(call), Live::argument(call, "adapter"));
    let (profile, app) = (profile_of(call), app_of(call));
    let name = name_of(&app);
    let bots = of_profile(&own, OTHERS, &profile).await?;
    let is_its = match &bots {
        Some(bots) if bots.is_one_of(&["builtins:dict"]).await? => {
            match super::get(bots, &app).await? {
                Some(now) => now.same(&bot).await?,
                None => false,
            }
        }
        _ => false,
    };
    let Some(bots) = bots.filter(|_| is_its) else {
        tracing::debug!(
            "Ignoring stale fatal error from secondary {name} adapter (profile: {profile})"
        );
        return Ok(Value::Null);
    };
    bots.call::<Value>("pop", json!([app, null])).await?;
    // The token stays taken while the bot ends, so no other profile takes it.
    let claims = later(&own, "_adapter_claims", json!([app, bot]), json!({}));
    let hold = json!([profile, app, bot, claims]);
    own.call::<Value>("_hold_secondary_claims", hold).await?;
    let work = async {
        let home = own.make("_routed_profile_home", [&profile]).await?;
        let home = super::scopes::known_home(home).await?;
        if !home.is_null() {
            let note = Live::name(call, module!("record_platform_disconnect"));
            note.call_named::<Value>("", [&bot], json!({"hermes_home": home}))
                .await?;
        }
        own.call::<Value>("_safe_adapter_disconnect", json!([bot, app]))
            .await?;
        // The profile can end while its bot ends.
        let now = of_profile(&own, OTHERS, &profile).await?;
        let is_served = match now {
            Some(now) => now.same(&bots).await?,
            None => false,
        };
        if !is_served || !is_running(&own).await? {
            return Ok(false);
        }
        let key = json!([format!("{profile}:{name}"), bot]);
        let delay: Value = own.call("_token_contention_reconnect_delay", key).await?;
        let args = json!([profile, app, bot, delay]);
        own.call::<Value>("_schedule_secondary_profile_reconnect", args)
            .await?;
        Ok(true)
    };
    let end = async {
        let args = json!([profile, app, bot]);
        own.call::<Value>("_release_secondary_claims", args).await?;
        Ok(())
    };
    if and_then_always(work, end).await? {
        let code: Value = bot.field("fatal_error_code").await?;
        let code = or_else(&code, "unknown");
        tracing::error!("Fatal {name} adapter error for multiplexed profile {profile} ({code})");
    }
    Ok(Value::Null)
}

/// Stops all these tasks before the gateway ends its bots. Otherwise one could bring a new bot after the end.
async fn cancel_all(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let Some(all) = own.child(HEALERS).await? else {
        return Ok(Value::Null);
    };
    if !all.is_one_of(&["builtins:dict"]).await? {
        return Ok(Value::Null);
    }
    let current = Live::name(call, CURRENT).later("", ()).await?;
    let mut tasks = Vec::new();
    let profiles = all.part_of("values", ()).await?;
    let profiles = all.other("builtins:list").part_of("", [profiles]).await?;
    for place in 0..profiles.length().await? {
        let Some(apps) = profiles.item(place).await? else {
            continue;
        };
        if !apps.is_one_of(&["builtins:dict"]).await? {
            continue;
        }
        let values = apps.part_of("values", ()).await?;
        let values = all.other("builtins:list").part_of("", [values]).await?;
        for place in 0..values.length().await? {
            let Some(task) = values.item(place).await? else {
                continue;
            };
            let is_current = match &current {
                Some(current) => current.same(&task).await?,
                None => false,
            };
            if !is_current
                && task.is_one_of(&["asyncio:Task"]).await?
                && !says(&task, "done").await?
            {
                tasks.push(task);
            }
        }
    }
    for task in &tasks {
        task.call::<Value>("cancel", ()).await?;
    }
    let Seconds(timeout) = own.call("_adapter_disconnect_timeout_secs", ()).await?;
    if !tasks.is_empty() && timeout > 0.0 {
        let wait = Live::name(call, "asyncio:wait");
        let done = wait
            .part_of_named("", [&tasks], json!({"timeout": Seconds(timeout)}))
            .await?;
        let rest: Vec<Value> = ask(call, "builtins:list", json!([done.item(1).await?])).await?;
        if !rest.is_empty() {
            let count = rest.len();
            tracing::warn!(
                "Timed out waiting for {count} secondary profile reconnect task(s) during shutdown"
            );
        }
    }
    all.call::<Value>("clear", ()).await?;
    Ok(Value::Null)
}

/// The tasks of a profile, by app. A new dictionary comes when there is none.
async fn tasks_of<'a>(own: &Live<'a>, profile: &str) -> Result<Live<'a>, HermesError> {
    let all = match own.child(HEALERS).await? {
        Some(all) if all.is_one_of(&["builtins:dict"]).await? => all,
        _ => {
            let all = own.other("builtins:dict").part_of("", ()).await?;
            own.set(HEALERS, &all).await?;
            all
        }
    };
    let apps = json!([profile, made("builtins:dict", json!([]))]);
    all.part_of("setdefault", apps).await
}

/// Starts a task that nobody waits for. The gateway has it until it ends.
async fn start<'a>(
    own: &Live<'a>,
    work: Value,
    name: &str,
) -> Result<Option<Live<'a>>, HermesError> {
    let create = own.other("asyncio:create_task");
    let task = create
        .later_named("", [work], json!({"name": name}))
        .await?;
    own.later("_retain_background_task", [task]).await
}

/// At the start of the gateway, the packages of an app come in the background. The task has the place of the bot
/// meanwhile, so nothing starts a second install. `false` says that there is nothing to install.
async fn install_later(call: &Call) -> Result<bool, HermesError> {
    let own = own(call);
    let (profile, app) = (profile_of(call), app_of(call));
    let name = name_of(&app);
    let check = json!([part_of(Object::name(REGISTRY), "needs_install"), name]);
    let Truth(needs_install) = own.call("_run_in_executor_with_context", check).await?;
    if !needs_install {
        return Ok(false);
    }
    tracing::info!(
        "[MULTIPLEX] Profile '{profile}': {name} dependencies missing — installing them in the background; the other \
         platforms start now"
    );
    let state = json!({"retrying": true, "needs_attention": false});
    let args = json!([format!("{profile}:{name}"), app]);
    own.call_named::<Value>("_mark_adapter_unavailable", args, state)
        .await?;
    let print = Object::argument("build_print");
    if Live::optional(call, "build_print").is_some() {
        // A change of the settings must find the bot that is not there yet.
        own.call::<Value>("_note_secondary_build", json!([profile, app, print]))
            .await?;
    }
    let takeover = part_of(&own, "_platform_lock_takeover_on_start");
    let takeover = made("builtins:bool", json!([takeover]));
    let first = json!([
        Object::argument("profile_home"),
        Object::argument("platform_config"),
        print,
        takeover,
        false
    ]);
    let first = made(recovery!("_DeferredFirstStart"), first);
    let apps = tasks_of(&own, &profile).await?;
    let args = json!([profile, app, first]);
    let work = later(&own, "_install_then_start_secondary", args, json!({}));
    let task = start(
        &own,
        work,
        &format!("secondary-deferred-install:{profile}:{name}"),
    )
    .await?;
    apps.call::<Value>("__setitem__", json!([app, task]))
        .await?;
    let tasks = set_in(&own, INSTALLS).await?;
    tasks.call::<Value>("add", [&task]).await?;
    if let Some(task) = &task {
        let discard = [part_of(&tasks, "discard")];
        task.call::<Value>("add_done_callback", discard).await?;
    }
    // The start of the gateway must wait for this bot.
    own.set(RETRIES, true).await?;
    Ok(true)
}

/// Installs the packages of an app and starts its bot. Nobody can stop an install, so the next one waits until this one
/// really ends.
async fn install(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let (profile, app) = (profile_of(call), app_of(call));
    let first = Live::argument(call, "first");
    let current = Live::name(call, CURRENT).later("", ()).await?;
    let free = async || {
        let args = json!([profile, app, current]);
        own.call::<Value>("_release_secondary_reconnect_slot", args)
            .await
    };
    let work = async {
        let install = async {
            let home: Value = first.field("profile_home").await?;
            let install = json!([
                part_of(Object::name(REGISTRY), "ensure_deps"),
                name_of(&app)
            ]);
            let install = later(&own, "_run_in_executor_with_context", install, json!({}));
            let install = made("asyncio:ensure_future", json!([install]));
            let wait = recovery!("_await_to_completion");
            in_scope(call, &home, ask::<Truth>(call, wait, json!([install]))).await
        };
        let Truth(is_ready) = own.within("_deferred_install_serial", (), install).await?;
        if !says(&own, "_await_running").await? {
            return Ok(());
        }
        let slot = own.later("_secondary_slot", json!([profile, app])).await?;
        let is_its = match (&slot, &current) {
            (Some(slot), Some(current)) => slot.same(current).await?,
            (None, None) => true,
            _ => false,
        };
        if !is_its {
            return Ok(());
        }
        if !is_ready {
            free().await?;
            own.call::<Value>(
                "_note_unbuilt_secondary_platform",
                json!([profile, app, false]),
            )
            .await?;
            return Ok(());
        }
        let first = Live::name(call, "dataclasses:replace")
            .make_named("", [&first], json!({"deps_ok": true}))
            .await?;
        let args = json!([profile, app, null]);
        own.call_named::<Value>(
            "_run_secondary_profile_reconnect",
            args,
            json!({"first_start": first}),
        )
        .await?;
        Ok(())
    };
    and_then_always(work, async { free().await.map(drop) }).await?;
    Ok(Value::Null)
}

/// Waits until the gateway has started. `false` is its end. A restart that somebody can still cancel is no end.
async fn runs(call: &Call) -> Result<bool, HermesError> {
    let own = own(call);
    while !is_running(&own).await? {
        if says(&own, "_startup_should_abort").await?
            && !says(&own, "_only_a_restart_is_pending").await?
        {
            return Ok(false);
        }
        ask::<Value>(call, "asyncio:sleep", json!([0.2])).await?;
    }
    Ok(true)
}

async fn only_restarts(call: &Call) -> Result<bool, HermesError> {
    let own = own(call);
    if !is_set(&own, "_restart_requested").await? || own.child("_stop_task").await?.is_some() {
        return Ok(false);
    }
    for sign in [
        "_draining",
        "_stop_requested_by_signal",
        "_planned_takeover_shutdown",
    ] {
        if is_set(&own, sign).await? {
            return Ok(false);
        }
    }
    match own.child("_shutdown_event").await? {
        Some(event) if event.is_one_of(&["asyncio:Event"]).await? => {
            Ok(!says(&event, "is_set").await?)
        }
        _ => Ok(true),
    }
}

/// What a try has: `(None, None)` for never, `(None, False)` for later, or the bot and whether it is connected.
fn result(bot: Option<&Live<'_>>, is_connected: Option<bool>) -> Value {
    json!({"$tuple": [bot, is_connected]})
}

/// One try to make and to connect a bot in the scope of its profile. The caller ends the bot that it gets.
async fn attempt(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let first = Live::optional(call, "first_start");
    let home: Value = if let Some(first) = &first {
        first.field("profile_home").await?
    } else {
        let profile = json!([profile_of(call)]);
        ask(call, "hermes_cli.profiles:get_profile_dir", profile).await?
    };
    let secrets = Object::name("hermes_cli.env_loader:hydrate_profile_secret_sources");
    ask::<Value>(call, "asyncio:to_thread", json!([secrets, home])).await?;
    in_scope(
        call,
        &home,
        attempt_in_scope(call, &own, first.as_ref(), &home),
    )
    .await
}

/// The settings of an app in a profile, if the profile uses it.
async fn settings<'a>(
    call: &'a Call,
    own: &Live<'a>,
    first: Option<&Live<'a>>,
    app: &Value,
) -> Result<Option<Live<'a>>, HermesError> {
    let name = name_of(app);
    let profile = profile_of(call);
    let is_new = Live::optional(call, "predecessor").is_none();
    let stand_down = async |why: &str| {
        if is_new {
            let args = json!([profile, app, why]);
            own.call::<Value>("_stand_down_unbuilt_secondary", args)
                .await?;
        }
        Ok::<_, HermesError>(())
    };
    let config = if let Some(first) = first {
        first.child("config").await?
    } else {
        let load = Live::name(call, "gateway.config:load_gateway_config");
        let all = load.part_of("", ()).await?;
        all.make("platforms.get", [app]).await?
    };
    let config = match config {
        Some(config) if config.field::<Truth>("enabled").await?.0 => config,
        _ => {
            stand_down("disabled in config").await?;
            return Ok(None);
        }
    };
    let Truth(has_token) = ask(call, HAS_TOKEN, json!([app, config])).await?;
    if !has_token {
        tracing::info!(
            "Secondary {name} reconnect skipped: no bot credential (profile: {profile})"
        );
        stand_down("no bot credential configured").await?;
        return Ok(None);
    }
    Ok(Some(config))
}

async fn attempt_in_scope(
    call: &Call,
    own: &Live<'_>,
    first: Option<&Live<'_>>,
    home: &Value,
) -> Result<Value, HermesError> {
    let (profile, app) = (profile_of(call), app_of(call));
    let name = name_of(&app);
    let never = || Ok(result(None, None));
    let Some(config) = settings(call, own, first, &app).await? else {
        return never();
    };
    // The first use of a plugin loads its code, and that can take long.
    let load = json!([part_of(Object::name(REGISTRY), "get"), name]);
    own.call::<Value>("_run_in_executor_with_context", load)
        .await?;
    // From before the bot: a change that comes meanwhile is then a change.
    let print = if let Some(first) = first {
        first.child("build_print").await?
    } else {
        let print = json!([part_of(own, "_secondary_build_print"), home, app, config]);
        own.make("_run_in_executor_with_context", print).await?
    };
    let verdicts = match first {
        Some(first) => json!({"$map": [[app, part_of(first, "deps_ok")]]}),
        None => Value::Null,
    };
    let args = json!([app, config, verdicts]);
    let done = own.part_of("_create_adapter_off_loop_probed", args).await?;
    let Some(bot) = done.item(0).await? else {
        let is_ready: Value = done.value(1).await?;
        let args = json!([app, config, is_ready]);
        let Truth(may_heal) = own.call("_adapter_may_heal", args).await?;
        if may_heal {
            tracing::info!("Secondary {name}: no adapter yet (profile: {profile})");
            return Ok(result(None, Some(false)));
        }
        tracing::warn!(
            "Secondary {name} reconnect skipped: adapter unavailable (profile: {profile})"
        );
        let state = json!({"retrying": false, "needs_attention": true});
        let args = json!([format!("{profile}:{name}"), app]);
        own.call_named::<Value>("_mark_adapter_unavailable", args, state)
            .await?;
        return never();
    };
    connect(call, own, first, home, (&bot, print)).await
}

/// Connects a new bot, if no other profile has its token.
async fn connect(
    call: &Call,
    own: &Live<'_>,
    first: Option<&Live<'_>>,
    home: &Value,
    (bot, print): (&Live<'_>, Option<Live<'_>>),
) -> Result<Value, HermesError> {
    let (profile, app) = (profile_of(call), app_of(call));
    let never = || Ok(result(None, None));
    let args = json!([profile, app, bot]);
    let Truth(is_on_shared) = own.call("_serves_on_shared_listener", args).await?;
    if is_on_shared && !has_shared_listener(own).await? {
        ask::<Value>(call, DROP, json!([bot])).await?;
        own.call::<Value>("_refuse_listenerless_secondary", json!([profile, app]))
            .await?;
        return never();
    }
    // Another profile can have the token meanwhile. Nothing waits between the check and the hold.
    let this = json!({"$tuple": [profile, app]});
    let owners = later(
        own,
        "_current_claim_owners",
        json!([]),
        json!({"exclude": this}),
    );
    let args = json!([profile, home, app, bot, owners]);
    let claims: Value = own.call("_claim_secondary_platform", args).await?;
    if claims.is_null() {
        return never();
    }
    let args = json!([profile, app, made(CURRENT, json!([])), claims]);
    own.call::<Value>("_hold_secondary_claims", args).await?;
    own.call::<Value>("_note_secondary_build", json!([profile, app, print]))
        .await?;
    let before = Object::argument("predecessor");
    ask::<Value>(call, recovery!("carry_inbound_dedup"), json!([before, bot])).await?;
    let connect = async {
        own.call::<Value>("_configure_profile_adapter", json!([bot, profile, app]))
            .await?;
        let args = json!([bot, app]);
        let (method, named) = match first {
            Some(first) => (
                "_connect_initial_adapter_with_timeout",
                json!({"takeover": part_of(first, "takeover")}),
            ),
            None => (
                "_connect_adapter_with_timeout",
                json!({"is_reconnect": true}),
            ),
        };
        let Truth(is_connected) = own.call_named(method, args, named).await?;
        Ok(is_connected)
    };
    match connect.await {
        Ok(is_connected) => Ok(result(Some(bot), Some(is_connected))),
        Err(error) => {
            own.call::<Value>("_safe_adapter_disconnect", json!([bot, app]))
                .await?;
            ask::<Value>(call, HAND_OVER, json!([bot, before])).await?;
            Err(error)
        }
    }
}

/// Whether the tries end here. An app that never had a bot then gives its place back.
async fn is_final(call: &Call) -> Result<bool, HermesError> {
    let is_connected: Option<Value> = call.get("success");
    let is_connected = is_connected.unwrap_or_default();
    let is_final = match Live::optional(call, "adapter") {
        None => is_connected.is_null(),
        // Another task has the place, or the gateway ends.
        Some(_) if crate::gateway::rules::values::is_true(&is_connected) => return Ok(true),
        Some(bot) => {
            let Truth(has_fault) = bot
                .known_field("has_fatal_error")
                .await?
                .unwrap_or_default();
            let may_heal = bot.known_field("fatal_error_retryable").await?;
            has_fault && !may_heal.is_none_or(|Truth(may_heal)| may_heal)
        }
    };
    if is_final && Live::optional(call, "predecessor").is_none() {
        let args = json!([profile_of(call), app_of(call)]);
        own(call)
            .call::<Value>("_disown_secondary_platform", args)
            .await?;
    }
    Ok(is_final)
}

/// What the task does after a try.
enum Next {
    End,
    /// `load` says that the code of the plugin must be loaded again.
    Try {
        load: bool,
    },
}

struct Healer<'a> {
    call: &'a Call,
    own: Live<'a>,
    profile: String,
    app: Value,
    task: Option<Live<'a>>,
}

impl Healer<'_> {
    async fn free(&self) -> Result<(), HermesError> {
        let args = json!([self.profile, self.app, self.task]);
        self.own
            .call::<Value>("_release_secondary_reconnect_slot", args)
            .await?;
        Ok(())
    }

    async fn hand_over(
        &self,
        from: &impl serde::Serialize,
        to: &impl serde::Serialize,
    ) -> Result<(), HermesError> {
        ask::<Value>(self.call, HAND_OVER, json!([from, to])).await?;
        Ok(())
    }

    async fn end(&self, bot: &Live<'_>) -> Result<(), HermesError> {
        let args = json!([bot, self.app]);
        self.own
            .call::<Value>("_safe_adapter_disconnect", args)
            .await?;
        Ok(())
    }

    async fn is_final(&self, bot: Option<&Live<'_>>, done: &Value) -> Result<bool, HermesError> {
        let before = Object::argument("predecessor");
        let args = json!([self.profile, self.app, before, bot, done]);
        let Truth(is_final) = self.own.call("_end_secondary_reconnect", args).await?;
        Ok(is_final)
    }

    /// Whether the place of the bot still belongs to this task. A change of the settings cancels the task, and it can
    /// give the place to another one.
    async fn is_its(&self) -> Result<bool, HermesError> {
        if let Some(task) = &self.task
            && task.call::<Truth>("cancelling", ()).await?.0
        {
            return Ok(false);
        }
        match (
            of_app(&self.own, HEALERS, &self.profile, &self.app).await?,
            &self.task,
        ) {
            (Some(slot), Some(task)) => slot.same(task).await,
            (slot, _) => Ok(slot.is_none()),
        }
    }

    /// Gives a connected bot to the gateway, with all that it missed.
    async fn publish(&self, bot: &Live<'_>) -> Result<bool, HermesError> {
        let (own, profile, app) = (&self.own, &self.profile, &self.app);
        let bots = json!([profile, made("builtins:dict", json!([]))]);
        let bots = own.part_of(&format!("{OTHERS}.setdefault"), bots).await?;
        if !self.is_its().await? || bots.call::<Truth>("__contains__", [app]).await?.0 {
            return Ok(false);
        }
        bots.call::<Value>("__setitem__", json!([app, bot])).await?;
        // The place is free now. When the bot fails in the steps below, a new task can start.
        self.free().await?;
        self.hand_over(&Object::argument("predecessor"), bot)
            .await?;
        own.call::<Value>("_sync_voice_mode_state_to_adapter", [bot])
            .await?;
        let name = name_of(app);
        tracing::info!("✓ {name} reconnected (profile: {profile})");
        let named = json!({"profile": profile});
        own.call_named::<Value>("_redeliver_failed_obligations_for_platform", [app], named)
            .await?;
        own.call::<Value>("_schedule_restart_notice_replay", ())
            .await?;
        let resume = json!({"platform": app});
        let resume = own.call_named::<Value>("_schedule_resume_pending_sessions", (), resume);
        quiet(resume, |error| {
            let kind = error.class_name();
            tracing::debug!(
                "resume-pending reschedule after {name} reconnect failed (profile: {profile}) ({kind})"
            );
        })
        .await?;
        Ok(true)
    }

    async fn after_try(&self, bot: Option<&Live<'_>>, done: &Value) -> Result<Next, HermesError> {
        let Some(bot) = bot else {
            return Ok(if self.is_final(None, done).await? {
                Next::End
            } else {
                Next::Try { load: true }
            });
        };
        if crate::gateway::rules::values::is_true(done)
            && is_running(&self.own).await?
            && self.publish(bot).await?
        {
            return Ok(Next::End);
        }
        self.end(bot).await?;
        self.hand_over(bot, &Object::argument("predecessor"))
            .await?;
        Ok(if self.is_final(Some(bot), done).await? {
            Next::End
        } else {
            Next::Try { load: false }
        })
    }

    async fn once(&self, is_first: bool) -> Result<Next, HermesError> {
        let own = &self.own;
        let mut named = json!({});
        if is_first && Live::optional(self.call, "first_start").is_some() {
            named["first_start"] = json!(Object::argument("first_start"));
        }
        let args = json!([self.profile, self.app, Object::argument("predecessor")]);
        let mut bot = None;
        let work = async {
            let done = own
                .part_of_named("_secondary_reconnect_attempt", args, named)
                .await?;
            bot = done.item(0).await?;
            let done: Value = done.value(1).await?;
            self.after_try(bot.as_ref(), &done).await
        };
        let done = work.await;
        let Err(error) = done else {
            return done;
        };
        if let Some(bot) = &bot {
            self.end(bot).await?;
            let now = of_app(own, OTHERS, &self.profile, &self.app).await?;
            let is_there = match now {
                Some(now) => now.same(bot).await?,
                None => false,
            };
            if !is_there {
                self.hand_over(bot, &Object::argument("predecessor"))
                    .await?;
            }
        }
        if error.is_cancel() {
            return Err(error);
        }
        let (name, profile, kind) = (name_of(&self.app), &self.profile, error.class_name());
        tracing::debug!("Secondary {name} reconnect attempt failed (profile: {profile}) ({kind})");
        Ok(Next::Try { load: false })
    }

    /// The steps after a try without a bot, in the scope of the profile: the plugin is one of this profile.
    async fn note(&self, entry: &Live<'_>, load: bool) -> Result<(), HermesError> {
        let (own, app) = (&self.own, &self.app);
        let (name, key) = (name_of(app), format!("{}:{}", self.profile, name_of(app)));
        if load {
            let load = own.call::<Value>("_rearm_failed_plugin_load", json!([app, entry]));
            quiet(load, |error| {
                let (profile, kind) = (&self.profile, error.class_name());
                tracing::debug!(
                    "plugin load re-arm for {name} failed (profile: {profile}): {kind}"
                );
            })
            .await?;
        }
        let now = made(CLOCK, json!([]));
        let args = json!([app, entry, now]);
        let Truth(is_flagged) = own
            .call_named(
                "_flag_reconnect_needs_attention",
                args,
                json!({"status_key": key}),
            )
            .await?;
        if is_flagged && load {
            let state = json!({"retrying": true});
            own.call_named::<Value>("_mark_adapter_unavailable", json!([key, app]), state)
                .await?;
        }
        Ok(())
    }

    async fn run(&self) -> Result<(), HermesError> {
        let (call, own) = (self.call, &self.own);
        let clock = async || ask::<f64>(call, CLOCK, json!([])).await;
        let mut count = 0_u64;
        let entry = json!({"queued_at": clock().await?, "attempts": 0});
        let entry = Live::name(call, "builtins:dict")
            .part_of("", [entry])
            .await?;
        while is_running(own).await? {
            let Next::Try { load } = self.once(count == 0).await? else {
                return Ok(());
            };
            if !is_running(own).await? {
                return Ok(());
            }
            count += 1;
            entry
                .call::<Value>("__setitem__", json!(["attempts", count]))
                .await?;
            let home = own.make("_routed_profile_home", [&self.profile]).await?;
            let scope = json!([Object::name(HOME_SCOPE)]);
            let scope = json!({
                (NEW.as_str()): "functools:partial", "args": scope, "named": {"hydrate_secrets": false},
            });
            own.within(
                "_scope_or_null",
                json!([scope, home]),
                self.note(&entry, load),
            )
            .await?;
            let time = json!([count]);
            let time: f64 = ask(call, "gateway.run:_reconnect_backoff", time).await?;
            let (name, profile) = (name_of(&self.app), &self.profile);
            tracing::info!("Secondary {name} reconnect retry in {time:.0}s (profile: {profile})");
            let from = clock().await?;
            ask::<Value>(call, "asyncio:sleep", json!([time])).await?;
            let discount = json!([[entry], from, time]);
            ask::<Value>(call, recovery!("discount_suspended_wait"), discount).await?;
        }
        Ok(())
    }
}

/// The task of a lost bot. It tries until the bot is there, or until no try can help.
async fn heal(call: &Call) -> Result<Value, HermesError> {
    let healer = Healer {
        call,
        own: own(call),
        profile: profile_of(call),
        app: app_of(call),
        task: Live::name(call, CURRENT).later("", ()).await?,
    };
    and_then_always(healer.run(), healer.free()).await?;
    Ok(Value::Null)
}

/// Gives the place of a bot back, unless a newer task has it.
async fn free(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let (profile, app) = (profile_of(call), app_of(call));
    let is_dict = async |object: &Live<'_>| object.is_one_of(&["builtins:dict"]).await;
    let Some(all) = own.child(HEALERS).await? else {
        return Ok(Value::Null);
    };
    if !is_dict(&all).await? {
        return Ok(Value::Null);
    }
    let Some(apps) = super::get(&all, &json!(profile)).await? else {
        return Ok(Value::Null);
    };
    if !is_dict(&apps).await? {
        return Ok(Value::Null);
    }
    let is_free = match super::get(&apps, &app).await? {
        Some(task) if task.is_one_of(&["asyncio:Task"]).await? => {
            match Live::optional(call, "current_task") {
                Some(current) => current.same(&task).await?,
                None => false,
            }
        }
        _ => true,
    };
    if is_free {
        apps.later("pop", json!([app, null])).await?;
        if !apps.is_true().await? {
            all.call::<Value>("pop", json!([profile, null])).await?;
        }
    }
    Ok(Value::Null)
}

/// Whether a bot can come back. A place without a bot can get one.
async fn may_come_back(bot: Option<&Live<'_>>) -> Result<bool, HermesError> {
    let Some(bot) = bot else {
        return Ok(true);
    };
    let may_heal = bot.known_field("fatal_error_retryable").await?;
    Ok(may_heal.is_none_or(|Truth(may_heal)| may_heal))
}

/// A bot that did not start with the gateway waits here until the gateway runs. Then its usual task starts.
async fn schedule_at_start(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let bot = Live::optional(call, "adapter");
    if !may_come_back(bot.as_ref()).await? {
        return Ok(Value::Null);
    }
    let (profile, app) = (profile_of(call), app_of(call));
    let name = name_of(&app);
    if let Some(bot) = &bot {
        let is_foreign = recovery!("is_foreign_startup_conflict");
        let Truth(is_foreign) = ask(call, is_foreign, json!([bot])).await?;
        if is_foreign {
            // Another gateway has the token. More tries would only disturb it.
            let fault = super::Fault::of(bot).await?;
            let (code, text) = (or_else(&fault.code, "None"), or_else(&fault.text, ""));
            tracing::error!(
                "[MULTIPLEX] Profile '{profile}': {name} credential is held by another gateway ({code}) — parked, not \
                 retried. {text}"
            );
            let args = json!([format!("{profile}:{name}"), bot]);
            own.call::<Value>("_mark_platform_fatal", args).await?;
            return Ok(Value::Null);
        }
    }
    // When the profile ends and starts again meanwhile, it has a new dictionary. Then this wait is an old one.
    let known = json!({
        "self": own,
        "profile_name": profile,
        "platform": app,
        "adapter": bot,
        "profile_map": of_profile(&own, OTHERS, &profile).await?,
    });
    let bridge = own.callback(BRIDGE, known, &[]).await?;
    let work = later(bridge, "__call__", json!([]), json!({}));
    let task = start(
        &own,
        work,
        &format!("secondary-startup-reconnect:{profile}:{name}"),
    )
    .await?;
    own.set(RETRIES, true).await?;
    if let Some(bot) = bot {
        let claims = later(&own, "_adapter_claims", json!([app, bot]), json!({}));
        let hold = json!([profile, app, task, claims]);
        own.call::<Value>("_hold_secondary_claims", hold).await?;
    }
    Ok(Value::Null)
}

async fn bridge(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    if !is_running(&own).await? {
        // A gateway without this event never starts, so the error must end the wait. It also frees the place of the bot.
        let is_ending = async || says(&own, "_shutdown_event.is_set").await;
        while !is_running(&own).await? && !is_ending().await? {
            ask::<Value>(call, "asyncio:sleep", json!([0.1])).await?;
        }
        if !is_running(&own).await? || is_ending().await? {
            return Ok(Value::Null);
        }
    }
    let (profile, app) = (profile_of(call), app_of(call));
    let (now, before) = (
        of_profile(&own, OTHERS, &profile).await?,
        Live::optional(call, "profile_map"),
    );
    let is_same = match (&now, &before) {
        (Some(now), Some(before)) => now.same(before).await?,
        (now, before) => now.is_none() && before.is_none(),
    };
    if !is_same {
        return Ok(Value::Null);
    }
    let args = json!([profile, app, Object::argument("adapter")]);
    let work = own.call::<Value>("_schedule_secondary_profile_reconnect", args);
    quiet(work, |error| {
        let (name, kind) = (name_of(&app), error.class_name());
        tracing::error!(
            "secondary-startup-reconnect handoff failed (profile={profile} platform={name}): {kind}"
        );
    })
    .await?;
    Ok(Value::Null)
}

/// Starts the task that brings a bot back. There is one for each app of a profile.
async fn schedule(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let (profile, app) = (profile_of(call), app_of(call));
    let bot = Live::optional(call, "adapter");
    if !is_running(&own).await?
        || !may_come_back(bot.as_ref()).await?
        || super::has(&own, "_retiring_profiles", &profile).await?
    {
        return Ok(Value::Null);
    }
    let apps = tasks_of(&own, &profile).await?;
    let Truth(is_there) = apps.call("__contains__", [&app]).await?;
    if is_there {
        return Ok(Value::Null);
    }
    let delay: f64 = call.get("delay").unwrap_or_default();
    let work = if delay > 0.0 {
        let known = json!({
            "self": own,
            "profile_name": profile,
            "platform": app,
            "adapter": bot,
            "delay": delay,
            "profile_pending": apps,
        });
        let work = own.callback(DELAYED, known, &[]).await?;
        later(work, "__call__", json!([]), json!({}))
    } else {
        let args = json!([profile, app, bot]);
        later(&own, "_run_secondary_profile_reconnect", args, json!({}))
    };
    let name = format!("secondary-reconnect:{profile}:{}", name_of(&app));
    let task = start(&own, work, &name).await?;
    apps.call::<Value>("__setitem__", json!([app, task]))
        .await?;
    if let Some(bot) = bot {
        // The token still belongs to the lost bot.
        let claims = later(&own, "_adapter_claims", json!([app, bot]), json!({}));
        let hold = json!([profile, app, task, claims]);
        own.call::<Value>("_hold_secondary_claims", hold).await?;
    }
    Ok(Value::Null)
}

/// The task has the place of the bot also while it waits for its first try.
async fn delayed(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let app = app_of(call);
    let delay = json!([Object::argument("delay")]);
    if let Err(error) = ask::<Value>(call, "asyncio:sleep", delay).await {
        if error.class() == super::CANCELLED {
            let apps = Live::argument(call, "profile_pending");
            let current = Live::name(call, CURRENT).later("", ()).await?;
            if let (Some(task), Some(current)) = (super::get(&apps, &app).await?, current)
                && task.same(&current).await?
            {
                apps.later("pop", json!([app, null])).await?;
            }
        }
        return Err(error);
    }
    let args = json!([profile_of(call), app, Object::argument("adapter")]);
    own.call::<Value>("_run_secondary_profile_reconnect", args)
        .await?;
    Ok(Value::Null)
}
