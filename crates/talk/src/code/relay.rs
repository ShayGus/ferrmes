//! `bots.relay` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `bots.relay:_mailbox_lock`
fn mailbox_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let lock = call(
            world,
            "bots.relay:_FileLock",
            Args::new([path.clone()]).with(
                "timeout",
                world.look_up("bots.relay:MAILBOX_LOCK_SECONDS").await?,
            ),
        )
        .await?;
        let mut done_1 = block(async {
            world.call(&lock, "__enter__", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:RuntimeError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    let cause = {
                        let first_3 = world.get(&exc, "__cause__").await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            exc.clone()
                        }
                    };
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "bots.relay:MailboxBusyError",
                            Args::new([{
                                let mut shown_4 = String::new();
                                shown_4 += &shown(
                                    world,
                                    &world
                                        .get(
                                            &call(
                                                world,
                                                "builtins:type",
                                                Args::new([cause.clone()]),
                                            )
                                            .await?,
                                            "__name__",
                                        )
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_4.push_str(" taking ");
                                shown_4 += &shown(world, &world.get(&path, "name").await?, ' ', "")
                                    .await?;
                                shown_4.push_str(": ");
                                shown_4 += &shown(world, &cause, ' ', "").await?;
                                Val::from(shown_4)
                            }]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let done_5 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_6 = block(async {
            world
                .call(
                    &lock,
                    "__exit__",
                    Args::new([Val::None, Val::None, Val::None]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_6 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `bots.relay:EnvelopeRefusedError.__init__`
fn envelope_refused_error_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let reason = locals.take("reason");
        let message = locals.take("message");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("bots.relay:EnvelopeRefusedError"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([message.clone()]),
            )
            .await?;
        world.set(&this, "reason", reason.clone()).await?;
        Ok(Val::None)
    })
}

/// `bots.relay:_atomic_write_json`
fn atomic_write_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let target = locals.take("target");
        let payload = locals.take("payload");
        let sort_keys = locals.take("sort_keys");
        call(
            world,
            "bots.relay:atomic_json_write",
            Args::new([target.clone(), payload.clone()])
                .with("indent", Val::None)
                .with("sort_keys", sort_keys.clone())
                .with("mode", Val::Int(384)),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `bots.relay:_normalize_roster_row`
fn normalize_roster_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let owner = locals.take("owner");
        if !(world
            .is_instance(&row, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let profile = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = world
                            .call(&row, "get", Args::new([text("profile")]))
                            .await?;
                        if world.is_true(&first_1).await? {
                            first_1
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
        let handle = {
            let first_2 = world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_3 = world
                                        .call(&row, "get", Args::new([text("handle")]))
                                        .await?;
                                    if world.is_true(&first_3).await? {
                                        first_3
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    "lstrip",
                    Args::new([text("@")]),
                )
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                if equal(world, &profile, &text("default")).await? {
                    text("hermes")
                } else {
                    profile.clone()
                }
            }
        };
        let connection_id = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_4 = world
                            .call(&row, "get", Args::new([text("connection_id")]))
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
        if !world.is_true(&profile).await?
            || !world.is_true(&connection_id).await?
            || !({
                let mut found_5 = true;
                let mut each_7 = Each::of(
                    world,
                    &Val::tuple([handle.clone(), profile.clone(), connection_id.clone()]),
                )
                .await?;
                'search_6: while let Some(thing_8) = each_7.next(world).await? {
                    let v = thing_8;
                    if !(world
                        .is_true(
                            &world
                                .call(
                                    &world.look_up("bots.relay:_HANDLE_RE").await?,
                                    "match",
                                    Args::new([v.clone()]),
                                )
                                .await?,
                        )
                        .await?)
                    {
                        found_5 = false;
                        break 'search_6;
                    }
                }
                found_5
            })
        {
            return Ok(Val::None);
        }
        let out = {
            let new_9 = NewDict::default();
            new_9.put(text("profile"), profile.clone());
            new_9.put(text("handle"), handle.clone());
            new_9.put(text("connection_id"), connection_id.clone());
            new_9.put(
                text("desktop"),
                call(
                    world,
                    "bots.relay:relay_owner",
                    Args::new([if !owner.is_none() {
                        owner.clone()
                    } else {
                        world
                            .call(&row, "get", Args::new([text("desktop")]))
                            .await?
                    }]),
                )
                .await?,
            );
            new_9.put(
                text("connection_label"),
                item(
                    world,
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_10 = world
                                        .call(&row, "get", Args::new([text("connection_label")]))
                                        .await?;
                                    if world.is_true(&first_10).await? {
                                        first_10
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    &slice(world, Val::None, Val::Int(80), Val::None).await?,
                )
                .await?,
            );
            new_9.put(
                text("title"),
                item(
                    world,
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_11 =
                                        world.call(&row, "get", Args::new([text("title")])).await?;
                                    if world.is_true(&first_11).await? {
                                        first_11
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    &slice(world, Val::None, Val::Int(120), Val::None).await?,
                )
                .await?,
            );
            new_9.put(
                text("description"),
                item(
                    world,
                    &world
                        .call(
                            &text(" "),
                            "join",
                            Args::new([world
                                .call(
                                    &call(
                                        world,
                                        "builtins:str",
                                        Args::new([{
                                            let first_12 = world
                                                .call(&row, "get", Args::new([text("description")]))
                                                .await?;
                                            if world.is_true(&first_12).await? {
                                                first_12
                                            } else {
                                                text("")
                                            }
                                        }]),
                                    )
                                    .await?,
                                    "split",
                                    Args::default(),
                                )
                                .await?]),
                        )
                        .await?,
                    &slice(world, Val::None, Val::Int(160), Val::None).await?,
                )
                .await?,
            );
            new_9.done()
        };
        if world
            .is_instance(
                &world.call(&row, "get", Args::new([text("online")])).await?,
                &world.name("builtins:bool")?,
            )
            .await?
        {
            put_item(
                world,
                &out,
                &text("online"),
                item(world, &row, &text("online")).await?,
            )
            .await?;
        }
        let mut install = Val::None;
        if world
            .is_true(&{
                install = call(
                    world,
                    "bots.relay:relay_owner",
                    Args::new([world
                        .call(&row, "get", Args::new([text("install")]))
                        .await?]),
                )
                .await?;
                install.clone()
            })
            .await?
        {
            put_item(world, &out, &text("install"), install.clone()).await?;
        }
        Ok(out.clone())
    })
}

/// `bots.relay:_stored_roster`
fn stored_roster(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let mut done_1 = block(async {
            let data = call(
                world,
                "json:loads",
                Args::new([world
                    .call(
                        &op(
                            world,
                            Op::Div,
                            &call(world, "bots.relay:relay_root", Args::new([root.clone()]))
                                .await?,
                            &world.look_up("bots.relay:ROSTER_FILE").await?,
                        )
                        .await?,
                        "read_text",
                        Args::default().with("encoding", text("utf-8-sig")),
                    )
                    .await?]),
            )
            .await?;
            let agents = if world
                .is_instance(&data, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(&data, "get", Args::new([text("agents")]))
                    .await?
            } else {
                Val::None
            };
            if !(world
                .is_instance(&agents, &world.name("builtins:list")?)
                .await?)
            {
                return Ok(Flow::Return(Val::tuple([
                    list(vec![]),
                    NewDict::default().done(),
                ])));
            }
            let rows = list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:map",
                        Args::new([
                            world.look_up("bots.relay:_normalize_roster_row").await?,
                            agents.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let r = thing_4;
                    if !world.is_true(&r).await? {
                        continue;
                    }
                    all_2.push(r.clone());
                }
                all_2
            });
            let synced = Shared::of(
                if world
                    .is_instance(
                        &world
                            .call(&data, "get", Args::new([text("synced")]))
                            .await?,
                        &world.name("builtins:dict")?,
                    )
                    .await?
                {
                    world
                        .call(&data, "get", Args::new([text("synced")]))
                        .await?
                } else {
                    NewDict::default().done()
                },
            );
            let written = Shared::of(
                world
                    .call(&data, "get", Args::new([text("updated_at")]))
                    .await?,
            );
            let last_sync = world.closure(
                "bots.relay:_stored_roster.<locals>.last_sync",
                &[],
                stored_roster_last_sync,
                vec![Param {
                    name: "owner",
                    kind: "",
                    default: None,
                }],
                &[("synced", &synced), ("written", &written)],
            );
            return Ok(Flow::Return(Val::tuple([rows.clone(), {
                let new_5 = NewDict::default();
                let mut each_6 = Each::of(world, &rows).await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let r = thing_7;
                    new_5.put(
                        item(world, &r, &text("desktop")).await?,
                        world
                            .call(
                                &last_sync,
                                "__call__",
                                Args::new([item(world, &r, &text("desktop")).await?]),
                            )
                            .await?,
                    );
                }
                new_5.done()
            }])));
        })
        .await;
        if let Err(error_8) = &done_1 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:FileNotFoundError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::tuple([
                        list(vec![]),
                        NewDict::default().done(),
                    ])));
                })
                .await;
            } else if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("bots.relay:logger").await?,
                            "debug",
                            Args::new([text("bot_relay roster read failed")])
                                .with("exc_info", error_8.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::tuple([
                        list(vec![]),
                        NewDict::default().done(),
                    ])));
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

/// `bots.relay:_stored_roster.<locals>.last_sync`
fn stored_roster_last_sync(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let owner = locals.take("owner");
        let synced = locals.shared("synced");
        let written = locals.shared("written");
        let at = world
            .call(
                &synced.get(),
                "get",
                Args::new([owner.clone(), written.get()]),
            )
            .await?;
        Ok(
            if world
                .is_instance(
                    &at,
                    &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
                )
                .await?
            {
                call(world, "builtins:float", Args::new([at.clone()])).await?
            } else {
                Val::Float(0.0)
            },
        )
    })
}

/// `bots.relay:read_remote_roster`
fn read_remote_roster(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let groups = NewDict::default().done();
        let mut row = Val::None;
        let mut each_1 = Each::of(
            world,
            &item(
                world,
                &call(
                    world,
                    "bots.relay:_stored_roster",
                    Args::new([root.clone()]),
                )
                .await?,
                &Val::Int(0),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            row = thing_2;
            world
                .call(
                    &world
                        .call(
                            &groups,
                            "setdefault",
                            Args::new([
                                Val::tuple([
                                    item(world, &row, &text("connection_id")).await?,
                                    item(world, &row, &text("profile")).await?,
                                ]),
                                list(vec![]),
                            ]),
                        )
                        .await?,
                    "append",
                    Args::new([row.clone()]),
                )
                .await?;
        }
        let out = list(vec![]);
        let mut each_3 = Each::of(
            world,
            &world.call(&groups, "values", Args::default()).await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let group = thing_4;
            let machines = NewDict::default().done();
            let mut each_5 = Each::of(world, &{
                let first_7 = list({
                    let mut all_8 = Vec::new();
                    let mut each_9 = Each::of(world, &group).await?;
                    while let Some(thing_10) = each_9.next(world).await? {
                        let row_2 = thing_10;
                        if !(world
                            .is_true(&item(world, &row_2, &text("desktop")).await?)
                            .await?)
                        {
                            continue;
                        }
                        all_8.push(row_2.clone());
                    }
                    all_8
                });
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    group.clone()
                }
            })
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                row = thing_6;
                world
                    .call(
                        &world
                            .call(
                                &machines,
                                "setdefault",
                                Args::new([
                                    {
                                        let first_12 = world
                                            .call(&row, "get", Args::new([text("install")]))
                                            .await?;
                                        if world.is_true(&first_12).await? {
                                            first_12
                                        } else {
                                            {
                                                let mut shown_11 = String::new();
                                                shown_11.push_str("desktop:");
                                                shown_11 += &shown(
                                                    world,
                                                    &item(world, &row, &text("desktop")).await?,
                                                    ' ',
                                                    "",
                                                )
                                                .await?;
                                                Val::from(shown_11)
                                            }
                                        }
                                    },
                                    list(vec![]),
                                ]),
                            )
                            .await?,
                        "append",
                        Args::new([row.clone()]),
                    )
                    .await?;
            }
            world
                .call(
                    &out,
                    "extend",
                    Args::new([list({
                        let mut all_13 = Vec::new();
                        let mut each_14 = Each::of(
                            world,
                            &world.call(&machines, "values", Args::default()).await?,
                        )
                        .await?;
                        while let Some(thing_15) = each_14.next(world).await? {
                            let rows = thing_15;
                            all_13.push(
                                if equal(
                                    world,
                                    &call(world, "builtins:len", Args::new([rows.clone()])).await?,
                                    &Val::Int(1),
                                )
                                .await?
                                {
                                    item(world, &rows, &Val::Int(0)).await?
                                } else {
                                    {
                                        let new_16 = NewDict::default();
                                        new_16
                                            .all(&item(world, &rows, &Val::Int(0)).await?, world)
                                            .await?;
                                        new_16.put(
                                            text("desktops"),
                                            list({
                                                let mut all_17 = Vec::new();
                                                let mut each_18 = Each::of(world, &rows).await?;
                                                while let Some(thing_19) =
                                                    each_18.next(world).await?
                                                {
                                                    let row_2 = thing_19;
                                                    all_17.push(
                                                        item(world, &row_2, &text("desktop"))
                                                            .await?,
                                                    );
                                                }
                                                all_17
                                            }),
                                        );
                                        new_16.done()
                                    }
                                },
                            );
                        }
                        all_13
                    })]),
                )
                .await?;
        }
        Ok(out.clone())
    })
}

/// `bots.relay:_target_ids`
fn target_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        set(
            world,
            vec![
                world
                    .call(
                        &item(world, &row, &text("handle")).await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                world
                    .call(
                        &item(world, &row, &text("profile")).await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
            ],
        )
        .await
    })
}

/// `bots.relay:_target_aliases`
fn target_aliases(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        op(
            world,
            Op::Or,
            &call(world, "bots.relay:_target_ids", Args::new([row.clone()])).await?,
            &call(
                world,
                "bots.relay:alias_forms",
                Args::new([{
                    let first_1 = world.call(&row, "get", Args::new([text("title")])).await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                }]),
            )
            .await?,
        )
        .await
    })
}

/// `bots.relay:remote_target_matches`
fn remote_target_matches(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw_target = locals.take("raw_target");
        let roster = locals.take("roster");
        let [part_5, part_6, part_7] = unpack(
            world,
            &world
                .iterator(&list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &world
                            .call(
                                &world
                                    .call(
                                        &world
                                            .call(
                                                &call(
                                                    world,
                                                    "builtins:str",
                                                    Args::new([{
                                                        let first_4 = raw_target.clone();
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
                                            .await?,
                                        "lstrip",
                                        Args::new([text("@")]),
                                    )
                                    .await?,
                                "partition",
                                Args::new([text("@")]),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let p = thing_3;
                        all_1.push(world.call(&p, "strip", Args::default()).await?);
                    }
                    all_1
                }))
                .await?,
        )
        .await?;
        let mut want = part_5;
        let at = part_6;
        let conn = part_7;
        if !world.is_true(&want).await?
            || (world.is_true(&at).await? && !world.is_true(&conn).await?)
        {
            return Ok(list(vec![]));
        }
        want = world.call(&want, "lower", Args::default()).await?;
        let rows = list({
            let mut all_8 = Vec::new();
            let mut each_9 = Each::of(world, &roster).await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let row = thing_10;
                if !(!world.is_true(&conn).await?
                    || (equal(
                        world,
                        &world
                            .call(
                                &item(world, &row, &text("connection_id")).await?,
                                "lower",
                                Args::default(),
                            )
                            .await?,
                        &world.call(&conn, "lower", Args::default()).await?,
                    )
                    .await?))
                {
                    continue;
                }
                all_8.push(row.clone());
            }
            all_8
        });
        Ok({
            let first_14 = list({
                let mut all_15 = Vec::new();
                let mut each_16 = Each::of(world, &rows).await?;
                while let Some(thing_17) = each_16.next(world).await? {
                    let row = thing_17;
                    if !(contains(
                        world,
                        &call(world, "bots.relay:_target_ids", Args::new([row.clone()])).await?,
                        &want,
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_15.push(row.clone());
                }
                all_15
            });
            if world.is_true(&first_14).await? {
                first_14
            } else {
                list({
                    let mut all_11 = Vec::new();
                    let mut each_12 = Each::of(world, &rows).await?;
                    while let Some(thing_13) = each_12.next(world).await? {
                        let row = thing_13;
                        if !(contains(
                            world,
                            &call(
                                world,
                                "bots.relay:_target_aliases",
                                Args::new([row.clone()]),
                            )
                            .await?,
                            &want,
                        )
                        .await?)
                        {
                            continue;
                        }
                        all_11.push(row.clone());
                    }
                    all_11
                })
            }
        })
    })
}

/// `bots.relay:resolve_remote_target`
fn resolve_remote_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw_target = locals.take("raw_target");
        let roster = locals.take("roster");
        let matches = call(
            world,
            "bots.relay:remote_target_matches",
            Args::new([raw_target.clone(), roster.clone()]),
        )
        .await?;
        if !world.is_true(&matches).await? {
            return Ok(Val::None);
        }
        Ok(
            if equal(
                world,
                &call(world, "builtins:len", Args::new([matches.clone()])).await?,
                &Val::Int(1),
            )
            .await?
            {
                item(world, &matches, &Val::Int(0)).await?
            } else {
                text("ambiguous")
            },
        )
    })
}

/// `bots.relay:_title_slug`
fn title_slug(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let title = call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = world.call(&row, "get", Args::new([text("title")])).await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        let slug = world
            .call(
                &call(
                    world,
                    "re:sub",
                    Args::new([
                        text("[^a-z0-9_-]+"),
                        text("-"),
                        world
                            .call(
                                &world.call(&title, "strip", Args::default()).await?,
                                "lower",
                                Args::default(),
                            )
                            .await?,
                    ]),
                )
                .await?,
                "strip",
                Args::new([text("-")]),
            )
            .await?;
        Ok(
            if contains(
                world,
                &call(world, "bots.relay:alias_forms", Args::new([title.clone()])).await?,
                &slug,
            )
            .await?
            {
                slug.clone()
            } else {
                text("")
            },
        )
    })
}

/// `bots.relay:remote_target_forms`
fn remote_target_forms(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let roster = locals.take("roster");
        let local_taken = locals.take("local_taken");
        let taken = Shared::of(
            set(world, {
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &local_taken).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let form_3 = thing_3;
                    all_1.push(world.call(&form_3, "lower", Args::default()).await?);
                }
                all_1
            })
            .await?,
        );
        let id_claims = Shared::of(NewDict::default().done());
        let alias_claims = Shared::of(NewDict::default().done());
        let mut form = Val::None;
        let mut each_4 = Each::of(world, &roster).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let row = thing_5;
            let mut each_6 = Each::of(
                world,
                &call(world, "bots.relay:_target_ids", Args::new([row.clone()])).await?,
            )
            .await?;
            while let Some(thing_7) = each_6.next(world).await? {
                form = thing_7;
                let new_8 = op(
                    world,
                    Op::Add,
                    &world
                        .call(
                            &id_claims.get(),
                            "get",
                            Args::new([form.clone(), Val::Int(0)]),
                        )
                        .await?,
                    &Val::Int(1),
                )
                .await?;
                put_item(world, &id_claims.get(), &form, new_8).await?;
            }
            let mut each_9 = Each::of(
                world,
                &call(
                    world,
                    "bots.relay:_target_aliases",
                    Args::new([row.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_10) = each_9.next(world).await? {
                form = thing_10;
                let new_11 = op(
                    world,
                    Op::Add,
                    &world
                        .call(
                            &alias_claims.get(),
                            "get",
                            Args::new([form.clone(), Val::Int(0)]),
                        )
                        .await?,
                    &Val::Int(1),
                )
                .await?;
                put_item(world, &alias_claims.get(), &form, new_11).await?;
            }
        }
        let form_2 = world.closure(
            "bots.relay:remote_target_forms.<locals>._form",
            &[],
            remote_target_forms_form,
            vec![Param {
                name: "row",
                kind: "",
                default: None,
            }],
            &[
                ("alias_claims", &alias_claims),
                ("id_claims", &id_claims),
                ("taken", &taken),
            ],
        );
        Ok(list({
            let mut all_12 = Vec::new();
            let mut each_13 = Each::of(world, &roster).await?;
            while let Some(thing_14) = each_13.next(world).await? {
                let row_2 = thing_14;
                all_12.push(
                    world
                        .call(&form_2, "__call__", Args::new([row_2.clone()]))
                        .await?,
                );
            }
            all_12
        }))
    })
}

/// `bots.relay:remote_target_forms.<locals>._form`
fn remote_target_forms_form(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let alias_claims = locals.shared("alias_claims");
        let id_claims = locals.shared("id_claims");
        let taken = locals.shared("taken");
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([item(world, &row, &text("handle")).await?, id_claims.get()]),
                Val::tuple([
                    call(world, "bots.relay:_title_slug", Args::new([row.clone()])).await?,
                    alias_claims.get(),
                ]),
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let candidate = part_3;
            let claims = part_4;
            if world.is_true(&candidate).await?
                && (!contains(
                    world,
                    &taken.get(),
                    &world.call(&candidate, "lower", Args::default()).await?,
                )
                .await?)
                && (equal(
                    world,
                    &world
                        .call(
                            &claims,
                            "get",
                            Args::new([
                                world.call(&candidate, "lower", Args::default()).await?,
                                Val::Int(0),
                            ]),
                        )
                        .await?,
                    &Val::Int(1),
                )
                .await?)
            {
                return Ok(candidate.clone());
            }
        }
        Ok({
            let mut shown_5 = String::new();
            shown_5 += &shown(world, &item(world, &row, &text("handle")).await?, ' ', "").await?;
            shown_5.push_str("@");
            shown_5 += &shown(
                world,
                &item(world, &row, &text("connection_id")).await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_5)
        })
    })
}

/// `bots.relay:qualify_sender_stamp`
fn qualify_sender_stamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let from_handle = locals.take("from_handle");
        let from_connection = locals.take("from_connection");
        let roster = locals.take("roster");
        let local_taken = locals.take("local_taken");
        let [part_3, part_4] = unpack(
            world,
            &Val::tuple([
                world
                    .call(
                        &world
                            .call(
                                &call(
                                    world,
                                    "builtins:str",
                                    Args::new([{
                                        let first_1 = from_handle.clone();
                                        if world.is_true(&first_1).await? {
                                            first_1
                                        } else {
                                            text("")
                                        }
                                    }]),
                                )
                                .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                        "lstrip",
                        Args::new([text("@")]),
                    )
                    .await?,
                world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_2 = from_connection.clone();
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
            ]),
        )
        .await?;
        let handle = part_3;
        let conn = part_4;
        let match_ = world
            .call(
                &world.look_up("bots.relay:_SENDER_STAMP_RE").await?,
                "match",
                Args::new([call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_5 = message.clone();
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?]),
            )
            .await?;
        if !world.is_true(&match_).await?
            || !world.is_true(&conn).await?
            || !(world
                .is_true(
                    &world
                        .call(
                            &world.look_up("bots.relay:_HANDLE_RE").await?,
                            "match",
                            Args::new([handle.clone()]),
                        )
                        .await?,
                )
                .await?)
            || !(world
                .is_true(
                    &world
                        .call(
                            &world.look_up("bots.relay:_HANDLE_RE").await?,
                            "match",
                            Args::new([conn.clone()]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(message.clone());
        }
        let forms = list({
            let mut all_6 = Vec::new();
            let mut each_7 = Each::of(
                world,
                &call(
                    world,
                    "builtins:zip",
                    Args::new([
                        roster.clone(),
                        call(
                            world,
                            "bots.relay:remote_target_forms",
                            Args::new([roster.clone(), local_taken.clone()]),
                        )
                        .await?,
                    ]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let [part_9, part_10] = unpack(world, &thing_8).await?;
                let row = part_9;
                let form_2 = part_10;
                if !(equal(
                    world,
                    &Val::tuple([
                        world
                            .call(
                                &item(world, &row, &text("connection_id")).await?,
                                "lower",
                                Args::default(),
                            )
                            .await?,
                        world
                            .call(
                                &item(world, &row, &text("handle")).await?,
                                "lower",
                                Args::default(),
                            )
                            .await?,
                    ]),
                    &Val::tuple([
                        world.call(&conn, "lower", Args::default()).await?,
                        world.call(&handle, "lower", Args::default()).await?,
                    ]),
                )
                .await?)
                {
                    continue;
                }
                all_6.push(form_2.clone());
            }
            all_6
        });
        let form = if equal(
            world,
            &call(world, "builtins:len", Args::new([forms.clone()])).await?,
            &Val::Int(1),
        )
        .await?
        {
            item(world, &forms, &Val::Int(0)).await?
        } else {
            {
                let mut shown_11 = String::new();
                shown_11 += &shown(world, &handle, ' ', "").await?;
                shown_11.push_str("@");
                shown_11 += &shown(world, &conn, ' ', "").await?;
                Val::from(shown_11)
            }
        };
        Ok({
            let mut shown_12 = String::new();
            shown_12 += &shown(
                world,
                &world
                    .call(&match_, "group", Args::new([Val::Int(1)]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_12 += &shown(world, &form, ' ', "").await?;
            shown_12 += &shown(
                world,
                &world
                    .call(&match_, "group", Args::new([Val::Int(3)]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_12 += &shown(
                world,
                &item(
                    world,
                    &message,
                    &slice(
                        world,
                        world.call(&match_, "end", Args::default()).await?,
                        Val::None,
                        Val::None,
                    )
                    .await?,
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_12)
        })
    })
}

/// `bots.relay:_target_liveness`
fn target_liveness(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let target = locals.take("target");
        let mut done_1 = block(async {
            let mut age = Val::None;
            let mut done_2 = block(async {
                age = op(
                    world,
                    Op::Sub,
                    &call(world, "time:time", Args::default()).await?,
                    &world
                        .get(
                            &world
                                .call(
                                    &op(
                                        world,
                                        Op::Div,
                                        &call(
                                            world,
                                            "bots.relay:relay_root",
                                            Args::new([root.clone()]),
                                        )
                                        .await?,
                                        &world.look_up("bots.relay:ROSTER_FILE").await?,
                                    )
                                    .await?,
                                    "stat",
                                    Args::default(),
                                )
                                .await?,
                            "st_mtime",
                        )
                        .await?,
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_3) = &done_2 {
                let error_3 = error_3.clone();
                if takes(world, &error_3, &world.name("builtins:OSError")?).await? {
                    done_2 = block(async {
                        return Ok(Flow::Return(Val::None));
                    })
                    .await;
                }
            }
            match done_2? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            if ordered(
                world,
                &age,
                &world.look_up("bots.relay:ROSTER_FRESH_SECONDS").await?,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            let roster = call(
                world,
                "bots.relay:read_remote_roster",
                Args::new([root.clone()]),
            )
            .await?;
            if !world.is_true(&roster).await? {
                return Ok(Flow::Return(Val::None));
            }
            let key = Val::tuple([
                call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_4 = world
                            .call(&target, "get", Args::new([text("desktop")]))
                            .await?;
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
                call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_5 = world
                            .call(&target, "get", Args::new([text("connection_id")]))
                            .await?;
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
                call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_6 = world
                            .call(&target, "get", Args::new([text("profile")]))
                            .await?;
                        if world.is_true(&first_6).await? {
                            first_6
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
            ]);
            let row = {
                let mut found_7 = None;
                let mut each_9 = Each::of(world, &roster).await?;
                'search_8: while let Some(thing_10) = each_9.next(world).await? {
                    let r = thing_10;
                    if !(equal(
                        world,
                        &Val::tuple([
                            item(world, &r, &text("desktop")).await?,
                            item(world, &r, &text("connection_id")).await?,
                            item(world, &r, &text("profile")).await?,
                        ]),
                        &key,
                    )
                    .await?)
                    {
                        continue;
                    }
                    found_7 = Some(r.clone());
                    break 'search_8;
                }
                match found_7 {
                    Some(found_7) => found_7,
                    None => Val::None,
                }
            };
            if row.is_none() {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            return Ok(Flow::Return(
                if world
                    .is_instance(
                        &world.call(&row, "get", Args::new([text("online")])).await?,
                        &world.name("builtins:bool")?,
                    )
                    .await?
                {
                    item(world, &row, &text("online")).await?
                } else {
                    Val::None
                },
            ));
        })
        .await;
        if let Err(error_11) = &done_1 {
            let error_11 = error_11.clone();
            if takes(world, &error_11, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("bots.relay:logger").await?,
                            "debug",
                            Args::new([text("bot_relay liveness check failed")])
                                .with("exc_info", error_11.clone()),
                        )
                        .await?;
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

/// `bots.relay:enqueue_envelope`
fn enqueue_envelope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let target = locals.take("target");
        let message = locals.take("message");
        let sender_profile = locals.take("sender_profile");
        let sender_handle = locals.take("sender_handle");
        if matches!(
            call(
                world,
                "bots.relay:_target_liveness",
                Args::new([root.clone(), target.clone()])
            )
            .await?,
            Val::Bool(false)
        ) {
            let label = {
                let mut shown_1 = String::new();
                shown_1.push_str("@");
                shown_1 += &shown(
                    world,
                    &{
                        let first_3 = world
                            .call(&target, "get", Args::new([text("handle")]))
                            .await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            {
                                let first_2 = world
                                    .call(&target, "get", Args::new([text("profile")]))
                                    .await?;
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    text("?")
                                }
                            }
                        }
                    },
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(" on ");
                shown_1 += &shown(
                    world,
                    &{
                        let first_5 = world
                            .call(&target, "get", Args::new([text("connection_label")]))
                            .await?;
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            {
                                let first_4 = world
                                    .call(&target, "get", Args::new([text("connection_id")]))
                                    .await?;
                                if world.is_true(&first_4).await? {
                                    first_4
                                } else {
                                    text("?")
                                }
                            }
                        }
                    },
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            };
            return Err(raised(world, &call(world, "bots.relay:EnvelopeRefusedError", Args::new([text("runtime_offline"), { let mut shown_6 = String::new();
shown_6 += &shown(world, &label, ' ', "").await?;
shown_6.push_str(" can't be reached right now: that machine is offline, or this profile's relay roster hasn't refreshed in the last ");
shown_6 += &shown(world, &op(world, Op::Floor, &world.look_up("bots.relay:ROSTER_FRESH_SECONDS").await?, &Val::Int(60)).await?, ' ', "").await?;
shown_6.push_str(" minutes. The message was NOT queued. Check that Bot Mode is on, Desktop is connected, and the roster is syncing, then try again.");
Val::from(shown_6) }])).await?).await);
        }
        let base = call(world, "bots.relay:_ensure_dirs", Args::new([root.clone()])).await?;
        let envelope = {
            let new_7 = NewDict::default();
            new_7.put(
                text("id"),
                world
                    .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
                    .await?,
            );
            new_7.put(
                text("created_at"),
                call(
                    world,
                    "builtins:int",
                    Args::new([call(world, "time:time", Args::default()).await?]),
                )
                .await?,
            );
            new_7.put(text("canonical_delivery_v1"), Val::Bool(true));
            new_7.put(text("from_profile"), sender_profile.clone());
            new_7.put(text("from_handle"), sender_handle.clone());
            new_7.put(
                text("target_connection"),
                item(world, &target, &text("connection_id")).await?,
            );
            new_7.put(
                text("target_profile"),
                item(world, &target, &text("profile")).await?,
            );
            new_7.put(
                text("target_handle"),
                item(world, &target, &text("handle")).await?,
            );
            new_7.put(text("message"), message.clone());
            new_7.done()
        };
        let mut owners = Val::None;
        if world
            .is_true(&{
                owners = list({
                    let mut all_8 = Vec::new();
                    let mut each_9 = Each::of(
                        world,
                        &call(
                            world,
                            "builtins:map",
                            Args::new([world.look_up("bots.relay:relay_owner").await?, {
                                let first_11 = world
                                    .call(&target, "get", Args::new([text("desktops")]))
                                    .await?;
                                if world.is_true(&first_11).await? {
                                    first_11
                                } else {
                                    list(vec![
                                        world
                                            .call(&target, "get", Args::new([text("desktop")]))
                                            .await?,
                                    ])
                                }
                            }]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_10) = each_9.next(world).await? {
                        let o = thing_10;
                        if !world.is_true(&o).await? {
                            continue;
                        }
                        all_8.push(o.clone());
                    }
                    all_8
                });
                owners.clone()
            })
            .await?
        {
            put_item(world, &envelope, &text("target_desktops"), owners.clone()).await?;
        }
        call(
            world,
            "bots.relay:_atomic_write_json",
            Args::new([
                op(
                    world,
                    Op::Div,
                    &op(
                        world,
                        Op::Div,
                        &base,
                        &world.look_up("bots.relay:OUTBOX_DIR").await?,
                    )
                    .await?,
                    &{
                        let mut shown_12 = String::new();
                        shown_12 +=
                            &shown(world, &item(world, &envelope, &text("id")).await?, ' ', "")
                                .await?;
                        shown_12.push_str(".json");
                        Val::from(shown_12)
                    },
                )
                .await?,
                envelope.clone(),
            ]),
        )
        .await?;
        Ok(envelope.clone())
    })
}

/// `bots.relay:_expire_if_stale`
fn expire_if_stale(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let path = locals.take("path");
        let ttl = locals.take("ttl");
        let now = locals.take("now");
        let mut env = Val::None;
        let mut created = Val::None;
        let mut done_1 = block(async {
            env = call(
                world,
                "json:loads",
                Args::new([world
                    .call(
                        &path,
                        "read_text",
                        Args::default().with("encoding", text("utf-8-sig")),
                    )
                    .await?]),
            )
            .await?;
            if !(world
                .is_instance(&env, &world.name("builtins:dict")?)
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([{
                            let mut shown_2 = String::new();
                            shown_2.push_str("expected a JSON object, got ");
                            shown_2 += &shown(
                                world,
                                &world
                                    .get(
                                        &call(world, "builtins:type", Args::new([env.clone()]))
                                            .await?,
                                        "__name__",
                                    )
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_2)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            created = call(
                world,
                "builtins:float",
                Args::new([{
                    let first_3 = world
                        .call(&env, "get", Args::new([text("created_at")]))
                        .await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        world
                            .get(
                                &world.call(&path, "stat", Args::default()).await?,
                                "st_mtime",
                            )
                            .await?
                    }
                }]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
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
        if ordered(
            world,
            &op(world, Op::Sub, &now, &created).await?,
            &ttl,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let scope_5 = call(
            world,
            "contextlib:suppress",
            Args::new([
                world.name("builtins:OSError")?,
                world.name("builtins:ValueError")?,
            ]),
        )
        .await?;
        enter(world, &scope_5).await?;
        let done_6 = block(async {
call(world, "bots.relay:write_reply", Args::new([root.clone(), call(world, "builtins:str", Args::new([{ let first_7 = world.call(&env, "get", Args::new([text("id")])).await?;
if world.is_true(&first_7).await? { first_7 } else { text("") } }])).await?]).with("reason", text("queued_expired")).with("error", { let mut shown_8 = String::new();
shown_8.push_str("queued message to @");
shown_8 += &shown(world, &{ let first_9 = world.call(&env, "get", Args::new([text("target_handle")])).await?;
if world.is_true(&first_9).await? { first_9 } else { text("?") } }, ' ', "").await?;
shown_8.push_str(" on ");
shown_8 += &shown(world, &{ let first_10 = world.call(&env, "get", Args::new([text("target_connection")])).await?;
if world.is_true(&first_10).await? { first_10 } else { text("?") } }, ' ', "").await?;
shown_8.push_str(" expired after ");
shown_8 += &shown(world, &ttl, ' ', "").await?;
shown_8.push_str("s waiting for the Desktop to drain it — it was NOT delivered. Resend once the Desktop reconnects.");
Val::from(shown_8) })).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

/// `bots.relay:_may_carry`
fn may_carry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let envelope = locals.take("envelope");
        let mine = locals.take("mine");
        let owners = if world
            .is_instance(&envelope, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&envelope, "get", Args::new([text("target_desktops")]))
                .await?
        } else {
            Val::None
        };
        Ok(Val::Bool(
            !(world
                .is_instance(&owners, &world.name("builtins:list")?)
                .await?
                && world.is_true(&owners).await?)
                || (contains(world, &owners, &mine).await?),
        ))
    })
}

/// `bots.relay:_sole_courier`
fn sole_courier(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let claimed = locals.take("claimed");
        let mut envelope = locals.take("envelope");
        let mine = locals.take("mine");
        let owners = world
            .call(&envelope, "get", Args::new([text("target_desktops")]))
            .await?;
        if !(world
            .is_instance(&owners, &world.name("builtins:list")?)
            .await?)
            || (ordered(
                world,
                &call(world, "builtins:len", Args::new([owners.clone()])).await?,
                &Val::Int(2),
                std::cmp::Ordering::is_lt,
            )
            .await?)
        {
            return Ok(envelope.clone());
        }
        let queued_at = world.call(&claimed, "stat", Args::default()).await?;
        envelope = {
            let new_1 = NewDict::default();
            new_1.all(&envelope, world).await?;
            new_1.put(text("target_desktops"), list(vec![mine.clone()]));
            new_1.done()
        };
        call(
            world,
            "bots.relay:_atomic_write_json",
            Args::new([claimed.clone(), envelope.clone()]),
        )
        .await?;
        call(
            world,
            "os:utime",
            Args::new([claimed.clone()]).with(
                "ns",
                Val::tuple([
                    world.get(&queued_at, "st_atime_ns").await?,
                    world.get(&queued_at, "st_mtime_ns").await?,
                ]),
            ),
        )
        .await?;
        Ok(envelope.clone())
    })
}

/// `bots.relay:_queued_at`
fn queued_at(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:OSError")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(Val::tuple([
                world
                    .get(
                        &world.call(&path, "stat", Args::default()).await?,
                        "st_mtime",
                    )
                    .await?,
                world.get(&path, "name").await?,
            ])));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([
            Val::Float(0.0),
            world.get(&path, "name").await?,
        ]))
    })
}

/// `bots.relay:_claim`
fn claim(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let base = locals.take("base");
        let mine = locals.take("mine");
        call(world, "bots.relay:_sweep_stale", Args::new([base.clone()])).await?;
        let ttl = call(world, "bots.relay:_envelope_ttl_seconds", Args::default()).await?;
        let now = call(world, "time:time", Args::default()).await?;
        let out = list(vec![]);
        let mut queued = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:sorted",
                Args::new([world
                    .call(
                        &op(
                            world,
                            Op::Div,
                            &base,
                            &world.look_up("bots.relay:OUTBOX_DIR").await?,
                        )
                        .await?,
                        "glob",
                        Args::new([text("*.json")]),
                    )
                    .await?])
                .with("key", world.look_up("bots.relay:_queued_at").await?),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let path = thing_2;
            if (ordered(world, &ttl, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
                && world
                    .is_true(
                        &call(
                            world,
                            "bots.relay:_expire_if_stale",
                            Args::new([root.clone(), path.clone(), ttl.clone(), now.clone()]),
                        )
                        .await?,
                    )
                    .await?
            {
                let scope_3 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([world.name("builtins:OSError")?]),
                )
                .await?;
                enter(world, &scope_3).await?;
                let done_4 = block(async {
                    world.call(&path, "unlink", Args::default()).await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_3, done_4).await? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
                continue;
            }
            let mut done_5 = block(async {
                queued = call(
                    world,
                    "json:loads",
                    Args::new([world
                        .call(
                            &path,
                            "read_text",
                            Args::default().with("encoding", text("utf-8-sig")),
                        )
                        .await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:FileNotFoundError")?).await? {
                    done_5 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                } else if takes(
                    world,
                    &error_6,
                    &Val::tuple([
                        world.name("builtins:OSError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    done_5 = block(async {
                        queued = Val::None;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            if !(world
                .is_true(
                    &call(
                        world,
                        "bots.relay:_may_carry",
                        Args::new([queued.clone(), mine.clone()]),
                    )
                    .await?,
                )
                .await?)
            {
                continue;
            }
            let claimed = op(
                world,
                Op::Div,
                &op(
                    world,
                    Op::Div,
                    &base,
                    &world.look_up("bots.relay:CLAIMED_DIR").await?,
                )
                .await?,
                &world.get(&path, "name").await?,
            )
            .await?;
            let order = call(world, "bots.relay:_queued_at", Args::new([path.clone()])).await?;
            let scope_7 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_7).await?;
            let done_8 = block(async {
                call(
                    world,
                    "os:replace",
                    Args::new([path.clone(), claimed.clone()]),
                )
                .await?;
                if world
                    .is_instance(&queued, &world.name("builtins:dict")?)
                    .await?
                {
                    world
                        .call(
                            &out,
                            "append",
                            Args::new([Val::tuple([
                                order.clone(),
                                call(
                                    world,
                                    "bots.relay:_sole_courier",
                                    Args::new([claimed.clone(), queued.clone(), mine.clone()]),
                                )
                                .await?,
                            ])]),
                        )
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_7, done_8).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        let seen = set(world, {
            let mut all_9 = Vec::new();
            let mut each_10 = Each::of(world, &out).await?;
            while let Some(thing_11) = each_10.next(world).await? {
                let [part_12, part_13] = unpack(world, &thing_11).await?;
                let _order_2 = part_12;
                let row = part_13;
                all_9.push(item(world, &row, &text("id")).await?);
            }
            all_9
        })
        .await?;
        world
            .call(
                &out,
                "extend",
                Args::new([call(
                    world,
                    "bots.relay:_replay_unanswered",
                    Args::new([
                        root.clone(),
                        base.clone(),
                        seen.clone(),
                        now.clone(),
                        mine.clone(),
                    ]),
                )
                .await?]),
            )
            .await?;
        Ok(list({
            let mut all_14 = Vec::new();
            let mut each_15 = Each::of(
                world,
                &call(
                    world,
                    "builtins:sorted",
                    Args::new([out.clone()]).with(
                        "key",
                        world.closure(
                            "bots.relay:_claim.<locals>.<lambda>",
                            &[],
                            claim_lambda,
                            vec![Param {
                                name: "item",
                                kind: "",
                                default: None,
                            }],
                            &[],
                        ),
                    ),
                )
                .await?,
            )
            .await?;
            while let Some(thing_16) = each_15.next(world).await? {
                let [part_17, part_18] = unpack(world, &thing_16).await?;
                let _order_2 = part_17;
                let envelope = part_18;
                all_14.push(envelope.clone());
            }
            all_14
        }))
    })
}

/// `bots.relay:_claim.<locals>.<lambda>`
fn claim_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let item_ = locals.take("item");
        Ok(item(world, &item_, &Val::Int(0)).await?)
    })
}

/// `bots.relay:_replay_unanswered`
fn replay_unanswered(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let base = locals.take("base");
        let seen = locals.take("seen");
        let now = locals.take("now");
        let mine = locals.take("mine");
        let out = list(vec![]);
        let mut envelope = Val::None;
        let mut env_id = Val::None;
        let mut label = Val::None;
        let mut created = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:sorted",
                Args::new([world
                    .call(
                        &op(
                            world,
                            Op::Div,
                            &base,
                            &world.look_up("bots.relay:CLAIMED_DIR").await?,
                        )
                        .await?,
                        "glob",
                        Args::new([text("*.json")]),
                    )
                    .await?])
                .with("key", world.look_up("bots.relay:_queued_at").await?),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let path = thing_2;
            if world
                .is_true(
                    &world
                        .call(
                            &op(
                                world,
                                Op::Div,
                                &op(
                                    world,
                                    Op::Div,
                                    &base,
                                    &world.look_up("bots.relay:REPLIES_DIR").await?,
                                )
                                .await?,
                                &world.get(&path, "name").await?,
                            )
                            .await?,
                            "exists",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
            {
                continue;
            }
            let scope_3 = call(
                world,
                "contextlib:suppress",
                Args::new([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
envelope = call(world, "json:loads", Args::new([world.call(&path, "read_text", Args::default().with("encoding", text("utf-8-sig"))).await?])).await?;
if !(world.is_instance(&envelope, &world.name("builtins:dict")?).await?) {
return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_5 = String::new();
shown_5.push_str("expected a JSON object, got ");
shown_5 += &shown(world, &world.get(&call(world, "builtins:type", Args::new([envelope.clone()])).await?, "__name__").await?, ' ', "").await?;
Val::from(shown_5) }])).await?).await);
}
if contains(world, &seen, &world.call(&envelope, "get", Args::new([text("id")])).await?).await? {
return Ok(Flow::Continue);
}
env_id = call(world, "builtins:str", Args::new([{ let first_6 = world.call(&envelope, "get", Args::new([text("id")])).await?;
if world.is_true(&first_6).await? { first_6 } else { text("") } }])).await?;
label = { let mut shown_7 = String::new();
shown_7.push_str("@");
shown_7 += &shown(world, &{ let first_8 = world.call(&envelope, "get", Args::new([text("target_handle")])).await?;
if world.is_true(&first_8).await? { first_8 } else { text("?") } }, ' ', "").await?;
shown_7.push_str(" on ");
shown_7 += &shown(world, &{ let first_9 = world.call(&envelope, "get", Args::new([text("target_connection")])).await?;
if world.is_true(&first_9).await? { first_9 } else { text("?") } }, ' ', "").await?;
Val::from(shown_7) };
if !matches!(world.call(&envelope, "get", Args::new([text("canonical_delivery_v1")])).await?, Val::Bool(true)) {
call(world, "bots.relay:_settle_pre_upgrade_claim", Args::new([root.clone(), path.clone(), env_id.clone(), label.clone(), now.clone()])).await?;
return Ok(Flow::Continue);
}
created = call(world, "builtins:float", Args::new([{ let first_10 = world.call(&envelope, "get", Args::new([text("created_at")])).await?;
if world.is_true(&first_10).await? { first_10 } else { world.get(&world.call(&path, "stat", Args::default()).await?, "st_mtime").await? } }])).await?;
if ordered(world, &op(world, Op::Sub, &now, &created).await?, &world.look_up("bots.relay:REPLY_WAIT_SECONDS").await?, std::cmp::Ordering::is_gt).await? {
call(world, "bots.relay:write_reply", Args::new([root.clone(), env_id.clone()]).with("reason", text("delivery_timeout")).with("error", { let mut shown_11 = String::new();
shown_11.push_str("no reply from ");
shown_11 += &shown(world, &label, ' ', "").await?;
shown_11.push_str(" within ");
shown_11 += &shown(world, &world.look_up("bots.relay:REPLY_WAIT_SECONDS").await?, ' ', "").await?;
shown_11.push_str("s of sending — the Desktop picked the message up but never reported a delivery. It will not be retried; resend if it matters.");
Val::from(shown_11) })).await?;
return Ok(Flow::Continue);
}
if world.is_true(&call(world, "bots.relay:_may_carry", Args::new([envelope.clone(), mine.clone()])).await?).await? {
world.call(&out, "append", Args::new([Val::tuple([call(world, "bots.relay:_queued_at", Args::new([path.clone()])).await?, call(world, "bots.relay:_sole_courier", Args::new([path.clone(), envelope.clone(), mine.clone()])).await?])])).await?;
}
Ok(Flow::Next)
}).await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(out.clone())
    })
}

/// `bots.relay:_settle_pre_upgrade_claim`
fn settle_pre_upgrade_claim(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let path = locals.take("path");
        let env_id = locals.take("env_id");
        let label = locals.take("label");
        let now = locals.take("now");
        let unknown = world.look_up("bots.failure_reasons:UNKNOWN").await?;
        if ordered(
            world,
            &op(
                world,
                Op::Sub,
                &now,
                &world
                    .get(
                        &world.call(&path, "stat", Args::default()).await?,
                        "st_mtime",
                    )
                    .await?,
            )
            .await?,
            &world.look_up("bots.relay:REOFFER_AFTER_SECONDS").await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Ok(Val::None);
        }
        call(world, "bots.relay:write_reply", Args::new([root.clone(), env_id.clone()]).with("reason", unknown.clone()).with("error", { let mut shown_1 = String::new();
shown_1.push_str("the message to ");
shown_1 += &shown(world, &label, ' ', "").await?;
shown_1.push_str(" was picked up before this gateway was upgraded and its delivery was never reported — it may or may not have been delivered. It will not be retried; check with the recipient before resending.");
Val::from(shown_1) })).await?;
        Ok(Val::None)
    })
}

/// `bots.relay:waiter_command`
fn waiter_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let envelope = locals.take("envelope");
        let reply_path = call(
            world,
            "builtins:str",
            Args::new([op(
                world,
                Op::Div,
                &op(
                    world,
                    Op::Div,
                    &call(world, "bots.relay:relay_root", Args::new([root.clone()])).await?,
                    &world.look_up("bots.relay:REPLIES_DIR").await?,
                )
                .await?,
                &{
                    let mut shown_1 = String::new();
                    shown_1 +=
                        &shown(world, &item(world, &envelope, &text("id")).await?, ' ', "").await?;
                    shown_1.push_str(".json");
                    Val::from(shown_1)
                },
            )
            .await?]),
        )
        .await?;
        let label = {
            let mut shown_2 = String::new();
            shown_2.push_str("@");
            shown_2 += &shown(
                world,
                &world
                    .call(
                        &envelope,
                        "get",
                        Args::new([text("target_handle"), text("")]),
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_2.push_str(" on ");
            shown_2 += &shown(
                world,
                &world
                    .call(
                        &envelope,
                        "get",
                        Args::new([text("target_connection"), text("")]),
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_2)
        };
        let runner_script = world.look_up("bots.dm_delivery:runner_script").await?;
        let mut argv = list(vec![
            {
                let first_3 = world.look_up("sys:executable").await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    text("python3")
                }
            },
            world
                .call(&runner_script, "__call__", Args::default())
                .await?,
            text("--wait-reply"),
            reply_path.clone(),
            label.clone(),
            call(
                world,
                "builtins:str",
                Args::new([world.look_up("bots.relay:REPLY_WAIT_SECONDS").await?]),
            )
            .await?,
        ]);
        if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            argv = list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(world, &argv).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let part = thing_6;
                    all_4.push(
                        world
                            .call(&part, "replace", Args::new([text("\\"), text("/")]))
                            .await?,
                    );
                }
                all_4
            });
        }
        call(world, "shlex:join", Args::new([argv.clone()])).await
    })
}

/// `bots.relay:_hermes_cli`
fn hermes_cli(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            text("hermes.exe")
        } else {
            text("hermes")
        };
        let project_root_str = world
            .look_up("hermes_cli._startup_fast:project_root_str")
            .await?;
        let published = op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &op(
                    world,
                    Op::Div,
                    &call(
                        world,
                        "bots.relay:Path",
                        Args::new([world
                            .call(&project_root_str, "__call__", Args::default())
                            .await?]),
                    )
                    .await?,
                    &text(".hermes"),
                )
                .await?,
                &text("bin"),
            )
            .await?,
            &name,
        )
        .await?;
        if world
            .is_true(&world.call(&published, "is_file", Args::default()).await?)
            .await?
        {
            return call(world, "builtins:str", Args::new([published.clone()])).await;
        }
        let sibling = op(
            world,
            Op::Div,
            &world
                .get(
                    &call(
                        world,
                        "bots.relay:Path",
                        Args::new([{
                            let first_1 = world.look_up("sys:executable").await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                    "parent",
                )
                .await?,
            &name,
        )
        .await?;
        Ok(
            if world
                .is_true(&world.call(&sibling, "is_file", Args::default()).await?)
                .await?
            {
                call(world, "builtins:str", Args::new([sibling.clone()])).await?
            } else {
                {
                    let first_2 = call(world, "shutil:which", Args::new([text("hermes")])).await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        text("hermes")
                    }
                }
            },
        )
    })
}

/// `bots.relay:DeliveryAuthor.__init__`
fn delivery_author_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let author = locals.take("author");
        world
            .set(
                &this,
                "author",
                call(world, "builtins:dict", Args::new([author.clone()])).await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `bots.relay:DeliveryAuthor.__eq__`
fn delivery_author_eq(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let other = locals.take("other");
        Ok({
            let first_1 = Val::Bool(
                world
                    .is_instance(&other, &world.look_up("bots.relay:DeliveryAuthor").await?)
                    .await?,
            );
            if world.is_true(&first_1).await? {
                Val::Bool(
                    equal(
                        world,
                        &world.get(&other, "author").await?,
                        &world.get(&this, "author").await?,
                    )
                    .await?,
                )
            } else {
                first_1
            }
        })
    })
}

/// `bots.relay:DeliveryAuthor.__repr__`
fn delivery_author_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("DeliveryAuthor(");
            shown_1 += &shown(world, &world.get(&this, "author").await?, 'r', "").await?;
            shown_1.push_str(")");
            Val::from(shown_1)
        })
    })
}

/// `bots.relay:delivery_turn_author`
fn delivery_turn_author(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let from_profile = locals.take("from_profile");
        let from_handle = locals.take("from_handle");
        let from_connection = locals.take("from_connection");
        let bot_author_id = world.look_up("agent.turn_author:bot_author_id").await?;
        let profile = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = from_profile.clone();
                        if world.is_true(&first_1).await? {
                            first_1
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
        if !world.is_true(&profile).await? {
            return Ok(Val::None);
        }
        Ok({
            let new_2 = NewDict::default();
            new_2.put(
                text("id"),
                world
                    .call(
                        &bot_author_id,
                        "__call__",
                        Args::new([
                            profile.clone(),
                            call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_3 = from_connection.clone();
                                    if world.is_true(&first_3).await? {
                                        first_3
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
            );
            new_2.put(text("name"), {
                let first_4 = world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_5 = from_handle.clone();
                                if world.is_true(&first_5).await? {
                                    first_5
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
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    profile.clone()
                }
            });
            new_2.put(text("is_bot"), Val::Bool(true));
            new_2.done()
        })
    })
}

/// `bots.relay:_delivery_child_session_env_names`
fn delivery_child_session_env_names(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let var_map = world.look_up("gateway.session_context:_VAR_MAP").await?;
        call(world, "builtins:tuple", Args::new([var_map.clone()])).await
    })
}

/// `bots.relay:relaying_principal_author`
fn relaying_principal_author(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let principal = locals.take("principal");
        let bot_author_id = world.look_up("agent.turn_author:bot_author_id").await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("id"),
                world
                    .call(
                        &bot_author_id,
                        "__call__",
                        Args::new([
                            text("relay"),
                            world
                                .call(
                                    &call(
                                        world,
                                        "builtins:str",
                                        Args::new([{
                                            let first_2 = principal.clone();
                                            if world.is_true(&first_2).await? {
                                                first_2
                                            } else {
                                                text("")
                                            }
                                        }]),
                                    )
                                    .await?,
                                    "strip",
                                    Args::default(),
                                )
                                .await?,
                        ]),
                    )
                    .await?,
            );
            new_1.put(text("name"), text("relayed teammate"));
            new_1.put(text("is_bot"), Val::Bool(true));
            new_1.done()
        })
    })
}

/// `bots.relay:delivery_env`
fn delivery_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let author = locals.take("author");
        let profile_home = locals.take("profile_home");
        let current_secret_scope = world
            .look_up("agent.secret_scope:current_secret_scope")
            .await?;
        let is_multiplex_active = world
            .look_up("agent.secret_scope:is_multiplex_active")
            .await?;
        let turn_author_env = world.look_up("agent.turn_author:TURN_AUTHOR_ENV").await?;
        let turn_author_env_2 = world.look_up("agent.turn_author:turn_author_env").await?;
        let get_hermes_home_override = world
            .look_up("hermes_constants:get_hermes_home_override")
            .await?;
        let get_routing_process_hermes_home = world
            .look_up("hermes_constants:get_routing_process_hermes_home")
            .await?;
        let served_profile_child_env = world
            .look_up("terminal_backends.local:served_profile_child_env")
            .await?;
        let mut target_home = profile_home.clone();
        if !world.is_true(&target_home).await?
            && world
                .is_true(
                    &world
                        .call(&is_multiplex_active, "__call__", Args::default())
                        .await?,
                )
                .await?
            && !(world
                .is_true(
                    &world
                        .call(&get_hermes_home_override, "__call__", Args::default())
                        .await?,
                )
                .await?)
            && (world
                .call(&current_secret_scope, "__call__", Args::default())
                .await?
                .is_none())
        {
            target_home = world
                .call(
                    &get_routing_process_hermes_home,
                    "__call__",
                    Args::default(),
                )
                .await?;
        }
        let env = world
            .call(
                &served_profile_child_env,
                "__call__",
                Args::default()
                    .with("base", world.look_up("os:environ").await?)
                    .with("target_home", target_home.clone())
                    .with("inherit_credentials", Val::Bool(true)),
            )
            .await?;
        world
            .call(&env, "pop", Args::new([turn_author_env.clone(), Val::None]))
            .await?;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "bots.relay:_delivery_child_session_env_names",
                Args::default(),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let name = thing_2;
            world
                .call(&env, "pop", Args::new([name.clone(), Val::None]))
                .await?;
        }
        if world.is_true(&author).await? {
            world
                .call(
                    &env,
                    "update",
                    Args::new([world
                        .call(&turn_author_env_2, "__call__", Args::new([author.clone()]))
                        .await?]),
                )
                .await?;
        }
        Ok(env.clone())
    })
}

/// `bots.relay:TurnBusyError.__init__`
fn turn_busy_error_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let profile = locals.take("profile");
        let waited_seconds = locals.take("waited_seconds");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([profile.clone(), waited_seconds.clone()]),
        )
        .await?;
        world.set(&this, "profile", part_1).await?;
        world.set(&this, "waited_seconds", part_2).await?;
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([world.class_value("bots.relay:TurnBusyError"), this.clone()]),
                )
                .await?,
                "__init__",
                Args::new([{
                    let mut shown_3 = String::new();
                    shown_3.push_str(
                        "target_busy: another delivery turn is already running for profile '",
                    );
                    shown_3 += &shown(world, &profile, ' ', "").await?;
                    shown_3.push_str("' — queued behind it for ~");
                    shown_3 += &shown(
                        world,
                        &call(world, "builtins:round", Args::new([waited_seconds.clone()])).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_3.push_str(
                        "s without it finishing. The message was NOT delivered; retry shortly.",
                    );
                    Val::from(shown_3)
                }]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `bots.relay:turn_wait_seconds`
fn turn_wait_seconds(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let val = call(
            world,
            "bots.relay:_bot_mode_cfg",
            Args::new([text("turn_wait_seconds")]).with("loader", text("load_config")),
        )
        .await?;
        Ok(if val.is_none() {
            call(
                world,
                "builtins:float",
                Args::new([world
                    .look_up("bots.relay:TURN_WAIT_SECONDS_FALLBACK")
                    .await?]),
            )
            .await?
        } else {
            call(
                world,
                "builtins:max",
                Args::new([
                    Val::Float(0.0),
                    call(world, "builtins:float", Args::new([val.clone()])).await?,
                ]),
            )
            .await?
        })
    })
}

/// `bots.relay:turn_lock_path`
fn turn_lock_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let profile = locals.take("profile");
        let safe = {
            let first_1 = item(
                world,
                &call(
                    world,
                    "re:sub",
                    Args::new([
                        text("[^a-zA-Z0-9_-]"),
                        text("_"),
                        call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_2 = profile.clone();
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                    ]),
                )
                .await?,
                &slice(world, Val::None, Val::Int(64), Val::None).await?,
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("_")
            }
        };
        op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &call(world, "bots.relay:relay_root", Args::new([root.clone()])).await?,
                &world.look_up("bots.relay:LOCKS_DIR").await?,
            )
            .await?,
            &{
                let mut shown_3 = String::new();
                shown_3 += &shown(world, &safe, ' ', "").await?;
                shown_3.push_str(".lock");
                Val::from(shown_3)
            },
        )
        .await
    })
}

/// `bots.relay:acquire_turn_lock`
fn acquire_turn_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let profile = locals.take("profile");
        let timeout_seconds = locals.take("timeout_seconds");
        let mut fcntl = Val::None;
        let mut done_1 = block(async {
            fcntl = world.look_up("fcntl").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ImportError")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("bots.relay:logger").await?,
                            "debug",
                            Args::new([text(
                                "bot turn lock disabled: fcntl unavailable on this platform",
                            )]),
                        )
                        .await?;
                    locals
                        .give(
                            call(
                                world,
                                "bots.relay:turn_lock_path",
                                Args::new([root.clone(), profile.clone()]),
                            )
                            .await?,
                        )
                        .await?;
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
        let budget = if timeout_seconds.is_none() {
            call(world, "bots.relay:turn_wait_seconds", Args::default()).await?
        } else {
            call(
                world,
                "builtins:max",
                Args::new([
                    Val::Float(0.0),
                    call(
                        world,
                        "builtins:float",
                        Args::new([timeout_seconds.clone()]),
                    )
                    .await?,
                ]),
            )
            .await?
        };
        let path = call(
            world,
            "bots.relay:turn_lock_path",
            Args::new([root.clone(), profile.clone()]),
        )
        .await?;
        world
            .call(
                &world.get(&path, "parent").await?,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        let fd = call(
            world,
            "os:open",
            Args::new([
                path.clone(),
                op(
                    world,
                    Op::Or,
                    &world.look_up("os:O_RDWR").await?,
                    &world.look_up("os:O_CREAT").await?,
                )
                .await?,
                Val::Int(384),
            ]),
        )
        .await?;
        let done_3 = block(async {
            let start = call(world, "time:monotonic", Args::default()).await?;
            let deadline = op(world, Op::Add, &start, &budget).await?;
            let mut now = Val::None;
            loop {
                let mut done_4 = block(async {
                    world
                        .call(
                            &fcntl,
                            "flock",
                            Args::new([
                                fd.clone(),
                                op(
                                    world,
                                    Op::Or,
                                    &world.get(&fcntl, "LOCK_EX").await?,
                                    &world.get(&fcntl, "LOCK_NB").await?,
                                )
                                .await?,
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Break);
                })
                .await;
                if let Err(error_5) = &done_4 {
                    let error_5 = error_5.clone();
                    if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                        done_4 = block(async {
                            now = call(world, "time:monotonic", Args::default()).await?;
                            if ordered(world, &now, &deadline, std::cmp::Ordering::is_ge).await? {
                                return Err(raised(
                                    world,
                                    &call(
                                        world,
                                        "bots.relay:TurnBusyError",
                                        Args::new([
                                            profile.clone(),
                                            op(world, Op::Sub, &now, &start).await?,
                                        ]),
                                    )
                                    .await?,
                                )
                                .await);
                            }
                            call(
                                world,
                                "time:sleep",
                                Args::new([call(
                                    world,
                                    "builtins:min",
                                    Args::new([
                                        Val::Float(0.1),
                                        call(
                                            world,
                                            "builtins:max",
                                            Args::new([
                                                Val::Float(0.005),
                                                op(world, Op::Sub, &deadline, &now).await?,
                                            ]),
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
                    }
                }
                match done_4? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
            let done_6 = block(async {
                locals.give(path.clone()).await?;
                Ok(Flow::Next)
            })
            .await;
            let end_7 = block(async {
                let scope_8 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([world.name("builtins:OSError")?]),
                )
                .await?;
                enter(world, &scope_8).await?;
                let done_9 = block(async {
                    world
                        .call(
                            &fcntl,
                            "flock",
                            Args::new([fd.clone(), world.get(&fcntl, "LOCK_UN").await?]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_8, done_9).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                Ok(Flow::Next)
            })
            .await?;
            match end_7 {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            match done_6? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        let end_10 = block(async {
            call(world, "os:close", Args::new([fd.clone()])).await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_10 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("bots.relay:_mailbox_lock", mailbox_lock),
    code!(
        "bots.relay:EnvelopeRefusedError.__init__",
        envelope_refused_error_init
    ),
    code!("bots.relay:_atomic_write_json", atomic_write_json),
    code!("bots.relay:_normalize_roster_row", normalize_roster_row),
    code!("bots.relay:_stored_roster", stored_roster),
    code!("bots.relay:read_remote_roster", read_remote_roster),
    code!("bots.relay:_target_ids", target_ids),
    code!("bots.relay:_target_aliases", target_aliases),
    code!("bots.relay:remote_target_matches", remote_target_matches),
    code!("bots.relay:resolve_remote_target", resolve_remote_target),
    code!("bots.relay:_title_slug", title_slug),
    code!("bots.relay:remote_target_forms", remote_target_forms),
    code!("bots.relay:qualify_sender_stamp", qualify_sender_stamp),
    code!("bots.relay:_target_liveness", target_liveness),
    code!("bots.relay:enqueue_envelope", enqueue_envelope),
    code!("bots.relay:_expire_if_stale", expire_if_stale),
    code!("bots.relay:_may_carry", may_carry),
    code!("bots.relay:_sole_courier", sole_courier),
    code!("bots.relay:_queued_at", queued_at),
    code!("bots.relay:_claim", claim),
    code!("bots.relay:_replay_unanswered", replay_unanswered),
    code!(
        "bots.relay:_settle_pre_upgrade_claim",
        settle_pre_upgrade_claim
    ),
    code!("bots.relay:waiter_command", waiter_command),
    code!("bots.relay:_hermes_cli", hermes_cli),
    code!("bots.relay:DeliveryAuthor.__init__", delivery_author_init),
    code!("bots.relay:DeliveryAuthor.__eq__", delivery_author_eq),
    code!("bots.relay:DeliveryAuthor.__repr__", delivery_author_repr),
    code!("bots.relay:delivery_turn_author", delivery_turn_author),
    code!(
        "bots.relay:_delivery_child_session_env_names",
        delivery_child_session_env_names
    ),
    code!(
        "bots.relay:relaying_principal_author",
        relaying_principal_author
    ),
    code!("bots.relay:delivery_env", delivery_env),
    code!("bots.relay:TurnBusyError.__init__", turn_busy_error_init),
    code!("bots.relay:turn_wait_seconds", turn_wait_seconds),
    code!("bots.relay:turn_lock_path", turn_lock_path),
    code!("bots.relay:acquire_turn_lock", acquire_turn_lock),
];
