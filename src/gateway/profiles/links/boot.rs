//! How the bots of all other profiles are made at the start. All of them are ready before the first one connects.

use serde_json::{Value, json};

use super::{
    HEALERS, HELD, OTHERS, Seconds, app_of, gateway, has, limits::in_scope, module, name_of,
    of_app, own, profile_of, refusals::is_shared,
};
use crate::gateway::{
    profiles::{
        bots::keys,
        http::{self, ask, is_a, made, part_of},
        served::{SIGNATURES, TO_THREAD, dict_in, first_profile, quiet, says},
    },
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth, Tuple, is_true, members},
    },
};

const BATCH: &str = module!("_SecondaryConnectBatch");
const CONFIGS: &str = "_profile_configs";
const PUBLISH: &str = "gateway.status:publish_runtime_status";
const SESSIONS_ONLY: &str = "gateway.run_sessions_only:runner_sessions_only";
const HAS_TOKEN: &str = "gateway.run:_platform_has_bot_credential";
const CONFIG_ERROR: &str = "gateway.run:MultiplexConfigError";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(gateway!("_max_boot_timeout_platform"), &[], |call| {
        Box::pin(async move { Some(Answer::result(slowest(&call).await)) })
    }),
    Rule::flow(gateway!("_renew_systemd_boot_during_prep"), &[], |call| {
        Box::pin(async move { Some(Answer::result(ask_for_time(&call).await)) })
    }),
    Rule::flow(
        gateway!("_start_secondary_profiles_parallel"),
        &[],
        |call| Box::pin(async move { Some(Answer::result(start_all(&call).await)) }),
    )
    .in_step(),
    Rule::flow(gateway!("_start_secondary_profile_adapters"), &[], |call| {
        Box::pin(async move { Some(Answer::result(start(&call).await)) })
    })
    .in_step(),
    Rule::flow(gateway!("_record_served_profiles"), &[], |call| {
        Box::pin(async move { Some(Answer::result(record(&call).await)) })
    }),
    Rule::flow(gateway!("_load_secondary_profile_config"), &[], |call| {
        Box::pin(async move { Some(Answer::result(load(&call).await)) })
    })
    .in_step(),
    Rule::flow(gateway!("_prepare_one_profile_platform"), &[], |call| {
        Box::pin(async move { Some(Answer::result(prepare(&call).await)) })
    })
    .in_step(),
    Rule::flow(gateway!("_prepare_one_profile_adapters"), &[], |call| {
        Box::pin(async move { Some(Answer::result(prepare_profile(&call).await)) })
    })
    .in_step(),
    Rule::flow(gateway!("_start_one_profile_adapters"), &[], |call| {
        Box::pin(async move { Some(Answer::result(start_profile(&call).await)) })
    })
    .in_step(),
];

/// The app whose connection can take the longest.
async fn slowest(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let apps: Vec<Value> = ask(
        call,
        "builtins:list",
        json!([Object::argument("platforms")]),
    )
    .await?;
    let mut slowest = (Value::Null, f64::NEG_INFINITY);
    for app in apps {
        let first = json!({"initial": true});
        let Seconds(time) = own
            .call_named("_platform_connect_timeout_secs", [&app], first)
            .await?;
        if slowest.0.is_null() || time > slowest.1 {
            slowest = (app, time);
        }
    }
    Ok(slowest.0)
}

async fn ask_for_time(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let batch = Live::argument(call, "batch");
    let mut apps: Vec<Value> = batch.call("staged_platforms", ()).await?;
    let app = app_of(call);
    if !app.is_null() {
        apps.push(app);
    }
    let slowest: Value = own.call("_max_boot_timeout_platform", [apps]).await?;
    own.call::<Value>("_extend_systemd_boot_for", [slowest])
        .await?;
    Ok(Value::Null)
}

/// The names and the homes of profiles in a list of Python.
fn profiles(list: &Value) -> Vec<(String, Value)> {
    let profile = |item: &Value| {
        let [name, home] = members(item)?.as_slice() else {
            return None;
        };
        Some((name.as_str()?.to_owned(), home.clone()))
    };
    let list = members(list).into_iter().flatten();
    list.filter_map(profile).collect()
}

async fn start_all(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let install_later = json!({"defer_installs": true});
    let batch = Live::name(call, BATCH)
        .part_of_named("", (), install_later)
        .await?;
    let first: String = call.get("active").unwrap_or_default();
    let (claimed, failed) = (
        Object::argument("claimed"),
        Live::argument(call, "transient_failed"),
    );
    let homes: Value = ask(
        call,
        "builtins:list",
        json!([Object::argument("profile_homes")]),
    )
    .await?;
    let prepare = async {
        for (profile, home) in profiles(&homes) {
            if profile == first {
                continue;
            }
            own.call::<Value>("_renew_systemd_boot_during_prep", [&batch])
                .await?;
            // The state from before the connection: a change that comes while a bot connects is then a change.
            let state = json!([Object::argument("profile_serve_signature"), home]);
            let state = Live::name(call, TO_THREAD).make("", state).await?;
            let args = json!([profile, home, claimed, batch]);
            let prepare = own.call::<Value>("_prepare_one_profile_adapters", args);
            match prepare.await {
                Ok(_) => {
                    let state = state.map_or(Value::Null, |state| json!(state));
                    let set = format!("{SIGNATURES}.__setitem__");
                    own.call::<Value>(&set, json!([profile, state])).await?;
                }
                Err(error)
                    if error.is_cancel()
                        || is_a(call, &error, Object::argument("config_error_cls")).await =>
                {
                    return Err(error);
                }
                Err(error) => {
                    let kind = error.class_name();
                    tracing::error!("Failed to start adapters for profile '{profile}': {kind}");
                    // Without the state of its settings, the next check tries the profile again.
                    failed.call::<Value>("add", [profile]).await?;
                }
            }
        }
        Ok(())
    };
    if let Err(error) = prepare.await {
        let free = part_of(&own, "_release_secondary_claims");
        batch.call::<Value>("rollback", [free]).await?;
        return Err(error);
    }
    let args = json!([batch, claimed, failed]);
    own.call("_connect_staged_profile_adapters", args).await
}

/// Starts the bots of all profiles but the first one. Only here all tokens are known, so only here two profiles with the
/// same one can be found.
async fn start(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    if !says(&own, "_multiplex_on").await? {
        // The record of an older gateway with more profiles would stay for ever.
        let publish = Live::name(call, PUBLISH);
        let clear = publish.call_named::<Value>("", (), json!({"served_profiles": []}));
        quiet(clear, |error| {
            let kind = error.class_name();
            tracing::debug!("could not clear served_profiles ({kind})");
        })
        .await?;
        return Ok(json!(0));
    }
    let first = first_profile(&own).await?;
    let all = Live::name(call, "hermes_cli.profiles:profiles_to_serve");
    let all: Value = all
        .call_named("", [true], json!({"include_parked": true}))
        .await?;
    for (name, home) in profiles(&all) {
        let is_parked = "hermes_cli.profiles:profile_is_parked";
        if name != "default" && ask::<Truth>(call, is_parked, json!([home])).await?.0 {
            tracing::info!(
                "profile '{name}' is parked (gateway.parked); not served by this gateway"
            );
        }
    }
    let claimed = own.part_of("_primary_resource_claims", [&first]).await?;
    let homes = Live::name(call, "gateway.run:_multiplex_profile_homes")
        .part_of("", [part_of(&own, "config")])
        .await?;
    own.set(SIGNATURES, json!({})).await?;
    let failed = Live::name(call, "builtins:set").part_of("", ()).await?;
    let state = Object::name("gateway.run_profile_reconcile:profile_serve_signature");
    let args = json!([
        first,
        homes,
        claimed,
        failed,
        state,
        Object::name(CONFIG_ERROR)
    ]);
    let count: Value = own.call("_start_secondary_profiles_parallel", args).await?;
    let record = "gateway.run_profile_reconcile:record_served_profiles_off_loop";
    ask::<Value>(call, record, json!([own, first, homes])).await?;
    // The step before gives each profile a state. A profile that failed must not have one, or no check tries it again.
    let states = own.part(SIGNATURES).await?;
    for profile in ask::<Vec<String>>(call, "builtins:list", json!([failed])).await? {
        states.call::<Value>("pop", json!([profile, null])).await?;
    }
    // A profile without a bot cannot get a message about a restart, so it is not on the list of the ones to tell.
    if let Some(configs) = own.child(CONFIGS).await? {
        let served = keys(&states).await?;
        for profile in keys(&configs).await? {
            if !served.contains(&profile) {
                configs.call::<Value>("pop", json!([profile, null])).await?;
            }
        }
    }
    let restore = part_of(&own, "_restore_secondary_completion_ledgers");
    ask::<Value>(call, TO_THREAD, json!([restore, homes])).await?;
    Ok(count)
}

/// Writes which profiles the gateway serves, for `hermes status` and for a second gateway.
async fn record(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let first: String = call.get("active").unwrap_or_default();
    let write = async {
        let homes: Value = ask(
            call,
            "builtins:list",
            json!([Object::argument("profile_homes")]),
        )
        .await?;
        let others = profiles(&homes).into_iter().map(|(name, _)| name);
        let mut served: Vec<String> = others.filter(|name| *name != first).collect();
        served.sort();
        served.insert(0, first.clone());
        own.call::<Value>("_note_served_profiles", [Object::argument("profile_homes")])
            .await?;
        let stores = own.part("pairing_stores").await?;
        for name in served.iter().filter(|name| !name.is_empty()) {
            let Truth(is_known) = stores.call("__contains__", [name]).await?;
            if is_known {
                continue;
            }
            let store = if *name == first {
                part_of(&own, "pairing_store")
            } else {
                let store = "gateway.pairing:PairingStore";
                json!(http::Made::by(store, json!([]), json!({"profile": name})))
            };
            stores
                .call::<Value>("__setitem__", json!([name, store]))
                .await?;
        }
        let publish = own.other(PUBLISH);
        publish
            .call_named::<Value>("", (), json!({"served_profiles": served}))
            .await?;
        let role: String = own
            .other("gateway.host_rendezvous:ROLE_GATEWAY")
            .field("")
            .await?;
        let is_owner = "gateway.host_rendezvous:owns_host_lock";
        let Truth(is_owner) = ask(call, is_owner, json!([role])).await?;
        if is_owner {
            // The home of the program, not the home of the profile that works now.
            let home = made("hermes_constants:get_process_hermes_home", json!([]));
            let named = json!({
                "profiles": Tuple { items: served }, "home": made("builtins:str", json!([home])),
            });
            let publish = own.other("gateway.host_rendezvous:publish_record");
            publish.call_named::<Value>("", [role], named).await?;
        }
        Ok(())
    };
    quiet(write, |error| {
        let kind = error.class_name();
        tracing::debug!("could not record served_profiles ({kind})");
    })
    .await?;
    Ok(Value::Null)
}

/// Reads the settings of a profile in the scope of this profile.
async fn load(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let profile = profile_of(call);
    let home: Value = call.get("profile_home").unwrap_or_default();
    // The secrets can come from another program. That takes time, so it happens once and in a worker thread.
    let secrets = Object::name("hermes_cli.env_loader:hydrate_profile_secret_sources");
    ask::<Value>(call, TO_THREAD, json!([secrets, home])).await?;
    let Truth(is_without_bots) = ask(call, SESSIONS_ONLY, json!([own])).await?;
    if !is_without_bots {
        let install = Object::name("gateway.run_startup:recover_left_core_in");
        let named = json!({"hydrate_secrets": false});
        let installed = Live::name(call, TO_THREAD)
            .make_named("", json!([install, home]), named)
            .await?;
        if let Some(installed) = installed
            && installed.is_true().await?
        {
            own.call::<Value>("_note_profile_installs", json!([profile, installed]))
                .await?;
        }
    }
    let read = async {
        let settings = Live::name(call, "gateway.run:_load_gateway_config")
            .make("", ())
            .await?;
        ask::<Value>(call, "hermes_cli.plugins:discover_plugins", json!([])).await?;
        let plugins = made("hermes_cli.plugins:get_plugin_manager", json!([]));
        let args = json!([plugins, profile, home]);
        own.call::<Value>("_subscribe_plugin_rewire", args).await?;
        let text = "shell-hook/webhook registration failed for profile '%s'";
        let level = json!({"level": 30});
        own.call_named::<Value>("_register_config_hooks", json!([text, profile]), level)
            .await?;
        // When nobody can read the file, a profile that runs already keeps its last good settings.
        let config = if has(&own, CONFIGS, &profile).await? {
            "gateway.run_platform_reconcile:load_platform_config_strict"
        } else {
            "gateway.config:load_gateway_config"
        };
        let config = Live::name(call, config).part_of("", ()).await?;
        let is_open = "gateway.run:_own_policy_open_startup_violation";
        let is_open: Value = ask(call, is_open, json!([config])).await?;
        Ok((settings, config, is_open))
    };
    let (settings, config, is_open) = in_scope(call, &home, read).await?;
    own.call::<Value>("_snapshot_profile_busy_modes", json!([profile, settings]))
        .await?;
    if is_true(&is_open) {
        let what = crate::gateway::python::str_of(&is_open);
        return Err(HermesError::new(
            CONFIG_ERROR,
            format!(
                "Profile '{profile}' enables {what}. Enable GATEWAY_ALLOW_ALL_USERS or the platform allow-all flag for \
                 that profile, or change dm_policy/group_policy away from 'open'."
            ),
        ));
    }
    Ok(json!(config))
}

/// Makes one bot of a profile. `None` is an app without a bot, and the log says why.
async fn prepare(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let (profile, app) = (profile_of(call), app_of(call));
    let name = name_of(&app);
    let home: Value = call.get("profile_home").unwrap_or_default();
    let config = Live::argument(call, "platform_config");
    let bots = Live::argument(call, "profile_map");
    let key = Tuple {
        items: (&profile, &app),
    };
    if !config.field::<Truth>("enabled").await?.0
        || ask::<Truth>(call, SESSIONS_ONLY, json!([own])).await?.0
        || bots.call::<Truth>("__contains__", [&app]).await?.0
        || of_app(&own, HEALERS, &profile, &app).await?.is_some()
        || has(&own, HELD, key).await?
    {
        return Ok(Value::Null);
    }
    let has_token = ask::<Truth>(call, HAS_TOKEN, json!([app, config]));
    let Truth(has_token) = in_scope(call, &home, has_token).await?;
    let Truth(is_one_of_many) = call.get("multiplex").unwrap_or_default();
    if is_one_of_many {
        let unserved = json!([profile, app]);
        if !has_token {
            if name == "whatsapp" {
                own.call::<Value>("_note_unserved_secondary_platform", unserved)
                    .await?;
            }
            tracing::info!(
                "[MULTIPLEX] Profile '{profile}': skipping {name} - no bot credential in this profile's secrets"
            );
            return Ok(Value::Null);
        }
        if name == "relay" {
            own.call::<Value>("_note_unserved_secondary_platform", unserved)
                .await?;
            return Ok(Value::Null);
        }
        if is_shared(&app) {
            tracing::info!(
                "[MULTIPLEX] Profile '{profile}': {name} is served by the default profile's listener at /p/{profile}/ — \
                 not starting a second listener"
            );
            return Ok(Value::Null);
        }
    }
    let made = in_scope(call, &home, make(call, &own, &app, &profile)).await?;
    let (bot, print) = match made {
        Made::Later => return Ok(Value::Null),
        Made::No { heals } => {
            own.call::<Value>(
                "_note_unbuilt_secondary_platform",
                json!([profile, app, heals]),
            )
            .await?;
            return Ok(Value::Null);
        }
        Made::Bot(bot, print) => (bot, print),
    };
    let args = json!([profile, app, bot]);
    let Truth(is_on_shared) = own.call("_serves_on_shared_listener", args).await?;
    if is_on_shared && !has_shared_listener(&own).await? {
        own.call::<Value>("_refuse_listenerless_secondary", json!([profile, app]))
            .await?;
        return Ok(Value::Null);
    }
    own.call::<Value>("_note_secondary_build", json!([profile, app, print]))
        .await?;
    Ok(json!(bot))
}

/// Whether the first profile has a listener that gets the messages of all profiles.
pub(super) async fn has_shared_listener(own: &Live<'_>) -> Result<bool, HermesError> {
    for name in ["API_SERVER", "WEBHOOK"] {
        let app = Object::name(&format!("gateway.config:Platform.{name}"));
        let Truth(is_there) = own.call("_default_owns_platform", [app]).await?;
        if is_there {
            return Ok(true);
        }
    }
    Ok(false)
}

enum Made<'a> {
    /// Its packages come in the background, or it had an error.
    Later,
    No {
        heals: bool,
    },
    Bot(Live<'a>, Value),
}

async fn make<'a>(
    call: &'a Call,
    own: &Live<'a>,
    app: &Value,
    profile: &str,
) -> Result<Made<'a>, HermesError> {
    let (home, config) = (
        Object::argument("profile_home"),
        Object::argument("platform_config"),
    );
    let print = json!([part_of(own, "_secondary_build_print"), home, app, config]);
    let print = own.make("_run_in_executor_with_context", print).await?;
    let print = print.map_or(Value::Null, |print| json!(print));
    let Truth(may_wait) = call.get("defer_install").unwrap_or_default();
    if may_wait {
        let args = json!([profile, home, app, config, print]);
        let Truth(waits) = own.call("_defer_secondary_install", args).await?;
        if waits {
            return Ok(Made::Later);
        }
    }
    // An install waits until the one in the background ends.
    let args = json!([app, config]);
    let bot = own.make("_create_adapter_off_loop_deps", &args);
    let bot = match own.within("_install_turn", [app], bot).await {
        Err(error) if !error.is_cancel() => {
            let (name, kind) = (name_of(app), error.class_name());
            tracing::error!(
                "[MULTIPLEX] Profile '{profile}': _create_adapter('{name}') raised ({kind})"
            );
            return Ok(Made::Later);
        }
        bot => bot?,
    };
    if let Some(bot) = bot
        && bot.is_true().await?
    {
        return Ok(Made::Bot(bot, print));
    }
    let Truth(heals) = own.call("_adapter_may_heal", args).await?;
    Ok(Made::No { heals })
}

/// Makes all bots of a profile, without a connection.
async fn prepare_profile(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let profile = profile_of(call);
    let home = Object::argument("profile_home");
    let (claimed, batch) = (Object::argument("claimed"), Live::argument(call, "batch"));
    let config = own
        .part_of("_load_secondary_profile_config", json!([profile, home]))
        .await?;
    let configs = dict_in(&own, CONFIGS).await?;
    let Truth(is_again) = configs.call("__contains__", [&profile]).await?;
    configs
        .call::<Value>("__setitem__", json!([profile, config]))
        .await?;
    if is_again {
        let args = json!([profile, home, config, claimed]);
        own.call::<Value>("_retire_stale_profile_platforms", args)
            .await?;
    }
    let is_one_of_many = says(&own, "_multiplex_on").await?;
    let bots = json!([profile, made("builtins:dict", json!([]))]);
    let bots = own.part_of(&format!("{OTHERS}.setdefault"), bots).await?;
    let checkpoint: Value = batch.call("checkpoint", ()).await?;
    let install_later = part_of(&batch, "defer_installs");
    let prepare = async {
        let settings = config.part("platforms").await?;
        for app in keys(&settings).await? {
            let config = settings.part_of("__getitem__", [&app]).await?;
            if config.field::<Truth>("enabled").await?.0 {
                own.call::<Value>("_renew_systemd_boot_during_prep", json!([batch, app]))
                    .await?;
            }
            let args = json!([profile, home, app, config, is_one_of_many, bots]);
            let named = json!({"defer_install": install_later});
            let bot = own.make_named("_prepare_one_profile_platform", args, named);
            if let Some(bot) = bot.await? {
                let item = made(
                    module!("_StagedProfileAdapter"),
                    json!([profile, home, app, bot]),
                );
                own.call::<Value>("_stage_or_defer_adapter", json!([item, claimed, batch]))
                    .await?;
            }
        }
        Ok(())
    };
    if let Err(error) = prepare.await {
        let free = part_of(&own, "_release_secondary_claims");
        batch
            .call::<Value>("rollback", json!([free, checkpoint]))
            .await?;
        return Err(error);
    }
    Ok(Value::Null)
}

async fn start_profile(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let batch = Live::name(call, BATCH).part_of("", ()).await?;
    let args = json!([
        profile_of(call),
        Object::argument("profile_home"),
        Object::argument("claimed"),
        batch
    ]);
    own.call::<Value>("_prepare_one_profile_adapters", args)
        .await?;
    let args = json!([batch, Object::argument("claimed")]);
    own.call("_connect_staged_profile_adapters", args).await
}
