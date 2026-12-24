//! The gateway itself: the object with its settings, its chats and its storage, from the start of the program.

use serde_json::{Value, json};

use crate::{
    access::ask::{Done, except, must, set_name, things},
    busy::{NONE, made},
    commands::step::log_error,
    rules::{
        Answer, HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Object, Truth, Tuple},
    },
};

use super::tools::{fields, given, inside, made_with, or_log, run_in, set_all, tell};

macro_rules! run {
    ($name:literal) => {
        concat!("gateway.run:", $name)
    };
}

macro_rules! runner {
    ($name:literal) => {
        concat!("gateway.run:GatewayRunner.", $name)
    };
}

macro_rules! start {
    ($name:literal) => {
        concat!("gateway.run_runtime_init:GatewayRuntimeInitMixin.", $name)
    };
}

const UNPINNED: &str = run!("_SESSION_DB_UNPINNED");
const PINNED: &str = "_session_db_pinned";
const CACHE: &str = "_session_db_handle_cache";
const HANDLES: &str = "_session_db_handles";
const HANDLES_LOCK: &str = "_session_db_handles_lock";
const OWNED: &str = "_session_db_owned";
const INIT_ERROR: &str = "_session_db_init_error";

pub(super) const RULES: &[Rule] = &[
    // The name of the gateway of this process. It finds nothing before there is one.
    Rule::plain(run!("_gateway_runner_ref"), &[], |_| {
        Answer::of(&Value::Null)
    }),
    flow!(runner!("__init__"), |call| async {
        make(&Live::argument(call, "self")).await
    }),
    flow!(runner!("_sessions_map"), |call| async {
        chats(&Live::argument(call, "self")).await
    }),
    flow!(runner!("_session_state"), |call| async {
        let chats = Live::argument(call, "self")
            .part_of("_sessions_map", ())
            .await?;
        let key = given("session_key");
        if let Some(state) = chats.make("get", [&key]).await? {
            return Ok(state);
        }
        let state = chats.other(run!("SessionState")).part_of("", ()).await?;
        chats.put("", key, &state).await?;
        Ok::<_, HermesError>(state)
    }),
    flow!(runner!("_peek_session_state"), |call| async {
        match Live::argument(call, "self").child("_sessions").await? {
            Some(chats) => chats.make("get", [given("session_key")]).await,
            None => Ok(None),
        }
    }),
    flow!(runner!("_is_session_running"), |call| async {
        let this = Live::argument(call, "self");
        match this
            .make("_peek_session_state", [given("session_key")])
            .await?
        {
            Some(state) => Ok(state.child("turn.agent").await?.is_some()),
            None => Ok::<_, HermesError>(false),
        }
    }),
    flow!(runner!("_running_agent_items"), |call| async {
        let chats = Live::argument(call, "self")
            .part_of("_sessions_map", ())
            .await?;
        let mut rows = Vec::new();
        for (key, agent) in running(&chats).await? {
            rows.push(Tuple {
                items: (key, agent),
            });
        }
        Ok::<_, HermesError>(rows)
    }),
    flow!(runner!("_running_agent_count"), |call| async {
        Live::argument(call, "self")
            .part("_running_agents")
            .await?
            .length()
            .await
    }),
    flow!(runner!("_running_agent_ids"), |call| async {
        let this = Live::argument(call, "self");
        let mut ids = Vec::new();
        for (_, agent) in ready(&this).await? {
            ids.push(made("builtins:id", &[agent]));
        }
        Ok::<_, HermesError>(made("builtins:set", &[ids]))
    }),
    flow!(runner!("_snapshot_running_agents"), |call| async {
        let agents = ready(&Live::argument(call, "self")).await?;
        let rows = agents.into_iter().map(|(key, agent)| Tuple {
            items: (key, agent),
        });
        Ok::<_, HermesError>(made("builtins:dict", &[rows.collect::<Vec<_>>()]))
    }),
    flow!(runner!("_session_db"), |call| async {
        let this = Live::argument(call, "self");
        if is_pinned(&this).await? {
            return this.child(PINNED).await;
        }
        this.make("_open_session_db_for_active_scope", ()).await
    }),
    flow!(runner!("_open_session_db_for_active_scope"), |call| async {
        let this = Live::argument(call, "self");
        let scope = this
            .other("persistence_assembly:profile_scope")
            .part_of("", ())
            .await?;
        let cache = if let Some(cache) = this.child(CACHE).await? {
            cache
        } else {
            this.set(CACHE, new_cache(&this)).await?; // for a gateway without a constructor, as in a test
            this.part(CACHE).await?
        };
        let known = json!({"self": &this, "scope": &scope});
        let open = runner!("_open_session_db_for_active_scope.<locals>._open");
        let open = this.callback(open, known, &[]).await?;
        let back = runner!("_open_session_db_for_active_scope.<locals>._recovered");
        let back = this.callback(back, json!({"self": &this}), &[]).await?;
        let named = json!({"raise_on_error": given("raise_on_error"), "on_recovered": back});
        cache
            .make_named("get", (inside(&scope, "profile_dir"), open), named)
            .await
    }),
    inner!(
        runner!("_open_session_db_for_active_scope.<locals>._open"),
        |call| async {
            open_storage(
                &Live::argument(call, "self"),
                &Live::argument(call, "scope"),
            )
            .await
        }
    ),
    inner!(
        runner!("_open_session_db_for_active_scope.<locals>._recovered"),
        |call| async {
            Live::argument(call, "self")
                .set(INIT_ERROR, Value::Null)
                .await?;
            tracing::info!("SQLite session store recovered");
            Ok::<_, HermesError>(())
        }
    ),
    flow!(runner!("close_all_session_db_handles"), |call| async {
        let this = Live::argument(call, "self");
        // The handles that belong to the store of the chats stay open. The store closes them.
        let owned = this.child(OWNED).await?;
        let owned = owned.map_or_else(|| json!([]), |owned| json!(owned));
        let known = json!({"owned": owned});
        let close = runner!("close_all_session_db_handles.<locals>._close");
        let close = this.callback(close, known, &["handle"]).await?;
        tell(&this, "_session_db_handle_cache.close_all", [close]).await
    }),
    inner!(
        runner!("close_all_session_db_handles.<locals>._close"),
        |call| async {
            let handle = Live::argument(call, "handle");
            let mut is_own = false;
            for own in things(&handle, given("owned")).await? {
                is_own |= own.same(&handle).await?;
            }
            if is_own && let Err(error) = except(handle.call::<Value>("close", ()).await)? {
                let error = error.text();
                tracing::debug!("Storage handle close error during handle sweep: {error}");
            }
            Ok::<_, HermesError>(())
        }
    )
    .keeps(&["owned"]),
    flow!(runner!("async_session_store"), |call| async {
        let this = Live::argument(call, "self");
        // Both can be `None`: a gateway without a store has one object for that too.
        let store = inside(&this, "session_store");
        if let Some(ready) = this.child("_async_session_store").await?
            && this
                .function::<bool>("operator:is_", (inside(&ready, "_store"), &store))
                .await?
        {
            return Ok(ready);
        }
        let new = this
            .other(run!("AsyncSessionStore"))
            .part_of("", [store])
            .await?;
        this.set("_async_session_store", &new).await?;
        Ok::<_, HermesError>(new)
    }),
    flow!(start!("_init_runtime_settings"), |call| async {
        settings(&Live::argument(call, "self")).await
    }),
    flow!(start!("_init_session_store"), |call| async {
        let this = Live::argument(call, "self");
        let name = start!("_init_session_store.<locals>.<lambda>");
        let is_busy = this.callback(name, json!({}), &["key"]).await?;
        let config = inside(&this, "config");
        let store = this.other(run!("SessionStore"));
        let args = (inside(&this, "config.sessions_dir"), &config);
        let named = json!({"has_active_processes_fn": is_busy});
        this.set("session_store", store.part_of_named("", args, named).await?)
            .await?;
        let store = inside(&this, "session_store");
        let rows = [
            (
                "_async_session_store",
                made(run!("AsyncSessionStore"), &[store]),
            ),
            ("delivery_router", made(run!("DeliveryRouter"), &[config])),
        ];
        set_all(&this, &rows).await
    }),
    inner!(
        start!("_init_session_store.<locals>.<lambda>"),
        |call| async {
            let programs = Live::name(call, "terminal_backends.process_registry:process_registry");
            programs
                .call::<Value>("has_active_for_session", [given("key")])
                .await
        }
    ),
    Rule::plain(start!("_init_lifecycle_state"), &[], |_| {
        fields(&lifecycle())
    }),
    flow!(start!("_init_runtime_caches"), |call| async {
        let this = Live::argument(call, "self");
        let launch: Value = this.call("_active_profile_name", ()).await?;
        let many = this
            .known_field::<Truth>("config.multiplex_profiles")
            .await?;
        let primary = if many.is_some_and(|many| many.0) {
            "default".into()
        } else {
            launch.clone()
        };
        let rows = [
            // One agent for each chat keeps the cache of its prompt. A new agent for each message costs ten times more.
            ("_agent_cache", made("collections:OrderedDict", &NONE)),
            ("_agent_cache_lock", made("threading:Lock", &NONE)),
            ("_kanban_notifier_profile", launch),
            ("_primary_profile_name", primary),
            ("_failed_platforms", json!({})),
            ("_fatal_handler_tasks", made("builtins:set", &NONE)),
            (
                "_slash_confirm_counter",
                made("gateway.platforms.helpers:prompt_id_counter", &NONE),
            ),
        ];
        set_all(&this, &rows).await
    }),
    flow!(start!("_init_session_db"), |call| async {
        storages(&Live::argument(call, "self")).await
    }),
    inner!(start!("_init_session_db.<locals>.<lambda>"), |call| async {
        let clean = Live::name(call, run!("_housekeeping_state_db_maintenance"));
        clean.call::<Value>("", [given("_launch_sessions")]).await
    }),
    flow!(start!("persistence"), |call| async {
        let this = Live::argument(call, "self");
        if is_pinned(&this).await? {
            return Ok(None);
        }
        match this.child("session_store").await? {
            Some(store) => store.child("persistence").await,
            None => this.make("_open_session_db_for_active_scope", ()).await,
        }
    }),
    Rule::plain(start!("_init_registries_and_clocks"), &[], |_| {
        let now = || made("time:time", &NONE);
        let modes = made(
            "operator:call",
            &[json!(Object::argument("self._load_voice_modes"))],
        );
        fields(&[
            ("pairing_store", made("gateway.pairing:PairingStore", &NONE)),
            ("pairing_stores", json!({})),
            ("hooks", made("gateway.hooks:ProfileHookRegistries", &NONE)),
            ("_voice_mode", modes),
            ("_recent_voice_transcripts", json!({})),
            ("_background_tasks", made("builtins:set", &NONE)),
            ("_gateway_started_at", now()),
            ("_loop_heartbeat_task", Value::Null),
            ("_loop_floor_timer_handle", Value::Null),
            ("_loop_liveness_watchdog", Value::Null),
            // The time of the last message. A new gateway is not idle.
            ("_last_inbound_at", now()),
            ("_scale_to_zero_cooldown_until", 0.0.into()),
            ("_scale_to_zero_refusals", 0.into()),
            ("_scale_to_zero_no_suspend_logged", false.into()),
            ("_scale_to_zero_direct_platform_logged", false.into()),
        ])
    }),
];

/// The constructor of the gateway.
async fn make(this: &Live<'_>) -> Done<()> {
    let is_given = this.given_or_none("config").is_some();
    let config = match this.given_or_none("config") {
        None => {
            this.made_by(run!("load_gateway_config_for_runner"), ())
                .await?
        }
        config => config,
    };
    this.set("config", &config).await?;
    if is_given {
        // The settings of a test or of `--config` do not make one profile a gateway for all.
        let decide = "hermes_cli.gateway_multiplex_mode:standalone_launcher_decision";
        if let Some(decision) = this.made_by(decide, [&config]).await? {
            let log = "hermes_cli.gateway_multiplex_mode:log_multiplex_decision";
            this.function::<()>(log, [decision]).await?;
        }
    }
    // With more than one profile, a login without a profile is an error, and never the login of another one.
    let lock = async {
        let many = made("builtins:getattr", &(&config, "multiplex_profiles", false));
        let many = made("builtins:bool", &[many]);
        this.function::<()>("agent.secret_scope:set_multiplex_active", [many])
            .await
    };
    or_log(lock.await, "could not set multiplex-active flag")?;
    let rows = [
        ("adapters", json!({})),
        (INIT_ERROR, Value::Null),
        ("_profile_adapters", json!({})),
        ("_profile_configs", json!({})),
    ];
    set_all(this, &rows).await?;
    tell(this, "_warn_if_docker_media_delivery_is_risky", ()).await?;
    set_name(
        this,
        run!("_gateway_runner_ref"),
        &made("weakref:ref", &[this]),
    )
    .await?;
    for step in [
        "_init_runtime_settings",
        "_init_session_store",
        "_init_lifecycle_state",
        "_init_runtime_caches",
        "_init_session_db",
        "_init_registries_and_clocks",
    ] {
        tell(this, step, ()).await?;
    }
    Ok(())
}

/// The settings that each turn needs, from the file of the settings.
async fn settings(this: &Live<'_>) -> Done<()> {
    let load = |method| run_in(this, method, vec![]);
    let config = || made(run!("_load_gateway_config"), &NONE);
    let rows = [
        ("_prefill_messages", load("_load_prefill_messages")),
        ("_reasoning_config", load("_load_reasoning_config")),
        ("_service_tier", load("_load_service_tier")),
        ("_show_reasoning", load("_load_show_reasoning")),
        ("_busy_input_mode", load("_load_busy_input_mode")),
        ("_busy_text_mode", load("_load_busy_text_mode")),
        ("_busy_input_modes_by_profile", json!({})),
        ("_busy_text_modes_by_profile", json!({})),
        (
            "_busy_text_timing",
            run_in(this, "_busy_text_timing_from_config", vec![config()]),
        ),
        ("_busy_text_timing_by_profile", json!({})),
        (
            "_human_delay",
            run_in(this, "_human_delay_from_config", vec![config()]),
        ),
        ("_human_delay_by_profile", json!({})),
        (
            "_restart_drain_timeout",
            load("_load_restart_drain_timeout"),
        ),
        ("_stop_requested_by_signal", false.into()),
    ];
    set_all(this, &rows).await?;
    // On a Mac, the system ends the gateway after this time.
    let drain = vec![inside(this, "_restart_drain_timeout")];
    let rows = [
        (
            "_launchd_exit_timeout_s",
            run_in(this, "_load_launchd_exit_timeout", drain),
        ),
        (
            "_restart_after_turn_timeout",
            load("_load_restart_after_turn_timeout"),
        ),
        ("_cron_drain_timeout", load("_load_cron_drain_timeout")),
        (
            "_signal_interrupt_grace_timeout",
            load("_load_signal_interrupt_grace_timeout"),
        ),
        ("_provider_routing", load("_load_provider_routing")),
        ("_fallback_model", load("_load_fallback_model")),
    ];
    set_all(this, &rows).await
}

/// The start values of the stop, the restart, the chats and the messages about finished programs.
fn lifecycle() -> Vec<(&'static str, Value)> {
    let lock = || made("threading:Lock", &NONE);
    let ordered = || made("collections:OrderedDict", &NONE);
    let set = || made("builtins:set", &NONE);
    let mut rows = vec![
        ("_shutdown_event", made("asyncio:Event", &NONE)),
        ("_profile_failed_platforms", json!({})),
        ("_profile_bot_platforms", json!({})),
        ("_startup_time", made("time:time", &NONE)),
        ("_executor_lock", lock()),
        // All values of a chat are here. The other parts ask `_session_state` and `_peek_session_state`.
        ("_sessions", json!({})),
        // Two names of a chat can have the same history. Only one turn at a time reads and writes it.
        (
            "_turn_leases",
            made(run!("SessionTurnLeaseRegistry"), &NONE),
        ),
        ("_session_stall_notified", json!({})),
        ("_transcript_lag_streaks", json!({})),
        ("_startup_restore_queue", json!([])),
        ("_startup_restore_tasks", json!([])),
        ("_session_sources", ordered()),
        ("_session_sources_max", 512.into()),
        ("_completion_delivery_lock", lock()),
        ("_completion_deliveries_inflight", set()),
        ("_completion_deliveries_delivered", ordered()),
        ("_completion_delivery_retention", 2048.into()),
        // More than one program can end at the same moment. The agent gets one message about all of them.
        ("_completion_notification_batches", json!({})),
        ("_completion_notification_batch_tasks", json!({})),
        ("_completion_notification_batch_flush_tasks", set()),
        ("_completion_notification_batch_window", 0.1.into()),
    ];
    let off = [
        "_running",
        "_exit_cleanly",
        "_exit_with_failure",
        "_draining",
        "_external_drain_active",
        "_restart_requested",
        "_signal_initiated_shutdown",
        "_restart_task_started",
        "_restart_detached",
        "_restart_via_service",
        "_detached_restart_helper_started",
        "_booted_from_restart",
        "_executor_closing",
        "_startup_restore_in_progress",
        "_platform_lock_takeover_on_start",
        "_completion_notification_batches_stopping",
    ];
    rows.extend(off.map(|name| (name, false.into())));
    let empty = [
        "_gateway_loop",
        "_exit_reason",
        "_exit_code",
        "_systemd_watchdog",
        "_restart_command_source",
        "_stop_task",
        "_restart_task",
        "_executor",
        "_housekeeping_executor",
    ];
    rows.extend(empty.map(|name| (name, Value::Null)));
    rows
}

/// Opens the storage of the chats, and cleans it for each profile.
async fn storages(this: &Live<'_>) -> Done<()> {
    let rows = [
        (PINNED, json!(Object::name(UNPINNED))),
        (HANDLES, json!({})),
        (HANDLES_LOCK, made("threading:Lock", &NONE)),
    ];
    set_all(this, &rows).await?;
    this.set(CACHE, new_cache(this)).await?;
    let open = "_open_session_db_for_active_scope";
    let opened = this
        .make_named(open, (), json!({"raise_on_error": true}))
        .await;
    if let Err(error) = except(opened)? {
        // The person gets a message about it when the chat apps are connected.
        let text = error.text();
        let line = format!("SQLite session store not available: {text}");
        log_error(this, "gateway.run_runtime_init", "warning", &line, &error).await?;
        this.set(INIT_ERROR, text).await?;
    }
    // The folder of this profile, before the work takes the settings of another one.
    let folder = this
        .made_by(run!("_launch_sessions_dir"), [inside(this, "config")])
        .await?;
    let name = start!("_init_session_db.<locals>.<lambda>");
    let clean = this
        .callback(name, json!({"_launch_sessions": folder}), &["_label"])
        .await?;
    let each = Object::name("gateway.run_profile_reconcile:_for_each_served_profile");
    let work = made("functools:partial", &(each, this, clean));
    this.function::<Value>(
        run!("_housekeeping_chore"),
        ("state.db startup maintenance", work),
    )
    .await?;
    Ok(())
}

fn new_cache(this: &Live<'_>) -> Value {
    let named = json!({"handles": inside(this, HANDLES), "lock": inside(this, HANDLES_LOCK)});
    made_with(
        "gateway.session_db_recovery:RecoverableHandleCache",
        &NONE,
        named,
    )
}

/// The storage of the profile. It is the one of the store of the chats, so that both read and write the same.
async fn open_storage<'a>(this: &Live<'a>, scope: &Live<'a>) -> Done<Live<'a>> {
    if let Some(store) = this.child("session_store").await? {
        let storage = store.make("_scoped_persistence", ()).await?;
        return storage.ok_or_else(|| {
            HermesError::new(
                "builtins:RuntimeError",
                "SessionStore SQLite handle unavailable",
            )
        });
    }
    let open = this.other("persistence_assembly:open_persistence");
    let handle = match open.make_named("", [scope], json!({"eager": true})).await {
        Err(error) if !error.is_cancel() => {
            let text = error.text();
            tracing::warn!("SQLite session store not available: {text}");
            return Err(error);
        }
        handle => must(handle?)?,
    };
    let owned = this.part("__dict__").await?;
    let owned = owned.part_of("setdefault", (OWNED, json!([]))).await?;
    tell(&owned, "append", [&handle]).await?;
    Ok(handle)
}

/// Whether a test put its own storage there.
async fn is_pinned(this: &Live<'_>) -> Done<bool> {
    let pinned = made("builtins:getattr", &(this, PINNED, Object::name(UNPINNED)));
    this.function("operator:is_not", (pinned, Object::name(UNPINNED)))
        .await
}

async fn chats<'a>(this: &Live<'a>) -> Done<Live<'a>> {
    if let Some(chats) = this.child("_sessions").await? {
        return Ok(chats);
    }
    this.set("_sessions", json!({})).await?;
    this.part("_sessions").await
}

/// The chats with a turn, and the agent of each.
async fn running<'a>(chats: &Live<'a>) -> Done<Vec<(Value, Live<'a>)>> {
    let mut found = Vec::new();
    for row in things(chats, run_in(chats, "items", vec![])).await? {
        if let Some(state) = row.item(1).await?
            && let Some(agent) = state.child("turn.agent").await?
        {
            found.push((row.value(0).await?, agent));
        }
    }
    Ok(found)
}

/// The same without the turns whose agent does not exist yet.
async fn ready<'a>(this: &Live<'a>) -> Done<Vec<(Value, Live<'a>)>> {
    let waiting = this.other(run!("_AGENT_PENDING_SENTINEL"));
    let mut found = Vec::new();
    for row in things(this, run_in(this, "_running_agent_items", vec![])).await? {
        if let Some(agent) = row.item(1).await?
            && !agent.same(&waiting).await?
        {
            found.push((row.value(0).await?, agent));
        }
    }
    Ok(found)
}
