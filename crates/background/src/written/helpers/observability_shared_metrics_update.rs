//! `hermes_cli.observability.shared_metrics_update` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.observability.shared_metrics_update:_fleet_bad`
fn fleet_bad(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let receipt = locals.take("receipt");
        let fleet = world
            .call(&receipt, "get", Args::new([text("fleet")]))
            .await?;
        Ok({
            let first_5 = Val::Bool(
                world
                    .is_instance(&fleet, &world.name("builtins:list")?)
                    .await?,
            );
            if world.is_true(&first_5).await? {
                Val::Bool({
                    let mut found_1 = false;
                    let mut each_3 = Each::of(world, &fleet).await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let row = thing_4;
                        if world.is_instance(&row, &world.name("builtins:dict")?).await? && (contains(world, &world.look_up("hermes_cli.observability.shared_metrics_update:_FLEET_BAD_STATES").await?, &world.call(&row, "get", Args::new([text("state")])).await?).await?) {
found_1 = true;
break 'search_2;
}
                    }
                    found_1
                })
            } else {
                first_5
            }
        })
    })
}

/// `hermes_cli.observability.shared_metrics_update:_restart_incomplete`
fn restart_incomplete(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let receipt = locals.take("receipt");
        let restart = world
            .call(&receipt, "get", Args::new([text("gateway_restart")]))
            .await?;
        if world
            .is_instance(&restart, &world.name("builtins:dict")?)
            .await?
            && matches!(
                world
                    .call(&restart, "get", Args::new([text("incomplete")]))
                    .await?,
                Val::Bool(true)
            )
            || world
                .is_true(
                    &world
                        .call(&restart, "get", Args::new([text("phase_error")]))
                        .await?,
                )
                .await?
            || world
                .is_true(
                    &world
                        .call(&restart, "get", Args::new([text("failed_units")]))
                        .await?,
                )
                .await?
        {
            return Ok(Val::Bool(true));
        }
        let outcomes = world
            .call(&receipt, "get", Args::new([text("runtime_outcomes")]))
            .await?;
        Ok({
            let first_5 = Val::Bool(
                world
                    .is_instance(&outcomes, &world.name("builtins:list")?)
                    .await?,
            );
            if world.is_true(&first_5).await? {
                Val::Bool({
                    let mut found_1 = false;
                    let mut each_3 = Each::of(world, &outcomes).await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let row = thing_4;
                        if world
                            .is_instance(&row, &world.name("builtins:dict")?)
                            .await?
                            && (equal(
                                world,
                                &world
                                    .call(&row, "get", Args::new([text("outcome")]))
                                    .await?,
                                &text("failed"),
                            )
                            .await?)
                        {
                            found_1 = true;
                            break 'search_2;
                        }
                    }
                    found_1
                })
            } else {
                first_5
            }
        })
    })
}

/// `hermes_cli.observability.shared_metrics_update:_named_stop`
fn named_stop(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let receipt = locals.take("receipt");
        let stages = locals.take("stages");
        let update_stop_classes = world
            .look_up("hermes_cli.observability.shared_metrics_contract:UPDATE_STOP_CLASSES")
            .await?;
        if (equal(
            world,
            &world
                .call(&receipt, "get", Args::new([text("outcome")]))
                .await?,
            &text("partial"),
        )
        .await?)
            && world
                .is_true(
                    &world
                        .call(&receipt, "get", Args::new([text("user_action")]))
                        .await?,
                )
                .await?
        {
            return Ok(text("local_changes_parked"));
        }
        let stop_class = world
            .call(&receipt, "get", Args::new([text("stop_class")]))
            .await?;
        if (contains(world, &update_stop_classes, &stop_class).await?)
            && !({
                let mut found_1 = false;
                let mut each_3 = Each::of(world, &stages).await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let s = thing_4;
                    if equal(
                        world,
                        &item(world, &s, &text("name")).await?,
                        &text("apply"),
                    )
                    .await?
                    {
                        found_1 = true;
                        break 'search_2;
                    }
                }
                found_1
            })
        {
            return Ok(stop_class.clone());
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_update:update_failure_class`
fn update_failure_class(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let receipt = locals.take("receipt");
        let stages = locals.take("stages");
        let outcome = locals.take("outcome");
        if !contains(
            world,
            &set(world, vec![text("failed"), text("refused")]).await?,
            &outcome,
        )
        .await?
        {
            return Ok(text("none"));
        }
        let raw_steps = world
            .call(&receipt, "get", Args::new([text("steps")]))
            .await?;
        let steps = if world
            .is_instance(&raw_steps, &world.name("builtins:list")?)
            .await?
        {
            raw_steps.clone()
        } else {
            list(vec![])
        };
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &steps).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let s = thing_4;
                if world.is_instance(&s, &world.name("builtins:dict")?).await?
                    && (equal(
                        world,
                        &world.call(&s, "get", Args::new([text("name")])).await?,
                        &text("admission"),
                    )
                    .await?)
                    && !(world
                        .is_true(&world.call(&s, "get", Args::new([text("ok")])).await?)
                        .await?)
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } {
            return Ok(text("managed_install"));
        }
        let raw_reason = world
            .call(&receipt, "get", Args::new([text("stop_reason")]))
            .await?;
        let reason = if world
            .is_instance(&raw_reason, &world.name("builtins:str")?)
            .await?
        {
            raw_reason.clone()
        } else {
            text("")
        };
        let exit_code = world
            .call(&receipt, "get", Args::new([text("exit_code")]))
            .await?;
        let match_ = world
            .call(
                &world
                    .look_up(
                        "hermes_cli.observability.shared_metrics_update:_EXCEPTION_STOP_REASON",
                    )
                    .await?,
                "match",
                Args::new([reason.clone()]),
            )
            .await?;
        let exc_type = if world.is_true(&match_).await? {
            world
                .call(&match_, "group", Args::new([Val::Int(1)]))
                .await?
        } else {
            text("")
        };
        if (equal(world, &exc_type, &text("KeyboardInterrupt")).await?)
            || (equal(world, &exit_code, &Val::Int(130)).await?)
        {
            return Ok(text("interrupted"));
        }
        let mut named = Val::None;
        if world
            .is_true(&{
                named = call(
                    world,
                    "hermes_cli.observability.shared_metrics_update:_named_stop",
                    Args::new([receipt.clone(), stages.clone()]),
                )
                .await?;
                named.clone()
            })
            .await?
        {
            return Ok(named.clone());
        }
        if equal(world, &outcome, &text("refused")).await? {
            return Ok(if equal(world, &exit_code, &Val::Int(2)).await? {
                text("lock_held")
            } else {
                text("other")
            });
        }
        let failed_marks = set(world, {
            let mut all_5 = Vec::new();
            let mut each_6 = Each::of(world, &stages).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let s = thing_7;
                if !(equal(
                    world,
                    &world.call(&s, "get", Args::new([text("outcome")])).await?,
                    &text("failed"),
                )
                .await?)
                {
                    continue;
                }
                all_5.push(item(world, &s, &text("name")).await?);
            }
            all_5
        })
        .await?;
        if contains(world, &failed_marks, &text("build")).await? {
            return Ok(text("build_failed"));
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.observability.shared_metrics_update:_fleet_bad",
                    Args::new([receipt.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(text("fleet_stale"));
        }
        if (contains(world, &failed_marks, &text("restart")).await?)
            || world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.observability.shared_metrics_update:_restart_incomplete",
                        Args::new([receipt.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(text("restart_failed"));
        }
        if equal(
            world,
            &world
                .call(&receipt, "get", Args::new([text("outcome")]))
                .await?,
            &text("partial"),
        )
        .await?
        {
            return Ok(text("fleet_unverified"));
        }
        if world.is_true(&stages).await?
            && (equal(
                world,
                &item(
                    world,
                    &item(world, &stages, &Val::Int(-1)).await?,
                    &text("name"),
                )
                .await?,
                &text("restart"),
            )
            .await?)
            && (equal(
                world,
                &world
                    .call(
                        &item(world, &stages, &Val::Int(-1)).await?,
                        "get",
                        Args::new([text("outcome")]),
                    )
                    .await?,
                &text("skipped"),
            )
            .await?)
        {
            return Ok(text("restart_failed"));
        }
        let mut by_reason = Val::None;
        if world.is_true(&{ by_reason = { let mut found_8 = None;
let mut each_10 = Each::of(world, &world.look_up("hermes_cli.observability.shared_metrics_update:_STOP_REASON_PREFIX_CLASSES").await?).await?;
'search_9: while let Some(thing_11) = each_10.next(world).await? {
let [part_12, part_13] = unpack(world, &thing_11).await?;
let prefix = part_12;
let cls = part_13;
if !(world.is_true(&world.call(&reason, "startswith", Args::new([prefix.clone()])).await?).await?) { continue; }
found_8 = Some(cls.clone());
break 'search_9;
}
match found_8 { Some(found_8) => found_8, None => Val::None } }; by_reason.clone() }).await? {
return Ok(by_reason.clone());
}
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up(
                                "hermes_cli.observability.shared_metrics_update:_DISK_FULL_ERRNO",
                            )
                            .await?,
                        "match",
                        Args::new([reason.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(text("disk_full"));
        }
        if world.is_true(&exc_type).await? {
            return Ok({
                let mut found_14 = None;
                let mut each_16 = Each::of(world, &world.look_up("hermes_cli.observability.shared_metrics_update:_EXCEPTION_TYPE_CLASSES").await?).await?;
                'search_15: while let Some(thing_17) = each_16.next(world).await? {
                    let [part_18, part_19] = unpack(world, &thing_17).await?;
                    let types = part_18;
                    let cls = part_19;
                    if !(contains(world, &types, &exc_type).await?) {
                        continue;
                    }
                    found_14 = Some(cls.clone());
                    break 'search_15;
                }
                match found_14 {
                    Some(found_14) => found_14,
                    None => text("exception"),
                }
            });
        }
        let marked = set(world, {
            let mut all_20 = Vec::new();
            let mut each_21 = Each::of(world, &stages).await?;
            while let Some(thing_22) = each_21.next(world).await? {
                let s = thing_22;
                all_20.push(item(world, &s, &text("name")).await?);
            }
            all_20
        })
        .await?;
        if contains(world, &marked, &text("apply")).await? {
            if !contains(world, &marked, &text("deps")).await? {
                return Ok(text("deps_failed"));
            }
            if !contains(world, &marked, &text("build")).await? {
                return Ok(text("build_failed"));
            }
            return Ok(text("other"));
        }
        if !contains(world, &receipt, &text("schema")).await? {
            return Ok(text("other"));
        }
        if !world.is_true(&reason).await? && exit_code.is_none() {
            return Ok(text("git_failed"));
        }
        Ok(text("aborted_before_apply"))
    })
}

/// `hermes_cli.observability.shared_metrics_update:_epoch`
fn epoch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let mut done_1 = block(async {
            if world
                .is_instance(
                    &value,
                    &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
                )
                .await?
                && !(world
                    .is_instance(&value, &world.name("builtins:bool")?)
                    .await?)
            {
                return Ok(Flow::Return(
                    call(world, "builtins:float", Args::new([value.clone()])).await?,
                ));
            }
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .call(
                                &world
                                    .look_up(
                                        "hermes_cli.observability.shared_metrics_update:datetime",
                                    )
                                    .await?,
                                "fromisoformat",
                                Args::new([call(
                                    world,
                                    "builtins:str",
                                    Args::new([value.clone()]),
                                )
                                .await?]),
                            )
                            .await?,
                        "timestamp",
                        Args::default(),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OverflowError")?,
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_update:_elapsed_ms`
fn elapsed_ms(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let start = locals.take("start");
        let end = locals.take("end");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "hermes_cli.observability.shared_metrics_update:_epoch",
                    Args::new([start.clone()]),
                )
                .await?,
                call(
                    world,
                    "hermes_cli.observability.shared_metrics_update:_epoch",
                    Args::new([end.clone()]),
                )
                .await?,
            ]),
        )
        .await?;
        let first = part_1;
        let last = part_2;
        Ok(
            if first.is_none()
                || last.is_none()
                || (ordered(world, &last, &first, std::cmp::Ordering::is_lt).await?)
            {
                Val::None
            } else {
                op(
                    world,
                    Op::Mul,
                    &op(world, Op::Sub, &last, &first).await?,
                    &Val::Int(1000),
                )
                .await?
            },
        )
    })
}

/// `hermes_cli.observability.shared_metrics_update:_receipt_stages`
fn receipt_stages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let receipt = locals.take("receipt");
        let update_stages = world
            .look_up("hermes_cli.observability.shared_metrics_contract:UPDATE_STAGES")
            .await?;
        let stages = list(vec![]);
        let mut previous = world
            .call(&receipt, "get", Args::new([text("started_at")]))
            .await?;
        let mut each_1 = Each::of(world, &{
            let first_3 = world
                .call(&receipt, "get", Args::new([text("stages")]))
                .await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                Val::tuple([])
            }
        })
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let mark = thing_2;
            if !(world
                .is_instance(&mark, &world.name("builtins:dict")?)
                .await?)
                || (!contains(
                    world,
                    &update_stages,
                    &world.call(&mark, "get", Args::new([text("name")])).await?,
                )
                .await?)
            {
                continue;
            }
            world
                .call(
                    &stages,
                    "append",
                    Args::new([{
                        let new_4 = NewDict::default();
                        new_4.all(&mark, world).await?;
                        new_4.put(
                            text("duration_ms"),
                            call(
                                world,
                                "hermes_cli.observability.shared_metrics_update:_elapsed_ms",
                                Args::new([
                                    previous.clone(),
                                    world.call(&mark, "get", Args::new([text("at")])).await?,
                                ]),
                            )
                            .await?,
                        );
                        new_4.done()
                    }]),
                )
                .await?;
            previous = {
                let first_5 = world.call(&mark, "get", Args::new([text("at")])).await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    previous.clone()
                }
            };
        }
        let fleet = world
            .call(&receipt, "get", Args::new([text("fleet")]))
            .await?;
        if world
            .is_instance(&fleet, &world.name("builtins:list")?)
            .await?
            && world.is_true(&fleet).await?
            && !({
                let mut found_12 = false;
                let mut each_14 = Each::of(world, &stages).await?;
                'search_13: while let Some(thing_15) = each_14.next(world).await? {
                    let s = thing_15;
                    if equal(
                        world,
                        &item(world, &s, &text("name")).await?,
                        &text("verify"),
                    )
                    .await?
                    {
                        found_12 = true;
                        break 'search_13;
                    }
                }
                found_12
            })
        {
            let bad = {
                let first_10 = call(
                    world,
                    "hermes_cli.observability.shared_metrics_update:_fleet_bad",
                    Args::new([receipt.clone()]),
                )
                .await?;
                if world.is_true(&first_10).await? {
                    first_10
                } else {
                    Val::Bool(
                        (equal(
                            world,
                            &world
                                .call(&receipt, "get", Args::new([text("outcome")]))
                                .await?,
                            &text("partial"),
                        )
                        .await?)
                            && !({
                                let mut found_6 = false;
                                let mut each_8 = Each::of(world, &stages).await?;
                                'search_7: while let Some(thing_9) = each_8.next(world).await? {
                                    let s = thing_9;
                                    if equal(
                                        world,
                                        &world
                                            .call(&s, "get", Args::new([text("outcome")]))
                                            .await?,
                                        &text("failed"),
                                    )
                                    .await?
                                    {
                                        found_6 = true;
                                        break 'search_7;
                                    }
                                }
                                found_6
                            }),
                    )
                }
            };
            world
                .call(
                    &stages,
                    "append",
                    Args::new([{
                        let new_11 = NewDict::default();
                        new_11.put(text("name"), text("verify"));
                        new_11.put(
                            text("outcome"),
                            if world.is_true(&bad).await? {
                                text("failed")
                            } else {
                                text("success")
                            },
                        );
                        new_11.put(
                            text("duration_ms"),
                            call(
                                world,
                                "hermes_cli.observability.shared_metrics_update:_elapsed_ms",
                                Args::new([
                                    previous.clone(),
                                    world
                                        .call(&receipt, "get", Args::new([text("finished_at")]))
                                        .await?,
                                ]),
                            )
                            .await?,
                        );
                        new_11.done()
                    }]),
                )
                .await?;
        }
        Ok(stages.clone())
    })
}

/// `hermes_cli.observability.shared_metrics_update:_failed_stage`
fn failed_stage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stages = locals.take("stages");
        let update_stage_order = world
            .look_up("hermes_cli.observability.shared_metrics_contract:UPDATE_STAGE_ORDER")
            .await?;
        if !world.is_true(&stages).await? {
            return Ok(text("other"));
        }
        let last = item(world, &stages, &Val::Int(-1)).await?;
        let terminal = {
            let first_1 = Val::Bool(
                equal(
                    world,
                    &item(world, &last, &text("name")).await?,
                    &text("verify"),
                )
                .await?,
            );
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Bool(
                    (equal(
                        world,
                        &item(world, &last, &text("name")).await?,
                        &text("restart"),
                    )
                    .await?)
                        && (equal(
                            world,
                            &world
                                .call(&last, "get", Args::new([text("outcome")]))
                                .await?,
                            &text("skipped"),
                        )
                        .await?),
                )
            }
        };
        if (equal(
            world,
            &world
                .call(&last, "get", Args::new([text("outcome")]))
                .await?,
            &text("failed"),
        )
        .await?)
            || world.is_true(&terminal).await?
        {
            let failed = list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(world, &stages).await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let s = thing_4;
                    if !(equal(
                        world,
                        &world.call(&s, "get", Args::new([text("outcome")])).await?,
                        &text("failed"),
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_2.push(item(world, &s, &text("name")).await?);
                }
                all_2
            });
            return Ok(if world.is_true(&failed).await? {
                item(world, &failed, &Val::Int(-1)).await?
            } else {
                item(world, &last, &text("name")).await?
            });
        }
        let index = world
            .call(
                &update_stage_order,
                "index",
                Args::new([item(world, &last, &text("name")).await?]),
            )
            .await?;
        Ok(
            if ordered(
                world,
                &op(world, Op::Add, &index, &Val::Int(1)).await?,
                &call(
                    world,
                    "builtins:len",
                    Args::new([update_stage_order.clone()]),
                )
                .await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                item(
                    world,
                    &update_stage_order,
                    &op(world, Op::Add, &index, &Val::Int(1)).await?,
                )
                .await?
            } else {
                text("other")
            },
        )
    })
}

/// `hermes_cli.observability.shared_metrics_update:_apply_mode`
fn apply_mode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let receipt = locals.take("receipt");
        let stages = locals.take("stages");
        let mut each_1 = Each::of(world, &stages).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let stage = thing_2;
            if (equal(
                world,
                &item(world, &stage, &text("name")).await?,
                &text("apply"),
            )
            .await?)
                && (contains(
                    world,
                    &set(world, vec![text("git"), text("zip")]).await?,
                    &world.call(&stage, "get", Args::new([text("mode")])).await?,
                )
                .await?)
            {
                return item(world, &stage, &text("mode")).await;
            }
        }
        if {
            let mut found_3 = false;
            let mut each_5 = Each::of(world, &{
                let first_7 = world
                    .call(&receipt, "get", Args::new([text("steps")]))
                    .await?;
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    Val::tuple([])
                }
            })
            .await?;
            'search_4: while let Some(thing_6) = each_5.next(world).await? {
                let s = thing_6;
                if world.is_instance(&s, &world.name("builtins:dict")?).await?
                    && (equal(
                        world,
                        &world.call(&s, "get", Args::new([text("name")])).await?,
                        &text("admission"),
                    )
                    .await?)
                    && !(world
                        .is_true(&world.call(&s, "get", Args::new([text("ok")])).await?)
                        .await?)
                {
                    found_3 = true;
                    break 'search_4;
                }
            }
            found_3
        } {
            return Ok(text("external"));
        }
        Ok(text("unknown"))
    })
}

/// `hermes_cli.observability.shared_metrics_update:_committed_with_work_owed`
fn committed_with_work_owed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let receipt = locals.take("receipt");
        let applied = Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &{
                let first_5 = world
                    .call(&receipt, "get", Args::new([text("stages")]))
                    .await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    Val::tuple([])
                }
            })
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let mark = thing_4;
                if world
                    .is_instance(&mark, &world.name("builtins:dict")?)
                    .await?
                    && (equal(
                        world,
                        &world.call(&mark, "get", Args::new([text("name")])).await?,
                        &text("apply"),
                    )
                    .await?)
                    && (!equal(
                        world,
                        &world
                            .call(&mark, "get", Args::new([text("outcome")]))
                            .await?,
                        &text("failed"),
                    )
                    .await?)
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        });
        let owed = {
            let first_7 = Val::Bool(
                equal(
                    world,
                    &world
                        .call(&receipt, "get", Args::new([text("outcome")]))
                        .await?,
                    &text("interrupted"),
                )
                .await?,
            );
            if world.is_true(&first_7).await? {
                first_7
            } else {
                {
                    let first_6 = Val::Bool(
                        equal(
                            world,
                            &world
                                .call(&receipt, "get", Args::new([text("outcome")]))
                                .await?,
                            &text("partial"),
                        )
                        .await?,
                    );
                    if world.is_true(&first_6).await? {
                        call(
                            world,
                            "builtins:bool",
                            Args::new([world
                                .call(&receipt, "get", Args::new([text("user_action")]))
                                .await?]),
                        )
                        .await?
                    } else {
                        first_6
                    }
                }
            }
        };
        Ok({
            let first_8 = applied.clone();
            if world.is_true(&first_8).await? {
                owed.clone()
            } else {
                first_8
            }
        })
    })
}

/// `hermes_cli.observability.shared_metrics_update:update_receipt_fields`
fn update_receipt_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let receipt = locals.take("receipt");
        let update_duration_bucket = world
            .look_up("hermes_cli.observability.shared_metrics_contract:update_duration_bucket")
            .await?;
        let version_age_bucket = world
            .look_up("hermes_cli.observability.shared_metrics_contract:version_age_bucket")
            .await?;
        if !(world
            .is_instance(&receipt, &world.name("builtins:dict")?)
            .await?)
            || !(world
                .is_true(
                    &world
                        .call(&receipt, "get", Args::new([text("finished_at")]))
                        .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let stages = call(
            world,
            "hermes_cli.observability.shared_metrics_update:_receipt_stages",
            Args::new([receipt.clone()]),
        )
        .await?;
        let mut outcome = world
            .call(
                &world
                    .look_up("hermes_cli.observability.shared_metrics_update:_RUN_OUTCOMES")
                    .await?,
                "get",
                Args::new([
                    call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_1 = world
                                .call(&receipt, "get", Args::new([text("outcome")]))
                                .await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                    text("failed"),
                ]),
            )
            .await?;
        if (equal(world, &outcome, &text("success")).await?) && {
            let mut found_2 = false;
            let mut each_4 = Each::of(world, &stages).await?;
            'search_3: while let Some(thing_5) = each_4.next(world).await? {
                let s = thing_5;
                if (equal(
                    world,
                    &item(world, &s, &text("name")).await?,
                    &text("apply"),
                )
                .await?)
                    && (equal(
                        world,
                        &world.call(&s, "get", Args::new([text("outcome")])).await?,
                        &text("skipped"),
                    )
                    .await?)
                {
                    found_2 = true;
                    break 'search_3;
                }
            }
            found_2
        } {
            outcome = text("noop");
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.observability.shared_metrics_update:_committed_with_work_owed",
                    Args::new([receipt.clone()]),
                )
                .await?,
            )
            .await?
        {
            outcome = text("partial");
        }
        let started = call(
            world,
            "hermes_cli.observability.shared_metrics_update:_epoch",
            Args::new([world
                .call(&receipt, "get", Args::new([text("started_at")]))
                .await?]),
        )
        .await?;
        let committed = call(
            world,
            "hermes_cli.observability.shared_metrics_update:_epoch",
            Args::new([world
                .call(
                    &{
                        let first_6 = world
                            .call(&receipt, "get", Args::new([text("pre_update")]))
                            .await?;
                        if world.is_true(&first_6).await? {
                            first_6
                        } else {
                            NewDict::default().done()
                        }
                    },
                    "get",
                    Args::new([text("commit_date")]),
                )
                .await?]),
        )
        .await?;
        let age_ms = if started.is_none() || committed.is_none() {
            Val::None
        } else {
            op(
                world,
                Op::Mul,
                &op(world, Op::Sub, &started, &committed).await?,
                &Val::Int(1000),
            )
            .await?
        };
        let failure_class = call(
            world,
            "hermes_cli.observability.shared_metrics_update:update_failure_class",
            Args::new([
                receipt.clone(),
                stages.clone(),
                if equal(world, &outcome, &text("partial")).await? {
                    text("failed")
                } else {
                    outcome.clone()
                },
            ]),
        )
        .await?;
        let run = {
            let new_7 = NewDict::default();
            new_7.put(
                text("apply_mode"),
                call(
                    world,
                    "hermes_cli.observability.shared_metrics_update:_apply_mode",
                    Args::new([receipt.clone(), stages.clone()]),
                )
                .await?,
            );
            new_7.put(
                text("duration_bucket"),
                world
                    .call(
                        &update_duration_bucket,
                        "__call__",
                        Args::new([call(
                            world,
                            "hermes_cli.observability.shared_metrics_update:_elapsed_ms",
                            Args::new([
                                world
                                    .call(&receipt, "get", Args::new([text("started_at")]))
                                    .await?,
                                world
                                    .call(&receipt, "get", Args::new([text("finished_at")]))
                                    .await?,
                            ]),
                        )
                        .await?]),
                    )
                    .await?,
            );
            new_7.put(
                text("failed_stage"),
                if equal(world, &failure_class, &text("local_changes_parked")).await? {
                    text("apply")
                } else {
                    if contains(
                        world,
                        &set(
                            world,
                            vec![text("failed"), text("refused"), text("partial")],
                        )
                        .await?,
                        &outcome,
                    )
                    .await?
                    {
                        call(
                            world,
                            "hermes_cli.observability.shared_metrics_update:_failed_stage",
                            Args::new([stages.clone()]),
                        )
                        .await?
                    } else {
                        text("none")
                    }
                },
            );
            new_7.put(
                text("from_version_age_bucket"),
                world
                    .call(&version_age_bucket, "__call__", Args::new([age_ms.clone()]))
                    .await?,
            );
            new_7.put(
                text("kind"),
                if equal(
                    world,
                    &world
                        .call(&receipt, "get", Args::new([text("initiator")]))
                        .await?,
                    &text("desktop"),
                )
                .await?
                {
                    text("desktop")
                } else {
                    text("cli")
                },
            );
            new_7.put(text("outcome"), outcome.clone());
            new_7.put(text("failure_class"), failure_class.clone());
            new_7.done()
        };
        if (equal(
            world,
            &item(world, &run, &text("outcome")).await?,
            &text("refused"),
        )
        .await?)
            && !world.is_true(&stages).await?
        {
            put_item(world, &run, &text("failed_stage"), text("none")).await?;
        }
        let stage_rows = list({
            let mut all_8 = Vec::new();
            let mut each_9 = Each::of(world, &stages).await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let stage = thing_10;
                all_8.push({
                    let new_11 = NewDict::default();
                    new_11.put(
                        text("duration_bucket"),
                        world
                            .call(
                                &update_duration_bucket,
                                "__call__",
                                Args::new([item(world, &stage, &text("duration_ms")).await?]),
                            )
                            .await?,
                    );
                    new_11.put(
                        text("outcome"),
                        if contains(
                            world,
                            &set(
                                world,
                                vec![text("success"), text("failed"), text("skipped")],
                            )
                            .await?,
                            &world
                                .call(&stage, "get", Args::new([text("outcome")]))
                                .await?,
                        )
                        .await?
                        {
                            call(
                                world,
                                "builtins:str",
                                Args::new([world
                                    .call(&stage, "get", Args::new([text("outcome")]))
                                    .await?]),
                            )
                            .await?
                        } else {
                            text("failed")
                        },
                    );
                    new_11.put(
                        text("stage"),
                        call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &stage, &text("name")).await?]),
                        )
                        .await?,
                    );
                    new_11.done()
                });
            }
            all_8
        });
        let mut died_in = Val::None;
        if world
            .is_true(&{
                died_in = call(
                    world,
                    "hermes_cli.observability.shared_metrics_update:_unmarked_failed_stage",
                    Args::new([run.clone(), stages.clone()]),
                )
                .await?;
                died_in.clone()
            })
            .await?
        {
            let last_mark = {
                let mut found_12 = None;
                let mut each_14 = Each::of(
                    world,
                    &call(world, "builtins:reversed", Args::new([stages.clone()])).await?,
                )
                .await?;
                'search_13: while let Some(thing_15) = each_14.next(world).await? {
                    let s = thing_15;
                    if !(world
                        .is_true(&world.call(&s, "get", Args::new([text("at")])).await?)
                        .await?)
                    {
                        continue;
                    }
                    found_12 = Some(item(world, &s, &text("at")).await?);
                    break 'search_13;
                }
                match found_12 {
                    Some(found_12) => found_12,
                    None => {
                        world
                            .call(&receipt, "get", Args::new([text("started_at")]))
                            .await?
                    }
                }
            };
            world.call(&stage_rows, "append", Args::new([{ let new_16 = NewDict::default();
new_16.put(text("duration_bucket"), world.call(&update_duration_bucket, "__call__", Args::new([call(world, "hermes_cli.observability.shared_metrics_update:_elapsed_ms", Args::new([last_mark.clone(), world.call(&receipt, "get", Args::new([text("finished_at")])).await?])).await?])).await?);
new_16.put(text("outcome"), text("failed"));
new_16.put(text("stage"), died_in.clone());
new_16.done() }])).await?;
        }
        Ok(Val::tuple([run.clone(), stage_rows.clone()]))
    })
}

/// `hermes_cli.observability.shared_metrics_update:_unmarked_failed_stage`
fn unmarked_failed_stage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let run = locals.take("run");
        let stages = locals.take("stages");
        let update_stages = world
            .look_up("hermes_cli.observability.shared_metrics_contract:UPDATE_STAGES")
            .await?;
        let died_in = item(world, &run, &text("failed_stage")).await?;
        if (!equal(
            world,
            &item(world, &run, &text("outcome")).await?,
            &text("failed"),
        )
        .await?)
            || (!contains(world, &update_stages, &died_in).await?)
            || {
                let mut found_1 = false;
                let mut each_3 = Each::of(world, &stages).await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let s = thing_4;
                    if equal(world, &item(world, &s, &text("name")).await?, &died_in).await? {
                        found_1 = true;
                        break 'search_2;
                    }
                }
                found_1
            }
        {
            return Ok(Val::None);
        }
        Ok(died_in.clone())
    })
}

/// `hermes_cli.observability.shared_metrics_update:_collection_on`
fn collection_on(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let read_raw_config_readonly = world
            .look_up("hermes_cli.config:read_raw_config_readonly")
            .await?;
        let mut config = {
            let first_1 = world
                .call(&read_raw_config_readonly, "__call__", Args::default())
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let mut each_2 = Each::of(
            world,
            &Val::tuple([text("telemetry"), text("shared_metrics")]),
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let key = thing_3;
            config = if world
                .is_instance(&config, &world.name("builtins:dict")?)
                .await?
            {
                world.call(&config, "get", Args::new([key.clone()])).await?
            } else {
                Val::None
            };
        }
        Ok({
            let first_4 = Val::Bool(
                world
                    .is_instance(&config, &world.name("builtins:dict")?)
                    .await?,
            );
            if world.is_true(&first_4).await? {
                Val::Bool(matches!(
                    world
                        .call(&config, "get", Args::new([text("enabled")]))
                        .await?,
                    Val::Bool(true)
                ))
            } else {
                first_4
            }
        })
    })
}

/// `hermes_cli.observability.shared_metrics_update:_claim_update_id`
fn claim_update_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let update_id = locals.take("update_id");
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        if !(world
            .is_instance(&update_id, &world.name("builtins:str")?)
            .await?)
            || !(world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up(
                                    "hermes_cli.observability.shared_metrics_update:_UPDATE_ID",
                                )
                                .await?,
                            "fullmatch",
                            Args::new([update_id.clone()]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::tuple([Val::Bool(true), Val::None]));
        }
        let directory = op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &op(
                    world,
                    Op::Div,
                    &world
                        .call(&get_hermes_home, "__call__", Args::default())
                        .await?,
                    &text("telemetry"),
                )
                .await?,
                &text("shared_metrics"),
            )
            .await?,
            &world
                .look_up("hermes_cli.observability.shared_metrics_update:RECORDED_DIRNAME")
                .await?,
        )
        .await?;
        world
            .call(
                &directory,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        let latch = op(world, Op::Div, &directory, &update_id).await?;
        let mut done_1 = block(async {
            call(
                world,
                "os:close",
                Args::new([call(
                    world,
                    "os:open",
                    Args::new([
                        latch.clone(),
                        op(
                            world,
                            Op::Or,
                            &op(
                                world,
                                Op::Or,
                                &world.look_up("os:O_CREAT").await?,
                                &world.look_up("os:O_EXCL").await?,
                            )
                            .await?,
                            &world.look_up("os:O_WRONLY").await?,
                        )
                        .await?,
                    ]),
                )
                .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:FileExistsError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::tuple([Val::Bool(false), Val::None])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut done_3 = block(async {
let mut each_4 = Each::of(world, &item(world, &call(world, "builtins:sorted", Args::new([world.call(&directory, "iterdir", Args::default()).await?]).with("key", world.closure("hermes_cli.observability.shared_metrics_update:_claim_update_id.<locals>.<lambda>", &[], claim_update_id_lambda, vec![Param { name: "p", kind: "", default: None }], &[])).with("reverse", Val::Bool(true))).await?, &slice(world, world.look_up("hermes_cli.observability.shared_metrics_update:_RECORDED_KEEP").await?, Val::None, Val::None).await?).await?).await?;
while let Some(thing_5) = each_4.next(world).await? {
let stale = thing_5;
world.call(&stale, "unlink", Args::default().with("missing_ok", Val::Bool(true))).await?;
}
Ok(Flow::Next)
}).await;
        if let Err(error_6) = &done_3 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:OSError")?).await? {
                done_3 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([Val::Bool(true), latch.clone()]))
    })
}

/// `hermes_cli.observability.shared_metrics_update:_claim_update_id.<locals>.<lambda>`
fn claim_update_id_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let p = locals.take("p");
        Ok(world
            .get(&world.call(&p, "stat", Args::default()).await?, "st_mtime")
            .await?)
    })
}

/// `hermes_cli.observability.shared_metrics_update:record_update_receipt`
fn record_update_receipt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let receipt = locals.take("receipt");
        let wait_saved = locals.take("wait_saved");
        let mut done_1 = block(async {
if !(world.is_true(&call(world, "hermes_cli.observability.shared_metrics_update:_collection_on", Args::default()).await?).await?) {
return Ok(Flow::Return(Val::Bool(true)));
}
let contract = world.look_up("hermes_cli.observability.shared_metrics_contract").await?;
let emit = world.look_up("hermes_cli.observability.shared_metrics_events:_emit").await?;
let emit_saved = world.look_up("hermes_cli.observability.shared_metrics_events:emit_saved").await?;
let derived = call(world, "hermes_cli.observability.shared_metrics_update:update_receipt_fields", Args::new([receipt.clone()])).await?;
if derived.is_none() {
return Ok(Flow::Return(Val::Bool(true)));
}
let [part_2, part_3] = unpack(world, &call(world, "hermes_cli.observability.shared_metrics_update:_claim_update_id", Args::new([world.call(&receipt, "get", Args::new([text("update_id")])).await?])).await?).await?;
let first = part_2;
let latch = part_3;
if !world.is_true(&first).await? {
return Ok(Flow::Return(Val::Bool(true)));
}
let [part_4, part_5] = unpack(world, &derived).await?;
let run = part_4;
let stage_rows = part_5;
let rows = list({ let mut all_6 = Vec::new();
all_6.push(Val::tuple([world.get(&contract, "UPDATE_RUN_MARK").await?, run.clone()]));
all_6.extend(world.items(&world.iterator(&list({ let mut all_7 = Vec::new();
let mut each_8 = Each::of(world, &stage_rows).await?;
while let Some(thing_9) = each_8.next(world).await? {
let row_2 = thing_9;
all_7.push(Val::tuple([world.get(&contract, "UPDATE_STAGE_MARK").await?, row_2.clone()]));
}
all_7 })).await?).await?);
all_6 });
if !world.is_true(&wait_saved).await? {
let mut each_10 = Each::of(world, &rows).await?;
while let Some(thing_11) = each_10.next(world).await? {
let [part_12, part_13] = unpack(world, &thing_11).await?;
let mark = part_12;
let row = part_13;
world.call(&emit, "__call__", Args::new([mark.clone(), world.closure("hermes_cli.observability.shared_metrics_update:record_update_receipt.<locals>.<lambda>", &[], record_update_receipt_lambda, vec![Param { name: "row", kind: "", default: Some(row.clone()) }], &[])])).await?;
}
return Ok(Flow::Return(Val::Bool(true)));
}
if world.is_true(&world.call(&emit_saved, "__call__", Args::new([rows.clone()])).await?).await? {
return Ok(Flow::Return(Val::Bool(true)));
}
if !latch.is_none() {
world.call(&latch, "unlink", Args::default().with("missing_ok", Val::Bool(true))).await?;
}
return Ok(Flow::Return(Val::Bool(false)));
}).await;
        if let Err(error_14) = &done_1 {
            let error_14 = error_14.clone();
            if takes(world, &error_14, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.shared_metrics_update:logger")
                                .await?,
                            "debug",
                            Args::new([text("Update shared metrics not recorded")])
                                .with("exc_info", error_14.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_update:record_update_receipt.<locals>.<lambda>`
fn record_update_receipt_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let row = locals.take("row");
        Ok(row.clone())
    })
}

/// `hermes_cli.observability.shared_metrics_update:pending_updates_dir`
fn pending_updates_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &op(world, Op::Div, &home, &text("telemetry")).await?,
                &text("shared_metrics"),
            )
            .await?,
            &world
                .look_up("hermes_cli.observability.shared_metrics_update:PENDING_DIRNAME")
                .await?,
        )
        .await
    })
}

/// `hermes_cli.observability.shared_metrics_update:purge_pending_updates`
fn purge_pending_updates(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        call(
            world,
            "shutil:rmtree",
            Args::new([call(
                world,
                "hermes_cli.observability.shared_metrics_update:pending_updates_dir",
                Args::new([home.clone()]),
            )
            .await?])
            .with("ignore_errors", Val::Bool(true)),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_update:report_pending_updates`
fn report_pending_updates(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
            let claim = world
                .look_up("hermes_cli.observability.shared_metrics_process:_claim")
                .await?;
            let settle_claim = world
                .look_up("hermes_cli.observability.shared_metrics_process:settle_claim")
                .await?;
            let directory = call(
                world,
                "hermes_cli.observability.shared_metrics_update:pending_updates_dir",
                Args::new([world
                    .call(&get_hermes_home, "__call__", Args::default())
                    .await?]),
            )
            .await?;
            if !(world
                .is_true(&world.call(&directory, "is_dir", Args::default()).await?)
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            let mut receipt = Val::None;
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "builtins:sorted",
                    Args::new([world.call(&directory, "iterdir", Args::default()).await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let path = thing_3;
                if world
                    .is_true(
                        &world
                            .call(
                                &world.get(&path, "name").await?,
                                "startswith",
                                Args::new([text(".")]),
                            )
                            .await?,
                    )
                    .await?
                    || (!contains(world, &world.get(&path, "name").await?, &text(".json")).await?)
                {
                    continue;
                }
                let claimed = world
                    .call(&claim, "__call__", Args::new([path.clone()]))
                    .await?;
                if claimed.is_none() {
                    continue;
                }
                let mut done_4 = block(async {
                    receipt = call(
                        world,
                        "json:loads",
                        Args::new([world
                            .call(
                                &claimed,
                                "read_text",
                                Args::default().with("encoding", text("utf-8-sig")),
                            )
                            .await?]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_5) = &done_4 {
                    let error_5 = error_5.clone();
                    if takes(
                        world,
                        &error_5,
                        &Val::tuple([
                            world.name("builtins:OSError")?,
                            world.name("builtins:ValueError")?,
                        ]),
                    )
                    .await?
                    {
                        done_4 = block(async {
                            receipt = Val::None;
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_4? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
                let saved = {
                    let first_6 = Val::Bool(
                        !(world
                            .is_instance(&receipt, &world.name("builtins:dict")?)
                            .await?),
                    );
                    if world.is_true(&first_6).await? {
                        first_6
                    } else {
                        call(
                            world,
                            "hermes_cli.observability.shared_metrics_update:record_update_receipt",
                            Args::new([receipt.clone()]).with("wait_saved", Val::Bool(true)),
                        )
                        .await?
                    }
                };
                world
                    .call(
                        &settle_claim,
                        "__call__",
                        Args::new([claimed.clone(), path.clone(), saved.clone()]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_1 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.shared_metrics_update:logger")
                                .await?,
                            "debug",
                            Args::new([text("Pending update shared metrics not reported")])
                                .with("exc_info", error_7.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.observability.shared_metrics_update:_fleet_bad",
        fleet_bad
    ),
    code!(
        "hermes_cli.observability.shared_metrics_update:_restart_incomplete",
        restart_incomplete
    ),
    code!(
        "hermes_cli.observability.shared_metrics_update:_named_stop",
        named_stop
    ),
    code!(
        "hermes_cli.observability.shared_metrics_update:update_failure_class",
        update_failure_class
    ),
    code!(
        "hermes_cli.observability.shared_metrics_update:_epoch",
        epoch
    ),
    code!(
        "hermes_cli.observability.shared_metrics_update:_elapsed_ms",
        elapsed_ms
    ),
    code!(
        "hermes_cli.observability.shared_metrics_update:_receipt_stages",
        receipt_stages
    ),
    code!(
        "hermes_cli.observability.shared_metrics_update:_failed_stage",
        failed_stage
    ),
    code!(
        "hermes_cli.observability.shared_metrics_update:_apply_mode",
        apply_mode
    ),
    code!(
        "hermes_cli.observability.shared_metrics_update:_committed_with_work_owed",
        committed_with_work_owed
    ),
    code!(
        "hermes_cli.observability.shared_metrics_update:update_receipt_fields",
        update_receipt_fields
    ),
    code!(
        "hermes_cli.observability.shared_metrics_update:_unmarked_failed_stage",
        unmarked_failed_stage
    ),
    code!(
        "hermes_cli.observability.shared_metrics_update:_collection_on",
        collection_on
    ),
    code!(
        "hermes_cli.observability.shared_metrics_update:_claim_update_id",
        claim_update_id
    ),
    code!(
        "hermes_cli.observability.shared_metrics_update:record_update_receipt",
        record_update_receipt
    ),
    code!(
        "hermes_cli.observability.shared_metrics_update:pending_updates_dir",
        pending_updates_dir
    ),
    code!(
        "hermes_cli.observability.shared_metrics_update:purge_pending_updates",
        purge_pending_updates
    ),
    code!(
        "hermes_cli.observability.shared_metrics_update:report_pending_updates",
        report_pending_updates
    ),
];
