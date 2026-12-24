//! How a bot of the first profile starts, at the start of the gateway and later.

use std::{
    mem,
    sync::{Mutex, PoisonError},
};

use serde_json::{Value, json};

use super::{PRINTS, gateway, get, name_of, own};
use crate::gateway::{
    profiles::{
        http::{ask, later, made, part_of},
        served::{and_then_always, dict_in, first_profile, is_set, quiet, says},
    },
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth, Tuple},
    },
};

const REGISTRY: &str = "gateway.platform_registry:platform_registry";
const WAITING: &str = "_failed_platforms";
const INSTALLS: &str = "_deferred_install_tasks";
const TAKEOVERS: &str = "_deferred_takeover_platforms";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(gateway!("_primary_platform_home"), &[], |call| {
        Box::pin(async move {
            let home = async {
                let home = if says(&own(&call), "_multiplex_on").await? {
                    "hermes_constants:get_default_hermes_root"
                } else {
                    "hermes_constants:get_process_hermes_home"
                };
                ask::<Value>(&call, "pathlib:Path", json!([made(home, json!([]))])).await
            };
            Some(Answer::result(home.await))
        })
    }),
    Rule::flow(gateway!("_primary_platform_wanted"), &[], |call| {
        Box::pin(async move { Some(Answer::result(is_wanted(&call).await)) })
    }),
    Rule::flow(gateway!("_primary_build_print"), &[], |call| {
        Box::pin(async move { Some(Answer::result(print(&call).await)) })
    }),
    Rule::flow(gateway!("_prepare_primary_adapter"), &[], |call| {
        Box::pin(async move { Some(Answer::result(prepare(&call).await)) })
    })
    .in_step(),
    Rule::flow(gateway!("_hot_start_primary_platforms"), &[], |call| {
        Box::pin(async move { Some(Answer::result(start(&call).await)) })
    })
    .in_step(),
    Rule::flow(gateway!("_deferred_install_serial"), &[], |call| {
        Box::pin(async move {
            let (own, field) = (own(&call), "_deferred_install_lock");
            let lock = async {
                if let Some(lock) = own.child(field).await? {
                    return Ok(json!(lock));
                }
                let lock = own.other("asyncio:Lock").part_of("", ()).await?;
                own.set(field, &lock).await?;
                Ok(json!(lock))
            };
            Some(Answer::result(lock.await))
        })
    }),
    Rule::flow(gateway!("_start_after_deferred_install"), &[], |call| {
        Box::pin(async move { Some(Answer::result(start_after_install(&call).await)) })
    })
    .in_step(),
    Rule::flow(gateway!("_hot_start_queued_platform"), &[], |call| {
        Box::pin(async move { Some(Answer::result(start_waiting(&call).await)) })
    })
    .in_step(),
];

/// Whether the profile wants a bot for this app. With more than one profile, another profile can have the token.
async fn is_wanted(call: &Call) -> Result<bool, HermesError> {
    let own = own(call);
    if !is_set(&Live::argument(call, "platform_config"), "enabled").await? {
        return Ok(false);
    }
    let app: Value = call.get("platform").unwrap_or_default();
    if name_of(&app) == "relay" {
        // A free computer of a pool has no person yet, so it has no login for the relay.
        let is_free = "hermes_cli.pool_claim:is_pool_unclaimed";
        let Truth(is_free) = ask(call, is_free, json!([])).await?;
        if is_free {
            return Ok(false);
        }
    }
    if !says(&own, "_multiplex_on").await? {
        return Ok(true);
    }
    let args = json!([app, Object::argument("platform_config")]);
    let Truth(has_token) = ask(call, "gateway.run:_platform_has_bot_credential", args).await?;
    Ok(has_token)
}

async fn print(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let home: Value = own.call("_primary_platform_home", ()).await?;
    let args = json!([
        Object::argument("platform"),
        Object::argument("platform_config"),
        home
    ]);
    let print = Live::name(call, super::module!("platform_build_print"));
    if says(&own, "_multiplex_on").await? {
        let scope = Live::name(call, super::HOME_SCOPE);
        return scope
            .within("", [&home], print.call::<Value>("", args))
            .await;
    }
    // The bots read the environment of this program. It has the values of the last read of `.env`, not of the file now.
    let known = json!({"dotenv": part_of(&own, "_primary_dotenv")});
    print.call_named("", args, known).await
}

/// Makes a bot and gives it to the gateway, without a connection. An app that cannot have a bot yet is tried again if it
/// can get well by itself.
async fn prepare(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let app = json!(Object::argument("platform"));
    let known: Value = call.get("platform").unwrap_or_default();
    let name = name_of(&known);
    let config = Object::argument("platform_config");
    let print = Object::argument("build_print");
    let prints = dict_in(&own, PRINTS).await?;
    prints
        .call::<Value>("__setitem__", json!([app, print]))
        .await?;
    let Truth(may_wait) = call.get("defer_install").unwrap_or_default();
    if may_wait {
        let check = json!([part_of(Object::name(REGISTRY), "needs_install"), name]);
        let Truth(needs_install) = own.call("_run_in_executor_with_context", check).await?;
        if needs_install {
            install_later(&own, &known).await?;
            return Ok(Value::Null);
        }
    }
    let verdicts = Live::optional(call, "deps_verdicts");
    let has_verdict = match &verdicts {
        Some(verdicts) => verdicts.call::<Truth>("__contains__", [&app]).await?.0,
        None => false,
    };
    let mut args = vec![app.clone(), json!(config)];
    args.extend(
        verdicts
            .filter(|_| has_verdict)
            .map(|verdicts| json!(verdicts)),
    );
    if let Some(bot) = own.make("_create_adapter_off_loop_deps", args).await?
        && bot.is_true().await?
    {
        let built = later(print, "built", json!([]), json!({}));
        prints
            .call::<Value>("__setitem__", json!([app, built]))
            .await?;
        own.call::<Value>("_wire_adapter_handlers", [&bot]).await?;
        return Ok(json!(bot));
    }
    let members = json!([Object::name("gateway.config:Platform.__members__")]);
    let members = made("builtins:dict", members);
    let core: Vec<Value> = ask(
        call,
        "builtins:list",
        json!([later(members, "values", json!([]), json!({}))]),
    )
    .await?;
    if core.iter().any(|app| name_of(app) == name) {
        tracing::warn!("No adapter available for {name}");
    } else {
        tracing::warn!(
            "No adapter for '{name}' -- is the plugin installed? (platform is enabled in config.yaml but no plugin \
             registered it)"
        );
    }
    let Truth(heals) = own.call("_adapter_may_heal", json!([app, config])).await?;
    let state = json!({"retrying": heals, "needs_attention": true});
    own.call_named::<Value>("_mark_adapter_unavailable", json!([name, app]), state)
        .await?;
    if heals {
        let entry = own
            .make("_startup_retry_entry", json!([app, null, config]))
            .await?;
        own.call::<Value>(&format!("{WAITING}.__setitem__"), json!([app, entry]))
            .await?;
    }
    Ok(Value::Null)
}

/// The packages of an app come in the background. They can take half an hour, and the other bots start meanwhile. The
/// place of the bot says that somebody works on it, so nothing starts a second install.
async fn install_later(own: &Live<'_>, app: &Value) -> Result<(), HermesError> {
    let name = name_of(app);
    tracing::info!(
        "Platform '{name}' dependencies missing — installing them in the background; the other platforms start now"
    );
    let state = json!({"retrying": true, "needs_attention": false});
    own.call_named::<Value>("_mark_adapter_unavailable", json!([name, app]), state)
        .await?;
    let args = json!([app, null, Object::argument("platform_config")]);
    let never = json!({"attempts": 0, "delay": {"$float": "inf"}});
    let slot = own
        .part_of_named("_reconnect_queue_entry", args, never)
        .await?;
    own.call::<Value>(&format!("{WAITING}.__setitem__"), json!([app, slot]))
        .await?;
    slot.call::<Value>("__setitem__", json!(["deferred_install", true]))
        .await?;
    if own.child(INSTALLS).await?.is_none() {
        let set = own.other("builtins:set").part_of("", ()).await?;
        own.set(INSTALLS, set).await?;
    }
    let takeover = made(
        "builtins:bool",
        json!([part_of(own, "_platform_lock_takeover_on_start")]),
    );
    let args = json!([app, slot, Object::argument("build_print"), takeover]);
    let work = later(own, "_start_after_deferred_install", args, json!({}));
    let task = own.other("asyncio:ensure_future").later("", [work]).await?;
    own.call::<Value>(&format!("{INSTALLS}.add"), [&task])
        .await?;
    if let Some(task) = task {
        let forget = [part_of(own, &format!("{INSTALLS}.discard"))];
        task.call::<Value>("add_done_callback", forget).await?;
    }
    Ok(())
}

/// Makes, connects and publishes bots while the gateway runs. With more than one profile, all of it is in the scope of
/// the first profile, so a bot gets only its secrets.
async fn start(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    if says(&own, "_multiplex_on").await? {
        let home: Value = own.call("_primary_platform_home", ()).await?;
        let scope = Live::name(call, "gateway.run:_async_profile_runtime_scope");
        scope.within("", [home], connect(call, &own)).await?;
    } else {
        connect(call, &own).await?;
    }
    let router = own.part("delivery_router").await?;
    router.set("adapters", part_of(&own, "adapters")).await?;
    if let Some(waiting) = own.child(WAITING).await?
        && waiting.is_true().await?
    {
        own.call::<Value>("_ensure_reconnect_watcher_running", ())
            .await?;
    }
    Ok(Value::Null)
}

async fn connect(call: &Call, own: &Live<'_>) -> Result<(), HermesError> {
    let first = first_profile(own).await?;
    // The bots stay taken from the check until they run or fail. So no other profile starts one of them meanwhile.
    let holder = Live::name(call, "builtins:object").part_of("", ()).await?;
    let items = Live::name(call, "builtins:list")
        .part_of("", [Object::argument("items")])
        .await?;
    let started = Mutex::new(Vec::new());
    let work = async {
        let mut ready = Vec::new();
        for place in 0..items.length().await? {
            let Some(item) = items.item(place).await? else {
                continue;
            };
            let app: Value = item.value(0).await?;
            let (config, print) = (item.item(1).await?, item.item(2).await?);
            own.call::<Value>("config.platforms.__setitem__", json!([app, config]))
                .await?;
            let verdicts = json!({"deps_verdicts": Object::argument("deps_verdicts")});
            let args = json!([app, config, print]);
            let Some(bot) = own
                .make_named("_prepare_primary_adapter", args, verdicts)
                .await?
            else {
                continue;
            };
            let args = json!([app, bot]);
            let Truth(is_refused) = own.call("_primary_claim_refused", &args).await?;
            if is_refused {
                let drop = "gateway.run:_dispose_unused_adapter";
                ask::<Value>(call, drop, json!([bot])).await?;
                continue;
            }
            let claims = own.make("_adapter_claims", args).await?;
            let hold = json!([first, app, holder, claims]);
            own.call::<Value>("_hold_secondary_claims", hold).await?;
            started
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(app.clone());
            ready.push(Tuple {
                items: (app, config, bot),
            });
        }
        let done = own.make("_start_connect_pending", [ready]).await?;
        let done = done.map_or_else(|| json!([]), |done| json!(done));
        let args = json!([done, [], []]);
        own.call::<Value>("_start_aggregate_connect_results", args)
            .await?;
        Ok(())
    };
    and_then_always(work, async {
        let started = mem::take(&mut *started.lock().unwrap_or_else(PoisonError::into_inner));
        for app in started {
            let free = json!([first, app, holder]);
            own.call::<Value>("_release_secondary_claims", free).await?;
        }
        Ok(())
    })
    .await
}

/// The end of an install in the background: the bot starts, unless somebody stopped it meanwhile.
async fn start_after_install(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let slot = Live::argument(call, "slot");
    let app: Value = call.get("platform").unwrap_or_default();
    let name = name_of(&app);
    let done = quiet(install(call, &own, &slot, &app), |error| {
        let kind = error.class_name();
        tracing::error!("Platform '{name}': start after its dependency install failed: {kind}");
    });
    and_then_always(done, async {
        // The bot did not start here, so from now on the usual check tries it. A person who stopped it for now starts it
        // again.
        if is_its(&own, &app, &slot).await? {
            slot.call::<Value>("pop", json!(["deferred_install", null]))
                .await?;
            let print = Object::argument("build_print");
            slot.call::<Value>("__setitem__", json!(["hot_start", print]))
                .await?;
            if !is_paused(&slot).await? {
                let now = made("time:monotonic", json!([]));
                slot.call::<Value>("__setitem__", json!(["next_retry", now]))
                    .await?;
            }
        }
        Ok(())
    })
    .await?;
    Ok(Value::Null)
}

/// Whether the place of the bot is still this one.
async fn is_its(own: &Live<'_>, app: &Value, slot: &Live<'_>) -> Result<bool, HermesError> {
    let waiting = own.part(WAITING).await?;
    match get(&waiting, app).await? {
        Some(now) => now.same(slot).await,
        None => Ok(false),
    }
}

async fn is_paused(slot: &Live<'_>) -> Result<bool, HermesError> {
    let Truth(is_paused) = slot.call("get", ["paused"]).await?;
    Ok(is_paused)
}

async fn install(
    call: &Call,
    own: &Live<'_>,
    slot: &Live<'_>,
    app: &Value,
) -> Result<(), HermesError> {
    let ends = async || says(own, "_startup_should_abort").await;
    let install = async {
        if !is_its(own, app, slot).await? || ends().await? {
            return Ok(None);
        }
        let install = json!([part_of(Object::name(REGISTRY), "ensure_deps"), name_of(app)]);
        own.call::<Value>("_run_in_executor_with_context", install)
            .await
            .map(Some)
    };
    let Some(is_ready) = own.within("_deferred_install_serial", (), install).await? else {
        return Ok(());
    };
    while !is_set(own, "_running").await? {
        if ends().await? {
            return Ok(());
        }
        ask::<Value>(call, "asyncio:sleep", json!([0.2])).await?;
    }
    let start = async {
        if !is_its(own, app, slot).await? || is_paused(slot).await? {
            return Ok(());
        }
        own.call::<Value>(&format!("{WAITING}.__delitem__"), [app])
            .await?;
        if own.child(TAKEOVERS).await?.is_none() {
            let set = own.other("builtins:set").part_of("", ()).await?;
            own.set(TAKEOVERS, set).await?;
        }
        let takeovers = own.part(TAKEOVERS).await?;
        let Truth(may_take) = call.get("takeover").unwrap_or_default();
        if may_take {
            takeovers.call::<Value>("add", [app]).await?;
        }
        // Only this bot gets the result of the install, not the bots of other profiles.
        let item = Tuple {
            items: (
                app,
                made("operator:getitem", json!([slot, "config"])),
                Object::argument("build_print"),
            ),
        };
        let verdict = json!({"deps_verdicts": {"$map": [[app, is_ready]]}});
        let start = own.call_named::<Value>("_hot_start_primary_platforms", [[item]], verdict);
        and_then_always(start, async {
            takeovers.call::<Value>("discard", [app]).await?;
            Ok(())
        })
        .await?;
        Ok(())
    };
    // No check sees the app without a bot and without a place.
    own.within("_reconcile_lock", (), start).await
}

async fn start_waiting(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let slot = Live::argument(call, "slot");
    let app: Value = call.get("platform").unwrap_or_default();
    let start = async {
        if !is_its(&own, &app, &slot).await? || is_paused(&slot).await? {
            return Ok(());
        }
        own.call::<Value>(&format!("{WAITING}.__delitem__"), [&app])
            .await?;
        let part = |name| made("operator:getitem", json!([slot, name]));
        let item = Tuple {
            items: (&app, part("config"), part("hot_start")),
        };
        own.call::<Value>("_hot_start_primary_platforms", [[item]])
            .await?;
        Ok(())
    };
    quiet(own.within("_reconcile_lock", (), start), |error| {
        let (name, kind) = (name_of(&app), error.class_name());
        tracing::error!("Platform '{name}': start after its dependency install failed: {kind}");
    })
    .await?;
    Ok(Value::Null)
}
