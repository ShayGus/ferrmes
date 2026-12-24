//! The chores of the gateway: a thread that does small work each minute, such as old files, old chats and the messages
//! of timed jobs.

use serde_json::{Value, json};

use super::super::tools::{all_of, each_of, tell};
use crate::gateway::{
    access::{
        ask::{Done, except, is_a, must},
        dictionary::Dictionary,
    },
    busy::{NONE, made},
    python::str_of,
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{HermesPath, Object, Tuple, is_true},
    },
};

const DRAIN: &str = "gateway.run:_drain_restart_safe_cron_deliveries";
const HOME: &str = "gateway.run:get_hermes_home";
const LOG: &str = "gateway.run:logger";
const SCOPES: &str = "gateway.run:_handoff_watch_scopes";
const CHORE: &str = "gateway.run:_housekeeping_chore";
const LAUNCH: &str = "gateway.run:_launch_sessions_dir";
const CHANNELS: &str = "Channel directory refresh";
const TIDY: &str = "gateway.run_housekeeping_disk";
/// The two small functions inside of functions of Hermes that another part of Python calls.
const OWNED: &str = "gateway.run:_drain_restart_safe_cron_deliveries.<locals>._owned";
const SERVED: &str = "gateway.run:_start_gateway_housekeeping.<locals>.served_homes";
const OWN: &[&str] = &[
    "adapters",
    "loop",
    "runner",
    "cron_provider",
    "cron_thread",
    "stop_event",
    "provider",
    "config",
];

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    flow!(CHORE, |call, label: Value| async {
        let args = each_of(&Live::argument(call, "args")).await?;
        let named = all_of(call, "kwargs").await?;
        // An error that stays, such as after half an update, would fill the log.
        let work = Live::argument(call, "fn");
        let work = work.later_named("", args, json!(named));
        if let Err(error) = except(work.await)? {
            tracing::debug!("{} error: {}", str_of(&label), error.text());
        }
        Ok(())
    })
    .keeps(&["args", "kwargs"]),
    flow!(
        "gateway.run:_housekeeping_channel_directory",
        |call| async {
            if Live::optional(call, "loop").is_none() {
                return Ok(());
            }
            // The search for channels belongs to the loop of the gateway, and this is another thread.
            let build = "gateway.channel_directory:build_channel_directory";
            let build = made(build, &[Object::argument("adapters")]);
            let named = json!({
                "logger": Object::name(LOG),
                "log_message": "Channel directory refresh scheduling error",
            });
            let start = Live::name(call, "gateway.run:safe_schedule_threadsafe");
            let args = (build, Object::argument("loop"));
            if let Some(work) = start.later_named("", args, named).await? {
                work.call_named::<Value>("result", (), json!({"timeout": 30}))
                    .await?;
            }
            Ok(())
        }
    )
    .keeps(OWN),
    flow!("gateway.run:_housekeeping_misfire_catch_up", |call| async {
        let fire = Live::name(call, "cron.scheduler_provider:fire_overdue_jobs");
        let [provider, adapters, r#loop] =
            ["cron_provider", "adapters", "loop"].map(Object::argument);
        let named = json!({"adapters": adapters, "loop": r#loop});
        let count: Value = fire.call_named("", [provider], named).await?;
        if is_true(&count) {
            tracing::info!("Misfire catch-up: fired {} overdue job(s)", str_of(&count));
        }
        Ok(())
    })
    .keeps(OWN),
    flow!("gateway.run:_housekeeping_curator", |call| async {
        let say = (Object::name("gateway.run:logger.info"), "curator: %s");
        let named = json!({
            "idle_for_seconds": made("builtins:float", &["inf"]),
            "on_summary": made("functools:partial", &say),
            "fence": Object::argument("idle_fence"),
        });
        let run = Live::name(call, "hermes_cli.plugins_idle_tasks:run_idle_jobs");
        run.call_named::<Value>("", (), named).await.map(drop)
    }),
    flow!(
        "gateway.run:_housekeeping_plugin_update_check",
        |call| async {
            // After an update of Hermes itself the old program is still here. New plugins must wait for its restart.
            let look = Live::name(call, "gateway.code_skew:detect_code_skew");
            if look.make("", ()).await?.is_none() {
                let run = look.other("hermes_cli.plugins_cadence:maybe_run_gateway_check");
                let named = json!({"log": Object::name(LOG)});
                run.call_named::<Value>("", (), named).await?;
            }
            Ok(())
        }
    ),
    flow!(LAUNCH, |call| async {
        let near = Live::name(call, HOME);
        let place = (Object::argument("config"), "sessions_dir", Value::Null);
        let folder: Value = near.function("builtins:getattr", place).await?;
        if folder.is_null() {
            return Ok(None);
        }
        let home: HermesPath = near.call("", ()).await?;
        Ok(Some(Tuple {
            items: (home, made("pathlib:Path", &[folder])),
        }))
    })
    .keeps(OWN),
    flow!("gateway.run:_profile_sessions_dir", |call,
                                                launch: Option<
        Tuple<(HermesPath, HermesPath)>,
    >| async {
        // The setting for this folder is only for the profile that started the program.
        let home: HermesPath = Live::name(call, HOME).call("", ()).await?;
        Ok(match launch {
            Some(Tuple {
                items: (own, folder),
            }) if own.path == home.path => folder,
            _ => HermesPath {
                path: home.path.join("sessions"),
            },
        })
    }),
    flow!(
        "gateway.run:_housekeeping_state_db_maintenance",
        |call| async { tidy_chats(&Live::name(call, HOME)).await }
    ),
    flow!(
        "gateway.run:_housekeeping_deferred_fts_retry",
        |call| async {
            let near = Live::name(call, "persistence_assembly:live_stores");
            let scope = near.open("", (), json!({})).await?;
            let work = async {
                for store in scope.object()?.items().await? {
                    if store
                        .says("search.retry_deferred_search_recovery", ())
                        .await?
                    {
                        let place = "persistence_assembly:store_location";
                        let place = store.function::<Value>(place, [store.part("scope").await?]);
                        tracing::info!(
                            "Deferred state.db FTS rebuild completed in-process for {}; full-text search restored.",
                            str_of(&place.await?)
                        );
                    }
                }
                Ok(())
            };
            let result = work.await;
            scope.leave(result).await
        }
    ),
    flow!("gateway.run:_housekeeping_memory_trim", |call| async {
        let trim = Live::name(call, "hermes_cli.mem_trim:trim_memory_when_idle");
        let named = json!({"reason": "messaging gateway housekeeping"});
        trim.call_named::<Value>("", (), named).await.map(drop)
    }),
    flow!("gateway.run:_housekeeping_checkpoint_prune", |call| async {
        let prune = "agent.checkpoints.maintenance:auto_prune_from_config";
        Live::name(call, prune)
            .call::<Value>("", ())
            .await
            .map(drop)
    }),
    flow!(DRAIN, |call| async {
        let send = Live::name(call, "cron.scheduler:drain_delivery_queue");
        match Live::optional(call, "runner") {
            Some(run) => send_for_profiles(&run, &send).await,
            None if Live::optional(call, "adapters").is_some() => {
                let args = ["adapters", "loop"].map(Object::argument);
                send.call::<Value>("", args).await.map(drop)
            }
            None => Ok(()),
        }
    })
    .keeps(OWN),
    inner!(OWNED, |call, name: Value| async {
        let run = Live::argument(call, "runner");
        match run.child("_profile_bot_platforms").await? {
            Some(all) => all.make("get", [name]).await,
            None => Ok(None),
        }
    })
    .keeps(OWN),
    flow!(
        "gateway.run:_start_gateway_housekeeping",
        |call, interval: Value| async {
            Chores::new(&Live::argument(call, "stop_event"))
                .await?
                .run(interval)
                .await
        }
    )
    .keeps(OWN),
    inner!(SERVED, |call| async {
        let Some(run) = Live::optional(call, "runner") else {
            return Ok(vec![Value::Null]);
        };
        let scopes: Vec<Tuple<(Value, Value)>> = run.function(SCOPES, [&run]).await?;
        Ok(scopes.into_iter().map(|scope| scope.items.1).collect())
    })
    .keeps(OWN),
    flow!(
        "gateway.run:_start_cron_ticker",
        |call, interval: Value| async {
            let [stop, adapters, r#loop] = ["stop_event", "adapters", "loop"].map(Object::argument);
            let new = Live::name(call, "cron.scheduler_provider:InProcessCronScheduler");
            let named = json!({"adapters": adapters, "loop": r#loop, "interval": interval});
            let ticker = new.part_of("", ()).await?;
            ticker
                .call_named::<Value>("start", [stop], named)
                .await
                .map(drop)
        }
    )
    .keeps(OWN),
    flow!("gateway.run:_stop_cron_provider", |call| async {
        let provider = Live::argument(call, "provider");
        match provider.call::<Value>("stop", ()).await {
            Err(error) if is_a(&provider, &error, &["builtins:SystemExit"]).await? => {
                tracing::warn!(
                    "Cron provider stop() attempted to exit the gateway with code {}; ignoring",
                    error.arg(0).map_or_else(|| "None".into(), str_of)
                );
            }
            result => {
                if let Err(error) = except(result)? {
                    tracing::debug!("Cron provider stop() error: {}", error.text());
                }
            }
        }
        Ok(())
    })
    .keeps(OWN),
    flow!(
        "gateway.run:_shutdown_gateway_health_export",
        |call| async {
            const NAME: &str = "_gateway_health_export_runtime";
            let run = Live::argument(call, "runner");
            let Some(export) = run.child(NAME).await? else {
                return Ok(());
            };
            run.set(NAME, Value::Null).await?;
            if except(export.call::<Value>("shutdown", ()).await)?.is_err() {
                tracing::debug!("gateway health OTLP export shutdown failed");
            }
            Ok(())
        }
    )
    .keeps(OWN),
    flow!("gateway.run:_gateway_stderr_formatter", |_call| async {
        let form = "%(asctime)s %(levelname)s %(name)s: %(message)s";
        Ok(made("agent.redact:RedactingFormatter", &[form]))
    }),
];

/// Puts old chats of one profile away and deletes very old ones, if the person switched this on.
async fn tidy_chats(near: &Live<'_>) -> Done<()> {
    let config: Dictionary = near.function("hermes_cli.config:load_config", ()).await?;
    let config = Dictionary::or_empty(config.named("sessions"));
    let (puts_away, deletes) = (
        config.some("auto_archive").is_some(),
        config.some("auto_prune").is_some(),
    );
    if !puts_away && !deletes {
        return Ok(());
    }
    let number = |class: &str, name: &str, normal: i64| {
        let value = config.named(name).cloned().unwrap_or_else(|| normal.into());
        made(&format!("builtins:{class}"), &[value])
    };
    let pause = || number("int", "min_interval_hours", 24);
    let storage = |name: &str| near.other(&format!("persistence_assembly:{name}"));
    let scope = storage("profile_scope").part_of("", ()).await?;
    let open = storage("open_persistence");
    let store = open
        .part_of_named("", [&scope], json!({"eager": true}))
        .await?;
    let work = async {
        if puts_away {
            let named = json!({
                "idle_days": number("float", "auto_archive_days", 3),
                "min_interval_hours": pause(),
            });
            let run = store.other("session_retention:run_auto_archive");
            run.call_named::<Value>("", [&store], named).await?;
        }
        if deletes {
            let admin = storage("open_store_admin");
            let admin = admin
                .part_of_named("", [&scope], json!({"read_only": false}))
                .await?;
            let media = made("gateway.session_ingress_media:native_inputs_root", &NONE);
            let folder = "gateway.run:_profile_sessions_dir";
            let named = json!({
                "store_home": scope.field::<Value>("profile_dir").await?,
                "media_root": made("builtins:str", &[media]),
                "retention_days": number("int", "retention_days", 90),
                "min_interval_hours": pause(),
                "min_vacuum_interval_days": number("int", "min_vacuum_interval_days", 30),
                "vacuum": config.named("vacuum_after_prune").is_none_or(is_true),
                "sessions_dir": made(folder, &[Object::argument("launch")]),
            });
            let run = store.other("session_retention:run_auto_prune_and_vacuum");
            run.call_named::<Value>("", (&store, admin), named).await?;
        }
        Ok(())
    };
    let result = work.await;
    tell(&store, "close", ()).await?;
    result
}

/// Sends the messages that timed jobs left for each profile, through the bots of that profile.
async fn send_for_profiles(run: &Live<'_>, send: &Live<'_>) -> Done<()> {
    let scopes: Vec<Tuple<(Option<String>, Value)>> = run.function(SCOPES, [run]).await?;
    for Tuple {
        items: (name, home),
    } in scopes
    {
        let own = match &name {
            None => run.given_or_none("adapters"),
            Some(name) => match run.child("_profile_adapters").await? {
                Some(all) => all.make("get", [name]).await?,
                None => None,
            },
        };
        let Some(own) = own else {
            continue;
        };
        let home = if is_true(&home) {
            home
        } else {
            made(HOME, &NONE)
        };
        let work = async {
            let own = match &name {
                Some(name) => {
                    // An app that the profile has no bot for goes through the bot of the main profile.
                    let known = json!({"runner": run, "name": name});
                    let is_owned = run.callback(OWNED, known, &[]).await?;
                    let choose = "cron.scheduler_preflight:cron_delivery_adapters";
                    let main = Object::argument("adapters");
                    must(run.made_by(choose, (own, is_owned, main)).await?)?
                }
                None => own,
            };
            let args = (own, Object::argument("loop"));
            send.call::<Value>("", args).await.map(drop)
        };
        let scope = run.other("gateway.run:_profile_runtime_scope");
        scope.within("", [home], work).await?;
    }
    Ok(())
}

/// One chore. It runs each time after this number of rounds.
struct Chore {
    rounds: u64,
    label: Value,
    work: Value,
}

impl Chore {
    fn new(rounds: u64, label: &str, work: Value) -> Self {
        let label = label.into();
        Self {
            rounds,
            label,
            work,
        }
    }
}

struct Chores<'a> {
    stop: Live<'a>,
    all: Vec<Chore>,
    /// It ends the small tasks of plugins when the gateway ends.
    fence: Live<'a>,
    /// It wakes the thread early when a timed job leaves a message.
    queue: Option<Live<'a>>,
}

/// A function of the main file.
fn own(name: &str) -> Value {
    json!(Object::name(&format!("gateway.run:{name}")))
}

/// A function that keeps the disk in order.
fn tidy(name: &str) -> Value {
    json!(Object::name(&format!("{TIDY}:{name}")))
}

/// `functools.partial(work, args)`.
fn with(work: Value, args: &[&Value]) -> Value {
    let mut all = vec![work];
    all.extend(args.iter().copied().cloned());
    made("functools:partial", &all)
}

impl<'a> Chores<'a> {
    async fn new(stop: &Live<'a>) -> Done<Self> {
        let [run, adapters, r#loop] =
            ["runner", "adapters", "loop"].map(|name| json!(Object::argument(name)));
        let has_apps = ["adapters", "runner"]
            .into_iter()
            .any(|name| stop.given_or_none(name).is_some());
        let fence = stop.other("hermes_cli.plugins_idle_tasks:IdleTaskFence");
        let fence = fence.part_of("", [stop]).await?;
        let drain = own("_drain_restart_safe_cron_deliveries");
        let drain = with(drain, &[&adapters, &r#loop, &run]);
        // The first chore says that this thread still works. When another one hangs, the next sign does not come.
        let mut all = vec![Chore::new(
            1,
            "Runtime heartbeat",
            own("_write_runtime_status_quiet"),
        )];
        if has_apps {
            let label = stop.other("gateway.run_delivery_queue_watch:DRAIN_LABEL");
            let label: String = label.field("").await?;
            all.push(Chore::new(1, &label, drain.clone()));
        }
        let channels = with(
            own("_housekeeping_channel_directory"),
            &[&adapters, &r#loop],
        );
        let ask = with(tidy("maybe_post_auto_prune_prompt"), &[&run, &r#loop]);
        all.extend([
            Chore::new(5, CHANNELS, channels),
            Chore::new(60, "Media cache cleanup", tidy("housekeeping_media_caches")),
            Chore::new(60, "Paste sweep", tidy("housekeeping_paste_sweep")),
            Chore::new(1, "Disk reserve", tidy("tend_reserve")),
            Chore::new(1, "Auto-prune low-disk prompt", ask),
        ]);
        // A new start of the timed jobs replaces the object, so each round looks for it again.
        let now = |name: &str, first: &str| {
            made("builtins:getattr", &(&run, name, Object::argument(first)))
        };
        if stop.given_or_none("cron_provider").is_some() {
            let provider = now("_cron_provider", "cron_provider");
            let late = own("_housekeeping_misfire_catch_up");
            let late = with(late, &[&provider, &adapters, &r#loop]);
            all.push(Chore::new(5, "Misfire catch-up sweep", late));
        }
        if stop.given_or_none("cron_thread").is_some() {
            let start = made("operator:methodcaller", &["restart_if_dead"]);
            let start = with(start, &[&now("_cron_thread", "cron_thread")]);
            all.push(Chore::new(1, "Cron ticker supervisor", start));
        }
        all.extend(Self::for_profiles(stop, &run, &fence).await?);
        let queue = if has_apps {
            let homes = stop.callback(SERVED, json!({"runner": run}), &[]).await?;
            let watch = "gateway.run_delivery_queue_watch:DeliveryQueueWatch";
            stop.made_by(watch, (homes, drain)).await?
        } else {
            None
        };
        Ok(Self {
            stop: stop.part("").await?,
            all,
            fence,
            queue,
        })
    }

    /// The chores that each profile needs for itself, and the ones that come after them.
    async fn for_profiles(stop: &Live<'a>, run: &Value, fence: &Live<'a>) -> Done<Vec<Chore>> {
        let each = stop.other("gateway.run_profile_reconcile:profile_scoped_chore");
        let each = async |rounds: u64, label: &str, work: Value| {
            let work = each.part_of("", (run, work)).await?;
            Done::Ok(Chore::new(rounds, label, json!(work)))
        };
        // The own folder of the main profile. Here no other profile is active.
        let config = made("builtins:getattr", &(run, "config", Value::Null));
        let launch: Value = stop.function(LAUNCH, [config]).await?;
        let skills = with(own("_housekeeping_curator"), &[&json!(fence)]);
        let chats = with(own("_housekeeping_state_db_maintenance"), &[&launch]);
        let plugins = own("_housekeeping_plugin_update_check");
        let search = own("_housekeeping_deferred_fts_retry");
        let results = tidy("housekeeping_settled_results");
        let memory = own("_housekeeping_memory_trim");
        let servers = "gateway.run_profile_reconcile:_mcp_config_reconciler";
        let servers = json!(stop.other(servers).part_of("", [run]).await?);
        let scratch = with(tidy("housekeeping_scratch_prune"), &[run]);
        // The last one can take a long time.
        let checkpoints = own("_housekeeping_checkpoint_prune");
        Ok(vec![
            each(60, "Curator tick", skills).await?,
            each(60, "state.db maintenance tick", chats).await?,
            each(1, "Plugin update check", plugins).await?,
            Chore::new(1, "Deferred FTS retry tick", search),
            Chore::new(1, "Settled result compaction tick", results),
            Chore::new(1, "gateway housekeeping memory trim", memory),
            Chore::new(1, "MCP config reconcile", servers),
            Chore::new(1, "Scratch prune tick", scratch),
            each(1, "Checkpoint prune tick", checkpoints).await?,
        ])
    }

    /// Does the chores until the gateway ends.
    async fn run(self, interval: Value) -> Done<()> {
        tracing::info!(
            "Gateway housekeeping started (interval={}s)",
            str_of(&interval)
        );
        let chore = self.stop.other(CHORE);
        let mut round = 0_u64;
        while !self.stop.says("is_set", ()).await? {
            round += 1;
            for Chore {
                rounds,
                label,
                work,
            } in &self.all
            {
                if !round.is_multiple_of(*rounds) {
                    continue;
                }
                if label != CHANNELS || self.has_apps().await? {
                    chore.call::<Value>("", (label, work)).await?;
                }
            }
            let wait = "gateway.run_delivery_queue_watch:wait_for_next_tick";
            let args = (&self.stop, &interval, &self.queue, Object::name(CHORE));
            self.stop.function::<Value>(wait, args).await?;
        }
        let end: Value = self.fence.call("close", ()).await?;
        tracing::info!(
            "Gateway housekeeping stopped (idle-task runs settled: {})",
            str_of(&end)
        );
        Ok(())
    }

    async fn has_apps(&self) -> Done<bool> {
        match self.stop.given_or_none("adapters") {
            Some(apps) => apps.is_true().await,
            None => Ok(false),
        }
    }
}
