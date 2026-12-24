//! `cron.delivery_outcome` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.delivery_outcome:_due_delivery_incident`
fn due_delivery_incident(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let has_lane = locals.take("has_lane");
        let delivery_failure_type = world
            .look_up("cron.incidents:DELIVERY_FAILURE_TYPE")
            .await?;
        let get_incident = world.look_up("cron.incidents:get_incident").await?;
        let set_incident_state = world.look_up("cron.incidents:set_incident_state").await?;
        let upsert_incident = world.look_up("cron.incidents:upsert_incident").await?;
        let repeat_alert_withheld = world
            .look_up("cron.scheduler:_repeat_alert_withheld")
            .await?;
        let mut lane = {
            let first_1 = world
                .call(&job, "get", Args::new([text("deliver")]))
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("local")
            }
        };
        if world
            .is_instance(
                &lane,
                &Val::tuple([world.name("builtins:list")?, world.name("builtins:tuple")?]),
            )
            .await?
        {
            lane = world
                .call(
                    &text(","),
                    "join",
                    Args::new([list({
                        let mut all_2 = Vec::new();
                        let mut each_3 = Each::of(world, &lane).await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let target = thing_4;
                            all_2.push(
                                call(world, "builtins:str", Args::new([target.clone()])).await?,
                            );
                        }
                        all_2
                    })]),
                )
                .await?;
        }
        let [part_6, part_7] = unpack(
            world,
            &world
                .call(
                    &upsert_incident,
                    "__call__",
                    Args::new([item(world, &job, &text("id")).await?, {
                        let mut shown_5 = String::new();
                        shown_5.push_str("output delivery to ");
                        shown_5 += &shown(world, &lane, ' ', "").await?;
                        shown_5.push_str(" failed");
                        Val::from(shown_5)
                    }])
                    .with(
                        "job_name",
                        world.call(&job, "get", Args::new([text("name")])).await?,
                    )
                    .with("failure_type", delivery_failure_type.clone()),
                )
                .await?,
        )
        .await?;
        let incident_id = part_6;
        let _unused = part_7;
        if !world.is_true(&has_lane).await? {
            return Ok(Val::None);
        }
        let incident = {
            let first_8 = world
                .call(&get_incident, "__call__", Args::new([incident_id.clone()]))
                .await?;
            if world.is_true(&first_8).await? {
                first_8
            } else {
                NewDict::default().done()
            }
        };
        let state = world
            .call(&incident, "get", Args::new([text("state")]))
            .await?;
        if (equal(world, &state, &text("detected")).await?)
            || ((equal(world, &state, &text("alerted")).await?)
                && !(world
                    .is_true(
                        &world
                            .call(
                                &repeat_alert_withheld,
                                "__call__",
                                Args::new([incident.clone()]),
                            )
                            .await?,
                    )
                    .await?))
        {
            world
                .call(
                    &set_incident_state,
                    "__call__",
                    Args::new([incident_id.clone(), text("alerted")]),
                )
                .await?;
            return Ok(incident_id.clone());
        }
        Ok(Val::None)
    })
}

/// `cron.delivery_outcome:_send_notice_now`
fn send_notice_now(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let notice_id = locals.shared("notice_id");
        let scheduler = Shared::of(world.look_up("cron.scheduler").await?);
        let drain = world.look_up("cron.delivery_queue:drain").await?;
        let send = world.closure(
            "cron.delivery_outcome:_send_notice_now.<locals>.send",
            &[],
            send_notice_now_send,
            vec![
                Param {
                    name: "job",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "text",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "for_failure",
                    kind: "",
                    default: None,
                },
            ],
            &[("notice_id", &notice_id), ("scheduler", &scheduler)],
        );
        world
            .call(
                &drain,
                "__call__",
                Args::new([send.clone()])
                    .with("limit", Val::Int(1))
                    .with("execution_id", notice_id.get()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `cron.delivery_outcome:_send_notice_now.<locals>.send`
fn send_notice_now_send(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let text_ = locals.take("text");
        let for_failure = locals.take("for_failure");
        let notice_id = locals.shared("notice_id");
        let scheduler = locals.shared("scheduler");
        put_item(world, &job, &text("execution_id"), notice_id.get()).await?;
        let error = world
            .call(
                &scheduler.get(),
                "_deliver_result",
                Args::new([job.clone(), text_.clone()]).with("for_failure", for_failure.clone()),
            )
            .await?;
        if !world.is_true(&error).await?
            && !(world
                .is_true(
                    &world
                        .call(
                            &job,
                            "get",
                            Args::new([text("_notification_all_targets_suppressed")]),
                        )
                        .await?,
                )
                .await?)
        {
            world
                .call(
                    &scheduler.get(),
                    "_mark_incident_alerted",
                    Args::new([world
                        .call(&job, "get", Args::new([text("_failure_incident_id")]))
                        .await?]),
                )
                .await?;
        }
        Ok(error.clone())
    })
}

/// `cron.delivery_outcome:_target_key`
fn target_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let target = locals.take("target");
        Ok(Val::tuple([
            world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &target, &text("platform")).await?]),
                    )
                    .await?,
                    "lower",
                    Args::default(),
                )
                .await?,
            call(
                world,
                "builtins:str",
                Args::new([item(world, &target, &text("chat_id")).await?]),
            )
            .await?,
            world
                .call(&target, "get", Args::new([text("thread_id")]))
                .await?,
        ]))
    })
}

/// `cron.delivery_outcome:_notice_lane`
fn notice_lane(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.shared("job");
        let expand_routing_tokens = world
            .look_up("cron.scheduler_delivery:_expand_routing_tokens")
            .await?;
        let normalize_deliver_value = world
            .look_up("cron.scheduler_delivery:_normalize_deliver_value")
            .await?;
        let resolve_delivery_targets = Shared::of(
            world
                .look_up("cron.scheduler_delivery:_resolve_delivery_targets")
                .await?,
        );
        let refused = world
            .call(
                &resolve_delivery_targets.get(),
                "__call__",
                Args::new([call(
                    world,
                    "builtins:dict",
                    Args::new([job.get()]).with("failure_deliver", Val::None),
                )
                .await?]),
            )
            .await?;
        let refused_keys = Shared::of(
            set(world, {
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &refused).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let target = thing_3;
                    all_1.push(
                        call(
                            world,
                            "cron.delivery_outcome:_target_key",
                            Args::new([target.clone()]),
                        )
                        .await?,
                    );
                }
                all_1
            })
            .await?,
        );
        let elsewhere = world.closure(
            "cron.delivery_outcome:_notice_lane.<locals>.elsewhere",
            &[],
            notice_lane_elsewhere,
            vec![Param {
                name: "part",
                kind: "",
                default: None,
            }],
            &[
                ("_resolve_delivery_targets", &resolve_delivery_targets),
                ("job", &job),
                ("refused_keys", &refused_keys),
            ],
        );
        let failure_lane = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_4 = world
                            .call(&job.get(), "get", Args::new([text("failure_deliver")]))
                            .await?;
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        let mut parts = Val::None;
        let mut built = Val::None;
        if world.is_true(&failure_lane).await? {
            if equal(
                world,
                &world
                    .call(
                        &normalize_deliver_value,
                        "__call__",
                        Args::new([failure_lane.clone()]),
                    )
                    .await?,
                &text("local"),
            )
            .await?
            {
                return Ok(Val::tuple([Val::None, Val::Bool(false)]));
            }
            let written = list({
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(
                    world,
                    &world
                        .call(&failure_lane, "split", Args::new([text(",")]))
                        .await?,
                )
                .await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let part = thing_7;
                    if !(world
                        .is_true(&world.call(&part, "strip", Args::default()).await?)
                        .await?)
                    {
                        continue;
                    }
                    all_5.push(world.call(&part, "strip", Args::default()).await?);
                }
                all_5
            });
            parts = list({
                let mut all_8 = Vec::new();
                let mut each_9 = Each::of(world, &written).await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    let part = thing_10;
                    let mut each_11 = Each::of(
                        world,
                        &world
                            .call(
                                &expand_routing_tokens,
                                "__call__",
                                Args::new([part.clone()]),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_12) = each_11.next(world).await? {
                        let platform = thing_12;
                        all_8.push(platform.clone());
                    }
                }
                all_8
            });
            built = Val::Bool({
                let mut found_13 = false;
                let mut each_15 = Each::of(world, &written).await?;
                'search_14: while let Some(thing_16) = each_15.next(world).await? {
                    let part = thing_16;
                    if !equal(
                        world,
                        &world
                            .call(
                                &expand_routing_tokens,
                                "__call__",
                                Args::new([part.clone()]),
                            )
                            .await?,
                        &list(vec![part.clone()]),
                    )
                    .await?
                    {
                        found_13 = true;
                        break 'search_14;
                    }
                }
                found_13
            });
        } else {
            parts = call(
                world,
                "builtins:list",
                Args::new([world
                    .call(
                        &world.name("builtins:dict")?,
                        "fromkeys",
                        Args::new([list({
                            let mut all_17 = Vec::new();
                            let mut each_18 = Each::of(world, &refused).await?;
                            while let Some(thing_19) = each_18.next(world).await? {
                                let target = thing_19;
                                all_17.push(
                                    world
                                        .call(
                                            &call(
                                                world,
                                                "builtins:str",
                                                Args::new([item(
                                                    world,
                                                    &target,
                                                    &text("platform"),
                                                )
                                                .await?]),
                                            )
                                            .await?,
                                            "lower",
                                            Args::default(),
                                        )
                                        .await?,
                                );
                            }
                            all_17
                        })]),
                    )
                    .await?]),
            )
            .await?;
            built = Val::Bool(true);
        }
        Ok(Val::tuple([
            {
                let first_20 = world
                    .call(
                        &text(","),
                        "join",
                        Args::new([list({
                            let mut all_21 = Vec::new();
                            let mut each_22 = Each::of(world, &parts).await?;
                            while let Some(thing_23) = each_22.next(world).await? {
                                let part = thing_23;
                                if !(world
                                    .is_true(
                                        &world
                                            .call(&elsewhere, "__call__", Args::new([part.clone()]))
                                            .await?,
                                    )
                                    .await?)
                                {
                                    continue;
                                }
                                all_21.push(part.clone());
                            }
                            all_21
                        })]),
                    )
                    .await?;
                if world.is_true(&first_20).await? {
                    first_20
                } else {
                    Val::None
                }
            },
            built.clone(),
        ]))
    })
}

/// `cron.delivery_outcome:_notice_lane.<locals>.elsewhere`
fn notice_lane_elsewhere(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let part = locals.take("part");
        let resolve_delivery_targets = locals.shared("_resolve_delivery_targets");
        let job = locals.shared("job");
        let refused_keys = locals.shared("refused_keys");
        let reached = world
            .call(
                &resolve_delivery_targets.get(),
                "__call__",
                Args::new([call(
                    world,
                    "builtins:dict",
                    Args::new([job.get()])
                        .with("deliver", part.clone())
                        .with("failure_deliver", Val::None),
                )
                .await?]),
            )
            .await?;
        Ok({
            let first_5 = call(world, "builtins:bool", Args::new([reached.clone()])).await?;
            if world.is_true(&first_5).await? {
                Val::Bool(
                    !({
                        let mut found_1 = false;
                        let mut each_3 = Each::of(world, &reached).await?;
                        'search_2: while let Some(thing_4) = each_3.next(world).await? {
                            let target = thing_4;
                            if contains(
                                world,
                                &refused_keys.get(),
                                &call(
                                    world,
                                    "cron.delivery_outcome:_target_key",
                                    Args::new([target.clone()]),
                                )
                                .await?,
                            )
                            .await?
                            {
                                found_1 = true;
                                break 'search_2;
                            }
                        }
                        found_1
                    }),
                )
            } else {
                first_5
            }
        })
    })
}

/// `cron.delivery_outcome:_unknown_deliveries`
fn unknown_deliveries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let execution_ids = locals.take("execution_ids");
        if !world.is_true(&execution_ids).await? {
            return call(world, "builtins:set", Args::default()).await;
        }
        let path = call(world, "cron.delivery_outcome:queue_path", Args::default()).await?;
        let mut done_1 = block(async {
            world.call(&path, "stat", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:FileNotFoundError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(world, "builtins:set", Args::default()).await?,
                    ));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let keys = world
            .call(
                &text(","),
                "join",
                Args::new([list({
                    let mut all_3 = Vec::new();
                    let mut each_4 = Each::of(
                        world,
                        &call(
                            world,
                            "builtins:range",
                            Args::new([
                                Val::Int(1),
                                op(
                                    world,
                                    Op::Add,
                                    &call(
                                        world,
                                        "builtins:len",
                                        Args::new([execution_ids.clone()]),
                                    )
                                    .await?,
                                    &Val::Int(1),
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let i = thing_5;
                        all_3.push({
                            let mut shown_6 = String::new();
                            shown_6.push_str("?");
                            shown_6 += &shown(world, &i, ' ', "").await?;
                            Val::from(shown_6)
                        });
                    }
                    all_3
                })]),
            )
            .await?;
        let scope_7 = call(
            world,
            "cron.delivery_outcome:closing",
            Args::new([call(
                world,
                "cron.delivery_outcome:connect_tracked",
                Args::new([call(
                    world,
                    "cron.delivery_outcome:read_only_db_uri",
                    Args::new([path.clone()]),
                )
                .await?])
                .with("tracking_path", path.clone())
                .with("uri", Val::Bool(true))
                .with("timeout", Val::Float(0.1)),
            )
            .await?]),
        )
        .await?;
        let entered_9 = enter(world, &scope_7).await?;
        let done_8 = block(async {
let conn = entered_9;
let rows = world.call(&conn, "execute", Args::new([{ let mut shown_10 = String::new();
shown_10.push_str("SELECT execution_id FROM deliveries\n                WHERE execution_id IN (");
shown_10 += &shown(world, &keys, ' ', "").await?;
shown_10.push_str(") AND status='unknown'\n                UNION ALL SELECT execution_id FROM delivery_tombstones\n                WHERE execution_id IN (");
shown_10 += &shown(world, &keys, ' ', "").await?;
shown_10.push_str(") AND terminal_status='unknown'");
Val::from(shown_10) }, execution_ids.clone()])).await?;
return Ok(Flow::Return(set(world, { let mut all_11 = Vec::new();
let mut each_12 = Each::of(world, &rows).await?;
while let Some(thing_13) = each_12.next(world).await? {
let row = thing_13;
all_11.push(item(world, &row, &Val::Int(0)).await?);
}
all_11 }).await?));
}).await;
        match leave(world, &scope_7, done_8).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.delivery_outcome:_last_message_outcome`
fn last_message_outcome(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let list_executions = world.look_up("cron.executions:list_executions").await?;
        let mut cursor = Val::None;
        let mut row = Val::None;
        loop {
            let rows = world
                .call(
                    &list_executions,
                    "__call__",
                    Args::default()
                        .with("job_id", job_id.clone())
                        .with("limit", Val::Int(500))
                        .with("before_claimed_at", cursor.clone()),
                )
                .await?;
            let mut each_1 = Each::of(world, &rows).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                row = thing_2;
                if !contains(
                    world,
                    &world
                        .look_up("cron.delivery_outcome:_SILENT_OUTCOMES")
                        .await?,
                    &world
                        .call(&row, "get", Args::new([text("delivery_outcome")]))
                        .await?,
                )
                .await?
                {
                    return item(
                        world,
                        &call(
                            world,
                            "cron.delivery_outcome:reported_outcomes",
                            Args::new([list(vec![row.clone()])]),
                        )
                        .await?,
                        &item(world, &row, &text("id")).await?,
                    )
                    .await;
                }
            }
            if ordered(
                world,
                &call(world, "builtins:len", Args::new([rows.clone()])).await?,
                &Val::Int(500),
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                return Ok(Val::None);
            }
            cursor = item(
                world,
                &item(world, &rows, &Val::Int(-1)).await?,
                &text("claimed_at"),
            )
            .await?;
        }
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "cron.delivery_outcome:_due_delivery_incident",
        due_delivery_incident
    ),
    code!("cron.delivery_outcome:_send_notice_now", send_notice_now),
    code!("cron.delivery_outcome:_target_key", target_key),
    code!("cron.delivery_outcome:_notice_lane", notice_lane),
    code!(
        "cron.delivery_outcome:_unknown_deliveries",
        unknown_deliveries
    ),
    code!(
        "cron.delivery_outcome:_last_message_outcome",
        last_message_outcome
    ),
];
