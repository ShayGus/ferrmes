//! `hermes_cli.update_receipt` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.update_receipt:current_correlation_id`
fn current_correlation_id(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let current = world
            .call(
                &world.look_up("hermes_cli.update_receipt:_current").await?,
                "get",
                Args::default(),
            )
            .await?;
        Ok(if !current.is_none() {
            world.get(&current, "correlation_id").await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.update_receipt:_utc_now_iso`
fn utc_now_iso(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &world
                    .call(
                        &world.look_up("hermes_cli.update_receipt:datetime").await?,
                        "now",
                        Args::new([world.look_up("hermes_cli.update_receipt:UTC").await?]),
                    )
                    .await?,
                "isoformat",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.update_receipt:_code_identity`
fn code_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let refresh = locals.take("refresh");
        let scope_1 = call(
            world,
            "hermes_cli.update_receipt:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let get_code_identity = world
                .look_up("hermes_cli.version_info:get_code_identity")
                .await?;
            return Ok(Flow::Return({
                let first_3 = world
                    .call(
                        &get_code_identity,
                        "__call__",
                        Args::default().with("refresh", refresh.clone()),
                    )
                    .await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    NewDict::default().done()
                }
            }));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(NewDict::default().done())
    })
}

/// `hermes_cli.update_receipt:_str_records`
fn str_records(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entries = locals.take("entries");
        let keys = locals.take("keys");
        let pid = locals.take("pid");
        let records = list(vec![]);
        let mut each_1 = Each::of(world, &entries).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let entry = thing_2;
            if !(world
                .is_instance(&entry, &world.name("builtins:dict")?)
                .await?)
            {
                continue;
            }
            let record = if world.is_true(&pid).await? {
                {
                    let new_3 = NewDict::default();
                    new_3.put(
                        text("pid"),
                        call(
                            world,
                            "builtins:int",
                            Args::new([{
                                let first_4 = world
                                    .call(&entry, "get", Args::new([text("pid"), Val::Int(0)]))
                                    .await?;
                                if world.is_true(&first_4).await? {
                                    first_4
                                } else {
                                    Val::Int(0)
                                }
                            }]),
                        )
                        .await?,
                    );
                    new_3.done()
                }
            } else {
                NewDict::default().done()
            };
            world
                .call(
                    &record,
                    "update",
                    Args::new([{
                        let new_5 = NewDict::default();
                        let mut each_6 = Each::of(world, &keys).await?;
                        while let Some(thing_7) = each_6.next(world).await? {
                            let key = thing_7;
                            new_5.put(
                                key.clone(),
                                call(
                                    world,
                                    "builtins:str",
                                    Args::new([world
                                        .call(&entry, "get", Args::new([key.clone(), text("")]))
                                        .await?]),
                                )
                                .await?,
                            );
                        }
                        new_5.done()
                    }]),
                )
                .await?;
            world
                .call(&records, "append", Args::new([record.clone()]))
                .await?;
        }
        Ok(records.clone())
    })
}

/// `hermes_cli.update_receipt:_launcher_correlation_id`
fn launcher_correlation_id(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let first_1 = world
                .call(
                    &call(
                        world,
                        "os:environ.get",
                        Args::new([text("HERMES_UPDATE_CORRELATION_ID"), text("")]),
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::None
            }
        })
    })
}

/// `hermes_cli.update_receipt:UpdateReceipt.__init__`
fn update_receipt_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .set(&this, "data", {
                let new_1 = NewDict::default();
                new_1.put(text("schema"), Val::Int(1));
                new_1.put(text("kind"), text("update"));
                new_1.put(
                    text("started_at"),
                    call(
                        world,
                        "hermes_cli.update_receipt:_utc_now_iso",
                        Args::default(),
                    )
                    .await?,
                );
                new_1.put(text("finished_at"), Val::None);
                new_1.put(
                    text("argv"),
                    call(
                        world,
                        "builtins:list",
                        Args::new([world.look_up("sys:argv").await?]),
                    )
                    .await?,
                );
                new_1.put(
                    text("pid"),
                    call(world, "os:getpid", Args::default()).await?,
                );
                new_1.put(text("outcome"), text("running"));
                new_1.put(
                    text("pre_update"),
                    call(
                        world,
                        "hermes_cli.update_receipt:_code_identity",
                        Args::default(),
                    )
                    .await?,
                );
                new_1.put(text("post_update"), NewDict::default().done());
                new_1.put(text("steps"), list(vec![]));
                new_1.put(text("skips"), list(vec![]));
                new_1.put(text("gateway_restart"), NewDict::default().done());
                new_1.put(text("fleet"), list(vec![]));
                new_1.done()
            })
            .await?;
        world
            .set(
                &this,
                "correlation_id",
                world
                    .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
                    .await?,
            )
            .await?;
        let new_2 = world.get(&this, "correlation_id").await?;
        put_item(
            world,
            &world.get(&this, "data").await?,
            &text("update_id"),
            new_2,
        )
        .await?;
        let new_3 = call(
            world,
            "hermes_cli.update_receipt:_launcher_correlation_id",
            Args::default(),
        )
        .await?;
        put_item(
            world,
            &world.get(&this, "data").await?,
            &text("correlation_id"),
            new_3,
        )
        .await?;
        let new_5 = {
            let first_4 = world
                .call(
                    &call(
                        world,
                        "os:environ.get",
                        Args::new([text("HERMES_ACTION_ID"), text("")]),
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            if world.is_true(&first_4).await? {
                first_4
            } else {
                Val::None
            }
        };
        put_item(
            world,
            &world.get(&this, "data").await?,
            &text("action_id"),
            new_5,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.update_receipt:UpdateReceipt.step`
fn update_receipt_step(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let ok_ = locals.take("ok");
        let detail = locals.take("detail");
        world
            .call(
                &item(world, &world.get(&this, "data").await?, &text("steps")).await?,
                "append",
                Args::new([{
                    let new_1 = NewDict::default();
                    new_1.put(text("name"), name.clone());
                    new_1.put(
                        text("ok"),
                        call(world, "builtins:bool", Args::new([ok_.clone()])).await?,
                    );
                    new_1.put(text("detail"), detail.clone());
                    new_1.put(
                        text("at"),
                        call(
                            world,
                            "hermes_cli.update_receipt:_utc_now_iso",
                            Args::default(),
                        )
                        .await?,
                    );
                    new_1.done()
                }]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.update_receipt:UpdateReceipt.skip`
fn update_receipt_skip(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let reason = locals.take("reason");
        world
            .call(
                &item(world, &world.get(&this, "data").await?, &text("skips")).await?,
                "append",
                Args::new([{
                    let new_1 = NewDict::default();
                    new_1.put(text("name"), name.clone());
                    new_1.put(text("reason"), reason.clone());
                    new_1.put(
                        text("at"),
                        call(
                            world,
                            "hermes_cli.update_receipt:_utc_now_iso",
                            Args::default(),
                        )
                        .await?,
                    );
                    new_1.done()
                }]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.update_receipt:UpdateReceipt.stage`
fn update_receipt_stage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let outcome = locals.take("outcome");
        let facts = locals.take("facts");
        world
            .call(
                &world
                    .call(
                        &world.get(&this, "data").await?,
                        "setdefault",
                        Args::new([text("stages"), list(vec![])]),
                    )
                    .await?,
                "append",
                Args::new([{
                    let new_1 = NewDict::default();
                    new_1.put(text("name"), name.clone());
                    new_1.put(text("outcome"), outcome.clone());
                    new_1.put(
                        text("at"),
                        call(
                            world,
                            "hermes_cli.update_receipt:_utc_now_iso",
                            Args::default(),
                        )
                        .await?,
                    );
                    new_1.all(&facts, world).await?;
                    new_1.done()
                }]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.update_receipt:UpdateReceipt.fact`
fn update_receipt_fact(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let value = locals.take("value");
        let new_1 = value.clone();
        put_item(world, &world.get(&this, "data").await?, &key, new_1).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.update_receipt:UpdateReceipt.followup`
fn update_receipt_followup(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let step = locals.take("step");
        let reason = locals.take("reason");
        world
            .call(
                &world
                    .call(
                        &world.get(&this, "data").await?,
                        "setdefault",
                        Args::new([text("followups"), list(vec![])]),
                    )
                    .await?,
                "append",
                Args::new([{
                    let new_1 = NewDict::default();
                    new_1.put(text("step"), step.clone());
                    new_1.put(text("reason"), reason.clone());
                    new_1.put(
                        text("at"),
                        call(
                            world,
                            "hermes_cli.update_receipt:_utc_now_iso",
                            Args::default(),
                        )
                        .await?,
                    );
                    new_1.done()
                }]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.update_receipt:UpdateReceipt.gateway_restart_result`
fn update_receipt_gateway_restart_result(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let restarted_services = locals.take("restarted_services");
        let relaunched_profiles = locals.take("relaunched_profiles");
        let externally_supervised_profiles = locals.take("externally_supervised_profiles");
        let killed_pids = locals.take("killed_pids");
        let failed_units = locals.take("failed_units");
        let incomplete = locals.take("incomplete");
        let phase_error = locals.take("phase_error");
        let fresh_recovery = locals.take("fresh_recovery");
        let result = {
            let new_1 = NewDict::default();
            new_1.put(
                text("restarted_services"),
                call(
                    world,
                    "builtins:list",
                    Args::new([{
                        let first_2 = restarted_services.clone();
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            list(vec![])
                        }
                    }]),
                )
                .await?,
            );
            new_1.put(
                text("relaunched_profiles"),
                call(
                    world,
                    "builtins:list",
                    Args::new([{
                        let first_3 = relaunched_profiles.clone();
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            list(vec![])
                        }
                    }]),
                )
                .await?,
            );
            new_1.put(
                text("externally_supervised_profiles"),
                call(
                    world,
                    "builtins:list",
                    Args::new([{
                        let first_4 = externally_supervised_profiles.clone();
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            list(vec![])
                        }
                    }]),
                )
                .await?,
            );
            new_1.put(
                text("killed_pids"),
                list({
                    let mut all_5 = Vec::new();
                    let mut each_6 = Each::of(world, &{
                        let first_8 = killed_pids.clone();
                        if world.is_true(&first_8).await? {
                            first_8
                        } else {
                            list(vec![])
                        }
                    })
                    .await?;
                    while let Some(thing_7) = each_6.next(world).await? {
                        let p = thing_7;
                        all_5.push(call(world, "builtins:int", Args::new([p.clone()])).await?);
                    }
                    all_5
                }),
            );
            new_1.put(
                text("failed_units"),
                list({
                    let mut all_9 = Vec::new();
                    let mut each_10 = Each::of(world, &{
                        let first_12 = failed_units.clone();
                        if world.is_true(&first_12).await? {
                            first_12
                        } else {
                            list(vec![])
                        }
                    })
                    .await?;
                    while let Some(thing_11) = each_10.next(world).await? {
                        let u = thing_11;
                        all_9.push(call(world, "builtins:str", Args::new([u.clone()])).await?);
                    }
                    all_9
                }),
            );
            new_1.put(
                text("incomplete"),
                call(world, "builtins:bool", Args::new([incomplete.clone()])).await?,
            );
            new_1.put(text("phase_error"), phase_error.clone());
            new_1.done()
        };
        if !fresh_recovery.is_none() {
            let persisted = {
                let new_13 = NewDict::default();
                let mut each_14 = Each::of(
                    world,
                    &Val::tuple([
                        text("requested"),
                        text("verified"),
                        text("relaunch_attempted"),
                        text("failed"),
                    ]),
                )
                .await?;
                while let Some(thing_15) = each_14.next(world).await? {
                    let key = thing_15;
                    new_13.put(
                        key.clone(),
                        list({
                            let mut all_16 = Vec::new();
                            let mut each_17 = Each::of(
                                world,
                                &world
                                    .call(
                                        &fresh_recovery,
                                        "get",
                                        Args::new([key.clone(), list(vec![])]),
                                    )
                                    .await?,
                            )
                            .await?;
                            while let Some(thing_18) = each_17.next(world).await? {
                                let profile = thing_18;
                                all_16.push(
                                    call(world, "builtins:str", Args::new([profile.clone()]))
                                        .await?,
                                );
                            }
                            all_16
                        }),
                    );
                }
                new_13.done()
            };
            put_item(
                world,
                &persisted,
                &text("skipped"),
                call(
                    world,
                    "hermes_cli.update_receipt:_str_records",
                    Args::new([
                        world
                            .call(
                                &fresh_recovery,
                                "get",
                                Args::new([text("skipped"), list(vec![])]),
                            )
                            .await?,
                        Val::tuple([
                            text("profile"),
                            text("kind"),
                            text("supervisor"),
                            text("reason"),
                        ]),
                    ]),
                )
                .await?,
            )
            .await?;
            let serve_units = {
                let first_19 = world
                    .call(&fresh_recovery, "get", Args::new([text("serve_units")]))
                    .await?;
                if world.is_true(&first_19).await? {
                    first_19
                } else {
                    NewDict::default().done()
                }
            };
            put_item(world, &persisted, &text("serve_units"), {
                let new_20 = NewDict::default();
                let mut each_21 =
                    Each::of(world, &Val::tuple([text("verified"), text("failed")])).await?;
                while let Some(thing_22) = each_21.next(world).await? {
                    let key = thing_22;
                    new_20.put(
                        key.clone(),
                        list({
                            let mut all_23 = Vec::new();
                            let mut each_24 = Each::of(world, &{
                                let first_26 = world
                                    .call(&serve_units, "get", Args::new([key.clone()]))
                                    .await?;
                                if world.is_true(&first_26).await? {
                                    first_26
                                } else {
                                    list(vec![])
                                }
                            })
                            .await?;
                            while let Some(thing_25) = each_24.next(world).await? {
                                let unit = thing_25;
                                all_23.push(
                                    call(world, "builtins:str", Args::new([unit.clone()])).await?,
                                );
                            }
                            all_23
                        }),
                    );
                }
                new_20.done()
            })
            .await?;
            put_item(
                world,
                &persisted,
                &text("stale_runtimes"),
                call(
                    world,
                    "hermes_cli.update_receipt:_str_records",
                    Args::new([
                        world
                            .call(
                                &fresh_recovery,
                                "get",
                                Args::new([text("stale_runtimes"), list(vec![])]),
                            )
                            .await?,
                        Val::tuple([text("kind"), text("profile"), text("supervisor")]),
                    ])
                    .with("pid", Val::Bool(true)),
                )
                .await?,
            )
            .await?;
            put_item(world, &result, &text("fresh_recovery"), persisted.clone()).await?;
        }
        let new_27 = result.clone();
        put_item(
            world,
            &world.get(&this, "data").await?,
            &text("gateway_restart"),
            new_27,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.update_receipt:UpdateReceipt.finalize`
fn update_receipt_finalize(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut outcome = locals.take("outcome");
        if (equal(world, &outcome, &text("success")).await?)
            && world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "data").await?,
                            "get",
                            Args::new([text("user_action")]),
                        )
                        .await?,
                )
                .await?
        {
            outcome = text("partial");
        }
        let new_1 = outcome.clone();
        put_item(
            world,
            &world.get(&this, "data").await?,
            &text("outcome"),
            new_1,
        )
        .await?;
        let new_2 = call(
            world,
            "hermes_cli.update_receipt:_utc_now_iso",
            Args::default(),
        )
        .await?;
        put_item(
            world,
            &world.get(&this, "data").await?,
            &text("finished_at"),
            new_2,
        )
        .await?;
        let new_3 = call(
            world,
            "hermes_cli.update_receipt:_code_identity",
            Args::default().with("refresh", Val::Bool(true)),
        )
        .await?;
        put_item(
            world,
            &world.get(&this, "data").await?,
            &text("post_update"),
            new_3,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.update_receipt:_receipt_dir`
fn receipt_dir(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_default_hermes_root = world
            .look_up("hermes_constants:get_default_hermes_root")
            .await?;
        op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &world
                    .call(&get_default_hermes_root, "__call__", Args::default())
                    .await?,
                &text("logs"),
            )
            .await?,
            &text("update_receipts"),
        )
        .await
    })
}

/// `hermes_cli.update_receipt:_record`
fn record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let method = locals.take("method");
        let what = locals.take("what");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        let mut done_1 = block(async {
            let copy = world.look_up("copy").await?;
            let current = world
                .call(
                    &world.look_up("hermes_cli.update_receipt:_current").await?,
                    "get",
                    Args::default(),
                )
                .await?;
            if current.is_none() {
                return Ok(Flow::Return(Val::None));
            }
            let clone = world
                .call(&copy, "copy", Args::new([current.clone()]))
                .await?;
            world
                .set(
                    &clone,
                    "data",
                    world
                        .call(
                            &copy,
                            "deepcopy",
                            Args::new([world.get(&current, "data").await?]),
                        )
                        .await?,
                )
                .await?;
            world
                .call(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([clone.clone(), method.clone()]),
                    )
                    .await?,
                    "__call__",
                    Args::default()
                        .all(&args_, world)
                        .await?
                        .all_named(&kwargs, world)
                        .await?,
                )
                .await?;
            world
                .call(
                    &world.look_up("hermes_cli.update_receipt:_current").await?,
                    "set",
                    Args::new([clone.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.update_receipt:logger").await?,
                            "debug",
                            Args::new([text("Could not record %s: %s"), what.clone(), exc.clone()]),
                        )
                        .await?;
                    Ok(Flow::Next)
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

/// `hermes_cli.update_receipt:record_step`
fn record_step(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let ok_ = locals.take("ok");
        let detail = locals.take("detail");
        call(
            world,
            "hermes_cli.update_receipt:_record",
            Args::new([
                text("step"),
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("update step ");
                    shown_1 += &shown(world, &name, ' ', "").await?;
                    Val::from(shown_1)
                },
                name.clone(),
                ok_.clone(),
                detail.clone(),
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.update_receipt:_profile_homes`
fn profile_homes(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_default_hermes_home = world
            .look_up("hermes_cli.profiles:_get_default_hermes_home")
            .await?;
        let get_profiles_root = world
            .look_up("hermes_cli.profiles:_get_profiles_root")
            .await?;
        let profile_id_re = world.look_up("hermes_cli.profiles:_PROFILE_ID_RE").await?;
        let homes = list(vec![]);
        let default_home = world
            .call(&get_default_hermes_home, "__call__", Args::default())
            .await?;
        if world
            .is_true(&world.call(&default_home, "is_dir", Args::default()).await?)
            .await?
        {
            world
                .call(
                    &homes,
                    "append",
                    Args::new([Val::tuple([text("default"), default_home.clone()])]),
                )
                .await?;
        }
        let root = world
            .call(&get_profiles_root, "__call__", Args::default())
            .await?;
        if world
            .is_true(&world.call(&root, "is_dir", Args::default()).await?)
            .await?
        {
            world
                .call(
                    &homes,
                    "extend",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(
                            world,
                            &call(
                                world,
                                "builtins:sorted",
                                Args::new([world.call(&root, "iterdir", Args::default()).await?]),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let entry = thing_3;
                            if !(world
                                .is_true(&world.call(&entry, "is_dir", Args::default()).await?)
                                .await?
                                && (!equal(
                                    world,
                                    &world.get(&entry, "name").await?,
                                    &text("default"),
                                )
                                .await?)
                                && world
                                    .is_true(
                                        &world
                                            .call(
                                                &profile_id_re,
                                                "match",
                                                Args::new([world.get(&entry, "name").await?]),
                                            )
                                            .await?,
                                    )
                                    .await?)
                            {
                                continue;
                            }
                            all_1.push(Val::tuple([
                                world.get(&entry, "name").await?,
                                entry.clone(),
                            ]));
                        }
                        all_1
                    })]),
                )
                .await?;
        }
        Ok(homes.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.update_receipt:current_correlation_id",
        current_correlation_id
    ),
    code!("hermes_cli.update_receipt:_utc_now_iso", utc_now_iso),
    code!("hermes_cli.update_receipt:_code_identity", code_identity),
    code!("hermes_cli.update_receipt:_str_records", str_records),
    code!(
        "hermes_cli.update_receipt:_launcher_correlation_id",
        launcher_correlation_id
    ),
    code!(
        "hermes_cli.update_receipt:UpdateReceipt.__init__",
        update_receipt_init
    ),
    code!(
        "hermes_cli.update_receipt:UpdateReceipt.step",
        update_receipt_step
    ),
    code!(
        "hermes_cli.update_receipt:UpdateReceipt.skip",
        update_receipt_skip
    ),
    code!(
        "hermes_cli.update_receipt:UpdateReceipt.stage",
        update_receipt_stage
    ),
    code!(
        "hermes_cli.update_receipt:UpdateReceipt.fact",
        update_receipt_fact
    ),
    code!(
        "hermes_cli.update_receipt:UpdateReceipt.followup",
        update_receipt_followup
    ),
    code!(
        "hermes_cli.update_receipt:UpdateReceipt.gateway_restart_result",
        update_receipt_gateway_restart_result
    ),
    code!(
        "hermes_cli.update_receipt:UpdateReceipt.finalize",
        update_receipt_finalize
    ),
    code!("hermes_cli.update_receipt:_receipt_dir", receipt_dir),
    code!("hermes_cli.update_receipt:_record", record),
    code!("hermes_cli.update_receipt:record_step", record_step),
    code!("hermes_cli.update_receipt:_profile_homes", profile_homes),
];
