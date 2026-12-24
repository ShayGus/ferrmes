//! `persistence.sqlite._state.common` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite._state.common:escape_like`
fn escape_like(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        world
            .call(
                &world
                    .call(
                        &world
                            .call(&text_, "replace", Args::new([text("\\"), text("\\\\")]))
                            .await?,
                        "replace",
                        Args::new([text("%"), text("\\%")]),
                    )
                    .await?,
                "replace",
                Args::new([text("_"), text("\\_")]),
            )
            .await
    })
}

/// `persistence.sqlite._state.common:key_prefix_range`
fn key_prefix_range(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let prefix = locals.take("prefix");
        if !world.is_true(&prefix).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("key prefix must be non-empty")]),
                )
                .await?,
            )
            .await);
        }
        let mut successor = op(
            world,
            Op::Add,
            &call(
                world,
                "builtins:ord",
                Args::new([item(world, &prefix, &Val::Int(-1)).await?]),
            )
            .await?,
            &Val::Int(1),
        )
        .await?;
        if ordered(
            world,
            &successor,
            &Val::Int(1_114_111),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("key prefix has no successor")]),
                )
                .await?,
            )
            .await);
        }
        if equal(world, &successor, &Val::Int(55_296)).await? {
            successor = Val::Int(57_344);
        }
        Ok(Val::tuple([
            prefix.clone(),
            op(
                world,
                Op::Add,
                &item(
                    world,
                    &prefix,
                    &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                )
                .await?,
                &call(world, "builtins:chr", Args::new([successor.clone()])).await?,
            )
            .await?,
        ]))
    })
}

/// `persistence.sqlite._state.common:key_prefix_ranges_casefold`
fn key_prefix_ranges_casefold(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let prefix = locals.take("prefix");
        let limit = locals.take("limit");
        let mut variants = list(vec![text("")]);
        let mut bounded = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &item(
                world,
                &prefix,
                &slice(world, Val::None, Val::Int(64), Val::None).await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let char = thing_2;
            if (equal(world, &char, &text("\u{0}")).await?)
                || ('compare: {
                    let side_5 = text("�");
                    let side_3 = char.clone();
                    if !(ordered(world, &side_5, &side_3, std::cmp::Ordering::is_le).await?) {
                        break 'compare false;
                    }
                    let side_4 = text("\u{ffff}");
                    if !(ordered(world, &side_3, &side_4, std::cmp::Ordering::is_le).await?) {
                        break 'compare false;
                    }
                    true
                })
            {
                break;
            }
            let choices = if world
                .is_true(&world.call(&char, "isascii", Args::default()).await?)
                .await?
                && world
                    .is_true(&world.call(&char, "isalpha", Args::default()).await?)
                    .await?
            {
                Val::tuple([
                    world.call(&char, "lower", Args::default()).await?,
                    world.call(&char, "upper", Args::default()).await?,
                ])
            } else {
                Val::tuple([char.clone()])
            };
            if ordered(
                world,
                &op(
                    world,
                    Op::Mul,
                    &call(world, "builtins:len", Args::new([variants.clone()])).await?,
                    &call(world, "builtins:len", Args::new([choices.clone()])).await?,
                )
                .await?,
                &limit,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                break;
            }
            variants = list({
                let mut all_6 = Vec::new();
                let mut each_7 = Each::of(world, &variants).await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let variant = thing_8;
                    let mut each_9 = Each::of(world, &choices).await?;
                    while let Some(thing_10) = each_9.next(world).await? {
                        let choice = thing_10;
                        all_6.push(op(world, Op::Add, &variant, &choice).await?);
                    }
                }
                all_6
            });
            if !equal(world, &char, &text("\u{10ffff}")).await? {
                bounded = variants.clone();
            }
        }
        Ok(list({
            let mut all_11 = Vec::new();
            let mut each_12 = Each::of(world, &bounded).await?;
            while let Some(thing_13) = each_12.next(world).await? {
                let variant = thing_13;
                all_11.push(
                    call(
                        world,
                        "persistence.sqlite._state.common:key_prefix_range",
                        Args::new([variant.clone()]),
                    )
                    .await?,
                );
            }
            all_11
        }))
    })
}

/// `persistence.sqlite._state.common:_shape_preview`
fn shape_preview(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let mut text_ = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = raw.clone();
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
        if !world.is_true(&text_).await? {
            return Ok(text(""));
        }
        text_ = world
            .call(
                &world
                    .call(&text_, "replace", Args::new([text("\n"), text(" ")]))
                    .await?,
                "replace",
                Args::new([text("\r"), text(" ")]),
            )
            .await?;
        let described = call(
            world,
            "persistence.sqlite._state.common:describe_skill_invocation",
            Args::new([text_.clone()]),
        )
        .await?;
        text_ = if !described.is_none() {
            described.clone()
        } else {
            item(
                world,
                &world
                    .call(
                        &text_,
                        "split",
                        Args::new([world
                            .look_up("persistence.sqlite._state.common:SKILL_EXCERPT_JOINT")
                            .await?]),
                    )
                    .await?,
                &Val::Int(0),
            )
            .await?
        };
        Ok(
            if ordered(
                world,
                &call(world, "builtins:len", Args::new([text_.clone()])).await?,
                &world
                    .look_up("persistence.sqlite._state.common:_PREVIEW_MAX_CHARS")
                    .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                op(
                    world,
                    Op::Add,
                    &item(
                        world,
                        &text_,
                        &slice(
                            world,
                            Val::None,
                            world
                                .look_up("persistence.sqlite._state.common:_PREVIEW_MAX_CHARS")
                                .await?,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                    &text("..."),
                )
                .await?
            } else {
                text_.clone()
            },
        )
    })
}

/// `persistence.sqlite._state.common:is_automatic_end_reason`
fn is_automatic_end_reason(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let reason = locals.take("reason");
        Ok({
            let first_1 = Val::Bool(
                world
                    .is_instance(&reason, &world.name("builtins:str")?)
                    .await?,
            );
            if world.is_true(&first_1).await? {
                Val::Bool(
                    contains(
                        world,
                        &world
                            .look_up("persistence.sqlite._state.common:_AUTOMATIC_END_REASONS")
                            .await?,
                        &reason,
                    )
                    .await?,
                )
            } else {
                first_1
            }
        })
    })
}

/// `persistence.sqlite._state.common:stat_db_file_identity`
fn stat_db_file_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut st = Val::None;
        let mut done_1 = block(async {
            st = call(world, "os:stat", Args::new([path.clone()])).await?;
            Ok(Flow::Next)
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
        Ok(
            if world.is_true(&world.get(&st, "st_dev").await?).await?
                && world.is_true(&world.get(&st, "st_ino").await?).await?
            {
                Val::tuple([
                    world.get(&st, "st_dev").await?,
                    world.get(&st, "st_ino").await?,
                ])
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.sqlite._state.common:_ended_by_compression`
fn ended_by_compression(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        Ok(Val::Bool(
            !row.is_none()
                && (!item(world, &row, &text("ended_at")).await?.is_none())
                && (equal(
                    world,
                    &item(world, &row, &text("end_reason")).await?,
                    &text("compression"),
                )
                .await?),
        ))
    })
}

/// `persistence.sqlite._state.common:_placeholders`
fn placeholders(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let items = locals.take("items");
        world
            .call(
                &text(","),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &call(
                            world,
                            "builtins:range",
                            Args::new([
                                if world
                                    .is_instance(&items, &world.name("builtins:int")?)
                                    .await?
                                {
                                    items.clone()
                                } else {
                                    call(world, "builtins:len", Args::new([items.clone()])).await?
                                },
                            ]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let _unused = thing_3;
                        all_1.push(text("?"));
                    }
                    all_1
                })]),
            )
            .await
    })
}

/// `persistence.sqlite._state.common:_id_chunks`
fn id_chunks(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut ids = locals.take("ids");
        let size = locals.take("size");
        ids = call(world, "builtins:list", Args::new([ids.clone()])).await?;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([
                    Val::Int(0),
                    call(world, "builtins:len", Args::new([ids.clone()])).await?,
                    size.clone(),
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let start = thing_2;
            locals
                .give(
                    item(
                        world,
                        &ids,
                        &slice(
                            world,
                            start.clone(),
                            op(world, Op::Add, &start, &size).await?,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.common:is_advisory_lock_contention`
fn is_advisory_lock_contention(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        Ok({
            let first_2 = Val::Bool(
                world
                    .is_instance(&exc, &world.name("builtins:BlockingIOError")?)
                    .await?,
            );
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = Val::Bool(
                        world
                            .is_instance(&exc, &world.name("builtins:OSError")?)
                            .await?,
                    );
                    if world.is_true(&first_1).await? {
                        Val::Bool(
                            contains(
                                world,
                                &world
                                    .look_up(
                                        "persistence.sqlite._state.common:_LOCK_CONTENTION_ERRNOS",
                                    )
                                    .await?,
                                &world.get(&exc, "errno").await?,
                            )
                            .await?,
                        )
                    } else {
                        first_1
                    }
                }
            }
        })
    })
}

/// `persistence.sqlite._state.common:_proc_start_ticks`
fn proc_start_ticks(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "builtins:open",
                Args::new([
                    {
                        let mut shown_4 = String::new();
                        shown_4.push_str("/proc/");
                        shown_4 += &shown(world, &pid, ' ', "").await?;
                        shown_4.push_str("/stat");
                        Val::from(shown_4)
                    },
                    text("rb"),
                ]),
            )
            .await?;
            let entered_5 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let fh = entered_5;
                return Ok(Flow::Return(
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(
                            world,
                            &world
                                .call(
                                    &item(
                                        world,
                                        &world
                                            .call(
                                                &world.call(&fh, "read", Args::default()).await?,
                                                "rsplit",
                                                Args::new([Val::from(vec![41]), Val::Int(1)]),
                                            )
                                            .await?,
                                        &Val::Int(1),
                                    )
                                    .await?,
                                    "split",
                                    Args::default(),
                                )
                                .await?,
                            &Val::Int(19),
                        )
                        .await?]),
                    )
                    .await?,
                ));
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                flow @ Flow::Return(_) => return Ok(flow),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(
                world,
                &error_6,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:IndexError")?,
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
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.common:_read_lock_holder_record`
fn read_lock_holder_record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let handle = locals.take("handle");
        let mut record = Val::None;
        let mut done_1 = block(async {
            world
                .call(&handle, "seek", Args::new([Val::Int(0)]))
                .await?;
            let raw = world
                .call(&handle, "read", Args::new([Val::Int(4096)]))
                .await?;
            record = if world.is_true(&raw).await? {
                call(
                    world,
                    "json:loads",
                    Args::new([world
                        .call(&raw, "decode", Args::new([text("utf-8"), text("replace")]))
                        .await?]),
                )
                .await?
            } else {
                Val::None
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:UnicodeDecodeError")?,
                    world.name("builtins:RecursionError")?,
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
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(
            if world
                .is_instance(&record, &world.name("builtins:dict")?)
                .await?
            {
                record.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.sqlite._state.common:_rewrite_lock_file`
fn rewrite_lock_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let handle = locals.take("handle");
        let payload = locals.take("payload");
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([
                world.name("builtins:OSError")?,
                world.name("builtins:ValueError")?,
            ]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(&handle, "seek", Args::new([Val::Int(0)]))
                .await?;
            world.call(&handle, "truncate", Args::default()).await?;
            if world.is_true(&payload).await? {
                world
                    .call(&handle, "write", Args::new([payload.clone()]))
                    .await?;
            }
            world.call(&handle, "flush", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.common:_write_lock_holder_record`
fn write_lock_holder_record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let handle = locals.take("handle");
        let record = {
            let new_1 = NewDict::default();
            new_1.put(
                text("pid"),
                call(world, "os:getpid", Args::default()).await?,
            );
            new_1.put(
                text("pidns"),
                call(
                    world,
                    "persistence.sqlite._state.common:pid_namespace_id",
                    Args::default(),
                )
                .await?,
            );
            new_1.put(
                text("start_ticks"),
                call(
                    world,
                    "persistence.sqlite._state.common:_proc_start_ticks",
                    Args::new([call(world, "os:getpid", Args::default()).await?]),
                )
                .await?,
            );
            new_1.put(
                text("acquired_at"),
                call(world, "time:time", Args::default()).await?,
            );
            new_1.done()
        };
        call(
            world,
            "persistence.sqlite._state.common:_rewrite_lock_file",
            Args::new([
                handle.clone(),
                world
                    .call(
                        &call(
                            world,
                            "json:dumps",
                            Args::new([record.clone()]).with("sort_keys", Val::Bool(true)),
                        )
                        .await?,
                        "encode",
                        Args::new([text("utf-8")]),
                    )
                    .await?,
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.common:_clear_lock_holder_record`
fn clear_lock_holder_record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let handle = locals.take("handle");
        call(
            world,
            "persistence.sqlite._state.common:_rewrite_lock_file",
            Args::new([handle.clone(), Val::from(Vec::new())]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.common:_lock_holder_provably_dead`
fn lock_holder_provably_dead(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let mut pid = Val::None;
        let mut done_1 = block(async {
            pid = call(
                world,
                "builtins:int",
                Args::new([item(world, &record, &text("pid")).await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:KeyError")?,
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:OverflowError")?,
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
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            return Ok(Val::Bool(false));
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite._state.common:persistent_record_pidns_checkable",
                    Args::new([world
                        .call(&record, "get", Args::new([text("pidns")]))
                        .await?]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut done_3 = block(async {
            call(world, "os:kill", Args::new([pid.clone(), Val::Int(0)])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:ProcessLookupError")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
                })
                .await;
            } else if takes(
                world,
                &error_4,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:OverflowError")?,
                ]),
            )
            .await?
            {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let recorded_ticks = world
            .call(&record, "get", Args::new([text("start_ticks")]))
            .await?;
        if !is_same(
            &call(world, "builtins:type", Args::new([recorded_ticks.clone()])).await?,
            &world.name("builtins:int")?,
        ) {
            return Ok(Val::Bool(false));
        }
        let current_ticks = call(
            world,
            "persistence.sqlite._state.common:_proc_start_ticks",
            Args::new([pid.clone()]),
        )
        .await?;
        Ok(Val::Bool(
            !current_ticks.is_none() && (!equal(world, &current_ticks, &recorded_ticks).await?),
        ))
    })
}

/// `persistence.sqlite._state.common:_acquire_db_flock`
fn acquire_db_flock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lock_path = locals.take("lock_path");
        let mut handle = locals.take("handle");
        let timeout_seconds = locals.take("timeout_seconds");
        let poll_seconds = locals.take("poll_seconds");
        let description = locals.take("description");
        let fcntl = world.look_up("fcntl").await?;
        let mut deadline = op(
            world,
            Op::Add,
            &call(world, "time:monotonic", Args::default()).await?,
            &timeout_seconds,
        )
        .await?;
        let mut broke_lock = Val::Bool(false);
        let mut exc = Val::None;
        let mut record = Val::None;
        let mut fd_stat = Val::None;
        let mut path_stat = Val::None;
        let mut same_file = Val::None;
        loop {
            let mut done_1 = block(async {
                world
                    .call(
                        &fcntl,
                        "flock",
                        Args::new([
                            world.call(&handle, "fileno", Args::default()).await?,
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
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(
                    world,
                    &error_2,
                    &Val::tuple([
                        world.name("builtins:BlockingIOError")?,
                        world.name("builtins:OSError")?,
                    ]),
                )
                .await?
                {
                    exc = Val::from(error_2.clone());
                    done_1 = block(async {
if !(world.is_true(&call(world, "persistence.sqlite._state.common:is_advisory_lock_contention", Args::new([exc.clone()])).await?).await?) {
world.call(&world.look_up("persistence.sqlite._state.common:logger").await?, "warning", Args::new([text("Could not acquire %s %s (%s) — deferring rather than waiting out the %.0fs holder timeout on a non-contention error."), description.clone(), lock_path.clone(), exc.clone(), timeout_seconds.clone()])).await?;
return Ok(Flow::Return(Val::tuple([Val::None, handle.clone()])));
}
if ordered(world, &call(world, "time:monotonic", Args::default()).await?, &deadline, std::cmp::Ordering::is_lt).await? {
call(world, "time:sleep", Args::new([poll_seconds.clone()])).await?;
return Ok(Flow::Continue);
}
if world.is_true(&broke_lock).await? {
return Ok(Flow::Return(Val::tuple([Val::Bool(false), handle.clone()])));
}
record = call(world, "persistence.sqlite._state.common:_read_lock_holder_record", Args::new([handle.clone()])).await?;
if !(world.is_true(&call(world, "persistence.sqlite._state.common:_lock_holder_provably_dead", Args::new([record.clone()])).await?).await?) {
return Ok(Flow::Return(Val::tuple([Val::Bool(false), handle.clone()])));
}
world.call(&world.look_up("persistence.sqlite._state.common:logger").await?, "warning", Args::new([text("%s %s is held by an orphaned file descriptor (recorded holder pid %s is dead — a forked child inherited the lock fd); breaking the stale lock and retaking it on a fresh file."), description.clone(), lock_path.clone(), world.call(&{ let first_3 = record.clone();
if world.is_true(&first_3).await? { first_3 } else { NewDict::default().done() } }, "get", Args::new([text("pid")])).await?])).await?;
let mut done_4 = block(async {
call(world, "os:unlink", Args::new([lock_path.clone()])).await?;
world.call(&handle, "close", Args::default()).await?;
handle = call(world, "builtins:open", Args::new([lock_path.clone(), text("a+b")])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_5) = &done_4 {
let error_5 = error_5.clone();
if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
exc = Val::from(error_5.clone());
done_4 = block(async {
world.call(&world.look_up("persistence.sqlite._state.common:logger").await?, "warning", Args::new([text("Could not break stale %s %s (%s) — deferring."), description.clone(), lock_path.clone(), exc.clone()])).await?;
return Ok(Flow::Return(Val::tuple([Val::Bool(false), handle.clone()])));
}).await;
}
}
match done_4? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
broke_lock = Val::Bool(true);
deadline = op(world, Op::Add, &call(world, "time:monotonic", Args::default()).await?, &world.look_up("persistence.sqlite._state.common:_LOCK_BREAK_REACQUIRE_SECONDS").await?).await?;
return Ok(Flow::Continue);
}).await;
                }
            }
            match done_1? {
                Flow::Return(value) => return Ok(value),
                Flow::Continue => continue,
                Flow::Next | Flow::Break => {}
            }
            let mut done_6 = block(async {
                let [part_7, part_8] = unpack(
                    world,
                    &Val::tuple([
                        call(
                            world,
                            "os:fstat",
                            Args::new([world.call(&handle, "fileno", Args::default()).await?]),
                        )
                        .await?,
                        call(world, "os:stat", Args::new([lock_path.clone()])).await?,
                    ]),
                )
                .await?;
                fd_stat = part_7;
                path_stat = part_8;
                same_file = Val::Bool(
                    (equal(
                        world,
                        &world.get(&fd_stat, "st_dev").await?,
                        &world.get(&path_stat, "st_dev").await?,
                    )
                    .await?)
                        && (equal(
                            world,
                            &world.get(&fd_stat, "st_ino").await?,
                            &world.get(&path_stat, "st_ino").await?,
                        )
                        .await?),
                );
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_9) = &done_6 {
                let error_9 = error_9.clone();
                if takes(world, &error_9, &world.name("builtins:OSError")?).await? {
                    done_6 = block(async {
                        same_file = Val::Bool(false);
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_6?;
            if world.is_true(&same_file).await? {
                call(
                    world,
                    "persistence.sqlite._state.common:_write_lock_holder_record",
                    Args::new([handle.clone()]),
                )
                .await?;
                return Ok(Val::tuple([Val::Bool(true), handle.clone()]));
            }
            let mut done_10 = block(async {
                world.call(&handle, "close", Args::default()).await?;
                handle = call(
                    world,
                    "builtins:open",
                    Args::new([lock_path.clone(), text("a+b")]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_11) = &done_10 {
                let error_11 = error_11.clone();
                if takes(world, &error_11, &world.name("builtins:OSError")?).await? {
                    done_10 = block(async {
                        return Ok(Flow::Return(Val::tuple([Val::Bool(false), handle.clone()])));
                    })
                    .await;
                }
            }
            match done_10? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            if ordered(
                world,
                &call(world, "time:monotonic", Args::default()).await?,
                &deadline,
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                return Ok(Val::tuple([Val::Bool(false), handle.clone()]));
            }
        }
    })
}

/// `persistence.sqlite._state.common:_describe_lock_holder`
fn describe_lock_holder(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        if !(world
            .is_instance(&record, &world.name("builtins:dict")?)
            .await?)
            || (!contains(world, &record, &text("pid")).await?)
        {
            return Ok(text(
                "unknown (no holder record; pre-fix writer or non-Hermes)",
            ));
        }
        let mut age = text("");
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([
                world.name("builtins:TypeError")?,
                world.name("builtins:ValueError")?,
                world.name("builtins:OverflowError")?,
            ]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if !world
                .call(&record, "get", Args::new([text("acquired_at")]))
                .await?
                .is_none()
            {
                age = {
                    let mut shown_3 = String::new();
                    shown_3.push_str(", acquired ");
                    shown_3 += &shown(
                        world,
                        &op(
                            world,
                            Op::Sub,
                            &call(world, "time:time", Args::default()).await?,
                            &call(
                                world,
                                "builtins:float",
                                Args::new([item(world, &record, &text("acquired_at")).await?]),
                            )
                            .await?,
                        )
                        .await?,
                        ' ',
                        ".0f",
                    )
                    .await?;
                    shown_3.push_str("s ago");
                    Val::from(shown_3)
                };
            }
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok({
            let mut shown_4 = String::new();
            shown_4.push_str("pid ");
            shown_4 += &shown(
                world,
                &world.call(&record, "get", Args::new([text("pid")])).await?,
                ' ',
                "",
            )
            .await?;
            shown_4 += &shown(world, &age, ' ', "").await?;
            Val::from(shown_4)
        })
    })
}

/// `persistence.sqlite._state.common:_acquire_msvcrt_lock`
fn acquire_msvcrt_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lock_path = locals.take("lock_path");
        let handle = locals.take("handle");
        let timeout = locals.take("timeout");
        if !equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            return Ok(Val::None);
        }
        let msvcrt = world.look_up("msvcrt").await?;
        let deadline = op(
            world,
            Op::Add,
            &call(world, "time:monotonic", Args::default()).await?,
            &timeout,
        )
        .await?;
        let mut exc = Val::None;
        loop {
            let mut done_1 = block(async {
                world
                    .call(&handle, "seek", Args::new([Val::Int(0)]))
                    .await?;
                world
                    .call(
                        &msvcrt,
                        "locking",
                        Args::new([
                            world.call(&handle, "fileno", Args::default()).await?,
                            world.get(&msvcrt, "LK_NBLCK").await?,
                            Val::Int(1),
                        ]),
                    )
                    .await?;
                return Ok(Flow::Return(Val::Bool(true)));
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(
                    world,
                    &error_2,
                    &Val::tuple([
                        world.name("builtins:BlockingIOError")?,
                        world.name("builtins:OSError")?,
                    ]),
                )
                .await?
                {
                    exc = Val::from(error_2.clone());
                    done_1 = block(async {
if !(world.is_true(&call(world, "persistence.sqlite._state.common:is_advisory_lock_contention", Args::new([exc.clone()])).await?).await?) {
world.call(&world.look_up("persistence.sqlite._state.common:logger").await?, "warning", Args::new([text("Could not acquire FTS rebuild lock %s (%s) — deferring on a non-contention error."), lock_path.clone(), exc.clone()])).await?;
return Ok(Flow::Return(Val::None));
}
if ordered(world, &call(world, "time:monotonic", Args::default()).await?, &deadline, std::cmp::Ordering::is_ge).await? {
return Ok(Flow::Return(Val::Bool(false)));
}
call(world, "time:sleep", Args::new([world.look_up("persistence.sqlite._state.common:_FTS_REBUILD_LOCK_POLL_SECONDS").await?])).await?;
Ok(Flow::Next)
}).await;
                }
            }
            match done_1? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
    })
}

/// `persistence.sqlite._state.common:fts_rebuild_admission`
fn fts_rebuild_admission(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let timeout_seconds = locals.take("timeout_seconds");
        if db_path.is_none() {
            locals.give(Val::Bool(true)).await?;
            return Ok(Val::None);
        }
        let timeout = if timeout_seconds.is_none() {
            world
                .look_up("persistence.sqlite._state.common:_FTS_REBUILD_LOCK_TIMEOUT_SECONDS")
                .await?
        } else {
            call(
                world,
                "builtins:max",
                Args::new([
                    call(
                        world,
                        "builtins:float",
                        Args::new([timeout_seconds.clone()]),
                    )
                    .await?,
                    Val::Float(0.0),
                ]),
            )
            .await?
        };
        let lock_path = {
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &db_path, ' ', "").await?;
            shown_1.push_str(".fts_rebuild.lock");
            Val::from(shown_1)
        };
        let mut handle = Val::None;
        let mut done_2 = block(async {
            handle = call(
                world,
                "builtins:open",
                Args::new([lock_path.clone(), text("a+b")]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_3.clone());
                done_2 = block(async {
world.call(&world.look_up("persistence.sqlite._state.common:logger").await?, "warning", Args::new([text("Could not open FTS rebuild lock %s (%s) — deferring this rebuild rather than running it without cross-process authority."), lock_path.clone(), exc.clone()])).await?;
locals.give(Val::Bool(false)).await?;
return Ok(Flow::Return(Val::None));
}).await;
            }
        }
        match done_2? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let mut acquired = Val::Bool(false);
        let done_4 = block(async {
if world.is_true(&world.look_up("persistence.sqlite._state.common:_IS_WINDOWS").await?).await? {
acquired = call(world, "persistence.sqlite._state.common:_acquire_msvcrt_lock", Args::new([lock_path.clone(), handle.clone(), timeout.clone()])).await?;
}
else {
let [part_5, part_6] = unpack(world, &call(world, "persistence.sqlite._state.common:_acquire_db_flock", Args::new([lock_path.clone(), handle.clone(), timeout.clone(), world.look_up("persistence.sqlite._state.common:_FTS_REBUILD_LOCK_POLL_SECONDS").await?, text("FTS rebuild lock")])).await?).await?;
acquired = part_5;
handle = part_6;
}
if acquired.is_none() {
acquired = Val::Bool(false);
} else if !world.is_true(&acquired).await? {
let record = if world.is_true(&world.look_up("persistence.sqlite._state.common:_IS_WINDOWS").await?).await? { Val::None } else { call(world, "persistence.sqlite._state.common:_read_lock_holder_record", Args::new([handle.clone()])).await? };
if ordered(world, &timeout, &Val::Int(0), std::cmp::Ordering::is_le).await? {
world.call(&world.look_up("persistence.sqlite._state.common:logger").await?, "info", Args::new([text("FTS rebuild lock %s is busy — deferring this retry (the stale-FTS breadcrumb keeps it retryable). Recorded holder: %s."), lock_path.clone(), call(world, "persistence.sqlite._state.common:_describe_lock_holder", Args::new([record.clone()])).await?])).await?;
}
else {
world.call(&world.look_up("persistence.sqlite._state.common:logger").await?, "warning", Args::new([text("FTS rebuild lock %s held by another process for more than %.0fs — deferring this rebuild to avoid racing the holder (the stale-FTS breadcrumb keeps it retryable). Recorded holder: %s."), lock_path.clone(), timeout.clone(), call(world, "persistence.sqlite._state.common:_describe_lock_holder", Args::new([record.clone()])).await?])).await?;
}
}
locals.give(acquired.clone()).await?;
Ok(Flow::Next)
}).await;
        block(async {
            let done_8 = block(async {
                let scope_9 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([world.name("builtins:OSError")?]),
                )
                .await?;
                enter(world, &scope_9).await?;
                let done_10 = block(async {
                    if world.is_true(&acquired).await?
                        && world
                            .is_true(
                                &world
                                    .look_up("persistence.sqlite._state.common:_IS_WINDOWS")
                                    .await?,
                            )
                            .await?
                    {
                        let msvcrt = world.look_up("msvcrt").await?;
                        world
                            .call(&handle, "seek", Args::new([Val::Int(0)]))
                            .await?;
                        world
                            .call(
                                &msvcrt,
                                "locking",
                                Args::new([
                                    world.call(&handle, "fileno", Args::default()).await?,
                                    world.get(&msvcrt, "LK_UNLCK").await?,
                                    Val::Int(1),
                                ]),
                            )
                            .await?;
                    } else if world.is_true(&acquired).await? {
                        let fcntl = world.look_up("fcntl").await?;
                        call(
                            world,
                            "persistence.sqlite._state.common:_clear_lock_holder_record",
                            Args::new([handle.clone()]),
                        )
                        .await?;
                        world
                            .call(
                                &fcntl,
                                "flock",
                                Args::new([
                                    world.call(&handle, "fileno", Args::default()).await?,
                                    world.get(&fcntl, "LOCK_UN").await?,
                                ]),
                            )
                            .await?;
                    }
                    Ok(Flow::Next)
                })
                .await;
                leave(world, &scope_9, done_10).await?;
                Ok(Flow::Next)
            })
            .await;
            block(async {
                world.call(&handle, "close", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await?;
            done_8?;
            Ok(Flow::Next)
        })
        .await?;
        done_4?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.common:_json_or`
fn json_or(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let fallback = locals.take("fallback");
        let warning = locals.take("warning");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(world, "json:loads", Args::new([raw.clone()])).await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.look_up("json:JSONDecodeError").await?,
                    world.name("builtins:TypeError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite._state.common:logger")
                                .await?,
                            "warning",
                            Args::new([warning.clone()]),
                        )
                        .await?;
                    return Ok(Flow::Return(fallback.clone()));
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

/// `persistence.sqlite._state.common:path_is_under`
fn path_is_under(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let root = locals.take("root");
        let mut path_key = Val::None;
        let mut root_key = Val::None;
        let mut done_1 = block(async {
            path_key = call(
                world,
                "posixpath:normcase",
                Args::new([call(
                    world,
                    "builtins:str",
                    Args::new([world.call(&path, "resolve", Args::default()).await?]),
                )
                .await?]),
            )
            .await?;
            root_key = call(
                world,
                "posixpath:normcase",
                Args::new([call(
                    world,
                    "builtins:str",
                    Args::new([world.call(&root, "resolve", Args::default()).await?]),
                )
                .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    path_key = call(
                        world,
                        "posixpath:normcase",
                        Args::new([call(world, "builtins:str", Args::new([path.clone()])).await?]),
                    )
                    .await?;
                    root_key = call(
                        world,
                        "posixpath:normcase",
                        Args::new([call(world, "builtins:str", Args::new([root.clone()])).await?]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        Ok({
            let first_3 = Val::Bool(equal(world, &path_key, &root_key).await?);
            if world.is_true(&first_3).await? {
                first_3
            } else {
                world
                    .call(
                        &path_key,
                        "startswith",
                        Args::new([
                            op(world, Op::Add, &root_key, &world.look_up("os:sep").await?).await?,
                        ]),
                    )
                    .await?
            }
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("persistence.sqlite._state.common:escape_like", escape_like),
    code!(
        "persistence.sqlite._state.common:key_prefix_range",
        key_prefix_range
    ),
    code!(
        "persistence.sqlite._state.common:key_prefix_ranges_casefold",
        key_prefix_ranges_casefold
    ),
    code!(
        "persistence.sqlite._state.common:_shape_preview",
        shape_preview
    ),
    code!(
        "persistence.sqlite._state.common:is_automatic_end_reason",
        is_automatic_end_reason
    ),
    code!(
        "persistence.sqlite._state.common:stat_db_file_identity",
        stat_db_file_identity
    ),
    code!(
        "persistence.sqlite._state.common:_ended_by_compression",
        ended_by_compression
    ),
    code!(
        "persistence.sqlite._state.common:_placeholders",
        placeholders
    ),
    code!("persistence.sqlite._state.common:_id_chunks", id_chunks),
    code!(
        "persistence.sqlite._state.common:is_advisory_lock_contention",
        is_advisory_lock_contention
    ),
    code!(
        "persistence.sqlite._state.common:_proc_start_ticks",
        proc_start_ticks
    ),
    code!(
        "persistence.sqlite._state.common:_read_lock_holder_record",
        read_lock_holder_record
    ),
    code!(
        "persistence.sqlite._state.common:_rewrite_lock_file",
        rewrite_lock_file
    ),
    code!(
        "persistence.sqlite._state.common:_write_lock_holder_record",
        write_lock_holder_record
    ),
    code!(
        "persistence.sqlite._state.common:_clear_lock_holder_record",
        clear_lock_holder_record
    ),
    code!(
        "persistence.sqlite._state.common:_lock_holder_provably_dead",
        lock_holder_provably_dead
    ),
    code!(
        "persistence.sqlite._state.common:_acquire_db_flock",
        acquire_db_flock
    ),
    code!(
        "persistence.sqlite._state.common:_describe_lock_holder",
        describe_lock_holder
    ),
    code!(
        "persistence.sqlite._state.common:_acquire_msvcrt_lock",
        acquire_msvcrt_lock
    ),
    code!(
        "persistence.sqlite._state.common:fts_rebuild_admission",
        fts_rebuild_admission
    ),
    code!("persistence.sqlite._state.common:_json_or", json_or),
    code!(
        "persistence.sqlite._state.common:path_is_under",
        path_is_under
    ),
];
