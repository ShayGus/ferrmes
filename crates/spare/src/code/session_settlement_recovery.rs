//! `gateway.session_settlement_recovery` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_settlement_recovery:_mark_unknown`
fn mark_unknown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let row = locals.take("row");
        let transfers = call(
            world,
            "gateway.session_settlement_recovery:_transfers",
            Args::new([
                authority.clone(),
                world
                    .call(
                        &world.get(&authority, "sessions").await?,
                        "get",
                        Args::new([item(world, &row, &text("target_session_id")).await?]),
                    )
                    .await?,
                row.clone(),
            ]),
        )
        .await?;
        world
            .call(
                &world
                    .get(
                        &call(
                            world,
                            "gateway.session_settlement_recovery:authority_persistence",
                            Args::new([authority.clone()]),
                        )
                        .await?,
                        "admissions",
                    )
                    .await?,
                "mark_unknown",
                Args::default()
                    .with("epoch", world.get(&authority, "epoch").await?)
                    .with(
                        "admission_id",
                        item(world, &row, &text("admission_id")).await?,
                    )
                    .with("generation", item(world, &row, &text("generation")).await?)
                    .with("transfers", transfers.clone()),
            )
            .await
    })
}

/// `gateway.session_settlement_recovery:_transfers`
fn transfers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let live = locals.take("live");
        let row = locals.take("row");
        if live.is_none() {
            return Ok(Val::None);
        }
        let steer_transfers = world
            .look_up("gateway.session_queued_controls:steer_transfers")
            .await?;
        let scope_1 = world.get(&live, "event_stream.lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &steer_transfers,
                        "__call__",
                        Args::new([
                            authority.clone(),
                            item(world, &row, &text("target_session_id")).await?,
                            item(world, &row, &text("generation")).await?,
                        ]),
                    )
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_settlement_recovery:completion_payload`
fn completion_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let settled = locals.take("settled");
        let response = locals.take("response");
        let captured = locals.take("captured");
        let complete = {
            let new_1 = NewDict::default();
            new_1.put(text("text"), response.clone());
            new_1.put(text("content"), response.clone());
            new_1.put(
                text("admission_id"),
                item(world, &row, &text("admission_id")).await?,
            );
            new_1.put(
                text("outcome"),
                if equal(
                    world,
                    &item(world, &settled, &text("outcome")).await?,
                    &text("interrupted"),
                )
                .await?
                {
                    text("cancelled")
                } else {
                    item(world, &settled, &text("outcome")).await?
                },
            );
            new_1.put(
                text("status"),
                world
                    .call(
                        &{
                            let new_2 = NewDict::default();
                            new_2.put(text("completed"), text("complete"));
                            new_2.put(text("interrupted"), text("interrupted"));
                            new_2.done()
                        },
                        "get",
                        Args::new([
                            item(world, &settled, &text("outcome")).await?,
                            text("error"),
                        ]),
                    )
                    .await?,
            );
            new_1.done()
        };
        let captured_result = {
            let first_3 = world
                .call(
                    &{
                        let first_4 = captured.clone();
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            NewDict::default().done()
                        }
                    },
                    "get",
                    Args::new([text("result")]),
                )
                .await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                NewDict::default().done()
            }
        };
        if matches!(
            world
                .call(&captured_result, "get", Args::new([text("silenced")]))
                .await?,
            Val::Bool(true)
        ) {
            let value_5 = text("");
            put_item(world, &complete, &text("text"), value_5.clone()).await?;
            put_item(world, &complete, &text("content"), value_5.clone()).await?;
        }
        let mut surface = world
            .call(&captured_result, "get", Args::new([text("error_surface")]))
            .await?;
        if !(world
            .is_instance(&surface, &world.name("builtins:dict")?)
            .await?)
            && (equal(
                world,
                &item(world, &complete, &text("status")).await?,
                &text("error"),
            )
            .await?)
        {
            let build_error_surface_from_result = world
                .look_up("agent.error_surface:build_error_surface_from_result")
                .await?;
            surface = world
                .call(
                    &build_error_surface_from_result,
                    "__call__",
                    Args::new([captured_result.clone()])
                        .with(
                            "provider",
                            call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_6 = world
                                        .call(
                                            &captured_result,
                                            "get",
                                            Args::new([text("provider")]),
                                        )
                                        .await?;
                                    if world.is_true(&first_6).await? {
                                        first_6
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?,
                        )
                        .with(
                            "model",
                            call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_7 = world
                                        .call(&captured_result, "get", Args::new([text("model")]))
                                        .await?;
                                    if world.is_true(&first_7).await? {
                                        first_7
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?,
                        ),
                )
                .await?;
        }
        if world
            .is_instance(&surface, &world.name("builtins:dict")?)
            .await?
        {
            put_item(world, &complete, &text("error_surface"), surface.clone()).await?;
        }
        if world
            .is_true(
                &world
                    .call(&captured_result, "get", Args::new([text("local_viewer")]))
                    .await?,
            )
            .await?
        {
            let mut final_ = Val::None;
            if !{
                final_ = call(
                    world,
                    "gateway.session_settlement_recovery:_local_viewer_streamed_final",
                    Args::new([response.clone(), captured_result.clone()]),
                )
                .await?;
                final_.clone()
            }
            .is_none()
            {
                let value_8 = final_.clone();
                put_item(world, &complete, &text("text"), value_8.clone()).await?;
                put_item(world, &complete, &text("content"), value_8.clone()).await?;
            }
            if world
                .is_true(
                    &world
                        .call(
                            &captured_result,
                            "get",
                            Args::new([text("response_previewed")]),
                        )
                        .await?,
                )
                .await?
            {
                put_item(
                    world,
                    &complete,
                    &text("response_previewed"),
                    Val::Bool(true),
                )
                .await?;
            }
            if world
                .is_true(
                    &world
                        .call(
                            &captured_result,
                            "get",
                            Args::new([text("response_transformed")]),
                        )
                        .await?,
                )
                .await?
            {
                put_item(
                    world,
                    &complete,
                    &text("response_transformed"),
                    Val::Bool(true),
                )
                .await?;
            }
            if world
                .is_instance(
                    &world
                        .call(&captured_result, "get", Args::new([text("warning")]))
                        .await?,
                    &world.name("builtins:str")?,
                )
                .await?
                && world
                    .is_true(&item(world, &captured_result, &text("warning")).await?)
                    .await?
            {
                put_item(
                    world,
                    &complete,
                    &text("warning"),
                    item(world, &captured_result, &text("warning")).await?,
                )
                .await?;
            }
            if world
                .is_instance(
                    &world
                        .call(&captured_result, "get", Args::new([text("unsaved")]))
                        .await?,
                    &world.name("builtins:str")?,
                )
                .await?
            {
                put_item(
                    world,
                    &complete,
                    &text("unsaved"),
                    item(world, &captured_result, &text("unsaved")).await?,
                )
                .await?;
            }
            if world
                .is_instance(
                    &world
                        .call(&captured_result, "get", Args::new([text("billing_block")]))
                        .await?,
                    &world.name("builtins:dict")?,
                )
                .await?
            {
                put_item(
                    world,
                    &complete,
                    &text("billing"),
                    item(world, &captured_result, &text("billing_block")).await?,
                )
                .await?;
            }
            if world
                .is_instance(
                    &world
                        .call(&captured_result, "get", Args::new([text("failure_reason")]))
                        .await?,
                    &world.name("builtins:str")?,
                )
                .await?
                && world
                    .is_true(&item(world, &captured_result, &text("failure_reason")).await?)
                    .await?
            {
                put_item(
                    world,
                    &complete,
                    &text("failure_reason"),
                    item(world, &captured_result, &text("failure_reason")).await?,
                )
                .await?;
            }
            if world
                .is_instance(
                    &world
                        .call(&captured_result, "get", Args::new([text("last_reasoning")]))
                        .await?,
                    &world.name("builtins:str")?,
                )
                .await?
                && world
                    .is_true(
                        &world
                            .call(
                                &item(world, &captured_result, &text("last_reasoning")).await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?
            {
                put_item(
                    world,
                    &complete,
                    &text("reasoning"),
                    world
                        .call(
                            &item(world, &captured_result, &text("last_reasoning")).await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
            }
        }
        if world
            .is_true(
                &world
                    .call(&complete, "get", Args::new([text("text")]))
                    .await?,
            )
            .await?
            && world
                .is_true(
                    &world
                        .call(
                            &captured_result,
                            "get",
                            Args::new([text("response_reused")]),
                        )
                        .await?,
                )
                .await?
        {
            put_item(world, &complete, &text("response_reused"), Val::Bool(true)).await?;
        }
        if world
            .is_instance(
                &world
                    .call(
                        &{
                            let first_9 = captured.clone();
                            if world.is_true(&first_9).await? {
                                first_9
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("session_usage")]),
                    )
                    .await?,
                &world.name("builtins:dict")?,
            )
            .await?
        {
            let tui_usage = world.look_up("gateway.session_usage:tui_usage").await?;
            put_item(
                world,
                &complete,
                &text("usage"),
                world
                    .call(
                        &tui_usage,
                        "__call__",
                        Args::new([item(world, &captured, &text("session_usage")).await?]),
                    )
                    .await?,
            )
            .await?;
        }
        if world
            .is_instance(
                &world
                    .call(&captured_result, "get", Args::new([text("persisted_turn")]))
                    .await?,
                &world.name("builtins:dict")?,
            )
            .await?
        {
            put_item(world, &complete, &text("persisted_turn"), {
                let new_10 = NewDict::default();
                new_10
                    .all(
                        &item(world, &captured_result, &text("persisted_turn")).await?,
                        world,
                    )
                    .await?;
                new_10.put(
                    text("submission_id"),
                    item(
                        world,
                        &{
                            let first_11 = world
                                .call(&row, "get", Args::new([text("submission_ids")]))
                                .await?;
                            if world.is_true(&first_11).await? {
                                first_11
                            } else {
                                list(vec![item(world, &row, &text("request_id")).await?])
                            }
                        },
                        &Val::Int(0),
                    )
                    .await?,
                );
                new_10.done()
            })
            .await?;
        }
        Ok(complete.clone())
    })
}

/// `gateway.session_settlement_recovery:gateway_refusal_boundary`
fn gateway_refusal_boundary(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let captured = locals.take("captured");
        let outcome = locals.take("outcome");
        let value = {
            let first_1 = world
                .call(
                    &{
                        let first_2 = captured.clone();
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            NewDict::default().done()
                        }
                    },
                    "get",
                    Args::new([text("result")]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let [part_3, part_4] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&value, "get", Args::new([text("error_surface")]))
                    .await?,
                world
                    .call(&value, "get", Args::new([text("error")]))
                    .await?,
            ]),
        )
        .await?;
        let surface = part_3;
        let error = part_4;
        if (!equal(world, &outcome, &text("failed")).await?)
            || !(world
                .is_instance(&surface, &world.name("builtins:dict")?)
                .await?)
            || !(world
                .is_instance(&error, &world.name("builtins:str")?)
                .await?)
            || !world.is_true(&error).await?
        {
            return Ok(Val::None);
        }
        Ok(Val::tuple([error.clone(), {
            let new_5 = NewDict::default();
            new_5.put(text("error"), error.clone());
            new_5.put(
                text("error_surface"),
                call(world, "builtins:dict", Args::new([surface.clone()])).await?,
            );
            new_5.done()
        }]))
    })
}

/// `gateway.session_settlement_recovery:commit_and_publish`
fn commit_and_publish(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let live = locals.take("live");
        let ref_ = locals.take("ref");
        let row = locals.take("row");
        let response = locals.take("response");
        let outcome = locals.take("outcome");
        let captured = locals.take("captured");
        let settlement = locals.take("settlement");
        let finish_result = world
            .look_up("gateway.session_results:finish_result")
            .await?;
        let prepare_result = world
            .look_up("gateway.session_results:prepare_result")
            .await?;
        let prepared = {
            let first_1 = world
                .call(&settlement, "get", Args::new([text("prepared")]))
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(
                        &prepare_result,
                        "__call__",
                        Args::new([
                            row.clone(),
                            response.clone(),
                            outcome.clone(),
                            captured.clone(),
                        ]),
                    )
                    .await?
            }
        };
        put_item(world, &settlement, &text("prepared"), prepared.clone()).await?;
        let admission_id = item(world, &row, &text("admission_id")).await?;
        let scope_2 = world.get(&live, "event_stream.lock").await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            world
                .call(
                    &world.get(&live, "settling").await?,
                    "update",
                    Args::new([list({
                        let mut all_4 = Vec::new();
                        let mut each_5 = Each::of(
                            world,
                            &Val::tuple({
                                let mut all_7 = Vec::new();
                                all_7.push(row.clone());
                                all_7.extend(
                                    world
                                        .items(
                                            &world
                                                .call(
                                                    &row,
                                                    "get",
                                                    Args::new([text("batch_rows"), Val::tuple([])]),
                                                )
                                                .await?,
                                        )
                                        .await?,
                                );
                                all_7
                            }),
                        )
                        .await?;
                        while let Some(thing_6) = each_5.next(world).await? {
                            let r = thing_6;
                            all_4.push(Val::tuple([
                                item(world, &r, &text("admission_id")).await?,
                                r.clone(),
                            ]));
                        }
                        all_4
                    })]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let transfers = call(
            world,
            "gateway.session_settlement_recovery:_transfers",
            Args::new([authority.clone(), live.clone(), row.clone()]),
        )
        .await?;
        let mut member = Val::None;
        let done_8 = block(async {
            let [part_9, part_10] = unpack(
                world,
                &world
                    .call(
                        &finish_result,
                        "__call__",
                        Args::new([call(
                            world,
                            "gateway.session_settlement_recovery:authority_persistence",
                            Args::new([authority.clone()]),
                        )
                        .await?])
                        .with("epoch", world.get(&authority, "epoch").await?)
                        .with("row", row.clone())
                        .with("response", response.clone())
                        .with("outcome", outcome.clone())
                        .with("result", captured.clone())
                        .with("prepared", prepared.clone())
                        .with("transfers", transfers.clone()),
                    )
                    .await?,
            )
            .await?;
            put_item(world, &settlement, &text("settled"), part_9).await?;
            put_item(world, &settlement, &text("response"), part_10).await?;
            let scope_11 = world.get(&live, "event_stream.lock").await?;
            enter(world, &scope_11).await?;
            let done_12 = block(async {
                let mut each_13 = Each::of(
                    world,
                    &Val::tuple({
                        let mut all_15 = Vec::new();
                        all_15.push(admission_id.clone());
                        all_15.extend(
                            world
                                .items(
                                    &world
                                        .call(
                                            &row,
                                            "get",
                                            Args::new([text("batch_ids"), Val::tuple([])]),
                                        )
                                        .await?,
                                )
                                .await?,
                        );
                        all_15
                    }),
                )
                .await?;
                while let Some(thing_14) = each_13.next(world).await? {
                    member = thing_14;
                    world
                        .call(
                            &world.get(&live, "settling").await?,
                            "pop",
                            Args::new([member.clone(), Val::None]),
                        )
                        .await?;
                    world
                        .call(
                            &world.get(&live, "shown").await?,
                            "pop",
                            Args::new([member.clone(), Val::None]),
                        )
                        .await?;
                }
                if !(world
                    .is_true(
                        &world
                            .call(&settlement, "get", Args::new([text("shown")]))
                            .await?,
                    )
                    .await?)
                {
                    call(
                        world,
                        "gateway.session_settlement_recovery:_publish_completion",
                        Args::new([
                            authority.clone(),
                            live.clone(),
                            ref_.clone(),
                            row.clone(),
                            item(world, &settlement, &text("settled")).await?,
                            item(world, &settlement, &text("response")).await?,
                            captured.clone(),
                        ]),
                    )
                    .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_11, done_12).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        let end_16 = block(async {
            let scope_17 = world.get(&live, "event_stream.lock").await?;
            enter(world, &scope_17).await?;
            let done_18 = block(async {
                let mut each_19 = Each::of(
                    world,
                    &Val::tuple({
                        let mut all_21 = Vec::new();
                        all_21.push(admission_id.clone());
                        all_21.extend(
                            world
                                .items(
                                    &world
                                        .call(
                                            &row,
                                            "get",
                                            Args::new([text("batch_ids"), Val::tuple([])]),
                                        )
                                        .await?,
                                )
                                .await?,
                        );
                        all_21
                    }),
                )
                .await?;
                while let Some(thing_20) = each_19.next(world).await? {
                    member = thing_20;
                    world
                        .call(
                            &world.get(&live, "settling").await?,
                            "pop",
                            Args::new([member.clone(), Val::None]),
                        )
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_17, done_18).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_16 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_8? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_settlement_recovery:settle_with_retry`
fn settle_with_retry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let live = locals.take("live");
        let ref_ = locals.take("ref");
        let row = locals.take("row");
        let response = locals.take("response");
        let outcome = locals.take("outcome");
        let captured = locals.take("captured");
        let settlement = locals.take("settlement");
        let mut exc = Val::None;
        let mut each_1 = Each::of(
            world,
            &Val::tuple({
                let mut all_3 = Vec::new();
                all_3.extend(
                    world
                        .items(
                            &world
                                .look_up(
                                    "gateway.session_settlement_recovery:_SETTLE_RETRY_DELAYS_S",
                                )
                                .await?,
                        )
                        .await?,
                );
                all_3.push(Val::None);
                all_3
            }),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let delay = thing_2;
            let mut done_4 = block(async {
                return Ok(Flow::Return(
                    world
                        .wait(
                            call(
                                world,
                                "gateway.session_settlement_recovery:_attempt",
                                Args::new([
                                    authority.clone(),
                                    live.clone(),
                                    ref_.clone(),
                                    row.clone(),
                                    response.clone(),
                                    outcome.clone(),
                                    captured.clone(),
                                    settlement.clone(),
                                ]),
                            )
                            .await?,
                        )
                        .await?,
                ));
            })
            .await;
            if let Err(error_5) = &done_4 {
                let error_5 = error_5.clone();
                if takes(
                    world,
                    &error_5,
                    &Val::tuple({
                        let mut all_6 = Vec::new();
                        all_6.push(world.name("builtins:OSError")?);
                        all_6.extend(
                            world
                                .items(
                                    &world
                                        .look_up(
                                            "gateway.session_settlement_recovery:STORE_FAILURES",
                                        )
                                        .await?,
                                )
                                .await?,
                        );
                        all_6
                    }),
                )
                .await?
                {
                    exc = Val::from(error_5.clone());
                    done_4 = block(async {
if (contains(world, &settlement, &text("settled")).await?) || (delay.is_none() && !(world.is_true(&call(world, "gateway.session_settlement_recovery:is_disk_full_error", Args::new([exc.clone()])).await?).await?)) {
return Err(error_5.clone());
}
if delay.is_none() {
return Ok(Flow::Break);
}
world.call(&world.look_up("gateway.session_settlement_recovery:logger").await?, "warning", Args::new([text("Settlement of admission %s deferred by storage (%r); retrying in %.1fs"), item(world, &row, &text("admission_id")).await?, exc.clone(), delay.clone()])).await?;
world.wait(call(world, "asyncio:sleep", Args::new([delay.clone()])).await?).await?;
Ok(Flow::Next)
}).await;
                }
            }
            match done_4? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        world
            .wait(
                call(
                    world,
                    "gateway.session_settlement_recovery:_settle_when_space_returns",
                    Args::new([
                        authority.clone(),
                        live.clone(),
                        ref_.clone(),
                        row.clone(),
                        response.clone(),
                        outcome.clone(),
                        captured.clone(),
                        settlement.clone(),
                    ]),
                )
                .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_settlement_recovery:_settle_when_space_returns`
fn settle_when_space_returns(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let live = locals.take("live");
        let ref_ = locals.take("ref");
        let row = locals.take("row");
        let response = locals.take("response");
        let outcome = locals.take("outcome");
        let captured = locals.take("captured");
        let settlement = locals.take("settlement");
        world.call(&world.look_up("gateway.session_settlement_recovery:logger").await?, "warning", Args::new([text("Admission %s: the disk is full; its reply is shown unsaved and settlement retries with backoff up to %.0fs until space is freed"), item(world, &row, &text("admission_id")).await?, world.look_up("gateway.session_settlement_recovery:_FULL_DISK_RETRY_MAX_S").await?])).await?;
        let [part_1, part_2] =
            unpack(world, &item(world, &settlement, &text("prepared")).await?).await?;
        let shown_outcome = part_1;
        let stored = part_2;
        let notice = call(
            world,
            "gateway.session_settlement_recovery:full_disk_notice",
            Args::new([authority.clone(), captured.clone()]),
        )
        .await?;
        let shown_ = {
            let new_3 = NewDict::default();
            new_3.all(&stored, world).await?;
            new_3.put(text("result"), {
                let new_4 = NewDict::default();
                new_4
                    .all(&item(world, &stored, &text("result")).await?, world)
                    .await?;
                new_4.put(text("storage_warning"), notice.clone());
                new_4.done()
            });
            new_3.done()
        };
        if !(world
            .is_true(
                &call(
                    world,
                    "gateway.session_settlement_recovery:_reply_row_committed",
                    Args::new([captured.clone()]),
                )
                .await?,
            )
            .await?)
        {
            let new_5 = notice.clone();
            put_item(
                world,
                &item(world, &stored, &text("result")).await?,
                &text("storage_warning"),
                new_5,
            )
            .await?;
        }
        let scope_6 = world.get(&live, "event_stream.lock").await?;
        enter(world, &scope_6).await?;
        let done_7 = block(async {
            call(
                world,
                "gateway.session_settlement_recovery:_publish_completion",
                Args::new([
                    authority.clone(),
                    live.clone(),
                    ref_.clone(),
                    row.clone(),
                    {
                        let new_8 = NewDict::default();
                        new_8.put(text("outcome"), shown_outcome.clone());
                        new_8.done()
                    },
                    response.clone(),
                    captured.clone(),
                ])
                .with("unsaved", notice.clone()),
            )
            .await?;
            put_item(world, &settlement, &text("shown"), Val::Bool(true)).await?;
            let mut each_9 = Each::of(
                world,
                &Val::tuple({
                    let mut all_11 = Vec::new();
                    all_11.push(row.clone());
                    all_11.extend(
                        world
                            .items(
                                &world
                                    .call(
                                        &row,
                                        "get",
                                        Args::new([text("batch_rows"), Val::tuple([])]),
                                    )
                                    .await?,
                            )
                            .await?,
                    );
                    all_11
                }),
            )
            .await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let member = thing_10;
                let new_13 = Val::tuple([
                    {
                        let new_12 = NewDict::default();
                        new_12.all(&member, world).await?;
                        new_12.put(text("status"), text("terminal"));
                        new_12.put(text("outcome"), shown_outcome.clone());
                        new_12.done()
                    },
                    shown_.clone(),
                ]);
                put_item(
                    world,
                    &world.get(&live, "shown").await?,
                    &item(world, &member, &text("admission_id")).await?,
                    new_13,
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_6, done_7).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if is_same(
            &world
                .call(
                    &world.get(&authority, "sessions").await?,
                    "get",
                    Args::new([world.get(&ref_, "session_id").await?]),
                )
                .await?,
            &live,
        ) {
            world
                .call(&authority, "_publish_pending", Args::new([ref_.clone()]))
                .await?;
        }
        let mut wait = world
            .look_up("gateway.session_settlement_recovery:_FULL_DISK_RETRY_S")
            .await?;
        let mut exc = Val::None;
        loop {
            world
                .wait(call(world, "asyncio:sleep", Args::new([wait.clone()])).await?)
                .await?;
            let mut done_14 = block(async {
                return Ok(Flow::Return(
                    world
                        .wait(
                            call(
                                world,
                                "gateway.session_settlement_recovery:_attempt",
                                Args::new([
                                    authority.clone(),
                                    live.clone(),
                                    ref_.clone(),
                                    row.clone(),
                                    response.clone(),
                                    outcome.clone(),
                                    captured.clone(),
                                    settlement.clone(),
                                ]),
                            )
                            .await?,
                        )
                        .await?,
                ));
            })
            .await;
            if let Err(error_15) = &done_14 {
                let error_15 = error_15.clone();
                if takes(
                    world,
                    &error_15,
                    &Val::tuple({
                        let mut all_16 = Vec::new();
                        all_16.push(world.name("builtins:OSError")?);
                        all_16.extend(
                            world
                                .items(
                                    &world
                                        .look_up(
                                            "gateway.session_settlement_recovery:STORE_FAILURES",
                                        )
                                        .await?,
                                )
                                .await?,
                        );
                        all_16
                    }),
                )
                .await?
                {
                    exc = Val::from(error_15.clone());
                    done_14 = block(async {
if contains(world, &settlement, &text("settled")).await? {
return Err(error_15.clone());
}
wait = call(world, "gateway.session_settlement_recovery:_next_disk_full_wait", Args::new([wait.clone()])).await?;
world.call(&world.look_up("gateway.session_settlement_recovery:logger").await?, "debug", Args::new([text("Settlement of admission %s still deferred by storage (%r); retrying in %.0fs"), item(world, &row, &text("admission_id")).await?, exc.clone(), wait.clone()])).await?;
Ok(Flow::Next)
}).await;
                }
            }
            match done_14? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => continue,
            }
        }
    })
}

/// `gateway.session_settlement_recovery:publish_terminal`
fn publish_terminal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let ref_ = locals.take("ref");
        let row = locals.take("row");
        let settled = locals.take("settled");
        let response = locals.take("response");
        let captured = locals.take("captured");
        let shown_ = locals.take("shown");
        let live = item(
            world,
            &world.get(&authority, "sessions").await?,
            &world.get(&ref_, "session_id").await?,
        )
        .await?;
        let scope_1 = world.get(&live, "event_stream.lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if !world.is_true(&shown_).await? {
                call(
                    world,
                    "gateway.session_settlement_recovery:_publish_completion",
                    Args::new([
                        authority.clone(),
                        live.clone(),
                        ref_.clone(),
                        row.clone(),
                        settled.clone(),
                        response.clone(),
                        captured.clone(),
                    ]),
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .call(&authority, "_publish_pending", Args::new([ref_.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_settlement_recovery:hand_collection_to_drain`
fn hand_collection_to_drain(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let admission_id = locals.take("admission_id");
        let mut owed = call(
            world,
            "builtins:getattr",
            Args::new([
                authority.clone(),
                text("_drain_owned_collection"),
                Val::None,
            ]),
        )
        .await?;
        if owed.is_none() {
            let value_1 = call(world, "builtins:set", Args::default()).await?;
            owed = value_1.clone();
            world
                .set(&authority, "_drain_owned_collection", value_1.clone())
                .await?;
        }
        world
            .call(&owed, "add", Args::new([admission_id.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_settlement_recovery:release_media_after_delivery`
fn release_media_after_delivery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let row = locals.take("row");
        let mut queue = call(
            world,
            "builtins:getattr",
            Args::new([authority.clone(), text("_media_release_queue"), Val::None]),
        )
        .await?;
        if queue.is_none() {
            let value_1 = list(vec![]);
            queue = value_1.clone();
            world
                .set(&authority, "_media_release_queue", value_1.clone())
                .await?;
        }
        world
            .call(
                &queue,
                "append",
                Args::new([item(world, &row, &text("admission_id")).await?]),
            )
            .await?;
        world
            .call(
                &queue,
                "extend",
                Args::new([world
                    .call(&row, "get", Args::new([text("batch_ids"), Val::tuple([])]))
                    .await?]),
            )
            .await?;
        let task = call(
            world,
            "builtins:getattr",
            Args::new([authority.clone(), text("_media_release_task"), Val::None]),
        )
        .await?;
        if task.is_none()
            || world
                .is_true(&world.call(&task, "done", Args::default()).await?)
                .await?
        {
            let track_mutation = world
                .look_up("gateway.session_runtime_workers:track_mutation")
                .await?;
            world
                .set(
                    &authority,
                    "_media_release_task",
                    world
                        .call(
                            &track_mutation,
                            "__call__",
                            Args::new([
                                authority.clone(),
                                call(
                                    world,
                                    "gateway.session_settlement_recovery:_collect_queued_media",
                                    Args::new([authority.clone(), queue.clone()]),
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "gateway.session_settlement_recovery:_mark_unknown",
        mark_unknown
    ),
    code!("gateway.session_settlement_recovery:_transfers", transfers),
    code!(
        "gateway.session_settlement_recovery:completion_payload",
        completion_payload
    ),
    code!(
        "gateway.session_settlement_recovery:gateway_refusal_boundary",
        gateway_refusal_boundary
    ),
    code!(
        "gateway.session_settlement_recovery:commit_and_publish",
        commit_and_publish
    ),
    code!(
        "gateway.session_settlement_recovery:settle_with_retry",
        settle_with_retry
    ),
    code!(
        "gateway.session_settlement_recovery:_settle_when_space_returns",
        settle_when_space_returns
    ),
    code!(
        "gateway.session_settlement_recovery:publish_terminal",
        publish_terminal
    ),
    code!(
        "gateway.session_settlement_recovery:hand_collection_to_drain",
        hand_collection_to_drain
    ),
    code!(
        "gateway.session_settlement_recovery:release_media_after_delivery",
        release_media_after_delivery
    ),
];
