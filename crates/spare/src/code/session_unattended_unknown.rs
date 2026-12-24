//! `gateway.session_unattended_unknown` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_unattended_unknown:_self_settling_unknown`
fn self_settling_unknown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let records = locals.take("records");
        let admission_row = world
            .look_up("gateway.session_authority:admission_row")
            .await?;
        let groups = NewDict::default().done();
        let mut key = Val::None;
        let mut each_1 = Each::of(world, &records).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let record = thing_2;
            if equal(
                world,
                &world.get(&record, "status").await?,
                &text("unknown"),
            )
            .await?
            {
                key = Val::tuple([
                    world.get(&record, "target_session_id").await?,
                    world.get(&record, "owner_epoch").await?,
                    world.get(&record, "generation").await?,
                ]);
                world
                    .call(
                        &world
                            .call(
                                &groups,
                                "setdefault",
                                Args::new([key.clone(), list(vec![])]),
                            )
                            .await?,
                        "append",
                        Args::new([world
                            .call(&admission_row, "__call__", Args::new([record.clone()]))
                            .await?]),
                    )
                    .await?;
            }
        }
        Ok(list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(
                world,
                &world.call(&groups, "values", Args::default()).await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let group = thing_5;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "builtins:all",
                            Args::new([call(
                                world,
                                "builtins:map",
                                Args::new([
                                    world
                                        .look_up(
                                            "gateway.session_unattended_unknown:_settles_itself",
                                        )
                                        .await?,
                                    group.clone(),
                                ]),
                            )
                            .await?]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_3.push(Val::tuple([
                    item(world, &group, &Val::Int(0)).await?,
                    call(
                        world,
                        "gateway.session_unattended_unknown:_notice",
                        Args::new([group.clone()]),
                    )
                    .await?,
                ]));
            }
            all_3
        }))
    })
}

/// `gateway.session_unattended_unknown:settle_recovered_unattended`
fn settle_recovered_unattended(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = locals.take("store");
        let epoch = locals.take("epoch");
        let automation_interrupted_notice = world
            .look_up("agent.turn_failure_copy:AUTOMATION_INTERRUPTED_NOTICE")
            .await?;
        let release_admission_media = world
            .look_up("gateway.session_ingress_media:release_admission_media")
            .await?;
        let authorityrefusal = world
            .look_up("persistence.core.errors:AuthorityRefusal")
            .await?;
        let mut records = world
            .call(
                &world.get(&store, "admissions").await?,
                "list_unknown",
                Args::default(),
            )
            .await?;
        let held = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&store, "worker_executions").await?,
                        "detached_holds",
                        Args::default().with("epoch", epoch.clone()),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let hold = thing_3;
                all_1.push(item(world, &hold, &text("admission_id")).await?);
            }
            all_1
        })
        .await?;
        let held_executions = set(world, {
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &records).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let r = thing_6;
                if !(contains(world, &held, &world.get(&r, "admission_id").await?).await?) {
                    continue;
                }
                all_4.push(Val::tuple([
                    world.get(&r, "target_session_id").await?,
                    world.get(&r, "owner_epoch").await?,
                    world.get(&r, "generation").await?,
                ]));
            }
            all_4
        })
        .await?;
        records = list({
            let mut all_7 = Vec::new();
            let mut each_8 = Each::of(world, &records).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let r = thing_9;
                if !(!contains(
                    world,
                    &held_executions,
                    &Val::tuple([
                        world.get(&r, "target_session_id").await?,
                        world.get(&r, "owner_epoch").await?,
                        world.get(&r, "generation").await?,
                    ]),
                )
                .await?)
                {
                    continue;
                }
                all_7.push(r.clone());
            }
            all_7
        });
        let found = call(
            world,
            "gateway.session_unattended_unknown:_self_settling_unknown",
            Args::new([records.clone()]),
        )
        .await?;
        let unattended = list({
            let mut all_10 = Vec::new();
            let mut each_11 = Each::of(world, &found).await?;
            while let Some(thing_12) = each_11.next(world).await? {
                let [part_13, part_14] = unpack(world, &thing_12).await?;
                let row_2 = part_13;
                let notice = part_14;
                if !(equal(world, &notice, &automation_interrupted_notice).await?) {
                    continue;
                }
                all_10.push(row_2.clone());
            }
            all_10
        });
        let executions = set(world, {
            let mut all_15 = Vec::new();
            let mut each_16 = Each::of(world, &found).await?;
            while let Some(thing_17) = each_16.next(world).await? {
                let [part_18, part_19] = unpack(world, &thing_17).await?;
                let row_2 = part_18;
                let _notice = part_19;
                all_15.push(Val::tuple([
                    item(world, &row_2, &text("target_session_id")).await?,
                    item(world, &row_2, &text("owner_epoch")).await?,
                    item(world, &row_2, &text("generation")).await?,
                ]));
            }
            all_15
        })
        .await?;
        let mut each_20 = Each::of(world, &records).await?;
        while let Some(thing_21) = each_20.next(world).await? {
            let record = thing_21;
            if !contains(
                world,
                &executions,
                &Val::tuple([
                    world.get(&record, "target_session_id").await?,
                    world.get(&record, "owner_epoch").await?,
                    world.get(&record, "generation").await?,
                ]),
            )
            .await?
            {
                world.call(&world.look_up("gateway.session_unattended_unknown:logger").await?, "warning", Args::new([text("Session %s admission %s (profile=%s) remains unknown_execution; queued input is blocked, not replayed. Use /discard (Slack: /hermes discard) to acknowledge the lost turn, or /reset"), world.get(&record, "target_session_id").await?, world.get(&record, "admission_id").await?, world.get(&store, "scope.hermes_home_key").await?])).await?;
            }
        }
        let mut settled = Val::Int(0);
        let mut exc = Val::None;
        let mut each_22 = Each::of(world, &unattended).await?;
        while let Some(thing_23) = each_22.next(world).await? {
            let row = thing_23;
            let mut done_24 = block(async {
                world
                    .call(
                        &world.get(&store, "admissions").await?,
                        "resolve_unknown",
                        Args::default()
                            .with("epoch", epoch.clone())
                            .with(
                                "admission_id",
                                item(world, &row, &text("admission_id")).await?,
                            )
                            .with("generation", item(world, &row, &text("generation")).await?)
                            .with("notice", automation_interrupted_notice.clone()),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_25) = &done_24 {
                let error_25 = error_25.clone();
                if takes(world, &error_25, &authorityrefusal).await? {
                    exc = Val::from(error_25.clone());
                    done_24 = block(async {
                        world
                            .call(
                                &world
                                    .look_up("gateway.session_unattended_unknown:logger")
                                    .await?,
                                "warning",
                                Args::new([
                                    text("Lost automation admission %s left unknown: %s"),
                                    item(world, &row, &text("admission_id")).await?,
                                    world.get(&exc, "reason").await?,
                                ]),
                            )
                            .await?;
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_24? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            world
                .call(
                    &release_admission_media,
                    "__call__",
                    Args::new([
                        store.clone(),
                        item(world, &row, &text("admission_id")).await?,
                    ]),
                )
                .await?;
            settled = change(world, Op::Add, &settled, &Val::Int(1)).await?;
            world.call(&world.look_up("gateway.session_unattended_unknown:logger").await?, "info", Args::new([text("Lost automation admission %s on session %s settled interrupted (not replayed)"), item(world, &row, &text("admission_id")).await?, item(world, &row, &text("target_session_id")).await?])).await?;
        }
        Ok(settled.clone())
    })
}

/// `gateway.session_unattended_unknown:drain_lost_turn_notices`
fn drain_lost_turn_notices(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let grace = locals.take("grace");
        let asyncio = world.look_up("asyncio").await?;
        let pending = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([authority.clone(), text("lost_turn_notices"), Val::tuple([])]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let task_2 = thing_3;
                if !(!(world
                    .is_true(&world.call(&task_2, "done", Args::default()).await?)
                    .await?))
                {
                    continue;
                }
                all_1.push(task_2.clone());
            }
            all_1
        });
        if !world.is_true(&pending).await? {
            return Ok(Val::Int(0));
        }
        let [part_4, part_5] = unpack(
            world,
            &world
                .wait(
                    world
                        .call(
                            &asyncio,
                            "wait",
                            Args::new([pending.clone()]).with("timeout", grace.clone()),
                        )
                        .await?,
                )
                .await?,
        )
        .await?;
        let _unused = part_4;
        let late = part_5;
        let mut each_6 = Each::of(world, &late).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let task = thing_7;
            world.call(&task, "cancel", Args::default()).await?;
            world.call(&world.look_up("gateway.session_unattended_unknown:logger").await?, "warning", Args::new([text("Lost chat turn notice %s cancelled at shutdown after %.0fs: the chat was not told"), world.call(&world.call(&task, "get_name", Args::default()).await?, "removeprefix", Args::new([text("lost-turn-notice:")])).await?, grace.clone()])).await?;
        }
        call(world, "builtins:len", Args::new([late.clone()])).await
    })
}

/// `gateway.session_unattended_unknown:unknown_admission_current`
fn unknown_admission_current(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let ref_ = locals.take("ref");
        let asyncio = world.look_up("asyncio").await?;
        let authority_persistence = world
            .look_up("gateway.session_persistence:authority_persistence")
            .await?;
        let store = world
            .call(
                &authority_persistence,
                "__call__",
                Args::new([authority.clone()]),
            )
            .await?;
        let rows = world
            .wait(
                world
                    .call(
                        &asyncio,
                        "to_thread",
                        Args::new([world.get(&store, "admissions.list").await?])
                            .with("session_id", world.get(&ref_, "session_id").await?),
                    )
                    .await?,
            )
            .await?;
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &rows).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let record = thing_4;
                if (equal(
                    world,
                    &world.get(&record, "status").await?,
                    &text("unknown"),
                )
                .await?)
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "gateway.session_unattended_unknown:_self_settling_unknown",
        self_settling_unknown
    ),
    code!(
        "gateway.session_unattended_unknown:settle_recovered_unattended",
        settle_recovered_unattended
    ),
    code!(
        "gateway.session_unattended_unknown:drain_lost_turn_notices",
        drain_lost_turn_notices
    ),
    code!(
        "gateway.session_unattended_unknown:unknown_admission_current",
        unknown_admission_current
    ),
];
