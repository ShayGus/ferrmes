//! `cron.missed_runs` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.missed_runs:count_missed_slots`
fn count_missed_slots(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let schedule = locals.take("schedule");
        let first = locals.take("first");
        let now = locals.take("now");
        let timezone = locals.take("timezone");
        let instant_after = world.look_up("cron.jobs:_instant_after").await?;
        let parse_aware = world.look_up("cron.jobs:_parse_aware").await?;
        let compute_next_run = world.look_up("cron.jobs:compute_next_run").await?;
        let [part_1, part_2] = unpack(world, &Val::tuple([Val::Int(0), first.clone()])).await?;
        let mut count = part_1;
        let mut cursor = part_2;
        while world.is_true(&cursor).await?
            && (ordered(
                world,
                &count,
                &world.look_up("cron.missed_runs:_MAX_COUNTED_SLOTS").await?,
                std::cmp::Ordering::is_lt,
            )
            .await?)
        {
            let at = world
                .call(&parse_aware, "__call__", Args::new([cursor.clone()]))
                .await?;
            if at.is_none()
                || world
                    .is_true(
                        &world
                            .call(
                                &instant_after,
                                "__call__",
                                Args::new([at.clone(), now.clone()]),
                            )
                            .await?,
                    )
                    .await?
            {
                break;
            }
            count = change(world, Op::Add, &count, &Val::Int(1)).await?;
            let following = world
                .call(
                    &compute_next_run,
                    "__call__",
                    Args::new([schedule.clone(), cursor.clone()])
                        .with("timezone", timezone.clone()),
                )
                .await?;
            cursor = if !equal(world, &following, &cursor).await? {
                following.clone()
            } else {
                Val::None
            };
        }
        Ok(count.clone())
    })
}

/// `cron.missed_runs:_book_missed`
fn book_missed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let count = locals.take("count");
        let first = locals.take("first");
        let mut detail = locals.take("detail");
        let capped = locals.take("capped");
        let record_missed_occurrences = world
            .look_up("cron.executions:record_missed_occurrences")
            .await?;
        if world.is_true(&capped).await? {
            detail = {
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &detail, ' ', "").await?;
                shown_1.push_str("; counting stopped at ");
                shown_1 += &shown(
                    world,
                    &world.look_up("cron.missed_runs:_MAX_COUNTED_SLOTS").await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            };
        }
        let mut done_2 = block(async {
            world
                .call(
                    &record_missed_occurrences,
                    "__call__",
                    Args::new([call(
                        world,
                        "builtins:str",
                        Args::new([world.call(&job, "get", Args::new([text("id")])).await?]),
                    )
                    .await?])
                    .with("count", count.clone())
                    .with("first_instant", first.clone())
                    .with("detail", detail.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_2 = block(async {
                    world
                        .call(
                            &world.look_up("cron.missed_runs:logger").await?,
                            "warning",
                            Args::new([
                                text("Job '%s': could not book its missed occurrences"),
                                world.call(&job, "get", Args::new([text("id")])).await?,
                            ])
                            .with("exc_info", error_3.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_2?;
        Ok(Val::None)
    })
}

/// `cron.missed_runs:fast_forward_missed_recurring`
fn fast_forward_missed_recurring(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let d = locals.take("d");
        let grace = locals.take("grace");
        let elapsed_seconds = world.look_up("cron.jobs:_elapsed_seconds").await?;
        let ensure_aware = world.look_up("cron.jobs:_ensure_aware").await?;
        let instant_after = world.look_up("cron.jobs:_instant_after").await?;
        let record_cron_missed = Shared::of(world.look_up("cron.jobs:record_cron_missed").await?);
        if ordered(
            world,
            &world
                .call(
                    &elapsed_seconds,
                    "__call__",
                    Args::new([
                        world.get(&d, "scan.now").await?,
                        world.get(&d, "next_run_dt").await?,
                    ]),
                )
                .await?,
            &grace,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let new_next = Shared::of(world.call(&d, "recompute_next", Args::default()).await?);
        if !world.is_true(&new_next.get()).await? {
            return Ok(Val::Bool(false));
        }
        world
            .call(
                &world.get(&d, "scan").await?,
                "persist",
                Args::new([item(world, &world.get(&d, "job").await?, &text("id")).await?])
                    .with("next_run_at", new_next.get()),
            )
            .await?;
        let missed = Shared::of(
            call(
                world,
                "cron.missed_runs:count_missed_slots",
                Args::new([
                    world.get(&d, "schedule").await?,
                    world.get(&d, "next_run").await?,
                    world.get(&d, "scan.now").await?,
                ])
                .with("timezone", world.get(&d, "job").await?),
            )
            .await?,
        );
        let capped = Shared::of(Val::Bool(
            ordered(
                world,
                &missed.get(),
                &world.look_up("cron.missed_runs:_MAX_COUNTED_SLOTS").await?,
                std::cmp::Ordering::is_ge,
            )
            .await?,
        ));
        if world
            .is_true(
                &world
                    .call(
                        &instant_after,
                        "__call__",
                        Args::new([
                            world
                                .call(
                                    &ensure_aware,
                                    "__call__",
                                    Args::new([world
                                        .call(
                                            &world.look_up("cron.missed_runs:datetime").await?,
                                            "fromisoformat",
                                            Args::new([new_next.get()]),
                                        )
                                        .await?]),
                                )
                                .await?,
                            world.get(&d, "scan.now").await?,
                        ]),
                    )
                    .await?,
            )
            .await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "cron.missed_runs:job_catches_up",
                        Args::new([world.get(&d, "job").await?]),
                    )
                    .await?,
                )
                .await?)
        {
            world.call(&world.look_up("cron.missed_runs:logger").await?, "info", Args::new([text("Job '%s' missed its scheduled time (%s, grace=%ds). Skipping %d missed occurrence(s) because catch-up is off for this job; next run: %s"), world.get(&d, "label").await?, world.get(&d, "next_run").await?, grace.clone(), missed.get(), new_next.get()])).await?;
            world
                .call(
                    &world.get(&d, "scan.on_saved").await?,
                    "append",
                    Args::new([world.closure(
                        "cron.missed_runs:fast_forward_missed_recurring.<locals>.<lambda>",
                        &[],
                        fast_forward_missed_recurring_lambda,
                        vec![Param {
                            name: "job",
                            kind: "",
                            default: Some(world.get(&d, "job").await?),
                        }],
                        &[("record_cron_missed", &record_cron_missed)],
                    )]),
                )
                .await?;
            world
                .call(
                    &world.get(&d, "scan.on_saved").await?,
                    "append",
                    Args::new([world.closure(
                        "cron.missed_runs:fast_forward_missed_recurring.<locals>.<lambda>",
                        &[],
                        fast_forward_missed_recurring_lambda_2,
                        vec![
                            Param {
                                name: "job",
                                kind: "",
                                default: Some(world.get(&d, "job").await?),
                            },
                            Param {
                                name: "first",
                                kind: "",
                                default: Some(world.get(&d, "next_run").await?),
                            },
                        ],
                        &[
                            ("capped", &capped),
                            ("missed", &missed),
                            ("new_next", &new_next),
                        ],
                    )]),
                )
                .await?;
            return Ok(Val::Bool(true));
        }
        world.call(&world.look_up("cron.missed_runs:logger").await?, "info", Args::new([text("Job '%s' missed its scheduled time (%s, grace=%ds). Running now; next run provisionally set to: %s (re-anchored on completion)"), world.get(&d, "label").await?, world.get(&d, "next_run").await?, grace.clone(), new_next.get()])).await?;
        let record_catch_up_occurrence = world
            .look_up("cron.occurrences:record_catch_up_occurrence")
            .await?;
        world
            .call(
                &world.get(&d, "scan.on_saved").await?,
                "append",
                Args::new([record_catch_up_occurrence.clone()]),
            )
            .await?;
        if ordered(
            world,
            &missed.get(),
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            world
                .call(
                    &world.get(&d, "scan.on_saved").await?,
                    "append",
                    Args::new([world.closure(
                        "cron.missed_runs:fast_forward_missed_recurring.<locals>.<lambda>",
                        &[],
                        fast_forward_missed_recurring_lambda_3,
                        vec![
                            Param {
                                name: "job",
                                kind: "",
                                default: Some(world.get(&d, "job").await?),
                            },
                            Param {
                                name: "first",
                                kind: "",
                                default: Some(world.get(&d, "next_run").await?),
                            },
                        ],
                        &[("capped", &capped), ("missed", &missed)],
                    )]),
                )
                .await?;
        }
        Ok(Val::Bool(false))
    })
}

/// `cron.missed_runs:fast_forward_missed_recurring.<locals>.<lambda>`
fn fast_forward_missed_recurring_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let record_cron_missed = locals.shared("record_cron_missed");
        Ok(world
            .call(
                &record_cron_missed.get(),
                "__call__",
                Args::new([job.clone()]),
            )
            .await?)
    })
}

/// `cron.missed_runs:fast_forward_missed_recurring.<locals>.<lambda>`
fn fast_forward_missed_recurring_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let first = locals.take("first");
        let capped = locals.shared("capped");
        let missed = locals.shared("missed");
        let new_next = locals.shared("new_next");
        Ok(call(
            world,
            "cron.missed_runs:_book_missed",
            Args::new([job.clone(), missed.get(), first.clone(), {
                let mut shown_1 = String::new();
                shown_1.push_str("skipped, catch-up off; next run ");
                shown_1 += &shown(world, &new_next.get(), ' ', "").await?;
                Val::from(shown_1)
            }])
            .with("capped", capped.get()),
        )
        .await?)
    })
}

/// `cron.missed_runs:fast_forward_missed_recurring.<locals>.<lambda>`
fn fast_forward_missed_recurring_lambda_3(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let first = locals.take("first");
        let capped = locals.shared("capped");
        let missed = locals.shared("missed");
        Ok(call(
            world,
            "cron.missed_runs:_book_missed",
            Args::new([
                job.clone(),
                op(world, Op::Sub, &missed.get(), &Val::Int(1)).await?,
                first.clone(),
                text("collapsed into one catch-up run"),
            ])
            .with("capped", capped.get()),
        )
        .await?)
    })
}

/// `cron.missed_runs:retire_expired_oneshot`
fn retire_expired_oneshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let d = locals.take("d");
        let store_health = world.look_up("cron.store_health").await?;
        let oneshot_grace_seconds = world.look_up("cron.jobs:ONESHOT_GRACE_SECONDS").await?;
        let current_cron_store = world.look_up("cron.jobs:_current_cron_store").await?;
        let elapsed_seconds = world.look_up("cron.jobs:_elapsed_seconds").await?;
        let record_cron_missed = Shared::of(world.look_up("cron.jobs:record_cron_missed").await?);
        let grace_starts_at = world.look_up("cron.dispatch_hold:grace_starts_at").await?;
        let write_missed = world
            .look_up("cron.jobs_oneshot_diagnostics:write_missed")
            .await?;
        if ordered(
            world,
            &world
                .call(
                    &elapsed_seconds,
                    "__call__",
                    Args::new([
                        world.get(&d, "scan.now").await?,
                        world.get(&d, "next_run_dt").await?,
                    ]),
                )
                .await?,
            &oneshot_grace_seconds,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let claimed = {
            let first_1 = world
                .call(
                    &world.get(&d, "job").await?,
                    "get",
                    Args::new([text("run_claim")]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(
                        &world.get(&d, "job").await?,
                        "get",
                        Args::new([text("fire_claim")]),
                    )
                    .await?
            }
        };
        let grace_start = if world.is_true(&claimed).await? {
            world
                .call(
                    &world.get(&d, "next_run_dt").await?,
                    "timestamp",
                    Args::default(),
                )
                .await?
        } else {
            world
                .call(
                    &grace_starts_at,
                    "__call__",
                    Args::new([
                        world
                            .get(
                                &world
                                    .call(&current_cron_store, "__call__", Args::default())
                                    .await?,
                                "cron_dir",
                            )
                            .await?,
                        world
                            .call(
                                &world.get(&d, "next_run_dt").await?,
                                "timestamp",
                                Args::default(),
                            )
                            .await?,
                        oneshot_grace_seconds.clone(),
                    ]),
                )
                .await?
        };
        if ordered(
            world,
            &op(
                world,
                Op::Sub,
                &world
                    .call(
                        &world.get(&d, "scan.now").await?,
                        "timestamp",
                        Args::default(),
                    )
                    .await?,
                &grace_start,
            )
            .await?,
            &oneshot_grace_seconds,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &call(
                    world,
                    "cron.missed_runs:job_catches_up",
                    Args::new([world.get(&d, "job").await?]),
                )
                .await?,
            )
            .await?
        {
            world.call(&world.look_up("cron.missed_runs:logger").await?, "info", Args::new([text("Job '%s' missed its one-shot time %s; firing it once now (catch_up on)."), world.get(&d, "label").await?, world.get(&d, "next_run").await?])).await?;
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &world
                    .call(
                        &store_health,
                        "outage_covers",
                        Args::new([
                            world
                                .get(
                                    &world
                                        .call(&current_cron_store, "__call__", Args::default())
                                        .await?,
                                    "cron_dir",
                                )
                                .await?,
                            world
                                .call(
                                    &world.get(&d, "next_run_dt").await?,
                                    "timestamp",
                                    Args::default(),
                                )
                                .await?,
                            oneshot_grace_seconds.clone(),
                        ]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        let claim = world
            .call(
                &world.get(&d, "job").await?,
                "get",
                Args::new([text("run_claim")]),
            )
            .await?;
        if world
            .is_instance(&claim, &world.name("builtins:dict")?)
            .await?
            && world
                .is_true(
                    &world
                        .call(&claim, "get", Args::new([text("outage")]))
                        .await?,
                )
                .await?
            && !(world
                .is_true(
                    &world
                        .call(
                            &world.get(&d, "job").await?,
                            "get",
                            Args::new([text("fire_claim")]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        if !(world.is_true(&claim).await?
            || world
                .is_true(
                    &world
                        .call(
                            &world.get(&d, "job").await?,
                            "get",
                            Args::new([text("fire_claim")]),
                        )
                        .await?,
                )
                .await?)
        {
            world
                .call(
                    &write_missed,
                    "__call__",
                    Args::new([
                        world.get(&d, "job").await?,
                        world.get(&d, "next_run").await?,
                    ]),
                )
                .await?;
            world
                .call(
                    &world.get(&d, "scan").await?,
                    "retire",
                    Args::new([item(world, &world.get(&d, "job").await?, &text("id")).await?]),
                )
                .await?;
            world
                .call(
                    &world.get(&d, "scan.on_saved").await?,
                    "append",
                    Args::new([world.closure(
                        "cron.missed_runs:retire_expired_oneshot.<locals>.<lambda>",
                        &[],
                        retire_expired_oneshot_lambda,
                        vec![Param {
                            name: "job",
                            kind: "",
                            default: Some(world.get(&d, "job").await?),
                        }],
                        &[("record_cron_missed", &record_cron_missed)],
                    )]),
                )
                .await?;
            world
                .call(
                    &world.get(&d, "scan.on_saved").await?,
                    "append",
                    Args::new([world.closure(
                        "cron.missed_runs:retire_expired_oneshot.<locals>.<lambda>",
                        &[],
                        retire_expired_oneshot_lambda_2,
                        vec![
                            Param {
                                name: "job",
                                kind: "",
                                default: Some(world.get(&d, "job").await?),
                            },
                            Param {
                                name: "first",
                                kind: "",
                                default: Some(world.get(&d, "next_run").await?),
                            },
                        ],
                        &[],
                    )]),
                )
                .await?;
        }
        Ok(Val::Bool(true))
    })
}

/// `cron.missed_runs:retire_expired_oneshot.<locals>.<lambda>`
fn retire_expired_oneshot_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let record_cron_missed = locals.shared("record_cron_missed");
        Ok(world
            .call(
                &record_cron_missed.get(),
                "__call__",
                Args::new([job.clone()]),
            )
            .await?)
    })
}

/// `cron.missed_runs:retire_expired_oneshot.<locals>.<lambda>`
fn retire_expired_oneshot_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let first = locals.take("first");
        Ok(call(
            world,
            "cron.missed_runs:_book_missed",
            Args::new([
                job.clone(),
                Val::Int(1),
                first.clone(),
                text("one-shot past its grace window; catch-up off"),
            ])
            .with("capped", Val::Bool(false)),
        )
        .await?)
    })
}

pub(super) static NAMES: Names = &[
    code!("cron.missed_runs:count_missed_slots", count_missed_slots),
    code!("cron.missed_runs:_book_missed", book_missed),
    code!(
        "cron.missed_runs:fast_forward_missed_recurring",
        fast_forward_missed_recurring
    ),
    code!(
        "cron.missed_runs:retire_expired_oneshot",
        retire_expired_oneshot
    ),
];
