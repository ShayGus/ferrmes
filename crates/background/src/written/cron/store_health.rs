//! `cron.store_health` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.store_health:_report_fields`
fn report_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = locals.take("store");
        let error = locals.take("error");
        let since = locals.take("since");
        let since_text = if since.is_none() {
            text("unknown")
        } else {
            world
                .call(
                    &world
                        .call(
                            &world
                                .call(
                                    &world.look_up("cron.store_health:datetime").await?,
                                    "fromtimestamp",
                                    Args::new([since.clone()]),
                                )
                                .await?,
                            "astimezone",
                            Args::default(),
                        )
                        .await?,
                    "isoformat",
                    Args::default().with("timespec", text("seconds")),
                )
                .await?
        };
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("store"), store.clone());
            new_1.put(text("error"), error.clone());
            new_1.put(text("since"), since_text.clone());
            new_1.put(
                text("fix"),
                world
                    .call(
                        &world.look_up("cron.store_health:FIX_HINT").await?,
                        "format",
                        Args::default().with("store", store.clone()),
                    )
                    .await?,
            );
            new_1.done()
        })
    })
}

/// `cron.store_health:StoreDegraded.skipped_runs`
fn store_degraded_skipped_runs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:len",
            Args::new([world.get(&this, "skipped").await?]),
        )
        .await
    })
}

/// `cron.store_health:StoreDegraded.notice_fields`
fn store_degraded_notice_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:dict",
            Args::new([call(
                world,
                "cron.store_health:_report_fields",
                Args::new([
                    world.get(&this, "store").await?,
                    world.get(&this, "error").await?,
                    world.get(&this, "since").await?,
                ]),
            )
            .await?])
            .with("skipped", world.get(&this, "skipped_runs").await?),
        )
        .await
    })
}

/// `cron.store_health:set_transition_listener`
fn set_transition_listener(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fn_ = locals.take("fn");
        put_global(world, "cron.store_health", "_listener", fn_.clone()).await?;
        Ok(Val::None)
    })
}

/// `cron.store_health:_notify`
fn notify(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let record = locals.take("record");
        let listener = world.look_up("cron.store_health:_listener").await?;
        if listener.is_none() {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            world
                .call(
                    &listener,
                    "__call__",
                    Args::new([event.clone(), record.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("cron.store_health:logger").await?,
                            "debug",
                            Args::new([
                                text("Cron store %s transition listener failed"),
                                event.clone(),
                            ])
                            .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        Ok(Val::None)
    })
}

/// `cron.store_health:_active_cron_dir`
fn active_cron_dir(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let current_cron_store = world.look_up("cron.jobs:_current_cron_store").await?;
        world
            .get(
                &world
                    .call(&current_cron_store, "__call__", Args::default())
                    .await?,
                "cron_dir",
            )
            .await
    })
}

/// `cron.store_health:_key`
fn key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cron_dir = locals.take("cron_dir");
        call(
            world,
            "posixpath:realpath",
            Args::new([if !cron_dir.is_none() {
                cron_dir.clone()
            } else {
                call(world, "cron.store_health:_active_cron_dir", Args::default()).await?
            }]),
        )
        .await
    })
}

/// `cron.store_health:_run_keys`
fn run_keys(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let jobs = locals.take("jobs");
        set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &jobs).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let job = thing_3;
                all_1.push(Val::tuple([
                    world.call(&job, "get", Args::new([text("id")])).await?,
                    world
                        .call(&job, "get", Args::new([text("next_run_at")]))
                        .await?,
                ]));
            }
            all_1
        })
        .await
    })
}

/// `cron.store_health:forget_stores`
fn forget_stores(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut stores = locals.take("stores");
        stores = call(world, "builtins:set", Args::new([stores.clone()])).await?;
        let scope_1 = world.look_up("cron.store_health:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mut store = Val::None;
            let mut each_3 = Each::of(
                world,
                &Val::tuple([
                    world.look_up("cron.store_health:_degraded").await?,
                    world.look_up("cron.store_health:_recovered").await?,
                ]),
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let records = thing_4;
                let mut each_5 = Each::of(
                    world,
                    &list({
                        let mut all_7 = Vec::new();
                        let mut each_8 = Each::of(world, &records).await?;
                        while let Some(thing_9) = each_8.next(world).await? {
                            let s = thing_9;
                            if !(contains(world, &stores, &s).await?) {
                                continue;
                            }
                            all_7.push(s.clone());
                        }
                        all_7
                    }),
                )
                .await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    store = thing_6;
                    remove_item(world, &records, &store).await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `cron.store_health:degraded_records`
fn degraded_records(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = world.look_up("cron.store_health:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:list",
                    Args::new([world
                        .call(
                            &world.look_up("cron.store_health:_degraded").await?,
                            "values",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.store_health:dispatch_blocked`
fn dispatch_blocked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let due_jobs = locals.take("due_jobs");
        let cron_dir = call(world, "cron.store_health:_active_cron_dir", Args::default()).await?;
        let record = world
            .call(
                &world.look_up("cron.store_health:_degraded").await?,
                "get",
                Args::new([call(
                    world,
                    "cron.store_health:_key",
                    Args::new([cron_dir.clone()]),
                )
                .await?]),
            )
            .await?;
        if record.is_none() || (world.get(&record, "last_probe").await?.is_none()) {
            return Ok(Val::Bool(false));
        }
        let now = call(world, "time:monotonic", Args::default()).await?;
        let throttled = Val::Bool(
            ordered(
                world,
                &op(
                    world,
                    Op::Sub,
                    &now,
                    &world.get(&record, "last_probe").await?,
                )
                .await?,
                &world
                    .look_up("cron.store_health:PROBE_INTERVAL_SECONDS")
                    .await?,
                std::cmp::Ordering::is_lt,
            )
            .await?,
        );
        let error = if world.is_true(&throttled).await? {
            Val::None
        } else {
            call(
                world,
                "cron.store_health:probe_store",
                Args::new([cron_dir.clone()]),
            )
            .await?
        };
        let mut blocked = Val::None;
        let scope_1 = world.look_up("cron.store_health:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if !world.is_true(&throttled).await? {
                world.set(&record, "last_probe", now.clone()).await?;
            }
            if !error.is_none() {
                world
                    .set(
                        &record,
                        "error",
                        call(
                            world,
                            "cron.store_health:describe_error",
                            Args::new([error.clone()]),
                        )
                        .await?,
                    )
                    .await?;
            }
            blocked = {
                let first_3 = throttled.clone();
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    Val::Bool(!error.is_none())
                }
            };
            if world.is_true(&blocked).await? {
                let own_4 = record.clone();
                let new = change(
                    world,
                    Op::Or,
                    &world.get(&own_4, "skipped").await?,
                    &call(
                        world,
                        "cron.store_health:_run_keys",
                        Args::new([due_jobs.clone()]),
                    )
                    .await?,
                )
                .await?;
                world.set(&own_4, "skipped", new).await?;
            }
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(blocked.clone())
    })
}

/// `cron.store_health:free_bytes`
fn free_bytes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut done_1 = block(async {
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([world.look_up("os").await?, text("geteuid")]),
                    )
                    .await?,
                )
                .await?
                && (equal(
                    world,
                    &call(world, "os:geteuid", Args::default()).await?,
                    &Val::Int(0),
                )
                .await?)
            {
                let stats = call(world, "os:statvfs", Args::new([path.clone()])).await?;
                return Ok(Flow::Return(
                    op(
                        world,
                        Op::Mul,
                        &world.get(&stats, "f_bfree").await?,
                        &world.get(&stats, "f_frsize").await?,
                    )
                    .await?,
                ));
            }
            return Ok(Flow::Return(
                world
                    .get(
                        &call(world, "shutil:disk_usage", Args::new([path.clone()])).await?,
                        "free",
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("cron.store_health:_report_fields", report_fields),
    code!(
        "cron.store_health:StoreDegraded.skipped_runs",
        store_degraded_skipped_runs
    ),
    code!(
        "cron.store_health:StoreDegraded.notice_fields",
        store_degraded_notice_fields
    ),
    code!(
        "cron.store_health:set_transition_listener",
        set_transition_listener
    ),
    code!("cron.store_health:_notify", notify),
    code!("cron.store_health:_active_cron_dir", active_cron_dir),
    code!("cron.store_health:_key", key),
    code!("cron.store_health:_run_keys", run_keys),
    code!("cron.store_health:forget_stores", forget_stores),
    code!("cron.store_health:degraded_records", degraded_records),
    code!("cron.store_health:dispatch_blocked", dispatch_blocked),
    code!("cron.store_health:free_bytes", free_bytes),
];
